using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.Processing;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class SolverResultsViewModelTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public void CannotRun_WithoutASave()
    {
        var harness = NewHarness();

        Assert.IsFalse(harness.Vm.RunCommand.CanExecute(null));
        Assert.IsFalse(harness.Vm.CanRunSolver);
        StringAssert.Contains(harness.Vm.SaveSummary, "No save loaded");
        Assert.AreEqual("Load a save and choose a target before running the solver.", harness.Vm.Readiness);
    }

    [TestMethod]
    public async Task CannotRun_WithoutAValidTarget()
    {
        var harness = await LoadedHarness();

        Assert.IsFalse(harness.Vm.RunCommand.CanExecute(null));
        StringAssert.Contains(harness.Vm.TargetSummary, "No target yet");
        Assert.AreEqual("Choose a species on the Target tab.", harness.Vm.Readiness);
        StringAssert.Contains(harness.Vm.SaveSummary, "Test World");
        StringAssert.Contains(harness.Vm.SaveSummary, "2 pals");
    }

    [TestMethod]
    public void CannotRun_WhenOnlyTheTargetIsReady()
    {
        var harness = NewHarness();
        Choose(harness, "Lamball");

        Assert.IsFalse(harness.Vm.RunCommand.CanExecute(null));
        Assert.AreEqual("Load a save on the Load save tab.", harness.Vm.Readiness);
    }

    [TestMethod]
    public async Task Ready_WhenTheSaveAndTargetAreBothValid()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");

        Assert.IsTrue(harness.Vm.RunCommand.CanExecute(null));
        Assert.IsTrue(harness.Vm.CanRunSolver);
        Assert.AreEqual("Ready to search.", harness.Vm.Readiness);
        StringAssert.Contains(harness.Vm.TargetSummary, "Lamball");
    }

    [TestMethod]
    public async Task AFinishedSearchWithPaths_AsksTheSolveTabToScrollToBreedingSteps()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");
        var finished = 0;
        harness.Vm.RunFinishedWithPaths += (_, _) => finished++;

        // Nothing found: no scroll.
        harness.Engine.Result = new SolverRunResult { Results = [], IsCanceled = false };
        await harness.Vm.RunCommand.ExecuteAsync(null);
        Assert.AreEqual(0, finished);

        harness.Engine.Result = new SolverRunResult
        {
            Results = [OwnedRef(Instance("Lamball", PalGender.MALE, ivHp: 1, ivAttack: 1, ivDefense: 1))],
            IsCanceled = false,
        };
        await harness.Vm.RunCommand.ExecuteAsync(null);

        Assert.AreEqual(1, finished);
        Assert.IsTrue(harness.Vm.HasSolutions);
    }

    [TestMethod]
    public async Task ClearingTheTarget_DropsTheLastSolve()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");
        harness.Engine.Result = new SolverRunResult
        {
            Results = [OwnedRef(Instance("Lamball", PalGender.MALE, ivHp: 1, ivAttack: 1, ivDefense: 1))],
            IsCanceled = false,
        };
        await harness.Vm.RunCommand.ExecuteAsync(null);
        Assert.IsTrue(harness.Vm.HasSolutions);

        harness.Target.SelectedSpecies = null;

        Assert.IsFalse(harness.Target.HasSpecies);
        Assert.IsFalse(harness.Vm.HasSolutions);
        Assert.IsEmpty(harness.Vm.Solutions);
        Assert.IsFalse(harness.Vm.CanRunSolver);

        Choose(harness, "Lamball");
        await harness.Vm.RunCommand.ExecuteAsync(null);
        Assert.IsTrue(harness.Vm.HasSolutions);

        harness.Target.ResetTargetCommand.Execute(null);

        Assert.IsFalse(harness.Vm.HasSolutions);
        Assert.IsEmpty(harness.Vm.Solutions);
    }

    [TestMethod]
    public async Task InvalidSettings_DisableTheRun()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");

        harness.Vm.MaxBreedingStepsText = "nope";
        Assert.IsFalse(harness.Vm.SettingsAreValid);
        Assert.IsFalse(harness.Vm.RunCommand.CanExecute(null));
        StringAssert.Contains(harness.Vm.SettingsHelp, "Breeding steps");

        harness.Vm.MaxBreedingStepsText = "0";
        Assert.IsFalse(harness.Vm.SettingsAreValid);
        harness.Vm.MaxBreedingStepsText = "21";
        Assert.IsFalse(harness.Vm.SettingsAreValid);

        harness.Vm.MaxBreedingStepsText = "6";
        harness.Vm.MaxWildPalsText = "16";
        Assert.IsFalse(harness.Vm.SettingsAreValid);

        harness.Vm.MaxWildPalsText = "0";
        harness.Vm.MaxThreadsText = (harness.Vm.ProcessorCount + 1).ToString();
        Assert.IsFalse(harness.Vm.SettingsAreValid);

        harness.Vm.MaxThreadsText = "0";
        harness.Vm.MaxEffortDaysText = "0";
        Assert.IsFalse(harness.Vm.SettingsAreValid);

        harness.Vm.MaxEffortDaysText = "7";
        Assert.IsTrue(harness.Vm.SettingsAreValid);
        Assert.IsTrue(harness.Vm.RunCommand.CanExecute(null));
        Assert.AreEqual("Ready to search.", harness.Vm.Readiness);
    }

    [TestMethod]
    public async Task Run_PassesTheSaveAndTarget_AndUsesBeginnerDefaults()
    {
        // Gold Chikipi shares the English name Chikipi, so use a species that has one row.
        var genderless = Instance("Jolthog", PalGender.NONE);
        var harness = await LoadedHarness(
            Instance("Lamball", PalGender.MALE),
            Instance("Cattiva", PalGender.FEMALE),
            genderless);
        Choose(harness, "Lamball");
        harness.Engine.Result = new SolverRunResult
        {
            Results = [OwnedRef(Instance("Lamball", PalGender.FEMALE, ivHp: 1, ivAttack: 1, ivDefense: 1))],
            IsCanceled = false,
        };

        await harness.Vm.RunCommand.ExecuteAsync(null);

        var request = harness.Engine.Request;
        Assert.IsNotNull(request);
        Assert.AreEqual("Lamball", request.Target.Pal.Name);
        Assert.HasCount(2, request.Settings.OwnedPals);
        Assert.IsFalse(request.Settings.OwnedPals.Any(pal => pal.Gender == PalGender.NONE));
        Assert.AreEqual(SolverSettingsFactory.DefaultMaxBreedingSteps, request.Settings.MaxBreedingSteps);
        Assert.AreEqual(SolverSettingsFactory.DefaultMaxSolverIterations, request.Settings.MaxSolverIterations);
        Assert.AreEqual(SolverSettingsFactory.DefaultMaxWildPals, request.Settings.MaxWildPals);
        Assert.AreEqual(SolverSettingsFactory.DefaultMaxInputIrrelevantPassives, request.Settings.MaxInputIrrelevantPassives);
        Assert.AreEqual(SolverSettingsFactory.DefaultMaxBredIrrelevantPassives, request.Settings.MaxBredIrrelevantPassives);
        Assert.AreEqual(Environment.ProcessorCount, request.Settings.MaxThreads);
        Assert.AreEqual(TimeSpan.FromDays(7), request.Settings.MaxEffort);
        Assert.AreEqual(SpecialCakePolicy.AttackInheritanceOnly, request.Settings.SpecialCakePolicy);
        Assert.IsFalse(request.Settings.AllowedWildPals.Any(pal => pal.InternalName is "PlantSlime_Flower" or "ChickenPal_Gold"));
        Assert.AreEqual(TimeSpan.FromMinutes(5), request.Settings.GameSettings.BreedingTime);
        Assert.AreEqual(TimeSpan.FromHours(2), request.Settings.GameSettings.MassiveEggIncubationTime);
        Assert.IsFalse(request.Settings.GameSettings.MultipleBreedingFarms);
        Assert.AreEqual(6, request.Settings.GameSettings.LocationTypeGridWidths[LocationType.Palbox]);
        Assert.AreEqual(5, request.Settings.GameSettings.LocationTypeGridHeights[LocationType.Palbox]);
        Assert.AreEqual(0, request.Settings.MaxSurgeryCost);
        Assert.IsFalse(request.Settings.UseGenderReversers);
        Assert.IsFalse(request.Settings.SkipSurgeryPassivesDuringSearch);
        // Swift is a disposable implant, so a new window leaves it unchecked. Serious is ordinary surgery.
        Assert.IsFalse(request.Settings.SurgeryPassives.Any(pal => pal.InternalName == "MoveSpeed_up_3"));
        Assert.IsTrue(request.Settings.SurgeryPassives.Any(pal => pal.InternalName == "CraftSpeed_up1"));
        Assert.AreEqual("Found 1 breeding path, fastest first.", harness.Vm.OutcomeMessage);
        Assert.IsFalse(harness.Vm.IsRunning);
    }

    [TestMethod]
    public async Task Run_PassesGameSettingsAndSurgeryChoices()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");
        harness.Load.GameSettings.BreedingTimeSecondsText = "90";
        harness.Load.GameSettings.MassiveEggIncubationMinutesText = "30";
        harness.Load.GameSettings.MultipleBreedingFarms = true;
        harness.Load.GameSettings.PalboxTabWidthText = "4";
        harness.Load.GameSettings.PalboxTabHeightText = "3";
        harness.Vm.Surgery.UseGenderReversers = true;
        harness.Vm.Surgery.SkipSurgerySearch = true;
        harness.Vm.Surgery.MaxGoldCostText = "2500";
        harness.Vm.Surgery.ClearCommand.Execute(null);
        var serious = harness.Vm.Surgery.Passives.Single(option => option.Skill.InternalName == "CraftSpeed_up1");
        serious.IsAllowed = true;

        await harness.Vm.RunCommand.ExecuteAsync(null);

        var settings = harness.Engine.Request!.Settings;
        Assert.AreEqual(TimeSpan.FromSeconds(90), settings.GameSettings.BreedingTime);
        Assert.AreEqual(TimeSpan.FromMinutes(30), settings.GameSettings.MassiveEggIncubationTime);
        Assert.IsTrue(settings.GameSettings.MultipleBreedingFarms);
        Assert.AreEqual(4, settings.GameSettings.LocationTypeGridWidths[LocationType.Palbox]);
        Assert.AreEqual(3, settings.GameSettings.LocationTypeGridHeights[LocationType.Palbox]);
        // A party slot keeps the built-in width. Only the Palbox entry is edited.
        Assert.AreEqual(GameSettings.Defaults.LocationTypeGridWidths[LocationType.PlayerParty], settings.GameSettings.LocationTypeGridWidths[LocationType.PlayerParty]);
        Assert.IsTrue(settings.UseGenderReversers);
        Assert.IsTrue(settings.SkipSurgeryPassivesDuringSearch);
        Assert.AreEqual(2500, settings.MaxSurgeryCost);
        Assert.HasCount(1, settings.SurgeryPassives);
        Assert.AreEqual("CraftSpeed_up1", settings.SurgeryPassives[0].InternalName);
        StringAssert.Contains(harness.Vm.TimeAssumption, "90 seconds");
        StringAssert.Contains(harness.Vm.TimeAssumption, "30 minutes");
    }

    [TestMethod]
    public async Task InvalidGameSettings_DisableTheRun()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");

        harness.Load.GameSettings.BreedingTimeSecondsText = "abc";

        Assert.IsFalse(harness.Vm.SettingsAreValid);
        Assert.IsFalse(harness.Vm.RunCommand.CanExecute(null));
        StringAssert.Contains(harness.Vm.SettingsHelp, "Breeding time");
        StringAssert.Contains(harness.Vm.Readiness, "Breeding time");

        harness.Load.GameSettings.BreedingTimeSecondsText = "300";
        harness.Vm.Surgery.MaxGoldCostText = "";
        Assert.IsFalse(harness.Vm.SettingsAreValid);
        StringAssert.Contains(harness.Vm.SettingsHelp, "Max gold");

        harness.Vm.Surgery.MaxGoldCostText = "0";
        Assert.IsTrue(harness.Vm.SettingsAreValid);
        Assert.IsTrue(harness.Vm.RunCommand.CanExecute(null));
    }

    [TestMethod]
    public async Task Run_ReportsBreedingProgressWhileItIsRunning()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");
        harness.Engine.BeforeReturn = (_, onStatus) =>
        {
            onStatus(new SolverStatus
            {
                CurrentPhase = SolverPhase.Breeding,
                CurrentStepIndex = 0,
                TargetSteps = 2,
                CurrentWorkSize = 8,
                WorkProcessedCount = 3,
            });

            Assert.IsTrue(harness.Vm.IsRunning);
            Assert.AreEqual("Searching breeding step 1 of 2.", harness.Vm.StatusMessage);
            Assert.AreEqual("Checked 3 of 8 pairings.", harness.Vm.StepDetail);
            Assert.AreEqual(37.5, harness.Vm.StepProgress, 0.001);
            Assert.AreEqual(100.0 / 3.0, harness.Vm.OverallProgress, 0.001);
            Assert.IsTrue(harness.Vm.ShowStepProgress);
        };

        await harness.Vm.RunCommand.ExecuteAsync(null);

        Assert.IsFalse(harness.Vm.IsRunning);
        Assert.AreEqual("Finished with no path.", harness.Vm.StatusMessage);
    }

    [TestMethod]
    public async Task Cancel_StopsTheRun_AndDropsPartialResults()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");
        var started = new ManualResetEventSlim(false);
        var pausedWhenReleased = true;
        harness.Engine.Result = new SolverRunResult
        {
            Results = [OwnedRef(Instance("Lamball", PalGender.MALE))],
            IsCanceled = false,
        };
        harness.Engine.BeforeReturn = (controller, _) =>
        {
            started.Set();
            if (!controller.CancellationToken.WaitHandle.WaitOne(TimeSpan.FromSeconds(5)))
                throw new TimeoutException("Cancel was not requested.");
            pausedWhenReleased = controller.IsPaused;
        };

        var running = harness.Vm.RunCommand.ExecuteAsync(null);
        Assert.IsTrue(started.Wait(TimeSpan.FromSeconds(5)));
        Assert.IsTrue(harness.Vm.IsRunning);
        Assert.IsFalse(harness.Vm.CanEditSettings);
        Assert.IsFalse(harness.Vm.Surgery.IsEditingEnabled);
        Assert.IsFalse(harness.Vm.Surgery.SelectAllCommand.CanExecute(null));
        Assert.IsFalse(harness.Vm.RunCommand.CanExecute(null));
        Assert.IsTrue(harness.Vm.CancelCommand.CanExecute(null));

        harness.Vm.PauseCommand.Execute(null);
        Assert.IsTrue(harness.Vm.IsPaused);
        Assert.IsFalse(harness.Vm.CanEditSettings);
        Assert.IsFalse(harness.Vm.Surgery.IsEditingEnabled);
        Assert.IsFalse(harness.Vm.PauseCommand.CanExecute(null));
        Assert.IsTrue(harness.Vm.ResumeCommand.CanExecute(null));

        harness.Vm.ResumeCommand.Execute(null);
        Assert.IsFalse(harness.Vm.IsPaused);

        harness.Vm.CancelCommand.Execute(null);
        await running;

        Assert.IsFalse(pausedWhenReleased);
        Assert.IsFalse(harness.Vm.IsRunning);
        Assert.AreEqual("Search canceled. No breeding path was kept.", harness.Vm.OutcomeMessage);
        Assert.IsFalse(harness.Vm.HasSolutions);
        Assert.IsTrue(harness.Vm.RunCommand.CanExecute(null));

        harness.Engine.BeforeReturn = null;
        harness.Engine.Result = new SolverRunResult { Results = [], IsCanceled = false };
        await harness.Vm.RunCommand.ExecuteAsync(null);
        Assert.AreEqual("No breeding path was found. Raise the breeding-step limit, allow a wild pal, or pick an easier target.", harness.Vm.OutcomeMessage);
    }

    // RUST-SOLVER: remove with the C# bridge (see rust/README.md).
    [TestMethod]
    public async Task Run_AddsTheEnginesNotice_ToTheOutcome()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");
        harness.Engine.Result = new SolverRunResult { Results = [], IsCanceled = false, Notice = "Ran in C#." };

        await harness.Vm.RunCommand.ExecuteAsync(null);

        Assert.AreEqual("No breeding path was found. Raise the breeding-step limit, allow a wild pal, or pick an easier target. Ran in C#.", harness.Vm.OutcomeMessage);
    }

    [TestMethod]
    public async Task Run_WithNoResults_SaysSo()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");

        await harness.Vm.RunCommand.ExecuteAsync(null);

        Assert.IsFalse(harness.Vm.HasSolutions);
        Assert.AreEqual("No breeding path was found. Raise the breeding-step limit, allow a wild pal, or pick an easier target.", harness.Vm.OutcomeMessage);
        Assert.AreEqual("Finished with no path.", harness.Vm.StatusMessage);
    }

    [TestMethod]
    public async Task Run_OnError_KeepsTheWindowUsable()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");
        harness.Engine.Error = new InvalidOperationException("The breeding table is missing.");

        await harness.Vm.RunCommand.ExecuteAsync(null);

        Assert.IsFalse(harness.Vm.IsRunning);
        Assert.IsTrue(harness.Vm.OutcomeIsError);
        StringAssert.Contains(harness.Vm.OutcomeMessage, "The solver hit an error and stopped.");
        StringAssert.Contains(harness.Vm.OutcomeMessage, "The breeding table is missing.");
        Assert.IsFalse(harness.Vm.HasSolutions);
        Assert.IsTrue(harness.Vm.RunCommand.CanExecute(null));
    }

    [TestMethod]
    public async Task Results_AreSortedByEffort_AndTheFastestPathIsSelected()
    {
        var harness = await LoadedHarness();
        Choose(harness, "Lamball");
        var owned = OwnedRef(Instance("Lamball", PalGender.MALE, ivHp: 1, ivAttack: 1, ivDefense: 1));
        var bred = Breed("Wixen Noct", owned, OwnedRef(Instance("Cattiva", PalGender.FEMALE)), 4);
        harness.Engine.Result = new SolverRunResult
        {
            // Hand the slow path over first. The list should still put the owned pal on top.
            Results = [bred, owned],
            IsCanceled = false,
        };

        await harness.Vm.RunCommand.ExecuteAsync(null);

        Assert.HasCount(2, harness.Vm.Solutions);
        Assert.IsTrue(harness.Vm.Solutions[0].Effort <= harness.Vm.Solutions[1].Effort);
        StringAssert.Contains(harness.Vm.Solutions[0].TitleLine, "Lamball");
        Assert.AreEqual("Already owned", harness.Vm.Solutions[0].EffortLabel);
        StringAssert.Contains(harness.Vm.Solutions[1].TitleLine, "Wixen Noct");
        StringAssert.Contains(harness.Vm.Solutions[1].StepsLabel, "1 breeding step");
        Assert.AreSame(harness.Vm.Solutions[0], harness.Vm.SelectedSolution);
        Assert.AreEqual(harness.Vm.Solutions[0].PathText, harness.Vm.SelectedPathText);
    }

    [TestMethod]
    public async Task PathText_DescribesOwnedWildBredCompositeAndSurgery()
    {
        var swift = "Swift".ToStandardPassive(Db);
        var owned = OwnedRef(
            Instance("Lamball", PalGender.MALE, "Ace", index: 0, ivHp: 11, ivAttack: 22, ivDefense: 33, passives: [swift]),
            effective: [swift]);
        var wild = Wild("Cattiva");
        var stepOne = Breed(
            "Wixen Noct",
            OwnedRef(Instance("Katress", PalGender.MALE, index: 2)),
            OwnedRef(Instance("Wixen", PalGender.FEMALE, index: 3)),
            2);
        var chain = Breed("Jolthog", stepOne, OwnedRef(Instance("Lamball", PalGender.FEMALE, index: 4)), 3);
        var composite = new CompositeOwnedPalReference(
            OwnedRef(Instance("Fuack", PalGender.MALE, index: 0, passives: [swift]), effective: [swift]),
            OwnedRef(Instance("Fuack", PalGender.FEMALE, index: 1)));
        var surgerySkill = new PassiveSkill("Swift", "SwiftTest", 1) { SurgeryCost = 2500 };
        var surgery = new SurgeryTablePalReference(
            OwnedRef(Instance("Foxparks", PalGender.FEMALE, index: 5)),
            [new AddPassiveSurgeryOperation(surgerySkill)]);

        var harness = await LoadedHarness();
        Choose(harness, "Lamball");
        harness.Engine.Result = new SolverRunResult
        {
            Results = [owned, wild, chain, composite, surgery],
            IsCanceled = false,
        };

        await harness.Vm.RunCommand.ExecuteAsync(null);

        var ownedRow = Row(harness, "Lamball");
        StringAssert.Contains(ownedRow.PathText, "owned male Lamball \"Ace\"");
        StringAssert.Contains(ownedRow.PathText, "Palbox (Tab 1 at (1,1))");
        StringAssert.Contains(ownedRow.PathText, "Passives: Swift");
        StringAssert.Contains(ownedRow.PathText, "IVs: HP 11, Attack 22, Defense 33");
        Assert.AreEqual("Swift", ownedRow.PassivesLabel);
        Assert.AreEqual("No breeding steps", ownedRow.StepsLabel);
        Assert.AreEqual("No wild pals", ownedRow.WildLabel);

        var wildRow = Row(harness, "Cattiva");
        StringAssert.Contains(wildRow.PathText, "wild Cattiva");
        StringAssert.Contains(wildRow.PathText, "Catching it takes");
        StringAssert.Contains(wildRow.PathText, "a random passive");
        StringAssert.Contains(wildRow.PathText, "IVs: any");
        Assert.AreEqual("1 wild pal", wildRow.WildLabel);

        var bredRow = Row(harness, "Jolthog");
        StringAssert.Contains(bredRow.PathText, "Step 1.");
        StringAssert.Contains(bredRow.PathText, "Step 2.");
        StringAssert.Contains(bredRow.PathText, "from step 1");
        StringAssert.Contains(bredRow.PathText, "Katress");
        StringAssert.Contains(bredRow.PathText, "Wixen");
        StringAssert.Contains(bredRow.PathText, "The child is");
        StringAssert.Contains(bredRow.PathText, "This step takes");
        StringAssert.Contains(bredRow.PathText, "egg");
        StringAssert.Contains(bredRow.IvsLabel, "80-100");
        StringAssert.Contains(bredRow.IvsLabel, "Attack any");
        Assert.AreEqual("2 breeding steps", bredRow.StepsLabel);

        var compositeRow = Row(harness, "Fuack");
        StringAssert.Contains(compositeRow.PathText, "both genders");
        StringAssert.Contains(compositeRow.PathText, "Male:");
        StringAssert.Contains(compositeRow.PathText, "Female:");
        StringAssert.Contains(compositeRow.PathText, "Palbox (Tab 1 at (1,1))");
        StringAssert.Contains(compositeRow.PathText, "Palbox (Tab 1 at (2,1))");

        var surgeryRow = Row(harness, "Foxparks");
        StringAssert.Contains(surgeryRow.PathText, "surgery table");
        StringAssert.Contains(surgeryRow.PathText, "Add Swift for 2,500 gold.");
        StringAssert.Contains(surgeryRow.PathText, "Passives afterward: Swift");
        StringAssert.Contains(surgeryRow.PathText, "Surgery doesn't add breeding time.");
        StringAssert.Contains(surgeryRow.PathText, "Palbox");

        harness.Vm.SelectedSolution = bredRow;
        Assert.AreEqual(bredRow.PathText, harness.Vm.SelectedPathText);
        Assert.AreEqual("Found 5 breeding paths, fastest first.", harness.Vm.OutcomeMessage);
    }

    [TestMethod]
    public async Task EndToEnd_Solve_FindsABreedingPathInTheGameData()
    {
        var harness = await LoadedHarness(
            Instance("Katress", PalGender.MALE),
            Instance("Wixen", PalGender.FEMALE));
        Choose(harness, "Wixen Noct");

        var vm = new SolverResultsViewModel(
            harness.Load,
            harness.Target,
            Db,
            new BreedingSolverEngine(),
            new InlineUiThread());
        vm.MaxBreedingStepsText = "1";
        vm.MaxWildPalsText = "0";
        vm.MaxThreadsText = "1";
        vm.MaxEffortDaysText = "7";

        await vm.RunCommand.ExecuteAsync(null);

        Assert.IsFalse(vm.IsRunning);
        Assert.IsFalse(vm.OutcomeIsError, vm.OutcomeMessage);
        Assert.IsTrue(vm.HasSolutions, vm.OutcomeMessage);
        StringAssert.Contains(vm.OutcomeMessage, "fastest first");
        Assert.IsTrue(vm.Solutions.Zip(vm.Solutions.Skip(1), (a, b) => a.Effort <= b.Effort).All(ok => ok));

        var fastest = vm.Solutions[0];
        Assert.IsTrue(fastest.Effort > TimeSpan.Zero);
        StringAssert.Contains(fastest.TitleLine, "Wixen Noct");
        StringAssert.Contains(fastest.StepsLabel, "breeding step");
        Assert.AreEqual("No wild pals", fastest.WildLabel);
        StringAssert.Contains(fastest.PathText, "Step 1.");
        StringAssert.Contains(fastest.PathText, "Katress");
        StringAssert.Contains(fastest.PathText, "Wixen");
        StringAssert.Contains(fastest.PathText, "The child is");
        Assert.AreEqual(fastest.PathText, vm.SelectedPathText);
    }

    private static Harness NewHarness()
    {
        var saves = new FakeSaves();
        var load = new LoadSaveViewModel(saves, new FakeSaveFilePicker());
        var target = new TargetSelectionViewModel(Db);
        var engine = new ScriptedEngine();
        var vm = new SolverResultsViewModel(load, target, Db, engine, new InlineUiThread());
        return new Harness(vm, load, target, saves, engine);
    }

    private static async Task<Harness> LoadedHarness(params PalInstance[] pals)
    {
        if (pals.Length == 0)
        {
            pals =
            [
                Instance("Lamball", PalGender.MALE),
                Instance("Cattiva", PalGender.FEMALE),
            ];
        }

        var harness = NewHarness();
        harness.Saves.Result = new LoadedSave
        {
            WorldFolder = "/saves/world",
            WorldName = "Test World",
            LastModified = new DateTime(2026, 6, 1),
            Players = [],
            Guilds = [],
            Pals = pals,
        };
        harness.Load.SavePath = "/saves/world";
        await harness.Load.LoadCommand.ExecuteAsync(null);
        Assert.IsTrue(harness.Load.HasSave, harness.Load.ErrorMessage);
        return harness;
    }

    private static void Choose(Harness harness, string species) =>
        harness.Target.SelectedSpecies = harness.Target.FilteredSpecies.Single(option => option.Name == species);

    private static BreedingSolutionRow Row(Harness harness, params string[] parts)
    {
        var row = harness.Vm.Solutions.Single(candidate => parts.All(part => candidate.TitleLine.Contains(part, StringComparison.Ordinal)));
        return row;
    }

    private static PalInstance Instance(
        string name,
        PalGender gender,
        string? nickname = null,
        int index = 0,
        int ivHp = 0,
        int ivAttack = 0,
        int ivDefense = 0,
        params PassiveSkill[] passives) => new()
    {
        OwnerPlayerId = "solver-ui-player",
        Pal = name.ToPal(Db),
        Gender = gender,
        NickName = nickname,
        PassiveSkills = passives.ToList(),
        Location = new PalLocation
        {
            ContainerId = "solver-ui-palbox",
            Type = LocationType.Palbox,
            Index = index,
        },
        IV_HP = ivHp,
        IV_Shot = ivAttack,
        IV_Defense = ivDefense,
        ActiveSkills = [],
        EquippedActiveSkills = [],
        Level = 1,
    };

    private static OwnedPalReference OwnedRef(PalInstance instance, IEnumerable<PassiveSkill>? effective = null) =>
        new(
            instance,
            effective?.ToList() ?? [],
            new IV_Set(IV_Value.Random, IV_Value.Random, IV_Value.Random),
            AttackProfile.Inactive);

    private static WildPalReference Wild(string name) =>
        new(
            name.ToPal(Db),
            [],
            1,
            Db.BreedingMechanics,
            AttackProfile.Inactive,
            new LevelRequirements(1, 1));

    private static BredPalReference Breed(string child, IPalReference parent1, IPalReference parent2, int eggs) =>
        new(
            new GameSettings(),
            child.ToPal(Db),
            PalGender.FEMALE,
            parent1,
            parent2,
            eggs,
            [],
            new BreedingOutcome(BreedingMethod.Ordinary, 0.5f),
            new IV_Set(new IV_Value(true, 80, 100), IV_Value.Random, new IV_Value(true, 50, 50)),
            1f,
            AttackProfile.Inactive,
            null,
            0);

    private sealed class ScriptedEngine : IBreedingSolverEngine
    {
        public SolverRunResult Result { get; set; } = new()
        {
            Results = [],
            IsCanceled = false,
        };

        public Exception? Error { get; set; }

        public BreedingSolverRequest? Request { get; private set; }

        public Action<SolverStateController, Action<SolverStatus>>? BeforeReturn { get; set; }

        public SolverRunResult Solve(
            BreedingSolverRequest request,
            SolverStateController controller,
            Action<SolverStatus> onStatus)
        {
            Request = request;
            BeforeReturn?.Invoke(controller, onStatus);
            if (Error is not null)
                throw Error;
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

    private sealed record Harness(
        SolverResultsViewModel Vm,
        LoadSaveViewModel Load,
        TargetSelectionViewModel Target,
        FakeSaves Saves,
        ScriptedEngine Engine);
}
