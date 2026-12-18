using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.UI.Avalonia.BreedingTree;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class BreedingTreeViewModelTests
{
    [TestMethod]
    public void EmptyTree_PointsBackToSolve()
    {
        var tree = NewTree(out var solve);

        Assert.IsFalse(tree.HasPath);
        Assert.IsEmpty(tree.Nodes);
        Assert.AreEqual("", tree.Summary);
        StringAssert.Contains(tree.EmptyMessage, "Solve");
        Assert.IsFalse(solve.OpenInBreedingTreeCommand.CanExecute(null));
        Assert.IsFalse(tree.ResetViewCommand.CanExecute(null));
    }

    [TestMethod]
    public void SelectedPath_StaysInSyncWithSolve_AndPreviousNextWalkTheList()
    {
        var tree = NewTree(out var solve);
        var first = Row("1. Lamball", BreedingTreeSamples.Owned("Lamball", PalGender.MALE));
        var second = Row("2. Cattiva", BreedingTreeSamples.Owned("Cattiva", PalGender.FEMALE));
        solve.Solutions.Add(first);
        solve.Solutions.Add(second);

        solve.SelectedSolution = first;
        Assert.AreEqual(first, tree.SelectedPath);
        Assert.IsTrue(tree.HasPath);
        Assert.AreEqual("Lamball", tree.Nodes.Single(node => node.IsTarget).SpeciesName);
        Assert.IsTrue(solve.OpenInBreedingTreeCommand.CanExecute(null));
        StringAssert.Contains(tree.Summary, "Already owned");
        StringAssert.Contains(tree.Summary, "No breeding steps");
        StringAssert.Contains(tree.Summary, "No wild pals");

        tree.NextPathCommand.Execute(null);
        Assert.AreEqual(second, solve.SelectedSolution);
        Assert.AreEqual("Cattiva", tree.Nodes.Single(node => node.IsTarget).SpeciesName);

        tree.SelectedPath = first;
        Assert.AreEqual(first, solve.SelectedSolution);
        tree.PreviousPathCommand.Execute(null);
        Assert.AreEqual(first, solve.SelectedSolution);
        Assert.IsFalse(tree.PreviousPathCommand.CanExecute(null));
        Assert.IsTrue(tree.NextPathCommand.CanExecute(null));
    }

    [TestMethod]
    public void Summary_IncludesSurgeryGoldAndAGenderReverser()
    {
        var tree = NewTree(out var solve);
        var owned = BreedingTreeSamples.Owned("Lamball", PalGender.MALE);
        var reversed = (OwnedPalReference)owned.WithGuaranteedGender(BreedingTreeSamples.Db, PalGender.FEMALE, true);
        var added = new PassiveSkill("Swift", "SwiftTest", 1) { SurgeryCost = 2500 };
        var surgery = new SurgeryTablePalReference(reversed, [new AddPassiveSurgeryOperation(added)]);
        solve.SelectedSolution = Row("1. Lamball", surgery);

        StringAssert.Contains(tree.Summary, "2,500 gold");
        StringAssert.Contains(tree.Summary, "1 Gender Reverser");
        Assert.IsTrue(tree.Nodes.Any(node => node.Source == BreedingTreeSource.Surgery && node.GoldCost == 2500));
        Assert.IsTrue(tree.Nodes.Any(node => node.UsesGenderReverser));
    }

    [TestMethod]
    public void ResetView_FitsAndCenters_AndZoomStaysInRange()
    {
        var tree = NewTree(out var solve);
        solve.SelectedSolution = Row("1. Pengullet", Chain());
        tree.SetViewport(1280, 640);

        Assert.IsGreaterThanOrEqualTo(BreedingTreeMetrics.MinZoom, tree.Zoom);
        Assert.IsLessThanOrEqualTo(1, tree.Zoom);
        AssertCentered(tree, 1280, 640);

        tree.PanBy(80, -30);
        Assert.AreNotEqual(0, tree.OffsetX);
        tree.ResetViewCommand.Execute(null);
        AssertCentered(tree, 1280, 640);

        for (var i = 0; i < 30; i++)
            tree.ZoomInCommand.Execute(null);
        Assert.IsLessThanOrEqualTo(BreedingTreeMetrics.MaxZoom + 0.0001, tree.Zoom);
        Assert.IsGreaterThan(1, tree.Zoom);

        for (var i = 0; i < 80; i++)
            tree.ZoomOutCommand.Execute(null);
        Assert.IsGreaterThanOrEqualTo(BreedingTreeMetrics.MinZoom - 0.0001, tree.Zoom);
        Assert.IsLessThan(1, tree.Zoom);
    }

    [TestMethod]
    public void ZoomAt_KeepsThePointUnderTheCursor()
    {
        var next = BreedingTreeViewState.Identity.ZoomAt(2, 100, 50);
        var contentX = (100 - next.OffsetX) / next.Zoom;
        var contentY = (50 - next.OffsetY) / next.Zoom;
        Assert.AreEqual(2, next.Zoom, 0.0001);
        Assert.AreEqual(100, contentX, 0.01);
        Assert.AreEqual(50, contentY, 0.01);

        var tiny = BreedingTreeViewState.Identity;
        for (var i = 0; i < 40; i++)
            tiny = tiny.ZoomAt(0.5, 0, 0);
        Assert.AreEqual(BreedingTreeMetrics.MinZoom, tiny.Zoom, 0.0001);

        var huge = BreedingTreeViewState.Identity;
        for (var i = 0; i < 40; i++)
            huge = huge.ZoomAt(2, 10, 10);
        Assert.AreEqual(BreedingTreeMetrics.MaxZoom, huge.Zoom, 0.0001);
    }

    [TestMethod]
    public void PalboxSize_OnTheLoadScreen_RenamesTheOwnedCard()
    {
        var tree = NewTree(out var solve, out var load);
        load.GameSettings.PalboxTabWidthText = "4";
        load.GameSettings.PalboxTabHeightText = "2";
        solve.SelectedSolution = Row(
            "1. Lamball",
            BreedingTreeSamples.Owned("Lamball", PalGender.MALE, index: 8));

        Assert.AreEqual("Palbox (Tab 2 at (1,1))", tree.Nodes.Single().LocationText);
    }

    private static void AssertCentered(BreedingTreeViewModel tree, double viewportWidth, double viewportHeight)
    {
        var midX = tree.OffsetX + tree.ContentWidth * tree.Zoom / 2;
        var midY = tree.OffsetY + tree.ContentHeight * tree.Zoom / 2;
        Assert.AreEqual(viewportWidth / 2, midX, 1);
        Assert.AreEqual(viewportHeight / 2, midY, 1);
    }

    private static IPalReference Chain()
    {
        IPalReference current = BreedingTreeSamples.Breed(
            "Lifmunk",
            BreedingTreeSamples.Owned("Lamball", PalGender.MALE),
            BreedingTreeSamples.Owned("Cattiva", PalGender.FEMALE));
        current = BreedingTreeSamples.Breed("Foxparks", current, BreedingTreeSamples.Owned("Jolthog", PalGender.MALE));
        current = BreedingTreeSamples.Breed("Depresso", current, BreedingTreeSamples.Owned("Pengullet", PalGender.FEMALE));
        return current;
    }

    private static BreedingSolutionRow Row(string title, IPalReference pal) => new()
    {
        TitleLine = title,
        EffortLabel = "time",
        StepsLabel = "steps",
        WildLabel = "wild",
        PassivesLabel = "passives",
        IvsLabel = "ivs",
        PathText = "path",
        Reference = pal,
        Effort = pal.BreedingEffort,
    };

    private static BreedingTreeViewModel NewTree(out SolverResultsViewModel solve) =>
        NewTree(out solve, out _);

    private static BreedingTreeViewModel NewTree(out SolverResultsViewModel solve, out LoadSaveViewModel load)
    {
        load = new LoadSaveViewModel(new IdleSaves(), new IdlePicker());
        var target = new TargetSelectionViewModel(BreedingTreeSamples.Db);
        solve = new SolverResultsViewModel(load, target, BreedingTreeSamples.Db);
        return new BreedingTreeViewModel(load, target, solve, BreedingTreeSamples.Db);
    }

    private sealed class IdleSaves : ISaveLoadService
    {
        public LoadedSave Load(string path) => throw new SaveLoadException("not used");
    }

    private sealed class IdlePicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }
}
