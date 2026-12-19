using Avalonia.Controls;
using Avalonia.Interactivity;
using Avalonia.Platform.Storage;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Views;

/// <summary>The "Something went wrong" window. See <see cref="CrashReportViewModel"/>.</summary>
public partial class CrashDialog : Window
{
    public CrashDialog()
    {
        InitializeComponent();
    }

    private CrashReportViewModel? Report => DataContext as CrashReportViewModel;

    private async void OnOpenLogFolder(object? sender, RoutedEventArgs e)
    {
        if (Report is not { LogFolder.Length: > 0 } report || !Directory.Exists(report.LogFolder))
            return;

        try
        {
            await Launcher.LaunchDirectoryInfoAsync(new DirectoryInfo(report.LogFolder));
        }
        catch (Exception)
        {
            // The path is on screen to copy by hand if the file manager won't open.
        }
    }

    private async void OnReport(object? sender, RoutedEventArgs e)
    {
        if (Report is null)
            return;

        try
        {
            await Launcher.LaunchUriAsync(Report.IssuesUri);
        }
        catch (Exception)
        {
            // Nothing else to do; the browser just didn't open.
        }
    }

    private void OnClose(object? sender, RoutedEventArgs e) => Close();
}
