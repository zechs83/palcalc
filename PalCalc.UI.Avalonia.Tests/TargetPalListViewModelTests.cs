using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.Processing;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class TargetPalListViewModelTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public void PickingASpecies_AddsACard_AndNewKeepsThatCard()
    {
        var harness = NewHarness();

        harness.Target.SelectedSpecies = Species(harness.Target, "Lamball");

        Assert.HasCount(1, harness.List.Targets);
        Assert.AreEqual("Lamball", harness.List.Targets[0].SpeciesName);
        Assert.AreSame(harness.List.Targets[0], harness.List.SelectedTarget);
        Assert.AreEqual("No passives", harness.List.Targets[0].PassivesSummary);

        harness.List.New();

        Assert.HasCount(1, harness.List.Targets);
        Assert.AreEqual("Lamball", harness.List.Targets[0].SpeciesName);
        Assert.IsNull(harness.List.SelectedTarget);
        Assert.IsNull(harness.Target.SelectedSpecies);
        Assert.IsFalse(harness.Target.HasSpecies);
    }

    [TestMethod]
    public void EditingTheSelectedCard_UpdatesSpeciesPassivesAndPortraitLive()
    {
        var harness = NewHarness();
        harness.Target.SelectedSpecies = Species(harness.Target, "Lamball");
        var card = harness.List.SelectedTarget!;

        harness.Target.TryAddPassive("Lucky".ToStandardPassive(Db));
        harness.Target.MinHpText = "70";

        Assert.AreEqual("Lamball", card.SpeciesName);
        StringAssert.Contains(card.PassivesSummary, "Lucky");
        Assert.IsFalse(string.IsNullOrWhiteSpace(card.Initials));

        harness.Target.SelectedSpecies = Species(harness.Target, "Cattiva");
        Assert.AreEqual("Cattiva", card.SpeciesName);
        StringAssert.Contains(card.PassivesSummary, "Lucky");
    }

    [TestMethod]
    public async Task SwitchingCards_RestoresSpecifierAndThatTargetsLastSolve()
    {
        var harness = await LoadedHarness();
        harness.Target.SelectedSpecies = Species(harness.Target, "Lamball");
        harness.Target.TryAddPassive("Lucky".ToStandardPassive(Db));
        harness.Engine.Result = new SolverRunResult
        {
            Results = [BreedingTreeSamples.Owned("Lamball", PalGender.MALE)],
            IsCanceled = false,
        };
        await harness.Solve.RunCommand.ExecuteAsync(null);

        Assert.HasCount(1, harness.Solve.Solutions);
        Assert.AreEqual("Lamball", harness.Solve.SelectedSolution?.Reference.Pal?.Name);
        var lamball = harness.List.SelectedTarget!;
        Assert.HasCount(1, lamball.Session.Solutions);

        harness.List.New();
        harness.Target.SelectedSpecies = Species(harness.Target, "Cattiva");
        harness.Target.MinAttackText = "80";
        harness.Engine.Result = new SolverRunResult
        {
            Results = [BreedingTreeSamples.Owned("Cattiva", PalGender.FEMALE)],
            IsCanceled = false,
        };
        await harness.Solve.RunCommand.ExecuteAsync(null);

        Assert.HasCount(2, harness.List.Targets);
        Assert.AreEqual("Cattiva", harness.Target.SelectedSpecies?.Name);
        Assert.AreEqual("Cattiva", harness.Solve.SelectedSolution?.Reference.Pal?.Name);

        harness.List.Select(lamball);

        Assert.AreEqual("Lamball", harness.Target.SelectedSpecies?.Name);
        Assert.IsTrue(harness.Target.SelectedPassives.Any(row => row.Name == "Lucky"));
        Assert.AreEqual("", harness.Target.MinAttackText);
        Assert.HasCount(1, harness.Solve.Solutions);
        Assert.AreEqual("Lamball", harness.Solve.SelectedSolution?.Reference.Pal?.Name);
        Assert.AreSame(lamball, harness.List.SelectedTarget);

        var cattiva = harness.List.Targets.Single(card => card.SpeciesName == "Cattiva");
        harness.List.Select(cattiva);
        Assert.AreEqual("Cattiva", harness.Target.SelectedSpecies?.Name);
        Assert.AreEqual("80", harness.Target.MinAttackText);
        Assert.AreEqual("Cattiva", harness.Solve.SelectedSolution?.Reference.Pal?.Name);
    }

    [TestMethod]
    public void Delete_RemovesTheCard_AndSelectsANeighborOrResets()
    {
        var harness = NewHarness();
        harness.Target.SelectedSpecies = Species(harness.Target, "Lamball");
        var lamball = harness.List.SelectedTarget!;
        harness.List.New();
        harness.Target.SelectedSpecies = Species(harness.Target, "Cattiva");
        var cattiva = harness.List.SelectedTarget!;
        harness.List.New();
        harness.Target.SelectedSpecies = Species(harness.Target, "Pengullet");
        var pengullet = harness.List.SelectedTarget!;

        harness.List.Select(cattiva);
        harness.List.Delete(cattiva);

        Assert.HasCount(2, harness.List.Targets);
        Assert.AreSame(pengullet, harness.List.SelectedTarget);
        Assert.AreEqual("Pengullet", harness.Target.SelectedSpecies?.Name);

        harness.List.Delete(pengullet);

        Assert.HasCount(1, harness.List.Targets);
        Assert.AreSame(lamball, harness.List.SelectedTarget);
        Assert.AreEqual("Lamball", harness.Target.SelectedSpecies?.Name);

        harness.List.Delete(lamball);

        Assert.IsEmpty(harness.List.Targets);
        Assert.IsNull(harness.List.SelectedTarget);
        Assert.IsNull(harness.Target.SelectedSpecies);
        Assert.IsEmpty(harness.Solve.Solutions);
    }

    [TestMethod]
    public async Task DeletingTheCardBeingSolved_StopsItsSearch_AndLeavesOtherCardsAlone()
    {
        var harness = await LoadedHarness();
        harness.Target.SelectedSpecies = Species(harness.Target, "Lamball");
        var lamball = harness.List.SelectedTarget!;
        harness.List.New();
        harness.Target.SelectedSpecies = Species(harness.Target, "Cattiva");
        var cattiva = harness.List.SelectedTarget!;
        harness.List.Select(lamball);

        harness.Engine.Result = new SolverRunResult
        {
            Results = [BreedingTreeSamples.Owned("Lamball", PalGender.MALE)],
            IsCanceled = false,
        };
        harness.Engine.Hold();
        var run = harness.Solve.RunCommand.ExecuteAsync(null);
        Assert.IsTrue(harness.Solve.IsRunning);

        harness.List.Delete(lamball);
        Assert.IsFalse(harness.Solve.IsRunning);
        harness.Engine.Release();
        await run;

        Assert.AreSame(cattiva, harness.List.SelectedTarget);
        Assert.IsEmpty(cattiva.Session.Solutions);
        Assert.IsEmpty(harness.Solve.Solutions);
        Assert.AreEqual("Search stopped because its Target Pal was deleted.", harness.Solve.StatusMessage);
    }

    [TestMethod]
    public async Task NewDuringASearch_KeepsItRunning_AndItsPathsLandOnTheirCard()
    {
        var harness = await LoadedHarness();
        harness.Target.SelectedSpecies = Species(harness.Target, "Lamball");
        var lamball = harness.List.SelectedTarget!;
        harness.Engine.Result = new SolverRunResult
        {
            Results = [BreedingTreeSamples.Owned("Lamball", PalGender.MALE)],
            IsCanceled = false,
        };
        harness.Engine.Hold();
        var run = harness.Solve.RunCommand.ExecuteAsync(null);

        harness.List.New();
        Assert.IsTrue(harness.Solve.IsRunning);
        Assert.IsNull(harness.List.SelectedTarget);

        harness.Engine.Release();
        await run;

        Assert.HasCount(1, lamball.Session.Solutions);
        Assert.AreEqual("Lamball", lamball.Session.Solutions[0].Reference.Pal?.Name);
        // The editor is on a new, empty target, so Solve shows nothing.
        Assert.IsEmpty(harness.Solve.Solutions);

        harness.List.Select(lamball);
        Assert.HasCount(1, harness.Solve.Solutions);
    }

    [TestMethod]
    public async Task ClearingTheSpeciesOfTheCardBeingSolved_StillStopsTheSearch()
    {
        var harness = await LoadedHarness();
        harness.Target.SelectedSpecies = Species(harness.Target, "Lamball");
        harness.Engine.Hold();
        var run = harness.Solve.RunCommand.ExecuteAsync(null);

        harness.Target.SelectedSpecies = null;
        Assert.IsFalse(harness.Solve.IsRunning);

        harness.Engine.Release();
        await run;
        Assert.IsEmpty(harness.Solve.Solutions);
    }

    private static PalSpeciesOption Species(TargetSelectionViewModel target, string name) =>
        target.FilteredSpecies.Single(option => option.Name == name);

    private static TargetPalListViewModelTestsHarness NewHarness()
    {
        var load = new LoadSaveViewModel(new FakeSaves(), new FakePicker());
        var target = new TargetSelectionViewModel(Db);
        var solve = new SolverResultsViewModel(load, target, Db, uiThread: new InlineUiThread());
        var list = new TargetPalListViewModel(target, solve, Db);
        return new TargetPalListViewModelTestsHarness(list, target, solve, load, new ScriptedEngine());
    }

    private static async Task<TargetPalListViewModelTestsHarness> LoadedHarness()
    {
        var engine = new ScriptedEngine();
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
        var load = new LoadSaveViewModel(saves, new FakePicker());
        var filters = new FiltersViewModel(load, Db);
        load.AttachFilters(filters);
        var target = new TargetSelectionViewModel(Db);
        var solve = new SolverResultsViewModel(load, target, Db, engine, new InlineUiThread(), filters);
        var list = new TargetPalListViewModel(target, solve, Db);
        load.SavePath = "/saves/world";
        await load.LoadCommand.ExecuteAsync(null);
        Assert.IsTrue(load.HasSave, load.ErrorMessage);
        return new TargetPalListViewModelTestsHarness(list, target, solve, load, engine);
    }

    private static PalInstance Instance(string name, PalGender gender) => new()
    {
        OwnerPlayerId = "target-player",
        Pal = name.ToPal(Db),
        Gender = gender,
        PassiveSkills = [],
        Location = new PalLocation
        {
            ContainerId = "target-palbox",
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
        // Hold makes Solve wait until Release, so a test can act mid-search.
        private TaskCompletionSource? _gate;

        public SolverRunResult Result { get; set; } = new() { Results = [], IsCanceled = false };

        public void Hold() => _gate = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);

        public void Release() => _gate?.TrySetResult();

        public SolverRunResult Solve(
            BreedingSolverRequest request,
            SolverStateController controller,
            Action<SolverStatus> onStatus)
        {
            _gate?.Task.Wait(TimeSpan.FromSeconds(30));
            return Result;
        }
    }

    private sealed class FakeSaves : ISaveLoadService
    {
        public LoadedSave? Result { get; set; }

        public LoadedSave Load(string path) => Result ?? throw new InvalidOperationException("Fake save was not set.");
    }

    private sealed class FakePicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }

    private sealed record TargetPalListViewModelTestsHarness(
        TargetPalListViewModel List,
        TargetSelectionViewModel Target,
        SolverResultsViewModel Solve,
        LoadSaveViewModel Load,
        ScriptedEngine Engine);
}
