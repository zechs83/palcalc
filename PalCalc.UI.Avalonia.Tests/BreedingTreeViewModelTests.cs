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
    public void EmptyTree_AsksForATargetAndRun()
    {
        var tree = NewTree(out var solve);

        Assert.IsFalse(tree.HasPath);
        Assert.IsEmpty(tree.Nodes);
        Assert.AreEqual("", tree.Summary);
        StringAssert.Contains(tree.EmptyMessage, "Target Pal");
        StringAssert.Contains(tree.EmptyMessage, "Run");
        Assert.AreEqual("0 Results", tree.ResultsHeader);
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
        tree.SetViewport(640, 400);

        Assert.IsGreaterThanOrEqualTo(BreedingTreeMetrics.MinZoom, tree.Zoom);
        Assert.IsLessThanOrEqualTo(BreedingTreeMetrics.FitMaxZoom, tree.Zoom);
        AssertCentered(tree, 640, 400);

        var scrollBefore = tree.ScrollX;
        tree.PanBy(80, -30);
        // A tree that already fits has nowhere to scroll. A wider one moves.
        if (tree.ContentWidth * tree.Zoom > 640)
            Assert.AreNotEqual(scrollBefore, tree.ScrollX);
        tree.ResetViewCommand.Execute(null);
        AssertCentered(tree, 640, 400);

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
    public void Fit_SmallTree_ZoomsInAndCenters()
    {
        var fit = BreedingTreeViewState.Fit(336, 180, 1280, 640);

        Assert.AreEqual(BreedingTreeMetrics.FitMaxZoom, fit.Zoom, 0.0001);
        Assert.AreEqual(0, fit.ScrollX, 0.01);
        Assert.AreEqual(0, fit.ScrollY, 0.01);
        Assert.IsLessThan(1280, 336 * fit.Zoom);
        Assert.IsLessThan(640, 180 * fit.Zoom);
    }

    [TestMethod]
    public void Fit_LargeTree_ZoomsOutAndCentersTheScroll()
    {
        var fit = BreedingTreeViewState.Fit(2400, 1600, 800, 500);

        Assert.IsLessThan(1, fit.Zoom);
        Assert.IsGreaterThanOrEqualTo(BreedingTreeMetrics.MinZoom, fit.Zoom);
        var scaledWidth = 2400 * fit.Zoom;
        var scaledHeight = 1600 * fit.Zoom;
        Assert.IsGreaterThan(800, scaledWidth);
        Assert.AreEqual((scaledWidth - 800) / 2, fit.ScrollX, 0.01);
        Assert.AreEqual((scaledHeight - 500) / 2, fit.ScrollY, 0.01);
    }

    [TestMethod]
    public void Fit_WaitsUntilTheViewportHasARealSize()
    {
        var tree = NewTree(out var solve);
        solve.SelectedSolution = Row("1. Lamball", BreedingTreeSamples.Owned("Lamball", PalGender.MALE));

        tree.SetViewport(0, 0);
        Assert.AreEqual(1, tree.Zoom, 0.0001);
        Assert.AreEqual(0, tree.ViewportWidth);

        tree.SetViewport(1280, 640);
        Assert.AreEqual(1280, tree.ViewportWidth);
        Assert.AreEqual(640, tree.ViewportHeight);
        Assert.IsGreaterThan(1, tree.Zoom);
        Assert.IsLessThanOrEqualTo(BreedingTreeMetrics.FitMaxZoom, tree.Zoom);
        AssertCentered(tree, 1280, 640);
    }

    [TestMethod]
    public void ZoomAt_KeepsThePointUnderTheCursor()
    {
        // Tree larger than the viewport, so the scroll offset is what moves.
        var start = BreedingTreeViewState.Centered(1, 2000, 1200, 800, 500);
        var next = start.ZoomAt(2, 100, 50, 2000, 1200, 800, 500);
        var contentX = (next.ScrollX + 100) / next.Zoom;
        var contentY = (next.ScrollY + 50) / next.Zoom;
        var beforeX = (start.ScrollX + 100) / start.Zoom;
        var beforeY = (start.ScrollY + 50) / start.Zoom;
        Assert.AreEqual(2, next.Zoom, 0.0001);
        Assert.AreEqual(beforeX, contentX, 0.01);
        Assert.AreEqual(beforeY, contentY, 0.01);

        var tiny = BreedingTreeViewState.Identity;
        for (var i = 0; i < 40; i++)
            tiny = tiny.ZoomAt(0.5, 0, 0, 2000, 1200, 800, 500);
        Assert.AreEqual(BreedingTreeMetrics.MinZoom, tiny.Zoom, 0.0001);

        var huge = BreedingTreeViewState.Identity;
        for (var i = 0; i < 40; i++)
            huge = huge.ZoomAt(2, 10, 10, 400, 200, 800, 500);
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

        Assert.AreEqual("Palbox, tab 2 at (1,1)", tree.Nodes.Single().LocationText);
    }

    private static void AssertCentered(BreedingTreeViewModel tree, double viewportWidth, double viewportHeight)
    {
        var scaledWidth = tree.ContentWidth * tree.Zoom;
        var scaledHeight = tree.ContentHeight * tree.Zoom;
        if (scaledWidth <= viewportWidth)
            Assert.AreEqual(0, tree.ScrollX, 1);
        else
            Assert.AreEqual((scaledWidth - viewportWidth) / 2, tree.ScrollX, 1);

        if (scaledHeight <= viewportHeight)
            Assert.AreEqual(0, tree.ScrollY, 1);
        else
            Assert.AreEqual((scaledHeight - viewportHeight) / 2, tree.ScrollY, 1);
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
