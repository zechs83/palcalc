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
            // The target list comes from the embedded game data. LoadEmbedded caches the parse,
            // and the solver screen uses that same database. Game Settings live on the load
            // screen and on the Breeding tree left sidebar; Solve reads that object when it
            // builds the search. Filters is shared so the Filters tab, Solve, and Breeding
            // tree all see the same source pals. Load save lists every pal in the save.
            // Breeding tree uses Game Settings again to notice a Gender Reverser on a wild catch.
            // That tab also binds Target, Filters, solver knobs, Solve, and the Target Pals
            // list so the workspace stays in sync with the stepped tabs.
            var database = PalDB.LoadEmbedded();
            var loadSave = new LoadSaveViewModel(new SaveLoadService(), new AvaloniaSaveFilePicker());
            var filters = new FiltersViewModel(loadSave, database);
            loadSave.AttachFilters(filters);
            var target = new TargetSelectionViewModel(database);
            var settings = new SolverSettingsViewModel();
            desktop.MainWindow = new MainWindow
            {
                DataContext = new MainWindowViewModel(
                    loadSave,
                    target,
                    new SolverResultsViewModel(loadSave, target, database, filters: filters, settings: settings),
                    database,
                    filters),
            };
        }

        base.OnFrameworkInitializationCompleted();
    }
}
