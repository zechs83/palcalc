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
            // Hand-wired on purpose. Two screens don't need a DI container yet.
            // The target list comes from the embedded game data. LoadEmbedded caches the parse.
            var database = PalDB.LoadEmbedded();
            desktop.MainWindow = new MainWindow
            {
                DataContext = new MainWindowViewModel(
                    new LoadSaveViewModel(new SaveLoadService(), new AvaloniaFolderPicker()),
                    new TargetSelectionViewModel(database)),
            };
        }

        base.OnFrameworkInitializationCompleted();
    }
}
