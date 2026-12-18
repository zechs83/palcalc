using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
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
            // Hand-wired on purpose. One window doesn't need a DI container yet.
            desktop.MainWindow = new MainWindow
            {
                DataContext = new LoadSaveViewModel(new SaveLoadService(), new AvaloniaFolderPicker()),
            };
        }

        base.OnFrameworkInitializationCompleted();
    }
}
