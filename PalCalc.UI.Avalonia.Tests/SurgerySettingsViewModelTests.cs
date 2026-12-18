using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class SurgerySettingsViewModelTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public void Defaults_MatchANewWpfWindow()
    {
        var vm = new SurgerySettingsViewModel(Db);

        Assert.IsFalse(vm.UseGenderReversers);
        Assert.IsFalse(vm.SkipSurgerySearch);
        Assert.AreEqual(0, vm.MaxGoldCost);
        Assert.AreEqual("0", vm.MaxGoldCostText);
        Assert.IsTrue(vm.IsValid);
        Assert.IsTrue(vm.IsEditingEnabled);

        var banned = new HashSet<string>(SurgeryPassiveDefaults.BannedInternalNames, StringComparer.OrdinalIgnoreCase);
        var catalog = SurgeryPassiveDefaults.Catalog(Db);
        Assert.HasCount(catalog.Count, vm.Passives);
        Assert.IsTrue(vm.Passives.All(option => option.IsAllowed == !banned.Contains(option.Skill.InternalName)));

        var swift = vm.Passives.Single(option => option.Skill.InternalName == "MoveSpeed_up_3");
        var serious = vm.Passives.Single(option => option.Skill.InternalName == "CraftSpeed_up1");
        Assert.IsFalse(swift.IsDefaultAllowed);
        Assert.IsFalse(swift.IsAllowed);
        StringAssert.Contains(swift.Detail, "disposable implant");
        Assert.IsTrue(serious.IsAllowed);

        var options = vm.ToOptions();
        Assert.IsFalse(options.UseGenderReversers);
        Assert.IsFalse(options.SkipSurgerySearch);
        Assert.AreEqual(0, options.MaxGoldCost);
        Assert.IsFalse(options.AllowedSurgeryPassives.Any(skill => skill.InternalName == "MoveSpeed_up_3"));
        Assert.IsTrue(options.AllowedSurgeryPassives.Any(skill => skill.InternalName == "CraftSpeed_up1"));
    }

    [TestMethod]
    public void SelectionCommands_ChangeOnlyTheChecklist()
    {
        var vm = new SurgerySettingsViewModel(Db);
        var swift = vm.Passives.Single(option => option.Skill.InternalName == "MoveSpeed_up_3");
        var serious = vm.Passives.Single(option => option.Skill.InternalName == "CraftSpeed_up1");

        vm.ClearCommand.Execute(null);
        Assert.IsFalse(serious.IsAllowed);
        Assert.IsEmpty(vm.AllowedPassives);
        StringAssert.Contains(vm.SelectionSummary, "0 of");

        vm.SelectAllCommand.Execute(null);
        Assert.IsTrue(swift.IsAllowed);
        Assert.IsTrue(serious.IsAllowed);
        Assert.HasCount(vm.Passives.Count, vm.AllowedPassives);

        vm.ResetToDefaultsCommand.Execute(null);
        Assert.IsFalse(swift.IsAllowed);
        Assert.IsTrue(serious.IsAllowed);
    }

    [TestMethod]
    public void Search_FiltersTheListWithoutChangingTheChecks()
    {
        var vm = new SurgerySettingsViewModel(Db);
        var before = vm.AllowedPassives.Count;

        vm.PassiveQuery = "swift";
        Assert.IsNotEmpty(vm.FilteredPassives);
        Assert.IsTrue(vm.FilteredPassives.All(option =>
            option.Name.Contains("swift", StringComparison.OrdinalIgnoreCase)
            || (option.Skill.InternalName?.Contains("swift", StringComparison.OrdinalIgnoreCase) ?? false)));
        Assert.IsLessThan(vm.Passives.Count, vm.FilteredPassives.Count);
        Assert.HasCount(before, vm.AllowedPassives);
        StringAssert.Contains(vm.FilterStatus, "Showing");

        vm.PassiveQuery = "not-a-real-passive-zzzz";
        Assert.IsEmpty(vm.FilteredPassives);
        Assert.AreEqual("No surgery passives match that search.", vm.FilterStatus);
        Assert.HasCount(before, vm.AllowedPassives);
    }

    [TestMethod]
    public void GoldText_ClampsAndRejectsGarbage()
    {
        var vm = new SurgerySettingsViewModel(Db);

        vm.MaxGoldCostText = "nope";
        Assert.IsFalse(vm.IsValid);
        StringAssert.Contains(vm.ValidationMessage, "Max gold");
        Assert.AreEqual(0, vm.ToOptions().MaxGoldCost);

        vm.MaxGoldCostText = "12";
        Assert.IsTrue(vm.IsValid);
        Assert.AreEqual(12, vm.MaxGoldCost);

        vm.MaxGoldCostText = "";
        Assert.IsFalse(vm.IsValid);
        Assert.AreEqual(12, vm.ToOptions().MaxGoldCost);

        vm.MaxGoldCostText = "1000001";
        Assert.AreEqual("1000000", vm.MaxGoldCostText);
        Assert.AreEqual(1_000_000, vm.MaxGoldCost);
        Assert.IsTrue(vm.IsValid);

        vm.MaxGoldCostText = "-3";
        Assert.AreEqual("0", vm.MaxGoldCostText);
        Assert.AreEqual(0, vm.MaxGoldCost);
    }

    [TestMethod]
    public void EditingLock_RejectsChangesWhileASearchOwnsTheControls()
    {
        var vm = new SurgerySettingsViewModel(Db);
        var serious = vm.Passives.Single(option => option.Skill.InternalName == "CraftSpeed_up1");
        vm.IsEditingEnabled = false;

        Assert.IsFalse(vm.SelectAllCommand.CanExecute(null));
        Assert.IsFalse(vm.ClearCommand.CanExecute(null));
        Assert.IsFalse(vm.ResetToDefaultsCommand.CanExecute(null));

        vm.UseGenderReversers = true;
        vm.SkipSurgerySearch = true;
        vm.MaxGoldCostText = "40";
        serious.IsAllowed = false;

        Assert.IsFalse(vm.UseGenderReversers);
        Assert.IsFalse(vm.SkipSurgerySearch);
        Assert.AreEqual("0", vm.MaxGoldCostText);
        Assert.AreEqual(0, vm.MaxGoldCost);
        Assert.IsTrue(serious.IsAllowed);
        Assert.IsTrue(vm.ToOptions().AllowedSurgeryPassives.Any(skill => skill.InternalName == "CraftSpeed_up1"));
    }

    [TestMethod]
    public void Factory_CopiesTheOptionsAndTheGameTimers()
    {
        var vm = new SurgerySettingsViewModel(Db);
        vm.UseGenderReversers = true;
        vm.SkipSurgerySearch = true;
        vm.MaxGoldCostText = "800";
        vm.ClearCommand.Execute(null);

        var game = new GameSettings
        {
            BreedingTime = TimeSpan.FromSeconds(90),
            MassiveEggIncubationTime = TimeSpan.FromMinutes(15),
            MultipleBreedingFarms = true,
        };
        var created = SolverSettingsFactory.Create(
            Db,
            [],
            new SolverSearchLimits(2, 0, 1, TimeSpan.FromDays(3)),
            game,
            vm.ToOptions());

        Assert.AreEqual(TimeSpan.FromSeconds(90), created.GameSettings.BreedingTime);
        Assert.AreEqual(TimeSpan.FromMinutes(15), created.GameSettings.MassiveEggIncubationTime);
        Assert.IsTrue(created.GameSettings.MultipleBreedingFarms);
        Assert.AreEqual(2, created.MaxBreedingSteps);
        Assert.AreEqual(800, created.MaxSurgeryCost);
        Assert.IsTrue(created.UseGenderReversers);
        Assert.IsTrue(created.SkipSurgeryPassivesDuringSearch);
        Assert.IsEmpty(created.SurgeryPassives);
        Assert.AreEqual(SpecialCakePolicy.AttackInheritanceOnly, created.SpecialCakePolicy);
    }
}
