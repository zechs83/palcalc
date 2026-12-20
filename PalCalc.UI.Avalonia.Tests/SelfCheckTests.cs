using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class SelfCheckTests
{
    [TestMethod]
    public void OnlyTheFlagAsTheFirstArgument_StartsTheCheck()
    {
        Assert.IsTrue(SelfCheck.IsRequested(["--self-check"]));
        Assert.IsTrue(SelfCheck.IsRequested(["--SELF-CHECK", "/saves/world"]));
        Assert.IsFalse(SelfCheck.IsRequested([]));
        Assert.IsFalse(SelfCheck.IsRequested(["/saves/world", "--self-check"]));
    }

    [TestMethod]
    public void Version_HasNoBuildSuffix()
    {
        Assert.AreEqual("1.0.0", SelfCheck.AppVersion);
    }

    [TestMethod]
    public void LibOozCheck_Passes_OnLinuxX64()
    {
        if (!OperatingSystem.IsLinux())
            Assert.Inconclusive("libooz.so is built for linux-x64.");

        var output = new StringWriter();
        var code = SelfCheck.Run([SelfCheck.Flag], output);

        Assert.AreEqual(0, code, output.ToString());
        StringAssert.Contains(output.ToString(), "OK   libooz");
        // RUST-SOLVER: remove with the C# bridge (see rust/README.md).
        StringAssert.Contains(output.ToString(), "OK   rust solver");
    }

    [TestMethod]
    public void SaveCheck_ReportsTheSave_OrTheError()
    {
        var output = new StringWriter();
        var code = SelfCheck.Run([SelfCheck.Flag, "/saves/world"], output, new FailingSaves());

        Assert.AreEqual(1, code);
        StringAssert.Contains(output.ToString(), "FAIL save: No Level.sav there.");
    }

    private sealed class FailingSaves : ISaveLoadService
    {
        public LoadedSave Load(string path) => throw new SaveLoadException("No Level.sav there.");
    }
}
