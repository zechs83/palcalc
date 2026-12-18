using PalCalc.Model;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class GameSettingsViewModelTests
{
    [TestMethod]
    public void Defaults_MatchGameSettings()
    {
        var vm = new GameSettingsViewModel();
        var defaults = GameSettings.Defaults;

        Assert.IsTrue(vm.IsValid);
        Assert.IsFalse(vm.HasValidationMessage);
        Assert.AreEqual((int)defaults.BreedingTime.TotalSeconds, vm.BreedingTimeSeconds);
        Assert.AreEqual((int)defaults.MassiveEggIncubationTime.TotalMinutes, vm.MassiveEggIncubationMinutes);
        Assert.AreEqual(defaults.MultipleBreedingFarms, vm.MultipleBreedingFarms);
        Assert.AreEqual(defaults.LocationTypeGridWidths[LocationType.Palbox], vm.PalboxTabWidth);
        Assert.AreEqual(defaults.LocationTypeGridHeights[LocationType.Palbox], vm.PalboxTabHeight);

        var model = vm.ToModel();
        Assert.AreEqual(TimeSpan.FromSeconds(vm.BreedingTimeSeconds), model.BreedingTime);
        Assert.AreEqual(TimeSpan.FromMinutes(vm.MassiveEggIncubationMinutes), model.MassiveEggIncubationTime);
        Assert.IsFalse(model.MultipleBreedingFarms);
        Assert.AreEqual(6, model.LocationTypeGridWidths[LocationType.Palbox]);
        Assert.AreEqual(5, model.LocationTypeGridHeights[LocationType.Palbox]);
        // The screen only edits the Palbox. Other containers keep the model defaults.
        Assert.AreEqual(defaults.LocationTypeGridWidths[LocationType.Base], model.LocationTypeGridWidths[LocationType.Base]);
        Assert.AreEqual(defaults.LocationTypeGridHeights[LocationType.ViewingCage], model.LocationTypeGridHeights[LocationType.ViewingCage]);
        Assert.AreNotSame(defaults, model);
    }

    [TestMethod]
    public void ToModel_UsesTheEditedNumbers()
    {
        var vm = new GameSettingsViewModel();
        vm.BreedingTimeSecondsText = "90";
        vm.MassiveEggIncubationMinutesText = "45";
        vm.MultipleBreedingFarms = true;
        vm.PalboxTabWidthText = "4";
        vm.PalboxTabHeightText = "2";

        var model = vm.ToModel();

        Assert.IsTrue(vm.IsValid);
        Assert.AreEqual(TimeSpan.FromSeconds(90), model.BreedingTime);
        Assert.AreEqual(TimeSpan.FromMinutes(45), model.MassiveEggIncubationTime);
        Assert.IsTrue(model.MultipleBreedingFarms);
        Assert.AreEqual(4, model.LocationTypeGridWidths[LocationType.Palbox]);
        Assert.AreEqual(2, model.LocationTypeGridHeights[LocationType.Palbox]);
    }

    [TestMethod]
    public void OutOfRangeNumbers_AreClampedIntoTheBox()
    {
        var vm = new GameSettingsViewModel();

        vm.BreedingTimeSecondsText = "0";
        Assert.AreEqual("1", vm.BreedingTimeSecondsText);
        Assert.AreEqual(1, vm.BreedingTimeSeconds);
        Assert.AreEqual(TimeSpan.FromSeconds(1), vm.ToModel().BreedingTime);

        vm.MassiveEggIncubationMinutesText = "-4";
        Assert.AreEqual("0", vm.MassiveEggIncubationMinutesText);
        Assert.AreEqual(0, vm.MassiveEggIncubationMinutes);
        Assert.AreEqual(TimeSpan.Zero, vm.ToModel().MassiveEggIncubationTime);

        vm.PalboxTabWidthText = "1000";
        vm.PalboxTabHeightText = "0";
        Assert.AreEqual("100", vm.PalboxTabWidthText);
        Assert.AreEqual("1", vm.PalboxTabHeightText);
        Assert.AreEqual(100, vm.ToModel().LocationTypeGridWidths[LocationType.Palbox]);
        Assert.AreEqual(1, vm.ToModel().LocationTypeGridHeights[LocationType.Palbox]);
        Assert.IsTrue(vm.IsValid);
    }

    [TestMethod]
    public void EmptyOrGarbledText_KeepsTheLastGoodModel()
    {
        var vm = new GameSettingsViewModel();
        vm.BreedingTimeSecondsText = "90";
        vm.PalboxTabWidthText = "8";

        vm.BreedingTimeSecondsText = "";
        Assert.IsFalse(vm.IsValid);
        Assert.IsTrue(vm.HasValidationMessage);
        StringAssert.Contains(vm.ValidationMessage, "Breeding time");
        Assert.AreEqual(TimeSpan.FromSeconds(90), vm.ToModel().BreedingTime);

        vm.BreedingTimeSecondsText = "90";
        vm.PalboxTabWidthText = "wide";
        Assert.IsFalse(vm.IsValid);
        StringAssert.Contains(vm.ValidationMessage, "Palbox width");
        Assert.AreEqual(8, vm.ToModel().LocationTypeGridWidths[LocationType.Palbox]);

        vm.PalboxTabWidthText = "8";
        vm.MassiveEggIncubationMinutesText = "1.5";
        Assert.IsFalse(vm.IsValid);
        StringAssert.Contains(vm.ValidationMessage, "incubation");
        Assert.AreEqual(TimeSpan.FromMinutes(vm.MassiveEggIncubationMinutes), vm.ToModel().MassiveEggIncubationTime);

        vm.MassiveEggIncubationMinutesText = "120";
        Assert.IsTrue(vm.IsValid);
        Assert.AreEqual("", vm.ValidationMessage);
    }
}
