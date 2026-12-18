using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class SaveFolderResolverTests
{
    [TestMethod]
    public void EmptyInput_AsksForAPath()
    {
        var ex = Assert.ThrowsExactly<SaveLoadException>(() => SaveFolderResolver.ResolveWorldFolder("   "));

        StringAssert.Contains(ex.Message, "Enter a save folder");
    }

    [TestMethod]
    public void MissingPath_NamesThePath()
    {
        using var tree = new TempSaveTree();
        var missing = Path.Combine(tree.Root, "nope");

        var ex = Assert.ThrowsExactly<SaveLoadException>(() => SaveFolderResolver.ResolveWorldFolder(missing));

        StringAssert.Contains(ex.Message, "Couldn't find");
        StringAssert.Contains(ex.Message, missing);
    }

    [TestMethod]
    public void Tilde_ExpandsBeforeTheLookup()
    {
        using var tree = new TempSaveTree();

        var ex = Assert.ThrowsExactly<SaveLoadException>(() => SaveFolderResolver.ResolveWorldFolder("~/missing-world", tree.Root));

        StringAssert.Contains(ex.Message, Path.Combine(tree.Root, "missing-world"));
    }

    [TestMethod]
    public void QuotedLevelSavPath_UsesTheParentFolder()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        var level = tree.Touch(world, "Level.sav");

        var resolved = SaveFolderResolver.ResolveWorldFolder("\"" + level + "\"");

        Assert.AreEqual(Path.GetFullPath(world), resolved);
    }

    [TestMethod]
    public void FileOutsideASave_IsRejected()
    {
        using var tree = new TempSaveTree();
        var notes = tree.Touch(tree.Root, "notes.txt");

        var ex = Assert.ThrowsExactly<SaveLoadException>(() => SaveFolderResolver.ResolveWorldFolder(notes));

        StringAssert.Contains(ex.Message, "doesn't look like a Palworld save");
    }

    [TestMethod]
    public void PickedLevelSav_BecomesTheParentFolder()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        var level = Path.Combine(world, "Level.sav");

        // The file doesn't have to exist yet. The name is enough to mean "the folder around it".
        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.NormalizeSavePath(level));
        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.NormalizeSavePath("  \"" + level + "\"  "));
    }

    [TestMethod]
    public void FolderPath_StaysAFolder()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        tree.Touch(world, "Level.sav");
        var players = tree.DirectoryAt("world", "Players");

        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.NormalizeSavePath(world));
        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.NormalizeSavePath("  \"" + world + Path.DirectorySeparatorChar + "\"  "));
        // A folder the user typed stays that folder. Only a file path climbs to the world.
        Assert.AreEqual(Path.GetFullPath(players), SaveFolderResolver.NormalizeSavePath(players));
    }

    [TestMethod]
    public void QuotesWhitespaceAndLevelSavCasing_ResolveToTheFolder()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        var level = Path.Combine(world, "level.sav");

        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.NormalizeSavePath(" \t'" + world + "' \r\n"));
        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.NormalizeSavePath("\"" + level + "\""));
    }

    [TestMethod]
    public void AnyFileInsideTheSave_UsesTheWorldFolder()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        tree.Touch(world, "Level.sav");
        var meta = tree.Touch(world, "LevelMeta.sav");
        var player = tree.Touch(tree.DirectoryAt("world", "Players"), "000000.sav");

        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.NormalizeSavePath("  \"" + meta + "\"  "));
        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.ResolveWorldFolder(meta));
        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.NormalizeSavePath(player));
        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.ResolveWorldFolder(player));
    }

    [TestMethod]
    public void WorldFolder_IsReturnedAsAFullPath()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        tree.Touch(world, "Level.sav");

        var resolved = SaveFolderResolver.ResolveWorldFolder(world + Path.DirectorySeparatorChar);

        Assert.AreEqual(Path.GetFullPath(world), resolved);
    }

    [TestMethod]
    public void LevelSibling_CountsAsAWorld()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        tree.Touch(world, "Level-1.sav");

        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.ResolveWorldFolder(world));
    }

    [TestMethod]
    public void LevelMetaAlone_IsNotAWorld()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        tree.Touch(world, "LevelMeta.sav");

        var ex = Assert.ThrowsExactly<SaveLoadException>(() => SaveFolderResolver.ResolveWorldFolder(world));

        StringAssert.Contains(ex.Message, "doesn't look like a Palworld save");
    }

    [TestMethod]
    public void ParentWithOneWorld_SelectsThatWorld()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("user", "only-world");
        tree.Touch(world, "Level.sav");

        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.ResolveWorldFolder(tree.DirectoryAt("user")));
    }

    [TestMethod]
    public void ParentWithTwoWorlds_ListsBoth()
    {
        using var tree = new TempSaveTree();
        tree.Touch(tree.DirectoryAt("user", "Alpha"), "Level.sav");
        tree.Touch(tree.DirectoryAt("user", "Beta"), "Level.sav");

        var ex = Assert.ThrowsExactly<SaveLoadException>(() => SaveFolderResolver.ResolveWorldFolder(tree.DirectoryAt("user")));

        StringAssert.Contains(ex.Message, "more than one world");
        StringAssert.Contains(ex.Message, "Alpha");
        StringAssert.Contains(ex.Message, "Beta");
    }

    [TestMethod]
    public void SaveGamesFolder_WithOneNestedWorld_SelectsIt()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("SaveGames", "userid", "world");
        tree.Touch(world, "Level.sav");

        Assert.AreEqual(Path.GetFullPath(world), SaveFolderResolver.ResolveWorldFolder(tree.DirectoryAt("SaveGames")));
    }
}
