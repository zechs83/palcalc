using System.Collections.Concurrent;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.Processing;
using PalCalc.Solver.Processing.Attacks;
using PalCalc.Solver.ResultPruning;
using PalCalc.Solver.Utils;

namespace PalCalc.Solver.Rust.Tests;

/// <summary>
/// The Rust solver end to end through the C# bridge: results rebuilt as C# objects, progress,
/// Pause, Cancel, errors, and many searches at once. (How its answers compare with the C#
/// solver is in SearchParityTests.) Uses the real embedded game data and made-up owned Pals,
/// so no save file is needed.
/// </summary>
[TestClass]
public sealed class RustBreedingSolverTests
{
    private static readonly PalDB DB = PalDB.LoadEmbedded();
    private static readonly PalBreedingDB BreedingDB = PalBreedingDB.LoadEmbedded(DB);
    private static int nextIndex;

    private static PassiveSkill Passive(string name) => name.ToStandardPassive(DB);

    private static PalInstance Owned(string pal, PalGender gender, string[]? passives = null,
        int level = 1, int ivHp = 0, int ivAttack = 0, int ivDefense = 0, PassiveSkill[]? extra = null) =>
        new()
        {
            OwnerPlayerId = "rust-test-player",
            Pal = pal.ToPal(DB),
            Gender = gender,
            PassiveSkills = (passives ?? []).Select(Passive).Concat(extra ?? []).ToList(),
            Location = new PalLocation { ContainerId = "rust-test-box", Type = LocationType.Palbox, Index = Interlocked.Increment(ref nextIndex) },
            Level = level,
            IV_HP = ivHp,
            IV_Shot = ivAttack,
            IV_Defense = ivDefense,
            ActiveSkills = [],
            EquippedActiveSkills = [],
        };

    private static BreedingSolverSettings Settings(
        IEnumerable<PalInstance> owned, int maxInputIrrelevantPassives = 2, bool trainPals = false,
        SpecialCakePolicy specialCakePolicy = SpecialCakePolicy.Never, bool useGenderReversers = false,
        IEnumerable<PassiveSkill>? surgeryPassives = null, bool skipSurgeryPassives = false, int maxBredIrrelevantPassives = 0) =>
        new(
            db: DB,
            breedingDB: BreedingDB,
            gameSettings: new GameSettings(),
            ownedPals: owned.ToList(),
            resultPruning: ResultPruningPolicy.Default,
            maxBreedingSteps: 2,
            maxSolverIterations: 2,
            maxWildPals: 0,
            allowedWildPals: [],
            bannedBredPals: [],
            maxInputIrrelevantPassives: maxInputIrrelevantPassives,
            maxBredIrrelevantPassives: maxBredIrrelevantPassives,
            maxEffort: TimeSpan.FromDays(7),
            maxThreads: 1,
            maxSurgeryCost: surgeryPassives is null ? 0 : 100_000,
            allowedSurgeryPassives: surgeryPassives ?? [],
            skipSurgeryPassivesDuringSearch: skipSurgeryPassives,
            useGenderReversers: useGenderReversers,
            specialCakePolicy: specialCakePolicy,
            trainPals: trainPals);

    /// <summary>Anubis that learns an attack after level 1, for attack tests.</summary>
    private static (ActiveSkill Attack, int Level) AnubisLaterAttack() =>
        "Anubis".ToPal(DB).AttackLeveling(DB).Where(x => x.Level > 1 && x.Attack.CanInherit).OrderBy(x => x.Level).First();

    private static List<PalInstance> MixedSave()
    {
        var (_, attackLevel) = AnubisLaterAttack();
        return
        [
            Owned("Anubis", PalGender.MALE),
            Owned("Anubis", PalGender.FEMALE, ["Swift"]),
            Owned("Anubis", PalGender.MALE, ["Swift", "Legend"]),
            Owned("Anubis", PalGender.FEMALE, ["Swift", "Lucky", "Musclehead", "Ferocious"]), // 3 extra with Swift wanted
            Owned("Anubis", PalGender.MALE, ["Legend"], ivHp: 80, ivAttack: 40, ivDefense: 100),
            Owned("Anubis", PalGender.FEMALE, level: attackLevel - 1),
            Owned("Anubis", PalGender.MALE, level: attackLevel),
            Owned("Anubis", PalGender.MALE, extra: [new UnrecognizedPassiveSkill("SomeFuturePassive")]),
            Owned("Lamball", PalGender.MALE, ["Swift"]),
            Owned("Penking", PalGender.FEMALE),
        ];
    }

