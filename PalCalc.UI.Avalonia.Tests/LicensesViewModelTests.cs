using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class LicensesViewModelTests
{
    [TestMethod]
    public void AllThreeLicenseTexts_AreBuiltIn()
    {
        var licenses = new LicensesViewModel();

        CollectionAssert.AreEqual(
            new[] { "LICENSE.txt", "THIRD-PARTY-NOTICES.txt", "GPL-3.0.txt" },
            licenses.Documents.Select(document => document.FileName).ToArray());
        StringAssert.Contains(licenses.Documents[0].Text, "Copyright 2024, Tyler Camp");
        StringAssert.Contains(licenses.Documents[1].Text, "GPL-3.0-or-later");
        StringAssert.Contains(licenses.Documents[1].Text, "https://github.com/zao/ooz/tree/ff5aeb9e45e362e8d6bb1199aa82406285dd2a18");
        StringAssert.Contains(licenses.Documents[1].Text, "https://github.com/zechs83/ooz/tree/ff5aeb9e45e362e8d6bb1199aa82406285dd2a18");
        StringAssert.Contains(licenses.Documents[1].Text, "https://github.com/powzix/ooz");
        StringAssert.Contains(licenses.Documents[2].Text, "GNU GENERAL PUBLIC LICENSE");
        StringAssert.Contains(licenses.Documents[2].Text, "Version 3, 29 June 2007");
        Assert.AreSame(licenses.Documents[0], licenses.Selected);
    }

    [TestMethod]
    public void About_ShowsTheVersion()
    {
        Assert.AreEqual("Version 1.0.0", new AboutViewModel().VersionLabel);
    }
}
