using Avalonia;
using PalCalc.UI.Avalonia.Services;
using Serilog;
using System;

namespace PalCalc.UI.Avalonia;

sealed class Program
{
    // Initialization code. Don't use any Avalonia, third-party APIs or any
    // SynchronizationContext-reliant code before AppMain is called: things aren't initialized
    // yet and stuff might break.
    [STAThread]
    public static int Main(string[] args)
    {
        // `--self-check [save folder]` tests a download without a window. Checked first,
        // so it never creates data/ or log.txt.
        if (SelfCheck.IsRequested(args))
            return SelfCheck.Run(args, Console.Out);

        // SaveReader reports parse problems through Serilog. This only configures
        // the logger (terminal plus data/log.txt); it doesn't touch Avalonia, so it's
        // safe before the app starts.
        AppLogging.Start(PortableSettingsStore.DefaultDataFolder());
        Log.Information("PalCalc Avalonia Edition starting");

        // Errors on the UI thread get the "Something went wrong" window (see App).
        // These two catch the rest, so at least the log says what happened.
        AppDomain.CurrentDomain.UnhandledException += (_, e) =>
        {
            Log.Fatal(e.ExceptionObject as Exception, "Unhandled error; the app is closing");
            Log.CloseAndFlush();
        };
        TaskScheduler.UnobservedTaskException += (_, e) =>
        {
            Log.Error(e.Exception, "Background task error");
            e.SetObserved();
        };

        try
        {
            return BuildAvaloniaApp()
                .StartWithClassicDesktopLifetime(args);
        }
        catch (Exception ex)
        {
            Log.Fatal(ex, "The app stopped because of an error");
            throw;
        }
        finally
        {
            Log.CloseAndFlush();
        }
    }

    // Avalonia configuration, don't remove; also used by visual designer.
    public static AppBuilder BuildAvaloniaApp()
        => AppBuilder.Configure<App>()
            .UsePlatformDetect()
#if DEBUG
            .WithDeveloperTools()
#endif
            .WithInterFont()
            .LogToTrace();
}