    private static IEnumerable<PalSpecifier> Targets()
    {
        var anubis = "Anubis".ToPal(DB);
        yield return new PalSpecifier { Pal = anubis };
        yield return new PalSpecifier { Pal = anubis, RequiredGender = PalGender.FEMALE };
        yield return new PalSpecifier { Pal = anubis, RequiredPassives = [Passive("Swift")] };
        yield return new PalSpecifier { Pal = anubis, RequiredPassives = [Passive("Swift"), Passive("Legend")] };
        yield return new PalSpecifier { Pal = anubis, RequiredPassives = [Passive("Legend")], OptionalPassives = [Passive("Swift")] };
        yield return new PalSpecifier { Pal = anubis, IV_HP = 70, IV_Defense = 90 };
        yield return new PalSpecifier { Pal = anubis, IV_Attack = 50 };
        yield return new PalSpecifier { Pal = anubis, RequiredAttacks = [AnubisLaterAttack().Attack] };
        yield return new PalSpecifier { Pal = "Lamball".ToPal(DB), RequiredPassives = [Passive("Swift")] };
        yield return new PalSpecifier { Pal = "Jetragon".ToPal(DB) };
    }

    /// <summary>Rust's reply for one search, to compare runs exactly.</summary>
    private static string RustReply(BreedingSolverRequest request) =>
        new RustBreedingSolver().Solve(request, new SolverStateController()).RawJson;

    [TestMethod]
    public void SurgeryGivesTheSameBestPathAsCSharp()
    {
        // Swift can be added at the surgery table, so some paths end with surgery.
        var target = new PalSpecifier { Pal = "Anubis".ToPal(DB), RequiredPassives = [Passive("Swift")] };
        var settings = Settings(MixedSave(), surgeryPassives: [Passive("Swift")]);
        var request = new BreedingSolverRequest(target, settings);

        var rust = new RustBreedingSolver().Solve(request, new SolverStateController()).Results;
        var csharp = new BreedingSolver().Solve(request, new SolverStateController()).Results;
        Assert.IsNotEmpty(rust);
        Assert.IsTrue(rust.Any(r => r is SurgeryTablePalReference), "no path uses surgery");
        Assert.IsTrue(rust.All(target.IsSatisfiedBy));
        var best = csharp.Min(r => r.BreedingEffort);
        Assert.AreEqual(best, rust.Min(r => r.BreedingEffort));
        Assert.AreEqual(
            csharp.Where(r => r.BreedingEffort == best).Min(r => r.TotalCost),
            rust.Where(r => r.BreedingEffort == best).Min(r => r.TotalCost));
    }

    [TestMethod]
    public void SkippingSurgeryPassivesDuringTheSearchMatchesCSharp()
    {
        // Only one parent has Swift. Skipped, the child doesn't aim for it (one passive from a
        // parent is certain, so one unwanted one is allowed) and surgery adds Swift at the end.
        // That changes the best path (here it's slower: aiming for Swift also accepts eggs with
        // Swift and an extra passive), and Rust must follow C# either way.
        var target = new PalSpecifier { Pal = "Anubis".ToPal(DB), RequiredPassives = [Passive("Swift")] };
        var row = BreedingDB.BreedingRowsByChild["Anubis".ToPal(DB)].First();
        List<PalInstance> save =
        [
            Owned(row.Parent1.Pal.Name, PalGender.MALE, ["Swift"]),
            Owned(row.Parent2.Pal.Name, PalGender.FEMALE),
        ];
        TimeSpan Best(IEnumerable<IPalReference> results) => results.Min(r => r.BreedingEffort);

        var times = new Dictionary<bool, TimeSpan>();
        foreach (var skip in new[] { false, true })
        {
            var request = new BreedingSolverRequest(target, Settings(save, surgeryPassives: [Passive("Swift")], skipSurgeryPassives: skip, maxBredIrrelevantPassives: 1));
            var csharp = new BreedingSolver().Solve(request, new SolverStateController()).Results;
            var rust = new RustBreedingSolver().Solve(request, new SolverStateController()).Results;
            Assert.IsNotEmpty(rust, $"skip {skip}");
            Assert.AreEqual(Best(csharp), Best(rust), $"skip {skip}");
            Assert.AreEqual(skip, rust.Any(r => r is SurgeryTablePalReference), $"skip {skip}");
            times[skip] = Best(rust);
        }
        Assert.AreNotEqual(times[false], times[true]);
    }

