using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;
using Serilog;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class AppLoggingTests
{
    // Serilog's logger is global, so this one doesn't run alongside other tests.
    [TestMethod]
    [DoNotParallelize]
    public void LogFile_GoesInTheDataFolder_AndSkipsDebugChatter()
    {
        var folder = Path.Combine(Path.GetTempPath(), "palcalc-log-" + Guid.NewGuid().ToString("N"));
        try
        {
            AppLogging.Start(folder);
            Log.Debug("debug line nobody needs");
            Log.Information("info line for the report");
            Log.CloseAndFlush();

            var path = AppLogging.LogPath(folder);
            Assert.AreEqual(Path.Combine(folder, "log.txt"), path);
            var text = File.ReadAllText(path);
            StringAssert.Contains(text, "info line for the report");
            Assert.IsFalse(text.Contains("debug line nobody needs", StringComparison.Ordinal));
        }
        finally
        {
            Log.Logger = Serilog.Core.Logger.None;
            if (Directory.Exists(folder))
                Directory.Delete(folder, recursive: true);
        }
    }

    [TestMethod]
    public void CrashReport_SaysWhatHappened_AndWhereTheLogIs()
    {
        var report = new CrashReportViewModel(new InvalidOperationException("The tree had no root."), "/apps/palcalc/data/log.txt");

        Assert.AreEqual("InvalidOperationException: The tree had no root.", report.ErrorText);
        Assert.AreEqual("/apps/palcalc/data", report.LogFolder);
        Assert.AreEqual("https://github.com/zechs83/palcalc/issues", report.IssuesUri.ToString());
        StringAssert.Contains(report.ReportHelp, "log.txt");
        StringAssert.Contains(report.Message, "Your settings and Target Pals are saved.");
    }

    [TestMethod]
    public void CrashReport_HandlesAnErrorWithNoMessage()
    {
        var report = new CrashReportViewModel(new BlankError(), "log.txt");
        Assert.AreEqual("BlankError: No details were given.", report.ErrorText);
    }

    private sealed class BlankError : Exception
    {
        public override string Message => "";
    }
}
