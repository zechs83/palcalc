using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class AboutViewModelTests
{
    private static readonly AboutViewModel About = new();

    private static string TextOf(AboutLine line) => string.Concat(line.Parts.Select(part => part.Text));

    [TestMethod]
    public void EveryLink_IsHttps_AndParses()
    {
        var links = About.AllLinks.ToList();

        Assert.IsGreaterThan(20, links.Count);
        foreach (var link in links)
        {
            Assert.IsTrue(link.Url!.StartsWith("https://", StringComparison.Ordinal), link.Url);
            Assert.IsNotNull(link.Uri);
        }
    }

    [TestMethod]
    public void CreditsTheOriginalAuthor_AndPointsIssuesAndReleasesHere()
    {
        Assert.AreEqual("PalCalc Avalonia Edition", About.Title);
        Assert.AreEqual("by zechs83", About.EditionAuthor);
        Assert.AreEqual("Based on the original PalCalc by Tyler Camp", About.Author);
        var urls = About.Links.SelectMany(line => line.Parts).Where(part => part.IsLink).Select(part => part.Url).ToList();
        CollectionAssert.Contains(urls, "https://github.com/zechs83/palcalc/issues");
        CollectionAssert.Contains(urls, "https://github.com/zechs83/palcalc/releases");
        CollectionAssert.Contains(urls, "https://github.com/tylercamp/palcalc");
    }

    [TestMethod]
    public void ShowsThePocketPairDisclaimer()
    {
        var text = string.Join(" ", About.Disclaimer);
        StringAssert.Contains(text, "not affiliated with Palworld or Pocket Pair, Inc.");
        StringAssert.Contains(text, "All Palworld assets are owned by Pocket Pair, Inc.");
    }

    [TestMethod]
    public void Libraries_IncludeTheLibOozGplNotice()
    {
        var ooz = About.Libraries.Select(TextOf).Single(text => text.Contains("libooz", StringComparison.Ordinal));
        StringAssert.Contains(ooz, "GPL-3.0-or-later");
        Assert.IsTrue(About.Libraries.Any(line => TextOf(line).StartsWith("Avalonia UI", StringComparison.Ordinal)));
        Assert.IsTrue(About.Libraries.Any(line => TextOf(line).StartsWith("CommunityToolkit.Mvvm", StringComparison.Ordinal)));
    }

    [TestMethod]
    public void KeepsAllFourTranslationCredits_FromTheOriginal()
    {
        CollectionAssert.AreEqual(
            new[] { "zh-Hans", "ko", "tr", "ja" },
            About.Translations.Select(translation => translation.Language.Split('|')[1].Trim()).ToArray());
        Assert.AreEqual(5, About.Translations.Sum(translation => translation.Translators.Count));
    }

    [TestMethod]
    public void NoXboxCredit_BecauseXboxSavesAreNotSupported()
    {
        Assert.IsFalse(About.References.Any(line => TextOf(line).Contains("Xbox", StringComparison.Ordinal)));
    }
}