    [TestMethod]
    public void FindsBredPathsNotJustOwnedPals()
    {
        // No owned Anubis has Swift and Legend together, but the parents of an Anubis
        // can pass them on, so every path here needs breeding.
        var target = new PalSpecifier { Pal = "Anubis".ToPal(DB), RequiredPassives = [Passive("Swift"), Passive("Legend")] };
        var save = MixedSave().Where(p => p.Pal.InternalName != "Anubis").ToList();
        save.AddRange(BreedingDB.BreedingRowsByChild["Anubis".ToPal(DB)].Take(1).SelectMany(row => new[]
        {
            Owned(row.Parent1.Pal.Name, PalGender.MALE, ["Swift"]),
            Owned(row.Parent2.Pal.Name, PalGender.FEMALE, ["Legend"]),
        }));
        var request = new BreedingSolverRequest(target, Settings(save));

        var rust = new RustBreedingSolver().Solve(request, new SolverStateController()).Results;
        Assert.IsNotEmpty(rust);
        Assert.IsTrue(rust.All(r => r is BredPalReference && target.IsSatisfiedBy(r)));
        var csharp = new BreedingSolver().Solve(request, new SolverStateController()).Results;
        Assert.AreEqual(csharp.Min(r => r.BreedingEffort), rust.Min(r => r.BreedingEffort));
    }

    [TestMethod]
    public void RebuiltResultsMatchWhatTheCSharpSolverBuilds()
    {
        var target = new PalSpecifier { Pal = "Anubis".ToPal(DB), RequiredPassives = [Passive("Swift")], IV_HP = 1 };
        var owned = Owned("Anubis", PalGender.FEMALE, ["Swift", "Lucky"], ivHp: 60);
        var result = new RustBreedingSolver().Solve(new BreedingSolverRequest(target, Settings([owned])), new SolverStateController());

        var reference = (OwnedPalReference)result.Results.Single();
        Assert.AreSame(owned, reference.UnderlyingInstance);
        Assert.AreEqual(PalGender.FEMALE, reference.Gender);
        Assert.AreEqual(0, reference.NumTotalBreedingSteps);
        Assert.AreEqual(TimeSpan.Zero, reference.BreedingEffort);
        // Wanted passives are kept; the rest become "random" placeholders, as in C#.
        Assert.AreEqual("Swift", reference.EffectivePassives[0].Name);
        Assert.IsInstanceOfType<RandomPassiveSkill>(reference.EffectivePassives[1]);
        Assert.AreEqual(60, reference.IVs.HP.Min);
        Assert.IsTrue(reference.IVs.HP.IsRelevant);
        Assert.IsTrue(target.IsSatisfiedBy(reference));
    }

    [TestMethod]
    public void ProgressGoesThroughEveryPhase()
    {
        var solver = new RustBreedingSolver();
        var statuses = new List<SolverStatus>();
        solver.StatusUpdated += statuses.Add;

        solver.Solve(new BreedingSolverRequest(new PalSpecifier { Pal = "Anubis".ToPal(DB), RequiredPassives = [Passive("Swift")] }, Settings(MixedSave())), new SolverStateController());

        Assert.AreEqual(SolverPhase.Initializing, statuses.First().CurrentPhase);
        Assert.AreEqual(SolverPhase.Finished, statuses.Last().CurrentPhase);
        var breeding = statuses.Where(s => s.CurrentPhase == SolverPhase.Breeding).ToList();
        Assert.IsNotEmpty(breeding);
        // Each step finishes all of its parent pairs, and the total adds them up.
        var steps = breeding.GroupBy(s => s.CurrentStepIndex).Select(g => g.Last()).ToList();
        Assert.IsTrue(steps.All(s => s.CurrentWorkSize > 0 && s.WorkProcessedCount == s.CurrentWorkSize));
        Assert.AreEqual(steps.Sum(s => s.CurrentWorkSize), statuses.Last().TotalWorkProcessedCount);
        Assert.IsFalse(statuses.Any(s => s.IsCanceled));
    }

    [TestMethod]
    public void CancelBeforeStartReturnsNoResults()
    {
        using var cts = new CancellationTokenSource();
        cts.Cancel();
        var solver = new RustBreedingSolver();
        SolverStatus? last = null;
        solver.StatusUpdated += s => last = s;

        var result = solver.Solve(
            new BreedingSolverRequest(new PalSpecifier { Pal = "Anubis".ToPal(DB) }, Settings([Owned("Anubis", PalGender.MALE)])),
            new SolverStateController(cts.Token));

        Assert.IsTrue(result.IsCanceled);
        Assert.IsEmpty(result.Results);
        Assert.AreEqual(SolverPhase.Finished, last!.CurrentPhase);
        Assert.IsTrue(last.IsCanceled);
    }

