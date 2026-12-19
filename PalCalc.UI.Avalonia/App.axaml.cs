using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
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
            // screen and on the Breeding tree left sidebar; Solve reads that object when it
            // builds the search. Filters is shared so the Filters tab, Solve, and Breeding
            // tree all see the same source pals. Load save lists every pal in the save.
            // Breeding tree uses Game Settings again to notice a Gender Reverser on a wild catch.
            // That tab also binds Target, Filters, solver knobs, Solve, and the Target Pals
            // list so the workspace stays in sync with the stepped tabs.
            // RememberedSettings reads data/settings.json, data/targets.json, and
            // data/presets.json beside the app before the window shows, then writes them
            // back as things change. The dashboard's Target Pals list and the Passive Skill
            // Presets are saved; the Target tab's editor never is.
            var database = PalDB.LoadEmbedded();
            var loadSave = new LoadSaveViewModel(new SaveLoadService(), new AvaloniaSaveFilePicker(), SaveLocator.FindAll);
            var filters = new FiltersViewModel(loadSave, database);
            loadSave.AttachFilters(filters);
            var target = new TargetSelectionViewModel(database);
            var settings = new SolverSettingsViewModel();
            var window = new MainWindowViewModel(
                loadSave,
                target,
                new SolverResultsViewModel(loadSave, target, database, filters: filters, settings: settings),
                database,
                filters);
            var remembered = new RememberedSettings(window, new PortableSettingsStore(PortableSettingsStore.DefaultDataFolder()), database);
            remembered.Restore();

            var mainWindow = new MainWindow { DataContext = window };
            // Write anything still waiting for the save delay before the app exits.
            mainWindow.Closing += (_, _) => remembered.Flush();
            desktop.MainWindow = mainWindow;
            _ = loadSave.DetectSavesAsync();
            // "Start here next time": load the last save and open the dashboard.
            _ = window.StartAsync();
        }

        base.OnFrameworkInitializationCompleted();
    }
}
