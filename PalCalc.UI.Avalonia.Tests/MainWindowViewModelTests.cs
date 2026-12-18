using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class MainWindowViewModelTests
{
    [TestMethod]
    public void Startup_HidesFiltersTargetAndSolve()
    {
        var window = NewWindow(out var load);

        Assert.IsFalse(load.HasSave);
        Assert.IsFalse(window.HasLoadedSave);
        Assert.AreEqual(0, window.SelectedTabIndex);
        Assert.IsFalse(load.GameSettingsExpanded);
    }

    [TestMethod]
    public void HiddenTabs_CannotStaySelected()
    {
        var window = NewWindow(out _);

        window.SelectedTabIndex = MainWindowViewModel.FiltersTab;
        Assert.AreEqual(0, window.SelectedTabIndex);

        window.SelectedTabIndex = MainWindowViewModel.TargetTab;
        Assert.AreEqual(0, window.SelectedTabIndex);

        window.SelectedTabIndex = MainWindowViewModel.SolveTab;
        Assert.AreEqual(0, window.SelectedTabIndex);

        window.SelectedTabIndex = MainWindowViewModel.BreedingTreeTab;
        Assert.AreEqual(0, window.SelectedTabIndex);
        window.ShowBreedingTree();
        Assert.AreEqual(0, window.SelectedTabIndex);
    }

    [TestMethod]
    public async Task SuccessfulLoad_ShowsTargetAndSolve()
    {
        var saves = new FakeSaveLoadService { Result = Sample() };
        var window = NewWindow(out var load, saves);
        load.SavePath = "/saves/user/world";

        await load.LoadCommand.ExecuteAsync(null);

        Assert.IsTrue(window.HasLoadedSave);
        window.SelectedTabIndex = MainWindowViewModel.FiltersTab;
        Assert.AreEqual(MainWindowViewModel.FiltersTab, window.SelectedTabIndex);
        window.SelectedTabIndex = MainWindowViewModel.SolveTab;
        Assert.AreEqual(MainWindowViewModel.SolveTab, window.SelectedTabIndex);
        window.SelectedTabIndex = MainWindowViewModel.TargetTab;
        Assert.AreEqual(MainWindowViewModel.TargetTab, window.SelectedTabIndex);
        window.ShowBreedingTree();
        Assert.AreEqual(MainWindowViewModel.BreedingTreeTab, window.SelectedTabIndex);
    }

    [TestMethod]
    public async Task FailedInitialLoad_KeepsTargetAndSolveHidden()
    {
        var entered = new ManualResetEventSlim(false);
        var release = new ManualResetEventSlim(false);
        var saves = new FakeSaveLoadService
        {
            Handler = _ =>
            {
                entered.Set();
                release.Wait();
                throw new SaveLoadException("Couldn't find \"/missing\".");
            },
        };
        var window = NewWindow(out var load, saves);
        load.SavePath = "/missing";

        var task = load.LoadCommand.ExecuteAsync(null);
        Assert.IsTrue(entered.Wait(TimeSpan.FromSeconds(5)), "Load did not start.");
        Assert.IsTrue(load.IsLoading);
        Assert.IsFalse(window.HasLoadedSave);
        Assert.AreEqual(0, window.SelectedTabIndex);

        release.Set();
        await task;

        Assert.IsFalse(load.HasSave);
        Assert.IsFalse(window.HasLoadedSave);
        Assert.AreEqual(0, window.SelectedTabIndex);
        window.SelectedTabIndex = MainWindowViewModel.SolveTab;
        Assert.AreEqual(0, window.SelectedTabIndex);
    }

    [TestMethod]
    public async Task FailedReload_HidesTheOtherTabsAndReturnsToLoadSave()
    {
        var entered = new ManualResetEventSlim(false);
        var release = new ManualResetEventSlim(false);
        var saves = new FakeSaveLoadService { Result = Sample() };
        var window = NewWindow(out var load, saves);
        load.SavePath = "/saves/user/world";
        await load.LoadCommand.ExecuteAsync(null);
        window.SelectedTabIndex = MainWindowViewModel.SolveTab;
        Assert.IsTrue(window.HasLoadedSave);

        saves.Result = null;
        saves.Handler = _ =>
        {
            entered.Set();
            release.Wait();
            throw new SaveLoadException("Couldn't find \"/missing\".");
        };
        var task = load.LoadCommand.ExecuteAsync(null);
        Assert.IsTrue(entered.Wait(TimeSpan.FromSeconds(5)), "Reload did not start.");
        Assert.IsTrue(load.IsLoading);
        // The previous save is cleared at the start of the read. The tabs stay up
        // until that read fails, so the window isn't blank in the meantime.
        Assert.IsTrue(window.HasLoadedSave);
        Assert.AreEqual(MainWindowViewModel.SolveTab, window.SelectedTabIndex);

        release.Set();
        await task;

        Assert.IsFalse(load.HasSave);
        Assert.IsFalse(window.HasLoadedSave);
        Assert.AreEqual(0, window.SelectedTabIndex);
    }

    [TestMethod]
    public async Task OpenInBreedingTree_SelectsTheTreeTab_OnlyAfterASaveLoads()
    {
        var saves = new FakeSaveLoadService { Result = Sample() };
        var window = NewWindow(out var load, saves);
        var row = new BreedingSolutionRow
        {
            TitleLine = "1. Lamball",
            EffortLabel = "Already owned",
            StepsLabel = "No breeding steps",
            WildLabel = "No wild pals",
            PassivesLabel = "none",
            IvsLabel = "any",
            PathText = "owned",
            Reference = BreedingTreeSamples.Owned("Lamball", PalGender.MALE),
            Effort = TimeSpan.Zero,
        };
        window.Solve.Solutions.Add(row);
        window.Solve.SelectedSolution = row;

        window.Solve.OpenInBreedingTreeCommand.Execute(null);
        Assert.AreEqual(0, window.SelectedTabIndex);
        Assert.IsFalse(window.HasLoadedSave);
        Assert.AreEqual(row, window.BreedingTree.SelectedPath);
        Assert.IsTrue(window.BreedingTree.HasPath);

        load.SavePath = "/saves/user/world";
        await load.LoadCommand.ExecuteAsync(null);

        Assert.IsTrue(window.HasLoadedSave);
        window.Solve.OpenInBreedingTreeCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.BreedingTreeTab, window.SelectedTabIndex);
    }

    private static MainWindowViewModel NewWindow(out LoadSaveViewModel load, FakeSaveLoadService? saves = null)
    {
        saves ??= new FakeSaveLoadService();
        load = new LoadSaveViewModel(saves, new FakeSaveFilePicker());
        var db = PalDB.MakeEmptyUnsafe("test");
        var target = new TargetSelectionViewModel(db);
        // The solver object is only here so the window can be built. These tests never run a search.
        var solve = new SolverResultsViewModel(load, target, db);
        return new MainWindowViewModel(load, target, solve);
    }

    private static LoadedSave Sample() => new()
    {
        WorldFolder = "/saves/user/world",
        WorldName = "My World",
        LastModified = new DateTime(2026, 12, 1),
        Players = [],
        Guilds = [],
        Pals = [],
    };

    private sealed class FakeSaveLoadService : ISaveLoadService
    {
        public LoadedSave? Result { get; set; }
        public Func<string, LoadedSave>? Handler { get; set; }

        public LoadedSave Load(string path)
        {
            if (Handler is not null)
                return Handler(path);
            return Result ?? throw new InvalidOperationException("Fake save was not set.");
        }
    }

    private sealed class FakeSaveFilePicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }
}
