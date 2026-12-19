using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class TargetSelectionViewModelTests
{
    [TestMethod]
    public void SpeciesList_IsSortedByPaldex_AndSkipsNothingInTheCatalog()
    {
        var vm = NewViewModel();

        Assert.AreEqual("4 species", vm.SpeciesStatus);
        CollectionAssert.AreEqual(
            new[] { "Lamball", "Cattiva", "Jolthog", "Jolthog Cryst" },
            vm.FilteredSpecies.Select(species => species.Name).ToArray());
        Assert.AreEqual("1", vm.FilteredSpecies[0].Dex);
        Assert.AreEqual("15.1", vm.FilteredSpecies[3].Dex);
    }

    [TestMethod]
    public void SpeciesFilter_MatchesEnglishName_AndNotTheInternalName()
    {
        var vm = NewViewModel();

        vm.SpeciesQuery = "  lAMB ";
        Assert.AreEqual("Lamball", vm.FilteredSpecies.Single().Name);

        vm.SpeciesQuery = "cryst";
        Assert.AreEqual("Jolthog Cryst", vm.FilteredSpecies.Single().Name);

        vm.SpeciesQuery = "sheep";
        Assert.IsEmpty(vm.FilteredSpecies);
        Assert.AreEqual("No species match \"sheep\".", vm.SpeciesStatus);
    }

    [TestMethod]
    public void SpeciesFilter_MatchesPaldexNumber_PrefixVariantAndZeroPadding()
    {
        var vm = NewViewModel();

        vm.SpeciesQuery = "1";
        CollectionAssert.AreEqual(
            new[] { "Lamball", "Jolthog", "Jolthog Cryst" },
            vm.FilteredSpecies.Select(species => species.Name).ToArray());

        vm.SpeciesQuery = "#2";
        Assert.AreEqual("Cattiva", vm.FilteredSpecies.Single().Name);

        vm.SpeciesQuery = "15.1";
        Assert.AreEqual("Jolthog Cryst", vm.FilteredSpecies.Single().Name);

        vm.SpeciesQuery = "015";
        CollectionAssert.AreEqual(
            new[] { "Jolthog", "Jolthog Cryst" },
            vm.FilteredSpecies.Select(species => species.Name).ToArray());

        vm.SpeciesQuery = "015.1";
        Assert.AreEqual("Jolthog Cryst", vm.FilteredSpecies.Single().Name);

        vm.SpeciesQuery = "15.2";
        Assert.IsEmpty(vm.FilteredSpecies);
    }

    [TestMethod]
    public void SpeciesFilter_DoesNotClearTheSpeciesAlreadyChosen()
    {
        var vm = NewViewModel();
        var lamball = vm.FilteredSpecies.Single(species => species.Name == "Lamball");
        vm.SelectedSpecies = lamball;

        vm.SpeciesQuery = "cattiva";

        Assert.AreSame(lamball, vm.SelectedSpecies);
        Assert.IsFalse(vm.FilteredSpecies.Any(species => species.Name == "Lamball"));
        Assert.AreEqual("Lamball", vm.BuildPalSpecifier()!.Pal.Name);
        Assert.IsNull(vm.ListedSpecies);
        Assert.IsTrue(vm.ShowOffListSelection);

        vm.SpeciesQuery = "";
        Assert.IsFalse(vm.ShowOffListSelection);
        Assert.AreSame(lamball, vm.ListedSpecies);
    }

    [TestMethod]
    public void PassiveList_ShowsStandardSkillsOnly_AndFiltersByName()
    {
        var vm = NewViewModel();

        Assert.HasCount(9, vm.FilteredPassives);
        Assert.IsFalse(vm.FilteredPassives.Any(skill => skill.Name == "Partner Boost"));
        Assert.AreEqual("9 passive skills", vm.PassiveStatus);

        vm.PassiveQuery = "sWi";
        Assert.AreEqual("Swift", vm.FilteredPassives.Single().Name);
    }

    [TestMethod]
    public void PassiveSlots_RejectADuplicateAcrossRequiredAndOptional()
    {
        var vm = NewViewModel();
        var swift = vm.AllPassives.Single(skill => skill.Name == "Swift");

        vm.RequiredSlots[0].Selected = swift;
        Assert.AreEqual("Swift", vm.SelectedPassives.Single().Name);
        Assert.IsTrue(vm.SelectedPassives[0].IsRequired);

        vm.OptionalSlots[0].Selected = swift;
        Assert.IsNull(vm.OptionalSlots[0].Selected);
        Assert.AreEqual("Swift is already on this target.", vm.PassiveMessage);
        Assert.HasCount(1, vm.SelectedPassives);
    }

    [TestMethod]
    public void PassiveSlots_StartBlank_AndClearingTheTextEmptiesTheSlot()
    {
        var vm = NewViewModel();
        Assert.IsTrue(vm.RequiredSlots.All(slot => slot.Selected is null && slot.Query == ""));
        Assert.IsTrue(vm.OptionalSlots.All(slot => slot.Selected is null && slot.Query == ""));

        var swift = vm.AllPassives.Single(skill => skill.Name == "Swift");
        vm.RequiredSlots[0].Selected = swift;
        Assert.AreEqual("Swift", vm.RequiredSlots[0].Query);

        vm.RequiredSlots[0].Query = "Sw";
        Assert.AreSame(swift, vm.RequiredSlots[0].Selected);

        vm.RequiredSlots[0].Query = "";
        Assert.IsNull(vm.RequiredSlots[0].Selected);
        Assert.IsEmpty(vm.SelectedPassives);
    }

    [TestMethod]
    public void SpeciesSearch_DoesNotClearTheChosenPalUntilTheBoxIsEmptied()
    {
        var vm = ChooseLamball();
        var lamball = vm.SelectedSpecies!;
        Assert.AreEqual(lamball.Display, vm.SpeciesSearchText);

        vm.SpeciesSearchText = "cat";
        Assert.AreSame(lamball, vm.SelectedSpecies);

        vm.SpeciesSearchText = "";
        Assert.IsNull(vm.SelectedSpecies);
    }

    [TestMethod]
    public void Passives_RejectDuplicates_AndANinthSkill()
    {
        var vm = NewViewModel();
        Assert.AreEqual(4, GameConstants.MaxTotalPassives);
        Assert.AreEqual(8, vm.MaxSelectedPassives);

        var swift = Skill(vm, "Swift");
        Assert.IsTrue(vm.TryAddPassive(swift));
        Assert.IsFalse(vm.TryAddPassive(swift));
        Assert.AreEqual("Swift is already on this target.", vm.PassiveMessage);
        Assert.HasCount(1, vm.SelectedPassives);

        // Same trait, different object. Equality is the internal name.
        Assert.IsFalse(vm.TryAddPassive(new PassiveSkill("Swift", "Swift", 3)));
        Assert.AreSame(swift, vm.SelectedPassives[0].Skill);

        // Required fills first, then Optional: 4 + 4 like the original window.
        string[] more = ["Runner", "Lucky", "Ferocious", "Musclehead", "Legend", "Nimble", "Serious"];
        foreach (var name in more)
            Assert.IsTrue(vm.TryAddPassive(Skill(vm, name)), name);
        Assert.HasCount(8, vm.SelectedPassives);
        Assert.AreEqual(4, vm.SelectedPassives.Count(row => row.IsRequired));
        Assert.IsTrue(vm.IsValid || !vm.HasSpecies, vm.ValidationMessage);

        Assert.IsFalse(vm.TryAddPassive(Skill(vm, "Brave")));
        Assert.AreEqual("All 4 Required and 4 Optional slots are full. Remove one to add another.", vm.PassiveMessage);
        Assert.HasCount(8, vm.SelectedPassives);

        var brave = vm.FilteredPassives.Single(skill => skill.Name == "Brave");
        Assert.IsTrue(brave.ListIsFull);
        Assert.AreEqual("Full", brave.AddLabel);
        Assert.IsFalse(brave.AddCommand.CanExecute(null));

        var added = vm.FilteredPassives.Single(skill => skill.Name == "Swift");
        Assert.IsTrue(added.IsAdded);
        Assert.AreEqual("Added", added.AddLabel);
        Assert.IsFalse(added.AddCommand.CanExecute(null));
    }

    [TestMethod]
    public void ThreeRequiredAndTwoOptional_IsAValidTarget()
    {
        var vm = NewViewModel();
        vm.SelectedSpecies = vm.FilteredSpecies.Single(option => option.Name == "Lamball");
        string[] required = ["Lucky", "Legend", "Swift"];
        string[] optional = ["Runner", "Nimble"];
        for (var i = 0; i < required.Length; i++)
            vm.RequiredSlots[i].Selected = vm.RequiredSlots[i].FilteredOptions.First(option => option.Name == required[i]);
        for (var i = 0; i < optional.Length; i++)
            vm.OptionalSlots[i].Selected = vm.OptionalSlots[i].FilteredOptions.First(option => option.Name == optional[i]);

        Assert.HasCount(5, vm.SelectedPassives);
        Assert.IsTrue(vm.IsValid, vm.ValidationMessage);
        var spec = vm.BuildPalSpecifier();
        Assert.IsNotNull(spec);
        Assert.HasCount(3, spec.RequiredPassives);
        Assert.HasCount(2, spec.OptionalPassives);
    }

    [TestMethod]
    public void Passives_RemoveAndClear_FreeTheSlot()
    {
        var vm = NewViewModel();
        var swift = vm.FilteredPassives.Single(skill => skill.Name == "Swift");
        swift.AddCommand.Execute(null);
        Assert.IsTrue(vm.TryAddPassive(Skill(vm, "Runner")));

        vm.RemovePassive(vm.SelectedPassives[0]);
        Assert.HasCount(1, vm.SelectedPassives);
        Assert.AreEqual("Runner", vm.SelectedPassives[0].Name);
        Assert.IsFalse(swift.IsAdded);
        Assert.AreEqual("Add", swift.AddLabel);

        vm.ClearPassivesCommand.Execute(null);
        Assert.IsEmpty(vm.SelectedPassives);
        Assert.AreEqual("", vm.PassiveMessage);
        Assert.IsFalse(vm.HasSelectedPassives);
    }

    [TestMethod]
    public void Passives_UnknownSkill_IsRejected()
    {
        var vm = NewViewModel();

        Assert.IsFalse(vm.TryAddPassive(null));
        Assert.AreEqual("Choose a passive skill first.", vm.PassiveMessage);

        Assert.IsFalse(vm.TryAddPassive(new PassiveSkill("Partner Boost", "PartnerBoost", 1)));
        Assert.AreEqual("That skill isn't in the passive list.", vm.PassiveMessage);
        Assert.IsEmpty(vm.SelectedPassives);
    }

    [TestMethod]
    public void Gender_DefaultsToAny_AndMapsOntoPalGender()
    {
        var vm = ChooseLamball();

        Assert.AreSame(GenderChoice.Any, vm.SelectedGender);
        CollectionAssert.AreEqual(
            new[] { PalGender.WILDCARD, PalGender.MALE, PalGender.FEMALE },
            vm.Genders.Select(gender => gender.Value).ToArray());

        Assert.AreEqual(PalGender.WILDCARD, vm.BuildPalSpecifier()!.RequiredGender);

        vm.SelectedGender = GenderChoice.Male;
        Assert.AreEqual(PalGender.MALE, vm.BuildPalSpecifier()!.RequiredGender);

        vm.SelectedGender = GenderChoice.Female;
        Assert.AreEqual(PalGender.FEMALE, vm.BuildPalSpecifier()!.RequiredGender);

        vm.SelectedGender = null;
        Assert.IsFalse(vm.IsValid);
        Assert.IsNull(vm.BuildPalSpecifier());
        StringAssert.Contains(vm.ValidationMessage, "Choose Any, Male, or Female.");
    }

    [TestMethod]
    public void Ivs_EmptyOrZeroMeansAny_AndOutOfRangeIsRejected()
    {
        var vm = ChooseLamball();

        Assert.AreEqual(0, vm.BuildPalSpecifier()!.IV_HP);
        Assert.AreEqual("Any", vm.HpHint);
        Assert.IsTrue(vm.HpIsValid);

        vm.MinHpText = "0";
        vm.MinAttackText = "  80 ";
        vm.MinDefenseText = "100";
        var spec = vm.BuildPalSpecifier();
        Assert.IsNotNull(spec);
        Assert.AreEqual(0, spec.IV_HP);
        Assert.AreEqual(80, spec.IV_Attack);
        Assert.AreEqual(100, spec.IV_Defense);
        Assert.AreEqual("At least 80", vm.AttackHint);
        StringAssert.Contains(vm.Summary, "Attack at least 80");
        StringAssert.Contains(vm.Summary, "Defense at least 100");
        StringAssert.Contains(vm.Summary, "HP can be anything");

        vm.MinHpText = "101";
        Assert.IsFalse(vm.IsValid);
        Assert.IsFalse(vm.HpIsValid);
        Assert.IsNull(vm.BuildPalSpecifier());
        Assert.AreEqual("Minimum HP must be from 0 to 100. 0 means any.", vm.ValidationMessage);

        vm.MinHpText = "-1";
        Assert.AreEqual("Minimum HP must be from 0 to 100. 0 means any.", vm.ValidationMessage);

        vm.MinHpText = "80.5";
        vm.MinAttackText = "abc";
        Assert.IsFalse(vm.AttackIsValid);
        StringAssert.Contains(vm.ValidationMessage, "Minimum HP must be a whole number from 0 to 100.");
        StringAssert.Contains(vm.ValidationMessage, "Minimum Attack must be a whole number from 0 to 100.");

        vm.ClearIvsCommand.Execute(null);
        Assert.AreEqual("", vm.MinHpText);
        Assert.AreEqual("", vm.MinAttackText);
        Assert.AreEqual("", vm.MinDefenseText);
        Assert.IsTrue(vm.IsValid);
        Assert.AreEqual(0, vm.BuildPalSpecifier()!.IV_Defense);
    }

    [TestMethod]
    public void BuildPalSpecifier_RequiresASpecies_AndReturnsAFreshValidTarget()
    {
        var vm = NewViewModel();

        Assert.IsFalse(vm.IsValid);
        Assert.IsNull(vm.PalSpecifier);
        Assert.IsNull(vm.BuildPalSpecifier());
        Assert.AreEqual("No target yet. Choose a Pal species to start.", vm.Summary);
        Assert.AreEqual("Not ready yet.", vm.ReadinessLabel);
        Assert.AreEqual("", vm.ValidationMessage);
        Assert.AreEqual("Choose a Pal to see what the solver will search for.", vm.SpecifierDetails);

        var lamball = vm.FilteredSpecies.Single(species => species.Name == "Lamball");
        vm.SelectedSpecies = lamball;
        vm.SelectedGender = GenderChoice.Female;
        Assert.IsTrue(vm.TryAddPassive(Skill(vm, "Swift")));
        Assert.IsTrue(vm.TryAddPassive(Skill(vm, "Runner")));
        vm.SelectedPassives[1].ToggleRequiredCommand.Execute(null);
        vm.MinHpText = "90";

        Assert.IsTrue(vm.IsValid);
        Assert.AreEqual("Ready for the solver.", vm.ReadinessLabel);
        Assert.AreEqual(
            "Looking for a female Lamball (#1) with Swift required and Runner optional. HP at least 90. Attack and Defense can be anything.",
            vm.Summary);
        Assert.AreEqual(
            """
            Pal: Lamball
            Gender: Female
            Required passives: Swift
            Optional passives: Runner
            Minimum HP: 90
            Minimum Attack: any
            Minimum Defense: any
            Attacks: none
            """.ReplaceLineEndings(),
            vm.SpecifierDetails.ReplaceLineEndings());

        var first = vm.BuildPalSpecifier();
        var second = vm.PalSpecifier;
        Assert.IsNotNull(first);
        Assert.IsNotNull(second);
        Assert.AreNotSame(first, second);
        Assert.AreNotSame(first.RequiredPassives, second.RequiredPassives);

        Assert.AreEqual("Lamball", first.Pal.Name);
        Assert.AreEqual(PalGender.FEMALE, first.RequiredGender);
        Assert.AreEqual("Swift", first.RequiredPassives.Single().Name);
        Assert.AreEqual("Runner", first.OptionalPassives.Single().Name);
        Assert.IsEmpty(first.RequiredAttacks);
        Assert.AreEqual(90, first.IV_HP);
        Assert.AreEqual(0, first.IV_Attack);
        Assert.AreEqual(0, first.IV_Defense);

        first.RequiredPassives.Clear();
        first.Pal = vm.FilteredSpecies.Single(species => species.Name == "Cattiva").Pal;
        Assert.AreEqual("Swift", vm.BuildPalSpecifier()!.RequiredPassives.Single().Name);
        Assert.AreEqual("Lamball", vm.PalSpecifier!.Pal.Name);

        vm.ClearSpeciesCommand.Execute(null);
        Assert.IsNull(vm.SelectedSpecies);
        Assert.IsNull(vm.BuildPalSpecifier());
    }

    [TestMethod]
    public void ResetTarget_ClearsSpeciesPassivesGenderIvsAndSearches()
    {
        var vm = ChooseLamball();
        vm.SpeciesQuery = "lamb";
        vm.PassiveQuery = "sw";
        vm.SelectedGender = GenderChoice.Female;
        vm.MinHpText = "90";
        Assert.IsTrue(vm.TryAddPassive(Skill(vm, "Swift")));

        vm.ResetTargetCommand.Execute(null);

        Assert.IsNull(vm.SelectedSpecies);
        Assert.AreEqual("", vm.SpeciesQuery);
        Assert.AreEqual("", vm.PassiveQuery);
        Assert.AreSame(GenderChoice.Any, vm.SelectedGender);
        Assert.AreEqual("", vm.MinHpText);
        Assert.IsEmpty(vm.SelectedPassives);
        Assert.IsFalse(vm.IsValid);
        Assert.AreEqual("4 species", vm.SpeciesStatus);
        Assert.AreEqual("9 passive skills", vm.PassiveStatus);
    }

    [TestMethod]
    public void EmbeddedCatalog_CanBuildALamballSpecifier()
    {
        var vm = new TargetSelectionViewModel(PalDB.LoadEmbedded());

        vm.SpeciesQuery = "Lamball";
        var lamball = vm.FilteredSpecies.Single(species => species.Name == "Lamball");
        Assert.AreEqual("1", lamball.Dex);
        vm.SelectedSpecies = lamball;

        vm.PassiveQuery = "Swift";
        var swift = vm.FilteredPassives.Single(skill => skill.Name == "Swift");
        Assert.IsTrue(vm.TryAddPassive(swift.Skill));

        vm.SelectedGender = GenderChoice.Female;
        vm.MinAttackText = "100";

        var spec = vm.BuildPalSpecifier();
        Assert.IsNotNull(spec);
        Assert.AreEqual("Lamball", spec.Pal.Name);
        Assert.AreEqual(1, spec.Pal.Id.PalDexNo);
        Assert.IsFalse(spec.Pal.Id.IsVariant);
        Assert.AreEqual(PalGender.FEMALE, spec.RequiredGender);
        Assert.AreEqual("Swift", spec.RequiredPassives.Single().Name);
        Assert.IsEmpty(spec.OptionalPassives);
        Assert.AreEqual(0, spec.IV_HP);
        Assert.AreEqual(100, spec.IV_Attack);
        Assert.AreEqual(0, spec.IV_Defense);
        StringAssert.Contains(vm.Summary, "female Lamball (#1)");
        StringAssert.Contains(vm.Summary, "Swift required");
    }

    private static TargetSelectionViewModel ChooseLamball()
    {
        var vm = NewViewModel();
        vm.SelectedSpecies = vm.FilteredSpecies.Single(species => species.Name == "Lamball");
        return vm;
    }

    private static PassiveSkill Skill(TargetSelectionViewModel vm, string name) =>
        vm.FilteredPassives.Single(skill => skill.Name == name).Skill;

    private static TargetSelectionViewModel NewViewModel()
    {
        var lamball = Pal("Lamball", 1, false, "Sheepball");
        var cattiva = Pal("Cattiva", 2, false, "PinkCat");
        var jolthog = Pal("Jolthog", 15, false, "ElecCat");
        var jolthogCryst = Pal("Jolthog Cryst", 15, true, "ElecCat_Ice");

        var db = PalDB.MakeEmptyUnsafe("test");
        db.PalsById = new Dictionary<PalId, Pal>
        {
            [jolthogCryst.Id] = jolthogCryst,
            [cattiva.Id] = cattiva,
            [lamball.Id] = lamball,
            [jolthog.Id] = jolthog,
        };
        db.PassiveSkills =
        [
            Passive("Runner", 2),
            Passive("Swift", 3),
            Passive("Lucky", 1),
            Passive("Ferocious", 3),
            Passive("Musclehead", 4),
            // Enough for 4 Required + 4 Optional plus one more.
            Passive("Legend", 4),
            Passive("Nimble", 1),
            Passive("Serious", 1),
            Passive("Brave", 1),
            // Present in the database, but not a trait the breeding form should offer.
            Passive("Partner Boost", 1, standard: false, internalName: "PartnerBoost"),
        ];

        return new TargetSelectionViewModel(db);
    }

    private static Pal Pal(string name, int dex, bool variant, string internalName)
    {
        return new Pal
        {
            Id = new PalId { PalDexNo = dex, IsVariant = variant },
            Name = name,
            InternalName = internalName,
        };
    }

    private static PassiveSkill Passive(string name, int rank, bool standard = true, string? internalName = null) =>
        new(name, internalName ?? name, rank) { IsStandardPassiveSkill = standard };
}
