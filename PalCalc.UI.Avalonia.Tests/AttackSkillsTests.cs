using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.UI.Avalonia.BreedingTree;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class AttackSkillsTests
{
    private static readonly PalDB Db = BreedingTreeSamples.Db;

    private static TargetSelectionViewModel NewTarget()
    {
        var target = new TargetSelectionViewModel(Db);
        target.SelectedSpecies = target.AllSpecies.First(option => option.Pal.InternalName == "SheepBall");
        return target;
    }

    private static AttackSkillOption Attack(TargetSelectionViewModel target, int index) => target.AllAttacks[index];

    [TestMethod]
    public void OnlyInheritableAttacks_AreListed_InSixSlots()
    {
        var target = new TargetSelectionViewModel(Db);

        Assert.HasCount(PalSpecifier.MaxRequiredAttacks, target.AttackSlots);
        Assert.HasCount(Db.ActiveSkills.Count(skill => skill.CanInherit), target.AllAttacks);
        Assert.IsTrue(target.AllAttacks.All(option => option.Skill.CanInherit));
    }

    [TestMethod]
    public void ChosenAttacks_GoToTheSolver_AndTheSummary()
    {
        var target = NewTarget();
        var first = Attack(target, 0);
        var second = Attack(target, 1);

        target.AttackSlots[0].Selected = first;
        target.AttackSlots[3].Selected = second;

        CollectionAssert.AreEqual(new[] { first.Skill, second.Skill }, target.PalSpecifier!.RequiredAttacks);
        StringAssert.Contains(target.Summary, first.Name);
        StringAssert.Contains(target.SpecifierDetails, second.Name);
    }

    [TestMethod]
    public void TheSameAttackTwice_IsRejected()
    {
        var target = NewTarget();
        var attack = Attack(target, 0);

        target.AttackSlots[0].Selected = attack;
        target.AttackSlots[1].Selected = attack;

        Assert.IsNull(target.AttackSlots[1].Selected);
        Assert.IsTrue(target.HasAttackMessage);
        Assert.HasCount(1, target.PalSpecifier!.RequiredAttacks);
    }

    [TestMethod]
    public void ResetAndClear_EmptyTheAttackSlots()
    {
        var target = NewTarget();
        target.AttackSlots[0].Selected = Attack(target, 0);

        target.ClearAttacksCommand.Execute(null);
        Assert.IsEmpty(target.SelectedAttacks);

        target.AttackSlots[0].Selected = Attack(target, 0);
        target.ResetTargetCommand.Execute(null);
        Assert.IsEmpty(target.SelectedAttacks);
    }

    [TestMethod]
    public void Snapshot_CarriesAttacks_BackIntoTheEditor()
    {
        var target = NewTarget();
        target.AttackSlots[0].Selected = Attack(target, 2);
        var snapshot = target.CaptureSnapshot("a");

        var other = new TargetSelectionViewModel(Db);
        other.ApplySnapshot(snapshot);

        Assert.AreEqual(Attack(target, 2).Skill, other.AttackSlots[0].Skill);
        Assert.AreEqual(Attack(target, 2).Name, other.AttackSlots[0].Query);
    }

    [TestMethod]
    public void Steps_AndTreeCards_ShowWhatToEquip()
    {
        var attack = Db.ActiveSkills.First(skill => skill.CanInherit);
        var mother = BreedingTreeSamples.Owned("Lamball", PalGender.FEMALE);
        var father = BreedingTreeSamples.Owned("Cattiva", PalGender.MALE);
        var child = BreedingTreeSamples.Breed("Lamball", mother, father, attacks: new MaterializedAttackInheritance(
            AttackInheritanceMode.Normal,
            [attack],
            [],
            [attack],
            [],
            1f));

        var steps = BreedingPathFormatter.Format(child);
        // The engine lists the male parent first, so the female Lamball is parent 2.
        StringAssert.Contains(steps, $"Before breeding, equip on parent 2 (Lamball): {attack.Name}.");
        StringAssert.Contains(steps, $"The child's attacks: {attack.Name}.");

        var layout = BreedingTreeLayoutBuilder.Build(child, requiredAttacks: [attack]);
        Assert.AreEqual($"Attacks: {attack.Name}", layout.Nodes.Single(node => node.IsTarget).AttacksText);
        Assert.AreEqual($"Equip: {attack.Name}", layout.Nodes.Single(node => node.TitleText == "Lamball" && !node.IsTarget).AttacksText);
        Assert.IsFalse(layout.Nodes.Single(node => node.TitleText == "Cattiva").HasAttacks);
    }

    [TestMethod]
    public void WithoutRequiredAttacks_CardsShowNoAttackLine()
    {
        var mother = BreedingTreeSamples.Owned("Lamball", PalGender.FEMALE);
        var father = BreedingTreeSamples.Owned("Cattiva", PalGender.MALE);
        var child = BreedingTreeSamples.Breed("Lamball", mother, father);

        var layout = BreedingTreeLayoutBuilder.Build(child);

        Assert.IsFalse(layout.Nodes.Any(node => node.HasAttacks));
        Assert.DoesNotContain("equip", BreedingPathFormatter.Format(child));
    }
}
