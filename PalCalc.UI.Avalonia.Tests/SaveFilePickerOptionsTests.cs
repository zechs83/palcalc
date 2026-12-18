using Avalonia.Platform.Storage;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class SaveFilePickerOptionsTests
{
    [TestMethod]
    public void OpenOptions_OfferLevelSavThenAllFiles()
    {
        var options = AvaloniaSaveFilePicker.CreateOpenOptions();

        Assert.IsFalse(options.AllowMultiple);
        Assert.IsNotNull(options.Title);
        StringAssert.Contains(options.Title, "Level.sav");
        Assert.IsNotNull(options.FileTypeFilter);
        Assert.HasCount(2, options.FileTypeFilter);

        var palworld = options.FileTypeFilter[0];
        Assert.IsNotNull(palworld.Patterns);
        CollectionAssert.Contains(palworld.Patterns.ToList(), "Level.sav");
        CollectionAssert.Contains(palworld.Patterns.ToList(), "*.sav");
        Assert.AreSame(palworld, options.SuggestedFileType);

        var all = options.FileTypeFilter[1];
        Assert.AreEqual(FilePickerFileTypes.All.Name, all.Name);
        CollectionAssert.AreEquivalent(FilePickerFileTypes.All.Patterns!.ToList(), all.Patterns!.ToList());
    }
}
