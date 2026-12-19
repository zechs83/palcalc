using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.Processing;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class NextTabNavigationTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public void NextButton_StartsRedUntilASaveLoads()
    {
        var window = NewWindow(out _, out _);

        Assert.IsFalse(window.ShowNextFromLoadSave);
        Assert.IsTrue(window.ShowNextButton);
        Assert.IsFalse(window.NextButtonReady);
        Assert.AreEqual("No Save Loaded", window.NextButtonLabel);
        window.GoNextCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.LoadSaveTab, window.SelectedTabIndex);
    }

    [TestMethod]
    public async Task LoadSave_ShowsNextFilters_AndClickingItOpensFilters()
    {
        var window = await LoadedWindow();

        Assert.IsTrue(window.ShowNextFromLoadSave);
        Assert.IsTrue(window.ShowNextButton);
        Assert.IsTrue(window.NextButtonReady);
        Assert.AreEqual("Next: Filters", window.NextButtonLabel);
        window.GoNextCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.FiltersTab, window.SelectedTabIndex);
    }

    [TestMethod]
    public async Task Filters_ShowsNextTarget_UntilEveryUsableSourceIsRemoved()
    {
        var window = await LoadedWindow();

        window.SelectedTabIndex = MainWindowViewModel.FiltersTab;
        Assert.IsFalse(window.ShowNextFromFilters);
        Assert.IsTrue(window.ShowNextButton);
        Assert.IsFalse(window.NextButtonReady);
        Assert.AreEqual("Select a Source", window.NextButtonLabel);
        window.GoNextCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.FiltersTab, window.SelectedTabIndex);

        foreach (var guild in window.Filters.Guilds)
            guild.IsChecked = true;
        Assert.IsTrue(window.ShowNextFromFilters);
        Assert.IsTrue(window.NextButtonReady);
        Assert.AreEqual("Next: Target", window.NextButtonLabel);
        Assert.AreEqual("0", window.Solve.Settings.MaxWildPalsText);

        foreach (var guild in window.Filters.Guilds)
            guild.IsChecked = false;
        foreach (var container in window.Filters.Containers)
            container.IsIncluded = false;

        Assert.IsEmpty(window.Filters.SourcePals);
        Assert.IsFalse(window.ShowNextFromFilters);
        Assert.AreEqual("Select a Source", window.NextButtonLabel);

        window.Filters.Containers.Single(container => container.Key == "palbox").IsIncluded = true;
        foreach (var guild in window.Filters.Guilds)
            guild.IsChecked = true;

        Assert.IsNotEmpty(window.Filters.SourcePals);
        Assert.IsTrue(window.ShowNextFromFilters);

        foreach (var guild in window.Filters.Guilds)
            guild.IsChecked = false;
        foreach (var container in window.Filters.Containers)
            container.IsIncluded = false;
        Assert.IsFalse(window.ShowNextFromFilters);

        window.Solve.Settings.MaxWildPalsText = "2";
        Assert.IsNotEmpty(window.Filters.WildPals.AllowedPals);
        Assert.IsTrue(window.ShowNextFromFilters);

        window.Solve.Settings.MaxWildPalsText = "0";
        Assert.IsFalse(window.ShowNextFromFilters);

        window.Filters.Containers.Single(container => container.Key == "palbox").IsIncluded = true;
        foreach (var guild in window.Filters.Guilds)
            guild.IsChecked = true;
        window.GoNextCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.TargetTab, window.SelectedTabIndex);
    }

    [TestMethod]
    public async Task Target_ShowsNextSolve_OnceTheSpecifierIsValid()
    {
        var window = await LoadedWindow();

        window.SelectedTabIndex = MainWindowViewModel.TargetTab;
        Assert.IsFalse(window.ShowNextFromTarget);
        Assert.IsTrue(window.ShowNextButton);
        Assert.AreEqual("Choose a Target Pal", window.NextButtonLabel);
        window.GoNextCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.TargetTab, window.SelectedTabIndex);

        window.Target.SelectedSpecies = window.Target.FilteredSpecies.Single(option => option.Name == "Lamball");
        Assert.IsTrue(window.Target.IsValid);
        Assert.IsTrue(window.ShowNextFromTarget);
        Assert.IsTrue(window.NextButtonReady);
        Assert.AreEqual("Next: Solve", window.NextButtonLabel);

        window.GoNextCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.SolveTab, window.SelectedTabIndex);

        window.SelectedTabIndex = MainWindowViewModel.TargetTab;
        window.Target.MinHpText = "nope";
        Assert.IsFalse(window.Target.IsValid);
        Assert.IsFalse(window.ShowNextFromTarget);
        Assert.AreEqual("Fix Target Settings", window.NextButtonLabel);
        window.GoNextCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.TargetTab, window.SelectedTabIndex);
    }

    [TestMethod]
    public async Task Solve_ShowsRedRunSolverFirst_ThenHidesOnceAResultExists()
    {
        var engine = new ScriptedEngine
        {
            Result = new SolverRunResult
            {
                Results = [BreedingTreeSamples.Owned("Lamball", PalGender.MALE)],
                IsCanceled = false,
            },
        };
        var window = await LoadedWindow(engine);
        window.Target.SelectedSpecies = window.Target.FilteredSpecies.Single(option => option.Name == "Lamball");

        window.SelectedTabIndex = MainWindowViewModel.SolveTab;
        Assert.IsFalse(window.ShowNextFromSolve);
        Assert.IsTrue(window.ShowNextButton);
        Assert.IsFalse(window.NextButtonReady);
        Assert.AreEqual("Run Solver First", window.NextButtonLabel);
        var scrolled = 0;
        window.ScrollSolveToRunRequested += (_, _) => scrolled++;
        window.GoNextCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.SolveTab, window.SelectedTabIndex);
        Assert.AreEqual(1, scrolled);

        // Another tab's red button doesn't scroll Solve.
        window.SelectedTabIndex = MainWindowViewModel.FiltersTab;
        Assert.AreEqual("Select a Source", window.NextButtonLabel);
        window.GoNextCommand.Execute(null);
        Assert.AreEqual(1, scrolled);
        window.SelectedTabIndex = MainWindowViewModel.SolveTab;

        await window.Solve.RunCommand.ExecuteAsync(null);

        Assert.IsTrue(window.Solve.HasSolutions);
        Assert.IsTrue(window.ShowNextFromSolve);
        Assert.IsFalse(window.ShowNextButton);
        window.GoNextCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.SolveTab, window.SelectedTabIndex);

        // The green button under Breeding steps is the way forward.
        window.Solve.OpenInBreedingTreeCommand.Execute(null);
        Assert.AreEqual(MainWindowViewModel.BreedingTreeTab, window.SelectedTabIndex);
        Assert.IsFalse(window.ShowNextButton);
        Assert.IsTrue(window.BreedingTree.HasPath);
    }

    private static MainWindowViewModel NewWindow(out LoadSaveViewModel load, out ScriptedEngine engine)
    {
        engine = new ScriptedEngine();
        load = new LoadSaveViewModel(new FakeSaves(), new FakePicker());
        var filters = new FiltersViewModel(load, Db);
        load.AttachFilters(filters);
        var target = new TargetSelectionViewModel(Db);
        var solve = new SolverResultsViewModel(load, target, Db, engine, new InlineUiThread(), filters);
        return new MainWindowViewModel(load, target, solve, Db, filters);
    }

    private static async Task<MainWindowViewModel> LoadedWindow(ScriptedEngine? engine = null)
    {
        engine ??= new ScriptedEngine();
        var saves = new FakeSaves
        {
            Result = new LoadedSave
            {
                WorldFolder = "/saves/world",
                WorldName = "Test World",
                LastModified = new DateTime(2026, 6, 1),
                Players =
                [
                    new PlayerInstance { Name = "Alex", PlayerId = "p1", PalboxContainerId = "box-p1" },
                ],
                Guilds =
                [
                    new GuildInstance { Name = "Camp", Id = "g1", InternalName = "Camp", MemberIds = ["p1"] },
                ],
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
        var window = new MainWindowViewModel(load, target, solve, Db, filters);
        load.SavePath = "/saves/world";
        await load.LoadCommand.ExecuteAsync(null);
        Assert.IsTrue(load.HasSave, load.ErrorMessage);
        return window;
    }

    private static PalInstance Instance(string name, PalGender gender) => new()
    {
        OwnerPlayerId = "p1",
        Pal = name.ToPal(Db),
        Gender = gender,
        PassiveSkills = [],
        Location = new PalLocation
        {
            ContainerId = "box-p1",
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
        public SolverRunResult Result { get; set; } = new() { Results = [], IsCanceled = false };

        public SolverRunResult Solve(
            BreedingSolverRequest request,
            SolverStateController controller,
            Action<SolverStatus> onStatus) => Result;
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
}
