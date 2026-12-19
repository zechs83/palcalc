using Avalonia.Controls;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Views;

public partial class MainWindow : Window
{
    private MainWindowViewModel? _window;

    public MainWindow()
    {
        InitializeComponent();
        DataContextChanged += (_, _) => AttachWindow(DataContext as MainWindowViewModel);
        AttachWindow(DataContext as MainWindowViewModel);
    }

    private void AttachWindow(MainWindowViewModel? window)
    {
        if (ReferenceEquals(_window, window))
            return;

        if (_window is not null)
            _window.ScrollSolveToRunRequested -= OnScrollSolveToRun;

        _window = window;
        if (_window is not null)
        {
            _window.ScrollSolveToRunRequested += OnScrollSolveToRun;
            _window.ConfirmResetAsync = () => ConfirmDialog.AskAsync(
                this,
                MainWindowViewModel.ResetConfirmTitle,
                MainWindowViewModel.ResetConfirmMessage,
                "Reset settings");

            // The Presets menu is in the shared Target editor, so one hookup covers
            // the Target tab and the dashboard.
            _window.Target.Presets.ConfirmAsync = (title, message, confirm) =>
                ConfirmDialog.AskAsync(this, title, message, confirm);
            _window.Target.Presets.AskNameAsync = (title, label, initial, validate) =>
                NameDialog.AskAsync(this, title, label, initial, validate);
        }
    }

    private void OnAbout(object? sender, global::Avalonia.Interactivity.RoutedEventArgs e) =>
        _ = new AboutWindow { DataContext = new AboutViewModel() }.ShowDialog(this);

    private void OnScrollSolveToRun(object? sender, EventArgs e) => SolveView.ScrollToRun();
}
