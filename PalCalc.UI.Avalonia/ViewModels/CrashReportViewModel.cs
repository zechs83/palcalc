namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Text for the "Something went wrong" window shown when an error reaches the top of
/// the app. The app keeps running after it closes; the error is already in the log.
/// </summary>
public sealed class CrashReportViewModel(Exception error, string logPath)
{
    public const string IssuesUrl = AboutViewModel.RepoUrl + "/issues";

    public string Heading => "Something went wrong";

    public string Message =>
        "PalCalc Avalonia Edition hit an error it didn't expect. You can keep using it, " +
        "but if something looks wrong, restart the app. Your settings and Target Pals are saved.";

    /// <summary>The error's own message, for the details box.</summary>
    public string ErrorText
    {
        get
        {
            var message = string.IsNullOrWhiteSpace(error.Message) ? "No details were given." : error.Message.Trim();
            return $"{error.GetType().Name}: {message}";
        }
    }

    public string LogPath { get; } = logPath;

    public string LogFolder => Path.GetDirectoryName(LogPath) ?? "";

    public string ReportHelp =>
        "To report it, open an issue and attach log.txt from the log folder. " +
        "The log lists file paths on your computer, so look it over before sharing.";

    public Uri IssuesUri => new(IssuesUrl);
}