    [TestMethod]
    public void PauseHoldsTheSearchUntilResumed()
    {
        var controller = new SolverStateController();
        controller.Pause();
        var solver = new RustBreedingSolver();
        using var paused = new ManualResetEventSlim();
        solver.StatusUpdated += s => { if (s.IsPaused) paused.Set(); };

        var request = new BreedingSolverRequest(new PalSpecifier { Pal = "Anubis".ToPal(DB) }, Settings([Owned("Anubis", PalGender.MALE)]));
        var task = Task.Run(() => solver.Solve(request, controller));

        Assert.IsTrue(paused.Wait(TimeSpan.FromSeconds(10)), "The search never reported it was paused.");
        Thread.Sleep(100);
        Assert.IsFalse(task.IsCompleted, "The search finished while paused.");

        controller.Resume();
        Assert.IsTrue(task.Wait(TimeSpan.FromSeconds(10)));
        Assert.HasCount(1, task.Result.Results);
    }

    [TestMethod]
    public void CancelWhilePausedStopsTheSearch()
    {
        using var cts = new CancellationTokenSource();
        var controller = new SolverStateController(cts.Token);
        controller.Pause();
        var solver = new RustBreedingSolver();
        using var paused = new ManualResetEventSlim();
        solver.StatusUpdated += s => { if (s.IsPaused) paused.Set(); };

        var request = new BreedingSolverRequest(new PalSpecifier { Pal = "Anubis".ToPal(DB) }, Settings([Owned("Anubis", PalGender.MALE)]));
        var task = Task.Run(() => solver.Solve(request, controller));
        Assert.IsTrue(paused.Wait(TimeSpan.FromSeconds(10)));

        cts.Cancel();
        Assert.IsTrue(task.Wait(TimeSpan.FromSeconds(10)));
        Assert.IsTrue(task.Result.IsCanceled);
        Assert.IsEmpty(task.Result.Results);
    }

    [TestMethod]
    public void AnExceptionInAProgressHandlerIsRethrown()
    {
        var solver = new RustBreedingSolver();
        solver.StatusUpdated += _ => throw new InvalidOperationException("handler broke");

        var request = new BreedingSolverRequest(new PalSpecifier { Pal = "Anubis".ToPal(DB) }, Settings([Owned("Anubis", PalGender.MALE)]));
        var ex = Assert.ThrowsExactly<InvalidOperationException>(() => solver.Solve(request, new SolverStateController()));
        Assert.AreEqual("handler broke", ex.Message);
    }

    [TestMethod]
    public void GameDataIsLoadedOnceAndShared()
    {
        Assert.AreSame(RustGameData.For(DB, BreedingDB), RustGameData.For(DB, BreedingDB));
    }

    [TestMethod]
    public void ManySearchesAtOnceAgree()
    {
        // Each search alone first; running many at once must give the identical replies.
        var settings = Settings(MixedSave());
        var targets = Targets().ToList();
        var expected = targets.Select(t => RustReply(new BreedingSolverRequest(t, settings))).ToList();
        var failures = new ConcurrentBag<string>();

        Parallel.For(0, 64, new ParallelOptions { MaxDegreeOfParallelism = 8 }, i =>
        {
            var index = i % targets.Count;
            if (RustReply(new BreedingSolverRequest(targets[index], settings)) != expected[index])
                failures.Add($"Run {i}, target {targets[index]}");
        });

        Assert.IsEmpty(failures, string.Join("; ", failures));
    }

    [TestMethod]
    public void BadGameDataIsAReadableError()
    {
        var reply = RustSolverLibrary.LoadGameData("""{"mechanics":{"ivInheritanceWeights":[1,1,1],"passiveInheritanceWeights":[],"passiveRandomWeights":[]},"pals":[],"passives":[],"attacks":[],"breeding":[],"minBreedingSteps":[]}"""u8);
        Assert.IsFalse(reply.IsSuccess);
        StringAssert.Contains(reply.Error, "no Pals");
    }

    [TestMethod]
    public void UnloadingTwiceIsHarmless()
    {
        var data = RustGameData.Load(DB, BreedingDB);
        var handle = data.Handle;
        data.Dispose();
        data.Dispose();
        Assert.IsFalse(RustSolverLibrary.UnloadGameData(handle));
    }

    [TestMethod]
    public void APalMissingFromTheGameDataIsAReadableError()
    {
        var stranger = new Pal { Name = "Not A Real Pal", InternalName = "NotReal", Id = new PalId { PalDexNo = 9999 } };
        var request = new BreedingSolverRequest(new PalSpecifier { Pal = stranger }, Settings([]));
        var ex = Assert.ThrowsExactly<RustSolverException>(() => new RustBreedingSolver().Solve(request, new SolverStateController()));
        StringAssert.Contains(ex.Message, "Not A Real Pal");
    }
}
