using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.Processing;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class BreedingWorkspaceTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public void ResultRow_FormatsEffortStepsCakesPassivesAndLocations()
    {
        var swift = "Swift".ToStandardPassive(Db);
        var male = BreedingTreeSamples.Owned("Lamball", PalGender.MALE, passives: [swift]);
        var female = BreedingTreeSamples.Owned(
            "Cattiva",
            PalGender.FEMALE,
            index: 1,
            location: LocationType.DimensionalPalStorage);
        var bred = BreedingTreeSamples.Breed("Jolthog", male, female, eggs: 4);
        var wild = BreedingTreeSamples.Wild("Pengullet", reverser: false);
        var mixed = BreedingTreeSamples.Breed("Foxparks", bred, wild, eggs: 3);
        var composite = new CompositeOwnedPalReference(
            BreedingTreeSamples.Owned("Fuack", PalGender.MALE, index: 0),
            BreedingTreeSamples.Owned("Fuack", PalGender.FEMALE, index: 1, location: LocationType.Base));

        var ownedRow = Row(male, TimeSpan.Zero);
        Assert.AreEqual("00:00:00", ownedRow.EffortClock);
        Assert.AreEqual("0", ownedRow.StepsCount);
        Assert.AreEqual("0", ownedRow.CakesCount);
        Assert.AreEqual("Swift", ownedRow.PassivesLabel);
        Assert.AreEqual("1 in Palbox", ownedRow.InputLocationsLabel);

        var bredRow = Row(bred, TimeSpan.FromHours(4) + TimeSpan.FromMinutes(20));
        Assert.AreEqual("04:20:00", bredRow.EffortClock);
        Assert.AreEqual("1", bredRow.StepsCount);
        Assert.AreEqual("4", bredRow.CakesCount);
        Assert.AreEqual("1 in Palbox, 1 in Dim. Storage", bredRow.InputLocationsLabel);

        var mixedRow = Row(mixed, TimeSpan.FromSeconds(90));
        Assert.AreEqual("00:01:30", mixedRow.EffortClock);
        Assert.AreEqual("2", mixedRow.StepsCount);
        Assert.AreEqual("7", mixedRow.CakesCount);
        Assert.AreEqual("1 in Palbox, 1 in Dim. Storage, 1 Wild", mixedRow.InputLocationsLabel);

        var compositeRow = Row(composite, TimeSpan.Zero);
        Assert.AreEqual("1 in Palbox, 1 in Base", compositeRow.InputLocationsLabel);

        Assert.AreEqual("00:00:00", BreedingResultFormatter.FormatEffortClock(TimeSpan.Zero));
        Assert.AreEqual("1 Result", BreedingResultFormatter.FormatResultsHeader(1));
        Assert.AreEqual("6 Results", BreedingResultFormatter.FormatResultsHeader(6));
        Assert.AreEqual("0 Results", BreedingResultFormatter.FormatResultsHeader(0));
    }

    [TestMethod]
    public async Task Workspace_SharesTargetFiltersSolverSettingsAndSelectedPath()
    {
        var harness = await LoadedWindow();
        var tree = harness.Window.BreedingTree;

        Assert.AreSame(harness.Window.Target, tree.Target);
        Assert.AreSame(harness.Window.Filters, tree.Filters);
        Assert.AreSame(harness.Window.Solve, tree.Solve);
        Assert.AreSame(harness.Window.Solve.Settings, tree.Settings);
        Assert.AreSame(harness.Window.Solve.Surgery, tree.Surgery);

        tree.Target.SelectedSpecies = tree.Target.FilteredSpecies.Single(option => option.Name == "Lamball");
        Assert.AreEqual("Lamball", harness.Window.Target.SelectedSpecies?.Name);
        Assert.IsTrue(harness.Window.Target.IsValid);

        tree.Target.MinHpText = "70";
        Assert.AreEqual("70", harness.Window.Target.MinHpText);

        var palbox = tree.Filters.Containers.Single(container => container.Key == "palbox");
        palbox.IsIncluded = false;
        Assert.IsFalse(harness.Window.Filters.Containers.Single(container => container.Key == "palbox").IsIncluded);
        palbox.IsIncluded = true;

        tree.Settings.MaxBreedingStepsText = "4";
        tree.Settings.MaxWildPalsText = "2";
        tree.Settings.AllowSpecialCakesForPassives = true;
        tree.Surgery.UseGenderReversers = true;
        Assert.AreEqual("4", harness.Window.Solve.Settings.MaxBreedingStepsText);
        Assert.AreEqual("2", harness.Window.Solve.MaxWildPalsText);
        Assert.IsTrue(harness.Window.Solve.AllowSpecialCakesForPassives);
        Assert.IsTrue(harness.Window.Solve.Surgery.UseGenderReversers);

        harness.Window.Solve.Settings.MaxSolverIterationsText = "12";
        Assert.AreEqual("12", tree.Settings.MaxSolverIterationsText);

        var first = Row(BreedingTreeSamples.Owned("Lamball", PalGender.MALE), TimeSpan.Zero);
        var second = Row(BreedingTreeSamples.Owned("Cattiva", PalGender.FEMALE), TimeSpan.Zero);
        harness.Window.Solve.Solutions.Add(first);
        harness.Window.Solve.Solutions.Add(second);
        Assert.AreEqual("2 Results", tree.ResultsHeader);

        tree.SelectedPath = second;
        Assert.AreSame(second, harness.Window.Solve.SelectedSolution);
        Assert.IsTrue(tree.HasPath);
        Assert.AreEqual("Cattiva", tree.Nodes.Single(node => node.IsTarget).SpeciesName);

        harness.Window.Solve.SelectedSolution = first;
        Assert.AreSame(first, tree.SelectedPath);
        Assert.AreEqual("Lamball", tree.Nodes.Single(node => node.IsTarget).SpeciesName);
    }

    [TestMethod]
    public async Task RunFromWorkspace_SelectsTheFastestPath_AndCancelClearsTheTree()
    {
        var harness = await LoadedWindow();
        harness.Window.BreedingTree.Target.SelectedSpecies =
            harness.Window.Target.FilteredSpecies.Single(option => option.Name == "Lamball");

        var owned = BreedingTreeSamples.Owned("Lamball", PalGender.MALE);
        var bred = BreedingTreeSamples.Breed(
            "Jolthog",
            BreedingTreeSamples.Owned("Lamball", PalGender.MALE),
            BreedingTreeSamples.Owned("Cattiva", PalGender.FEMALE),
            eggs: 4);
        harness.Engine.Result = new SolverRunResult
        {
            Results = [bred, owned],
            IsCanceled = false,
        };

        Assert.IsTrue(harness.Window.BreedingTree.Solve.RunCommand.CanExecute(null));
        await harness.Window.BreedingTree.Solve.RunCommand.ExecuteAsync(null);

        Assert.IsTrue(harness.Window.BreedingTree.HasResults);
        Assert.AreEqual("2 Results", harness.Window.BreedingTree.ResultsHeader);
        Assert.AreSame(harness.Window.Solve.Solutions[0], harness.Window.Solve.SelectedSolution);
        Assert.AreSame(harness.Window.Solve.SelectedSolution, harness.Window.BreedingTree.SelectedPath);
        Assert.IsTrue(harness.Window.BreedingTree.HasPath);
        Assert.AreEqual("Lamball", harness.Window.BreedingTree.Nodes.Single(node => node.IsTarget).SpeciesName);
        StringAssert.Contains(harness.Window.Solve.ElapsedLabel, ":");

        var started = new ManualResetEventSlim(false);
        harness.Engine.BeforeReturn = (controller, _) =>
        {
            started.Set();
            if (!controller.CancellationToken.WaitHandle.WaitOne(TimeSpan.FromSeconds(5)))
                throw new TimeoutException("Cancel was not requested.");
        };
        harness.Engine.Result = new SolverRunResult
        {
            Results = [owned],
            IsCanceled = false,
        };

        var running = harness.Window.BreedingTree.Solve.RunCommand.ExecuteAsync(null);
        Assert.IsTrue(started.Wait(TimeSpan.FromSeconds(5)));
        Assert.IsTrue(harness.Window.Solve.IsRunning);
        Assert.IsTrue(harness.Window.Solve.ShowCancel);
        harness.Window.BreedingTree.Solve.CancelCommand.Execute(null);
        await running;

        Assert.IsFalse(harness.Window.Solve.IsRunning);
        Assert.IsFalse(harness.Window.BreedingTree.HasResults);
        Assert.IsFalse(harness.Window.BreedingTree.HasPath);
        Assert.AreEqual("0 Results", harness.Window.BreedingTree.ResultsHeader);
        Assert.AreEqual("Search canceled. No breeding path was kept.", harness.Window.Solve.OutcomeMessage);
    }

    [TestMethod]
    public async Task ClearingTheTarget_ClearsSolveResultsAndTheTree()
    {
        var harness = await LoadedWindow();
        harness.Window.Target.SelectedSpecies =
            harness.Window.Target.FilteredSpecies.Single(option => option.Name == "Lamball");
        harness.Engine.Result = new SolverRunResult
        {
            Results = [BreedingTreeSamples.Owned("Lamball", PalGender.MALE)],
            IsCanceled = false,
        };
        Assert.IsTrue(harness.Window.Solve.CanRunSolver);
        await harness.Window.Solve.RunCommand.ExecuteAsync(null);

        Assert.IsTrue(harness.Window.Solve.HasSolutions);
        Assert.IsTrue(harness.Window.BreedingTree.HasPath);
        Assert.IsTrue(harness.Window.BreedingTree.HasResults);

        harness.Window.Target.SelectedSpecies = null;

        Assert.IsFalse(harness.Window.Solve.HasSolutions);
        Assert.IsFalse(harness.Window.BreedingTree.HasPath);
        Assert.IsFalse(harness.Window.BreedingTree.HasResults);
        Assert.AreEqual("0 Results", harness.Window.BreedingTree.ResultsHeader);

        harness.Window.Target.SelectedSpecies =
            harness.Window.Target.FilteredSpecies.Single(option => option.Name == "Lamball");
        await harness.Window.Solve.RunCommand.ExecuteAsync(null);
        Assert.IsTrue(harness.Window.BreedingTree.HasPath);

        harness.Window.Target.ResetTargetCommand.Execute(null);

        Assert.IsFalse(harness.Window.Solve.HasSolutions);
        Assert.IsFalse(harness.Window.BreedingTree.HasPath);
        Assert.IsFalse(harness.Window.BreedingTree.HasResults);
    }

    private static BreedingSolutionRow Row(IPalReference pal, TimeSpan effort) => new()
    {
        TitleLine = pal.Pal?.Name ?? "pal",
        EffortLabel = "time",
        StepsLabel = "steps",
        WildLabel = "wild",
        PassivesLabel = BreedingPathFormatter.FormatPassives(pal.EffectivePassives),
        IvsLabel = "ivs",
        PathText = "path",
        Reference = pal,
        Effort = effort,
    };

    private static async Task<Harness> LoadedWindow()
    {
        var saves = new FakeSaves
        {
            Result = new LoadedSave
            {
                WorldFolder = "/saves/world",
                WorldName = "Test World",
                LastModified = new DateTime(2026, 6, 1),
                Players = [],
                Guilds = [],
                Pals =
                [
                    Instance("Lamball", PalGender.MALE),
                    Instance("Cattiva", PalGender.FEMALE),
                ],
            },
        };
        var load = new LoadSaveViewModel(saves, new FakeSaveFilePicker());
        var filters = new FiltersViewModel(load, Db);
        load.AttachFilters(filters);
        var target = new TargetSelectionViewModel(Db);
        var settings = new SolverSettingsViewModel();
        var engine = new ScriptedEngine();
        var solve = new SolverResultsViewModel(load, target, Db, engine, new InlineUiThread(), filters, settings);
        var window = new MainWindowViewModel(load, target, solve, Db, filters);
        load.SavePath = "/saves/world";
        await load.LoadCommand.ExecuteAsync(null);
        Assert.IsTrue(load.HasSave, load.ErrorMessage);
        return new Harness(window, engine);
    }

    private static PalInstance Instance(string name, PalGender gender) => new()
    {
        OwnerPlayerId = "workspace-player",
        Pal = name.ToPal(Db),
        Gender = gender,
        PassiveSkills = [],
        Location = new PalLocation
        {
            ContainerId = "workspace-palbox",
            Type = LocationType.Palbox,
            Index = 0,
        },
        IV_HP = 1,
        IV_Shot = 1,
        IV_Defense = 1,
        ActiveSkills = [],
        EquippedActiveSkills = [],
        Level = 1,
    };

    private sealed class ScriptedEngine : IBreedingSolverEngine
    {
        public SolverRunResult Result { get; set; } = new()
        {
            Results = [],
            IsCanceled = false,
        };

        public Action<SolverStateController, Action<SolverStatus>>? BeforeReturn { get; set; }

        public SolverRunResult Solve(
            BreedingSolverRequest request,
            SolverStateController controller,
            Action<SolverStatus> onStatus)
        {
            BeforeReturn?.Invoke(controller, onStatus);
            if (controller.CancellationToken.IsCancellationRequested)
                return new SolverRunResult { Results = Result.Results, IsCanceled = true };

            return Result;
        }
    }

    private sealed class FakeSaves : ISaveLoadService
    {
        public LoadedSave? Result { get; set; }

        public LoadedSave Load(string path) => Result ?? throw new InvalidOperationException("Fake save was not set.");
    }

    private sealed class FakeSaveFilePicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }

    private sealed record Harness(MainWindowViewModel Window, ScriptedEngine Engine);
}
