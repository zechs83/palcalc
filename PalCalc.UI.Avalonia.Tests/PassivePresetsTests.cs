using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class PassivePresetsTests
{
    private static readonly PalDB Db = BreedingTreeSamples.Db;

    private static TargetSelectionViewModel NewTarget(params string[] required)
    {
        var target = new TargetSelectionViewModel(Db);
        target.SelectedSpecies = target.AllSpecies.First(option => option.Pal.InternalName == "SheepBall");
        for (var i = 0; i < required.Length; i++)
            target.RequiredSlots[i].Selected = target.AllPassives.First(option => option.Name == required[i]);
        return target;
    }

    private static PassiveSkill Skill(TargetSelectionViewModel target, string name) =>
        target.AllPassives.First(option => option.Name == name).Skill;

    [TestMethod]
    public async Task SaveNew_StoresTheEditorsPassives_InNameOrder()
    {
        var target = NewTarget("Swift", "Runner");
        target.OptionalSlots[0].Selected = target.AllPassives.First(option => option.Name == "Lucky");
        var presets = target.Presets;

        presets.AskNameAsync = (_, _, _, _) => Task.FromResult<string?>("  Speed  ");
        await presets.SaveNewCommand.ExecuteAsync(null);
        presets.AskNameAsync = (_, _, _, _) => Task.FromResult<string?>("Attack");
        await presets.SaveNewCommand.ExecuteAsync(null);

        CollectionAssert.AreEqual(new[] { "Attack", "Speed" }, presets.Presets.Select(preset => preset.Name).ToArray());
        var speed = presets.Presets[1];
        CollectionAssert.AreEqual(new[] { Skill(target, "Swift"), Skill(target, "Runner") }, speed.Required.ToArray());
        CollectionAssert.AreEqual(new[] { Skill(target, "Lucky") }, speed.Optional.ToArray());
    }

    [TestMethod]
    public void Apply_FillsOnlyThePassives()
    {
        var target = NewTarget("Swift");
        var preset = target.Presets.Add("Lucky set", [Skill(target, "Lucky")], [Skill(target, "Runner")]);
        target.MinHpText = "50";
        target.AttackSlots[0].Selected = target.AllAttacks[0];

        preset.ApplyCommand.Execute(null);

        CollectionAssert.AreEqual(new[] { Skill(target, "Lucky") }, target.CurrentRequiredPassives.ToArray());
        CollectionAssert.AreEqual(new[] { Skill(target, "Runner") }, target.CurrentOptionalPassives.ToArray());
        Assert.AreEqual("SheepBall", target.SelectedSpecies?.Pal.InternalName);
        Assert.AreEqual("50", target.MinHpText);
        Assert.HasCount(1, target.SelectedAttacks);
    }

    [TestMethod]
    public void Names_MustBeFilledIn_AndNotTaken()
    {
        var target = NewTarget();
        var preset = target.Presets.Add("Speed", [], []);

        Assert.AreNotEqual("", target.Presets.ValidateName("  "));
        Assert.AreNotEqual("", target.Presets.ValidateName("speed"));
        Assert.AreEqual("", target.Presets.ValidateName("Speed", except: preset));
        Assert.AreEqual("", target.Presets.ValidateName("Tank"));
    }

    [TestMethod]
    public async Task CancelingTheNameBox_AddsNothing()
    {
        var target = NewTarget("Swift");
        target.Presets.AskNameAsync = (_, _, _, _) => Task.FromResult<string?>(null);

        await target.Presets.SaveNewCommand.ExecuteAsync(null);

        Assert.IsEmpty(target.Presets.Presets);
    }

    [TestMethod]
    public async Task Rename_Overwrite_AndDelete_AskFirst()
    {
        var target = NewTarget("Swift");
        var presets = target.Presets;
        var preset = presets.Add("Speed", [Skill(target, "Swift")], []);
        var changes = 0;
        presets.PresetsChanged += (_, _) => changes++;

        presets.AskNameAsync = (_, _, initial, _) =>
        {
            Assert.AreEqual("Speed", initial);
            return Task.FromResult<string?>("Fast");
        };
        await preset.RenameCommand.ExecuteAsync(null);
        Assert.AreEqual("Fast", preset.Name);

        target.ApplyPassives([Skill(target, "Runner")], []);
        presets.ConfirmAsync = (_, _, _) => Task.FromResult(false);
        await preset.OverwriteCommand.ExecuteAsync(null);
        await preset.DeleteCommand.ExecuteAsync(null);
        CollectionAssert.AreEqual(new[] { Skill(target, "Swift") }, preset.Required.ToArray());
        Assert.HasCount(1, presets.Presets);

        presets.ConfirmAsync = (_, _, _) => Task.FromResult(true);
        await preset.OverwriteCommand.ExecuteAsync(null);
        CollectionAssert.AreEqual(new[] { Skill(target, "Runner") }, preset.Required.ToArray());
        await preset.DeleteCommand.ExecuteAsync(null);
        Assert.IsEmpty(presets.Presets);

        Assert.AreEqual(3, changes);
    }

    [TestMethod]
    public void Presets_AreSaved_AndComeBackNextLaunch_WithTheTargetTabStillEmpty()
    {
        var store = new InMemorySettingsStore();
        var first = NewWindow(store);
        var swift = Skill(first.Target, "Swift");
        first.Target.Presets.Add("Speed", [swift], [Skill(first.Target, "Lucky")]);

        var record = store.Presets.Presets.Single();
        Assert.AreEqual("Speed", record.Name);
        CollectionAssert.AreEqual(new[] { swift.InternalName }, record.RequiredPassives);

        var second = NewWindow(store);
        var preset = second.Target.Presets.Presets.Single();
        Assert.AreEqual("Speed", preset.Name);
        Assert.AreEqual(swift, preset.Required.Single());
        Assert.IsEmpty(second.Target.CurrentRequiredPassives);
        // Only the Add wrote the file. Restoring presets must not write them back.
        Assert.AreEqual(1, store.PresetWrites);
    }

    [TestMethod]
    public void UnknownPassives_AreSkipped_AndBadNamesDropped()
    {
        var store = new InMemorySettingsStore();
        var swift = Db.PassiveSkills.First(skill => skill.IsStandardPassiveSkill);
        store.Presets = new PassivePresetsFile
        {
            Presets =
            [
                new PassivePresetRecord { Name = "Keep", RequiredPassives = ["NotARealPassive", swift.InternalName] },
                new PassivePresetRecord { Name = "  " },
                new PassivePresetRecord { Name = "keep" },
            ],
        };

        var window = NewWindow(store);

        var preset = window.Target.Presets.Presets.Single();
        Assert.AreEqual(swift, preset.Required.Single());
    }

    [TestMethod]
    public async Task ResetAllSettings_KeepsPresets()
    {
        var store = new InMemorySettingsStore();
        var window = NewWindow(store);
        window.Target.Presets.Add("Speed", [Skill(window.Target, "Swift")], []);
        window.ConfirmResetAsync = () => Task.FromResult(true);

        await window.ResetAllSettingsCommand.ExecuteAsync(null);

        Assert.HasCount(1, window.Target.Presets.Presets);
        Assert.HasCount(1, store.Presets.Presets);
    }

    private static MainWindowViewModel NewWindow(InMemorySettingsStore store) =>
        RememberedSettingsTests.NewWindowForTests(store);
}
