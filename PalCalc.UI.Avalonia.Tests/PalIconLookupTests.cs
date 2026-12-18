using PalCalc.UI.Avalonia.BreedingTree;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class PalIconLookupTests
{
    [TestMethod]
    public void Catalog_FindsTheLinkedPortraitFolder()
    {
        var folder = PalIconCatalog.FindPalsDirectory();
        Assert.IsNotNull(folder);
        Assert.Contains("SheepBall.png", PalIconCatalog.FileNames);
        Assert.Contains("Human.png", PalIconCatalog.FileNames);
    }

    [TestMethod]
    public void Match_IsCaseInsensitive_AndRejectsAPath()
    {
        var files = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { "SheepBall.png" };

        var hit = PalIconLookup.Match("sheepball", "Lamball", files);
        Assert.IsTrue(hit.HasIcon);
        StringAssert.EndsWith(hit.ResourceUri, "SheepBall.png");

        var miss = PalIconLookup.Match("NotARealPal", "Nope", files);
        Assert.IsFalse(miss.HasIcon);
        Assert.AreEqual("N", miss.Initials);

        Assert.IsNull(PalIconLookup.FileName("Pals/SheepBall"));
        Assert.IsNull(PalIconLookup.FileName("..\\SheepBall"));
    }
}
