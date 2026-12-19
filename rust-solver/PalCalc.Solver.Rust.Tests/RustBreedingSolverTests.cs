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
/// Phase 2 and later: the Rust solver finds Pals the save already has. These tests check it agrees
/// with the C# solver's rules, and that progress, Pause, Cancel, and errors work end to end.
/// Uses the real embedded game data and made-up owned Pals, so no save file is needed.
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

    private static BreedingSolverSettings Settings(IEnumerable<PalInstance> owned, int maxInputIrrelevantPassives = 2, bool trainPals = false) =>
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
            maxBredIrrelevantPassives: 0,
            maxEffort: TimeSpan.FromDays(7),
            maxThreads: 1,
            maxSurgeryCost: 0,
            allowedSurgeryPassives: [],
            skipSurgeryPassivesDuringSearch: false,
            useGenderReversers: false,
            specialCakePolicy: SpecialCakePolicy.Never,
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

    /// <summary>
    /// What the C# solver's own rules say: owned Pals allowed into a search
    /// (InitialPalBuilder's extra-passive limit) that satisfy the target (PalSpecifier.IsSatisfiedBy).
    /// </summary>
    private static HashSet<PalInstance> ExpectedByCSharpRules(BreedingSolverRequest request)
    {
        var target = request.Target;
        return request.Settings.OwnedPals
            .Where(p => p.PassiveSkills.Except(target.DesiredPassives).Count() <= request.Settings.MaxInputIrrelevantPassives)
            .Where(p => target.IsSatisfiedBy(RustResultReader.Owned(p, target, CSharpAttackProfile(p, target), null)))
            .ToHashSet();
    }

    /// <summary>The attack profile the C# solver gives an owned Pal (InitialPalBuilder).</summary>
    private static AttackProfile CSharpAttackProfile(PalInstance pal, PalSpecifier target)
    {
        if (target.RequiredAttacks.Count == 0)
            return AttackProfile.Inactive;
        var learned = pal.AvailableActiveSkills(DB).ToArray();
        return new AttackProfile(learned.Any(a => !a.CanInherit), new AttackTargetContext(target, DB).MaskOf(learned));
    }

    private static HashSet<PalInstance> Instances(IEnumerable<IPalReference> results) =>
        results.Select(r => ((OwnedPalReference)r).UnderlyingInstance).ToHashSet();

    [TestMethod]
    public void MatchesTheCSharpRulesForEveryTarget()
    {
        var settings = Settings(MixedSave());
        var targetsWithMatches = 0;
        foreach (var target in Targets())
        {
            var request = new BreedingSolverRequest(target, settings);
            var result = new RustBreedingSolver().Solve(request, new SolverStateController());
            if (result.Results.Count > 0)
                targetsWithMatches++;

            Assert.IsFalse(result.IsCanceled);
            CollectionAssert.AreEquivalent(
                ExpectedByCSharpRules(request).ToList(),
                Instances(result.Results).ToList(),
                $"Target: {target}");
        }

        // Guard against a test that passes only because nothing matched (Jetragon never does).
        Assert.IsGreaterThanOrEqualTo(8, targetsWithMatches);
    }

    [TestMethod]
    public void EveryOwnedPalTheCSharpSolverReturnsIsFoundByRust()
    {
        // The real C# solver also merges or drops look-alike owned Pals, so it can return
        // fewer. Every owned Pal it does return must be in Rust's list.
        var settings = Settings(MixedSave());
        var csharpOwnedTotal = 0;
        foreach (var target in Targets())
        {
            var request = new BreedingSolverRequest(target, settings);
            var csharp = new BreedingSolver().Solve(request, new SolverStateController()).Results;
            var csharpOwned = csharp
                .Where(r => r.NumTotalBreedingSteps == 0)
                .SelectMany(r => r switch
                {
                    OwnedPalReference o => [o.UnderlyingInstance],
                    CompositeOwnedPalReference c => new[] { c.Male.UnderlyingInstance, c.Female.UnderlyingInstance },
                    _ => [],
                })
                .ToHashSet();

            var rust = Instances(new RustBreedingSolver().Solve(request, new SolverStateController()).Results);

            Assert.IsTrue(csharpOwned.IsSubsetOf(rust), $"Target: {target}. C# found owned Pals Rust missed.");
            csharpOwnedTotal += csharpOwned.Count;
        }

        Assert.IsGreaterThanOrEqualTo(8, csharpOwnedTotal, "The C# solver returned too few owned Pals for this test to mean much.");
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

        var owned = Enumerable.Range(0, 1000).Select(_ => Owned("Anubis", PalGender.MALE)).ToList();
        solver.Solve(new BreedingSolverRequest(new PalSpecifier { Pal = "Anubis".ToPal(DB) }, Settings(owned)), new SolverStateController());

        Assert.AreEqual(SolverPhase.Initializing, statuses.First().CurrentPhase);
        Assert.AreEqual(SolverPhase.Finished, statuses.Last().CurrentPhase);
        var breeding = statuses.Where(s => s.CurrentPhase == SolverPhase.Breeding).ToList();
        Assert.IsNotEmpty(breeding);
        Assert.AreEqual(1000, breeding.Last().CurrentWorkSize);
        Assert.AreEqual(1000, statuses.Last().TotalWorkProcessedCount);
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
        var settings = Settings(MixedSave());
        var targets = Targets().ToList();
        var expected = targets.Select(t => ExpectedByCSharpRules(new BreedingSolverRequest(t, settings))).ToList();
        var failures = new ConcurrentBag<string>();

        Parallel.For(0, 64, new ParallelOptions { MaxDegreeOfParallelism = 8 }, i =>
        {
            var index = i % targets.Count;
            var result = new RustBreedingSolver().Solve(new BreedingSolverRequest(targets[index], settings), new SolverStateController());
            if (!Instances(result.Results).SetEquals(expected[index]))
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
