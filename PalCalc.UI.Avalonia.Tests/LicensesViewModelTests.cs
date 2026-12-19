using System.Text.RegularExpressions;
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
        // The release build fills in whichever libooz commit it just built, so we only
        // check that some exact commit is named, not which one.
        StringAssert.Matches(licenses.Documents[1].Text, new Regex(@"https://github\.com/zao/ooz/tree/[0-9a-f]{40}\b"));
        StringAssert.Contains(licenses.Documents[1].Text, "https://github.com/zechs83/ooz");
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
