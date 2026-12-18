using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class BreedingPathFormatterTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public void Format_DescribesSurgeryGoldAndAReplacedPassive()
    {
        var removed = new PassiveSkill("Runner", "RunnerTest", 1);
        var added = new PassiveSkill("Swift", "SwiftTest", 1) { SurgeryCost = 2500 };
        var surgery = new SurgeryTablePalReference(
            Owned("Foxparks", PalGender.FEMALE, passives: [removed]),
            [new ReplacePassiveSurgeryOperation(removed, added)]);

        var text = BreedingPathFormatter.Format(surgery);

        StringAssert.Contains(text, "surgery table");
        StringAssert.Contains(text, "Replace Runner with Swift for 2,500 gold.");
        StringAssert.Contains(text, "Total gold cost: 2,500.");
        StringAssert.Contains(text, "Gold spent: 2,500.");
        StringAssert.Contains(text, "Includes 1 surgery visit.");
        StringAssert.Contains(text, "Passives afterward: Swift");
        StringAssert.Contains(text, "Surgery doesn't add breeding time.");
    }

    [TestMethod]
    public void Format_NamesAGenderReverserOnAnOwnedPal()
    {
        var owned = Owned("Lamball", PalGender.MALE, "Ace");
        var reversed = (OwnedPalReference)owned.WithGuaranteedGender(Db, PalGender.FEMALE, true);
        var child = Breed("Jolthog", reversed, Owned("Cattiva", PalGender.FEMALE), 2);

        var text = BreedingPathFormatter.Format(reversed);

        StringAssert.Contains(text, "Gender Reverser");
        StringAssert.Contains(text, "owned male Lamball \"Ace\"");
        StringAssert.Contains(text, "counts as female");
        StringAssert.Contains(text, "The save has this pal as male.");
        StringAssert.Contains(text, "doesn't add breeding time");
        StringAssert.Contains(text, "Includes 1 Gender Reverser.");

        var bred = BreedingPathFormatter.Format(child);
        StringAssert.Contains(bred, "Step 1.");
        StringAssert.Contains(bred, "Gender Reverser");
        StringAssert.Contains(bred, "Step 2.");
        StringAssert.Contains(bred, "from step 1");
        StringAssert.Contains(bred, "The child is");
    }

    [TestMethod]
    public void Format_NamesAGenderReverserOnAWildCatch()
    {
        var wild = new WildPalReference(
            "Cattiva".ToPal(Db),
            [],
            1,
            Db.BreedingMechanics,
            AttackProfile.Inactive,
            new LevelRequirements(1, 1));
        var female = (WildPalReference)wild.WithGuaranteedGender(Db, PalGender.FEMALE, true);

        var text = BreedingPathFormatter.Format(female, database: Db);

        StringAssert.Contains(text, "wild female Cattiva");
        StringAssert.Contains(text, "Use a Gender Reverser so this catch counts as female without extra catches.");
    }

    [TestMethod]
    public void Format_UsesThePalboxTabSizeForOwnedLocations()
    {
        var settings = new GameSettings();
        settings.LocationTypeGridWidths[LocationType.Palbox] = 4;
        settings.LocationTypeGridHeights[LocationType.Palbox] = 2;

        var text = BreedingPathFormatter.Format(Owned("Lamball", PalGender.MALE, index: 8), settings);

        StringAssert.Contains(text, "Palbox (Tab 2 at (1,1))");
    }

    private static OwnedPalReference Owned(
        string name,
        PalGender gender,
        string? nickname = null,
        int index = 0,
        params PassiveSkill[] passives) =>
        new(
            new PalInstance
            {
                OwnerPlayerId = "formatter-player",
                Pal = name.ToPal(Db),
                Gender = gender,
                NickName = nickname,
                PassiveSkills = passives.ToList(),
                Location = new PalLocation
                {
                    ContainerId = "formatter-palbox",
                    Type = LocationType.Palbox,
                    Index = index,
                },
                IV_HP = 10,
                IV_Shot = 20,
                IV_Defense = 30,
                ActiveSkills = [],
                EquippedActiveSkills = [],
                Level = 1,
            },
            passives.ToList(),
            new IV_Set(IV_Value.Random, IV_Value.Random, IV_Value.Random),
            AttackProfile.Inactive);

    private static BredPalReference Breed(string child, IPalReference parent1, IPalReference parent2, int eggs) =>
        new(
            new GameSettings(),
            child.ToPal(Db),
            PalGender.FEMALE,
            parent1,
            parent2,
            eggs,
            [],
            new BreedingOutcome(BreedingMethod.Ordinary, 0.5f),
            new IV_Set(new IV_Value(true, 80, 100), IV_Value.Random, new IV_Value(true, 50, 50)),
            1f,
            AttackProfile.Inactive,
            null,
            0);
}
