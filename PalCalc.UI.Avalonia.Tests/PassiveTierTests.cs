using PalCalc.Model;
using PalCalc.UI.Avalonia.BreedingTree;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class PassiveTierTests
{
    [TestMethod]
    public void Classify_MatchesTheWpfPassiveRanks()
    {
        Assert.AreEqual(PassiveTier.Rainbow, PassiveTierClassifier.Classify(4));
        Assert.AreEqual(PassiveTier.Rainbow, PassiveTierClassifier.Classify(5));
        Assert.AreEqual(PassiveTier.Gold, PassiveTierClassifier.Classify(3));
        Assert.AreEqual(PassiveTier.Gold, PassiveTierClassifier.Classify(2));
        Assert.AreEqual(PassiveTier.Silver, PassiveTierClassifier.Classify(1));
        Assert.AreEqual(PassiveTier.Negative, PassiveTierClassifier.Classify(-1));
        Assert.AreEqual(PassiveTier.Negative, PassiveTierClassifier.Classify(-3));
        Assert.AreEqual(PassiveTier.Random, PassiveTierClassifier.Classify(new RandomPassiveSkill()));
    }

    [TestMethod]
    public void ChevronCount_FollowsTheRank()
    {
        Assert.AreEqual(1, PassiveTierClassifier.ChevronCount(1, random: false));
        Assert.AreEqual(2, PassiveTierClassifier.ChevronCount(2, random: false));
        Assert.AreEqual(3, PassiveTierClassifier.ChevronCount(3, random: false));
        Assert.AreEqual(4, PassiveTierClassifier.ChevronCount(4, random: false));
        Assert.AreEqual(3, PassiveTierClassifier.ChevronCount(-3, random: false));
        Assert.AreEqual(1, PassiveTierClassifier.ChevronCount(0, random: true));
    }

    [TestMethod]
    public void BredCard_ShowsATotalClockWhenThePlanHasEarlierSteps()
    {
        var first = BreedingTreeSamples.Breed(
            "Cattiva",
            BreedingTreeSamples.Owned("Lamball", PalGender.MALE),
            BreedingTreeSamples.Owned("Foxparks", PalGender.FEMALE),
            2);
        var second = BreedingTreeSamples.Breed(
            "Jolthog",
            first,
            BreedingTreeSamples.Owned("Depresso", PalGender.MALE),
            3);

        var layout = BreedingTreeLayoutBuilder.Build(second);
        var target = layout.Nodes.Single(node => node.IsTarget);
        var earlier = layout.Nodes.Single(node => node.SpeciesName == "Cattiva" && node.Source == BreedingTreeSource.Bred);

        StringAssert.Contains(target.DetailText, "3 attempts -");
        StringAssert.Contains(target.DetailText, "(");
        StringAssert.Contains(earlier.DetailText, "2 attempts -");
        Assert.IsFalse(earlier.DetailText.Contains('(', StringComparison.Ordinal));
    }
}
