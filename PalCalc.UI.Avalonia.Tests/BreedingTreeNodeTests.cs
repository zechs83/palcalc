using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.UI.Avalonia.BreedingTree;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class BreedingTreeNodeTests
{
    [TestMethod]
    public void OwnedNode_UsesThePalboxTabSize_AndShowsBaseAndParty()
    {
        var settings = new GameSettings();
        settings.LocationTypeGridWidths[LocationType.Palbox] = 4;
        settings.LocationTypeGridHeights[LocationType.Palbox] = 2;

        var palbox = Node(BreedingTreeSamples.Owned("Lamball", PalGender.MALE, "Ace", index: 8), settings);
        Assert.AreEqual(BreedingTreeSource.Owned, palbox.Source);
        Assert.AreEqual("Owned", palbox.SourceLabel);
        Assert.AreEqual("Male", palbox.GenderLabel);
        Assert.AreEqual("♂", palbox.GenderSymbol);
        Assert.AreEqual("Ace", palbox.Nickname);
        Assert.AreEqual("Ace", palbox.TitleText);
        Assert.AreEqual("Palbox, tab 2 at (1,1)", palbox.LocationText);
        Assert.AreEqual("10", palbox.IvHp);
        Assert.AreEqual("20", palbox.IvAttack);
        Assert.AreEqual("30", palbox.IvDefense);
        Assert.IsFalse(palbox.UsesGenderReverser);

        var ownedBy = BreedingTreeLayoutBuilder.Build(
            BreedingTreeSamples.Owned("Lamball", PalGender.MALE),
            ownerNames: new Dictionary<string, string> { ["tree-player"] = "Robin" })
            .Nodes.Single(node => node.IsTarget);
        Assert.AreEqual("Owned by Robin", ownedBy.OwnerText);

        var party = Node(BreedingTreeSamples.Owned("Cattiva", PalGender.FEMALE, location: LocationType.PlayerParty));
        Assert.AreEqual("Party, slot 1", party.LocationText);
        Assert.AreEqual("♀", party.GenderSymbol);

        var basePal = Node(BreedingTreeSamples.Owned("Foxparks", PalGender.MALE, location: LocationType.Base));
        Assert.AreEqual("A base, slot (1,1)", basePal.LocationText);
    }

    [TestMethod]
    public void OwnedNode_MarksAGenderReverser()
    {
        var owned = BreedingTreeSamples.Owned("Lamball", PalGender.MALE, "Ace");
        var reversed = (OwnedPalReference)owned.WithGuaranteedGender(BreedingTreeSamples.Db, PalGender.FEMALE, true);

        var node = Node(reversed);

        Assert.AreEqual(BreedingTreeSource.Owned, node.Source);
        Assert.IsTrue(node.UsesGenderReverser);
        Assert.AreEqual("Female", node.GenderLabel);
        Assert.AreEqual("♀", node.GenderSymbol);
        Assert.AreEqual("⇄", node.ReverserSymbol);
        StringAssert.Contains(node.DetailText, "male");
        Assert.AreEqual("Ace", node.Nickname);
    }

    [TestMethod]
    public void WildNode_DescribesACatch_AndAGenderReverser()
    {
        var plain = Node(BreedingTreeSamples.Wild("Cattiva", reverser: false), database: BreedingTreeSamples.Db);
        Assert.AreEqual(BreedingTreeSource.Wild, plain.Source);
        Assert.AreEqual("Wild", plain.SourceLabel);
        Assert.AreEqual("Female", plain.GenderLabel);
        Assert.AreEqual("Wild catch", plain.LocationText);
        Assert.IsFalse(plain.UsesGenderReverser);
        Assert.AreEqual("-", plain.IvHp);
        StringAssert.Contains(plain.DetailText, "attempts -");

        var reversed = Node(BreedingTreeSamples.Wild("Cattiva", reverser: true), database: BreedingTreeSamples.Db);
        Assert.IsTrue(reversed.UsesGenderReverser);
        Assert.AreEqual("⇄", reversed.ReverserSymbol);
        Assert.AreEqual("♀", reversed.GenderSymbol);
    }

    [TestMethod]
    public void WildNode_UsesTheWildBadge_WhenGenderIsUnspecified()
    {
        var wild = new WildPalReference(
            "Lamball".ToPal(BreedingTreeSamples.Db),
            [],
            0,
            BreedingTreeSamples.Db.BreedingMechanics,
            AttackProfile.Inactive,
            new LevelRequirements(1, 1));

        var node = Node(wild);
        Assert.AreEqual("Wild", node.GenderLabel);
        Assert.AreEqual("⚤", node.GenderSymbol);
        Assert.IsFalse(node.UsesGenderReverser);
    }

    [TestMethod]
    public void BredNode_ShowsEggsTimeAndHighlightedPassives()
    {
        var required = new PassiveSkill("Swift", "SwiftTest", 1);
        var optional = new PassiveSkill("Runner", "RunnerTest", 1);
        var other = new PassiveSkill("Nimble", "NimbleTest", 1);
        var parent = BreedingTreeSamples.Owned("Lamball", PalGender.MALE, passives: [required, optional, other, new RandomPassiveSkill()]);
        var child = BreedingTreeSamples.Breed("Cattiva", parent, BreedingTreeSamples.Owned("Foxparks", PalGender.FEMALE), 4);

        var layout = BreedingTreeLayoutBuilder.Build(
            child,
            requiredPassives: [required],
            optionalPassives: [optional]);
        var bred = layout.Nodes.Single(node => node.IsTarget);

        Assert.AreEqual(BreedingTreeSource.Bred, bred.Source);
        Assert.AreEqual("Female", bred.GenderLabel);
        StringAssert.Contains(bred.DetailText, "4 attempts -");
        StringAssert.Contains(bred.DetailText, ":");
        Assert.IsTrue(bred.ShowIvs);
        Assert.AreEqual("80–100", bred.IvHp);
        Assert.AreEqual("-", bred.IvAttack);
        Assert.AreEqual("50", bred.IvDefense);

        var owned = layout.Nodes.Single(node => node.SpeciesName == "Lamball");
        Assert.AreEqual(BreedingTreePassiveRole.Required, owned.Passives.Single(chip => chip.Name == "Swift").Role);
        Assert.AreEqual(BreedingTreePassiveRole.Optional, owned.Passives.Single(chip => chip.Name == "Runner").Role);
        Assert.AreEqual(BreedingTreePassiveRole.Normal, owned.Passives.Single(chip => chip.Name == "Nimble").Role);
        Assert.AreEqual(PassiveTier.Random, owned.Passives.Single(chip => chip.Name == "(Random)").Tier);
    }

    [TestMethod]
    public void SurgeryNode_ListsTheSwapAndTheGold()
    {
        var removed = new PassiveSkill("Runner", "RunnerTest", 1);
        var added = new PassiveSkill("Swift", "SwiftTest", 1) { SurgeryCost = 2500 };
        var surgery = new SurgeryTablePalReference(
            BreedingTreeSamples.Owned("Foxparks", PalGender.FEMALE, passives: [removed]),
            [new ReplacePassiveSurgeryOperation(removed, added)]);

        var node = Node(surgery);

        Assert.AreEqual(BreedingTreeSource.Surgery, node.Source);
        Assert.AreEqual(2500, node.GoldCost);
        StringAssert.Contains(node.DetailText, "Surgery • 2,500g: Runner → Swift");
        Assert.AreEqual("Swift", node.Passives.Single(chip => chip.Role != BreedingTreePassiveRole.Random).Name);
        Assert.IsGreaterThan(layoutLeft(surgery), node.X);
    }

    [TestMethod]
    public void CompositeNode_SitsToTheRightOfBothOwnedPals()
    {
        var male = BreedingTreeSamples.Owned("Lamball", PalGender.MALE, "Buck", index: 0);
        var female = BreedingTreeSamples.Owned("Lamball", PalGender.FEMALE, "Doe", index: 1);
        var composite = new CompositeOwnedPalReference(male, female);
        var child = BreedingTreeSamples.Breed("Cattiva", composite, BreedingTreeSamples.Owned("Foxparks", PalGender.MALE));

        var layout = BreedingTreeLayoutBuilder.Build(child);
        var pair = layout.Nodes.Single(node => node.Source == BreedingTreeSource.Composite);
        var buck = layout.Nodes.Single(node => node.Nickname == "Buck");
        var doe = layout.Nodes.Single(node => node.Nickname == "Doe");

        Assert.AreEqual("Owned", pair.SourceLabel);
        Assert.AreEqual("Any", pair.GenderLabel);
        Assert.AreEqual("⚤", pair.GenderSymbol);
        StringAssert.Contains(pair.LocationText, "Male:");
        StringAssert.Contains(pair.LocationText, "Female:");
        Assert.IsLessThan(pair.X, buck.X);
        Assert.IsLessThan(pair.X, doe.X);
        Assert.IsLessThan(layout.Nodes.Single(node => node.IsTarget).X, pair.X);
    }

    [TestMethod]
    public void Icon_UsesTheSpeciesFile_AndFallsBackWhenItIsMissing()
    {
        var known = Node(BreedingTreeSamples.Owned("Lamball", PalGender.MALE));
        Assert.IsTrue(known.HasIcon);
        StringAssert.EndsWith(known.IconUri, "SheepBall.png");
        Assert.AreEqual("L", known.Initials);

        var variant = "ChickenPal_Gold".InternalToPal(BreedingTreeSamples.Db);
        var files = PalIconCatalog.FileNames;
        var match = PalIconLookup.Match(variant.InternalName, variant.Name, files);
        Assert.Contains("ChickenPal_Gold.png", files);
        Assert.IsTrue(match.HasIcon);
        StringAssert.EndsWith(match.ResourceUri, "ChickenPal_Gold.png");

        var missing = PalIconLookup.Match("NoSuchPal", "Mystery Beast", files);
        Assert.IsFalse(missing.HasIcon);
        Assert.IsNull(missing.ResourceUri);
        Assert.AreEqual("MB", missing.Initials);
        Assert.IsNull(PalIconLookup.FileName("../Human"));
        Assert.AreEqual("?", PalIconLookup.Initials(" ", null));
    }

    private static BreedingTreeNode Node(IPalReference pal, GameSettings? settings = null, PalDB? database = null) =>
        BreedingTreeLayoutBuilder.Build(pal, settings, database).Nodes.Single(node => node.IsTarget);

    private static double layoutLeft(IPalReference pal)
    {
        var layout = BreedingTreeLayoutBuilder.Build(pal);
        return layout.Nodes.Where(node => !node.IsTarget).Min(node => node.X);
    }
}
