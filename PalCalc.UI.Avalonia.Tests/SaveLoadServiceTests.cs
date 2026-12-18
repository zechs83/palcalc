using System.Text;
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
    public void OodleHeaderWithoutNativeLibrary_ExplainsWhy()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        using (var stream = File.Create(Path.Combine(world, "Level.sav")))
        using (var writer = new BinaryWriter(stream))
        {
            writer.Write(100);
            writer.Write(10);
            writer.Write(Encoding.ASCII.GetBytes("PlM1"));
        }

        var ex = Assert.ThrowsExactly<SaveLoadException>(() => new SaveLoadService().Load(world));

        StringAssert.Contains(ex.Message, "Oodle");
    }
}
