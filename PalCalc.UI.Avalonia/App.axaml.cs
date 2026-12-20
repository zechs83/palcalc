using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Threading;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;
using PalCalc.UI.Avalonia.Views;

namespace PalCalc.UI.Avalonia;

public partial class App : Application
{
    public override void Initialize()
    {
        AvaloniaXamlLoader.Load(this);
    }

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            // Hand-wired on purpose. Five screens don't need a DI container yet.
            // Browse picks Level.sav; the load screen stores the folder that contains it.
            // The save dropdown also lists Steam saves SaveLocator finds on this computer.
            // The target list comes from the embedded game data. LoadEmbedded caches the parse,
            // and the solver screen uses that same database. Game Settings live on the load
            // screen and on the Breeding Dashboard & Tree left sidebar; Solve reads that object when it
            // builds the search. Filters is shared so the Filters tab, Solve, and Breeding
            // tree all see the same source pals. Load save lists every pal in the save.
            // Breeding Dashboard & Tree uses Game Settings again to notice a Gender Reverser on a wild catch.
            // That tab also binds Target, Filters, solver knobs, Solve, and the Target Pals
            // list so the workspace stays in sync with the stepped tabs.
            // RememberedSettings reads data/settings.json, data/targets.json, and
            // data/presets.json beside the app before the window shows, then writes them
            // back as things change. The dashboard's Target Pals list and the Passive Skill
            // Presets are saved; the Target tab's editor never is. Program.Main already set up
            // data/log.txt, and an error that reaches the UI thread shows CrashDialog.
            var database = PalDB.LoadEmbedded();
            var loadSave = new LoadSaveViewModel(new SaveLoadService(), new AvaloniaSaveFilePicker(), SaveLocator.FindAll);
            var filters = new FiltersViewModel(loadSave, database);
            loadSave.AttachFilters(filters);
            var target = new TargetSelectionViewModel(database);
            var settings = new SolverSettingsViewModel();
            var window = new MainWindowViewModel(
                loadSave,
                target,
                // RUST-SOLVER: SelectableSolverEngine runs the solver picked in Settings, with the
                // C# solver as fallback. Without the C# bridge, drop the engine argument.
                new SolverResultsViewModel(
                    loadSave, target, database,
                    engine: new SelectableSolverEngine(() => settings.UseRustSolver),
                    filters: filters, settings: settings),
                database,
                filters);
            var remembered = new RememberedSettings(window, new PortableSettingsStore(PortableSettingsStore.DefaultDataFolder()), database);
            remembered.Restore();

            var mainWindow = new MainWindow { DataContext = window };
            Dispatcher.UIThread.UnhandledException += (_, e) => OnUnhandledError(mainWindow, e);
            // Write anything still waiting for the save delay before the app exits.
            mainWindow.Closing += (_, _) => remembered.Flush();
            desktop.MainWindow = mainWindow;
            _ = loadSave.DetectSavesAsync();
            // "Start here next time": load the last save and open the dashboard.
            _ = window.StartAsync();
        }

        base.OnFrameworkInitializationCompleted();
    }

    private bool _showingCrash;

    /// <summary>
    /// An error reached the top of the UI thread. It goes to the log, the user gets the
    /// "Something went wrong" window, and the app keeps running instead of vanishing.
    /// Only one of those windows shows at a time; repeats are just logged.
    /// </summary>
    private void OnUnhandledError(MainWindow owner, DispatcherUnhandledExceptionEventArgs e)
    {
        Serilog.Log.Error(e.Exception, "Unhandled error on the UI thread");
        e.Handled = true;
        if (_showingCrash || !owner.IsVisible)
            return;

        _showingCrash = true;
        var report = new CrashReportViewModel(e.Exception, AppLogging.LogPath(PortableSettingsStore.DefaultDataFolder()));
        var dialog = new CrashDialog { DataContext = report };
        dialog.Closed += (_, _) => _showingCrash = false;
        _ = dialog.ShowDialog(owner);
    }
}
