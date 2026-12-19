using PalCalc.Model;
using Serilog;
using Serilog.Events;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Sets up logging for the app: the terminal (as before) plus <c>log.txt</c> in the
/// data folder beside the app, so a user who double-clicked the download still has a
/// file to attach to a bug report.
/// </summary>
/// <remarks>
/// The file keeps Information and above; the save reader's Debug chatter would fill it
/// on every load. It rolls over at 1 MB and keeps one older copy (<c>log_001.txt</c>), so
/// it never grows past about 2 MB. If the folder can't be written, Serilog skips the file
/// quietly and the app carries on.
/// </remarks>
public static class AppLogging
{
    public const string LogFileName = "log.txt";
    public const long MaxLogBytes = 1024 * 1024;

    public static string LogPath(string dataFolder) => Path.Combine(dataFolder, LogFileName);

    public static void Start(string dataFolder)
    {
        Log.Logger = new LoggerConfiguration()
            .PalCommon()
            .WriteTo.File(
                Logging.MessageFormat,
                LogPath(dataFolder),
                restrictedToMinimumLevel: LogEventLevel.Information,
                fileSizeLimitBytes: MaxLogBytes,
                rollOnFileSizeLimit: true,
                retainedFileCountLimit: 2)
            .CreateLogger();
    }
}
