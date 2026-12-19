using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.Processing;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class SolverSettingsViewModelTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public void Defaults_MatchANewWpfWindowAndTheStoredSolverSteps()
    {
        var vm = new SolverSettingsViewModel();

        Assert.AreEqual("6", vm.MaxBreedingStepsText);
        Assert.AreEqual("0", vm.MaxWildPalsText);
        Assert.AreEqual("20", vm.MaxSolverIterationsText);
        Assert.AreEqual("0", vm.MaxThreadsText);
        Assert.AreEqual("2", vm.MaxInputIrrelevantPassivesText);
        Assert.AreEqual("1", vm.MaxBredIrrelevantPassivesText);
        Assert.AreEqual("7", vm.MaxEffortDaysText);
        Assert.IsFalse(vm.AllowSpecialCakesForPassives);
        Assert.IsTrue(vm.SettingsAreValid);
        StringAssert.Contains(vm.SettingsHelp, "0 uses every core");

        Assert.IsTrue(vm.TryReadLimits(out var limits, out _));
        Assert.AreEqual(6, limits.MaxBreedingSteps);
        Assert.AreEqual(0, limits.MaxWildPals);
        Assert.AreEqual(20, limits.MaxSolverIterations);
        Assert.AreEqual(0, limits.MaxThreads);
        Assert.AreEqual(2, limits.MaxInputIrrelevantPassives);
        Assert.AreEqual(1, limits.MaxBredIrrelevantPassives);
        Assert.IsFalse(limits.AllowSpecialCakesForPassives);
    }

    [TestMethod]
    public void InvalidNumbers_AreRejectedAndDoNotReachTheSolver()
    {
        var vm = new SolverSettingsViewModel();

        vm.MaxSolverIterationsText = "0";
        Assert.IsFalse(vm.SettingsAreValid);
        StringAssert.Contains(vm.SettingsHelp, "Solver steps");

        vm.MaxSolverIterationsText = "100";
        Assert.IsFalse(vm.SettingsAreValid);

        vm.MaxSolverIterationsText = "20";
        vm.MaxInputIrrelevantPassivesText = "5";
        Assert.IsFalse(vm.SettingsAreValid);
        StringAssert.Contains(vm.SettingsHelp, "Input irrelevant passives");

        vm.MaxInputIrrelevantPassivesText = "2";
        vm.MaxBredIrrelevantPassivesText = "-1";
        Assert.IsFalse(vm.SettingsAreValid);

        vm.MaxBredIrrelevantPassivesText = "1";
        vm.MaxThreadsText = "nope";
        Assert.IsFalse(vm.SettingsAreValid);

        vm.MaxThreadsText = "0";
        Assert.IsTrue(vm.SettingsAreValid);
    }

    [TestMethod]
    public void RaisingBreedingSteps_AlsoRaisesSolverStepsWhenNeeded()
    {
        var vm = new SolverSettingsViewModel();
        vm.MaxSolverIterationsText = "6";
        vm.MaxBreedingStepsText = "8";

        Assert.AreEqual("8", vm.MaxSolverIterationsText);
        Assert.IsTrue(vm.SettingsAreValid);
    }

    [TestMethod]
    public void Factory_WiresEveryKnobAndTheParentLists()
    {
        var settings = new SolverSettingsViewModel
        {
            MaxBreedingStepsText = "4",
            MaxWildPalsText = "2",
            MaxSolverIterationsText = "9",
            MaxThreadsText = "1",
            MaxEffortDaysText = "3",
            MaxInputIrrelevantPassivesText = "0",
            MaxBredIrrelevantPassivesText = "3",
            AllowSpecialCakesForPassives = true,
        };
        Assert.IsTrue(settings.TryReadLimits(out var limits, out _));

        var lamball = "Lamball".ToPal(Db);
        var parents = new ParentAllowLists([lamball], ["Cattiva".ToPal(Db)]);
        var surgery = new SurgerySearchOptions(false, 0, false, []);
        var built = SolverSettingsFactory.Create(Db, [], limits, new GameSettings(), surgery, parents);

        Assert.AreEqual(4, built.MaxBreedingSteps);
        Assert.AreEqual(2, built.MaxWildPals);
        Assert.AreEqual(9, built.MaxSolverIterations);
        Assert.AreEqual(1, built.MaxThreads);
        Assert.AreEqual(TimeSpan.FromDays(3), built.MaxEffort);
        Assert.AreEqual(0, built.MaxInputIrrelevantPassives);
        Assert.AreEqual(3, built.MaxBredIrrelevantPassives);
        Assert.AreEqual(SpecialCakePolicy.AttacksAndPassives, built.SpecialCakePolicy);
        Assert.HasCount(1, built.AllowedWildPals);
        Assert.AreEqual("Lamball", built.AllowedWildPals[0].Name);
        Assert.HasCount(1, built.BannedBredPals);
        Assert.AreEqual("Cattiva", built.BannedBredPals[0].Name);
    }

    [TestMethod]
    public async Task Solve_UsesFilteredSourcePalsAndTheNewKnobs()
    {
        var saves = new FakeSaves
        {
            Result = new LoadedSave
            {
                WorldFolder = "/saves/user/world",
                WorldName = "Test World",
                LastModified = new DateTime(2026, 12, 1),
                Players =
                [
                    new PlayerInstance { Name = "Alex", PlayerId = "p1" },
                    new PlayerInstance { Name = "Blake", PlayerId = "p2" },
                ],
                Guilds = [],
                Pals =
                [
                    Owned("Lamball", PalGender.MALE, "p1"),
                    Owned("Cattiva", PalGender.FEMALE, "p2"),
                ],
            },
        };
        var load = new LoadSaveViewModel(saves, new FakePicker());
        var filters = new FiltersViewModel(load, Db);
        load.AttachFilters(filters);
        var target = new TargetSelectionViewModel(Db);
        var engine = new ScriptedEngine();
        var solve = new SolverResultsViewModel(load, target, Db, engine, new InlineUiThread(), filters);
        load.SavePath = "/saves/user/world";
        await load.LoadCommand.ExecuteAsync(null);

        foreach (var player in filters.Guilds.SelectMany(guild => guild.Players))
            player.IsChecked = true;
        filters.Guilds.SelectMany(guild => guild.Players).Single(player => player.PlayerId == "p2").IsChecked = false;
        solve.Settings.MaxSolverIterationsText = "12";
        solve.Settings.MaxInputIrrelevantPassivesText = "1";
        solve.Settings.MaxBredIrrelevantPassivesText = "0";
        solve.Settings.AllowSpecialCakesForPassives = true;
        filters.WildPals.ClearCommand.Execute(null);
        var lamballWild = filters.WildPals.Pals.Single(option => option.Pal.Name == "Lamball" && option.Pal.InternalName == "SheepBall");
        lamballWild.IsAllowed = true;
        filters.BredPals.ClearCommand.Execute(null);
        var cattivaBred = filters.BredPals.Pals.Single(option => option.Pal.InternalName == "PinkCat");
        cattivaBred.IsAllowed = true;

        target.SelectedSpecies = target.FilteredSpecies.Single(option => option.Name == "Lamball");
        Assert.IsTrue(solve.RunCommand.CanExecute(null));

        await solve.RunCommand.ExecuteAsync(null);

        var request = engine.Request;
        Assert.IsNotNull(request);
        Assert.HasCount(1, request.Settings.OwnedPals);
        Assert.AreEqual("Lamball", request.Settings.OwnedPals[0].Pal.Name);
        Assert.AreEqual(12, request.Settings.MaxSolverIterations);
        Assert.AreEqual(1, request.Settings.MaxInputIrrelevantPassives);
        Assert.AreEqual(0, request.Settings.MaxBredIrrelevantPassives);
        Assert.AreEqual(SpecialCakePolicy.AttacksAndPassives, request.Settings.SpecialCakePolicy);
        Assert.HasCount(1, request.Settings.AllowedWildPals);
        Assert.AreEqual("SheepBall", request.Settings.AllowedWildPals[0].InternalName);
        Assert.IsTrue(request.Settings.BannedBredPals.Any(pal => pal.InternalName != "PinkCat"));
        Assert.IsFalse(request.Settings.BannedBredPals.Any(pal => pal.InternalName == "PinkCat"));
        StringAssert.Contains(solve.SaveSummary, "1 of 2 pals included");
    }

    private static PalInstance Owned(string name, PalGender gender, string owner) => new()
    {
        OwnerPlayerId = owner,
        Pal = name.ToPal(Db),
        Gender = gender,
        PassiveSkills = [],
        Location = new PalLocation { Type = LocationType.Palbox, Index = 0, ContainerId = owner + "-box" },
        ActiveSkills = [],
        EquippedActiveSkills = [],
        Level = 1,
    };

    private sealed class FakeSaves : ISaveLoadService
    {
        public LoadedSave? Result { get; set; }

        public LoadedSave Load(string path) => Result ?? throw new InvalidOperationException("Fake save was not set.");
    }

    private sealed class FakePicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }

    private sealed class ScriptedEngine : IBreedingSolverEngine
    {
        public BreedingSolverRequest? Request { get; private set; }

        public SolverRunResult Solve(
            BreedingSolverRequest request,
            SolverStateController controller,
            Action<SolverStatus> onStatus) =>
            Remember(request);

        private SolverRunResult Remember(BreedingSolverRequest request)
        {
            Request = request;
            return new SolverRunResult { Results = [], IsCanceled = false };
        }
    }

    private sealed class InlineUiThread : IUiThread
    {
        public void Post(Action action) => action();
    }
}
