using System.Text;
using PalCalc.SaveReader;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class SaveLoadServiceTests
{
    [TestMethod]
    public void MissingFolder_UsesTheResolverMessage()
    {
        var missing = Path.Combine(Path.GetTempPath(), "palcalc-missing-" + Guid.NewGuid().ToString("N"));

        var ex = Assert.ThrowsExactly<SaveLoadException>(() => new SaveLoadService().Load(missing));

        StringAssert.Contains(ex.Message, "Couldn't find");
    }

    [TestMethod]
    public void EmptyLevelSav_ReportsAnUnreadableSave()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        tree.Touch(world, "Level.sav");

        var ex = Assert.ThrowsExactly<SaveLoadException>(() => new SaveLoadService().Load(world));

        StringAssert.Contains(ex.Message, "couldn't read Level.sav");
    }

    [TestMethod]
    public void OodleHeader_ExplainsAMissingLibraryOrAnUnreadableFile()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        using (var stream = File.Create(Path.Combine(world, "Level.sav")))
        using (var writer = new BinaryWriter(stream))
        {
            // A PlM1 marker with no real Kraken bytes. The header is enough to
            // recognize Oodle; the payload is not a save.
            writer.Write(100);
            writer.Write(10);
            writer.Write(Encoding.ASCII.GetBytes("PlM1"));
        }

        var ex = Assert.ThrowsExactly<SaveLoadException>(() => new SaveLoadService().Load(world));

        // linux-x64 ships libooz.so, so this reaches the "couldn't read" path.
        // A system without the library still gets the fallback that names Oodle.
        if (LibOoz.IsMissingDependencies)
            StringAssert.Contains(ex.Message, "Oodle");
        else
            StringAssert.Contains(ex.Message, "couldn't read Level.sav");
    }
}
