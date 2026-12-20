using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.ResultPruning;

namespace PalCalc.Solver.Rust.Tests;

/// <summary>
/// Phase 3.3: the Rust breeding search against the C# solver, over many random saves,
/// targets, and settings.
///
/// The C# solver breaks ties by hash code, which changes every time the program starts, so
/// its full result list differs between launches. Its best path can also change with the
/// number of threads: which of several near-equal paths survive trimming depends on the
/// order work finishes, and one dropped early can be the better parent later. So these
/// tests check:
/// 1. Rust's fastest path takes exactly as long as one-thread C#'s, and Rust finds paths
///    exactly when C# does. If not, C# runs again on every core; when that agrees with Rust,
///    C# itself varies on that search. That's counted and must stay rare, never hidden.
/// 2. Every path Rust returns is real: rebuilt as C# objects, each bred Pal's time is the one
///    Rust worked out, and the path meets the target and the limits.
/// 3. Rust gives the identical list when the same search runs again.
/// </summary>
[TestClass]
public sealed class SearchParityTests
{
    private static readonly PalDB DB = PalDB.LoadEmbedded();
    private static readonly PalBreedingDB BreedingDB = PalBreedingDB.LoadEmbedded(DB);
    private static readonly RustGameData Data = RustGameData.For(DB, BreedingDB);
    private static readonly LocationType[] Locations = Enum.GetValues<LocationType>();

    /// <summary>
    /// A random save, target, and settings the Rust search supports (no required attacks,
    /// Special Cakes for passives, surgery, or Gender Reversers). Owned Pals are mostly a
    /// step or two from the target so searches find something.
    /// </summary>
    private static Func<int, BreedingSolverRequest> RandomScenario(Random random)
    {
        var pals = DB.Pals.Where(p => BreedingDB.MinBreedingSteps.ContainsKey(p)).ToList();
        var targetPal = pals[random.Next(pals.Count)];
        var near = pals.Where(p => BreedingDB.MinBreedingSteps[p][targetPal] is >= 1 and <= 2).ToList();
        if (near.Count < 2)
            near = pals;

        var standard = DB.StandardPassiveSkills.ToList();
        var wanted = Enumerable.Range(0, 5).Select(_ => standard[random.Next(standard.Count)]).Distinct().ToList();

        var target = new PalSpecifier
        {
            Pal = targetPal,
            RequiredGender = random.Next(4) switch { 0 => PalGender.MALE, 1 => PalGender.FEMALE, _ => PalGender.WILDCARD },
            RequiredPassives = wanted.Take(random.Next(0, 3)).ToList(),
            OptionalPassives = wanted.Skip(3).Take(random.Next(0, 3)).ToList(),
            IV_HP = random.Next(6) == 0 ? random.Next(1, 70) : 0,
            IV_Attack = random.Next(8) == 0 ? random.Next(1, 70) : 0,
            IV_Defense = random.Next(8) == 0 ? random.Next(1, 70) : 0,
        };

        var owned = new List<PalInstance>();
        var count = random.Next(6, 20);
        for (var i = 0; i < count; i++)
        {
            var pal = random.Next(5) == 0 ? pals[random.Next(pals.Count)] : near[random.Next(near.Count)];
            var passives = new List<PassiveSkill>();
            for (var p = random.Next(0, 5); p > 0; p--)
            {
                var roll = random.Next(10);
                var passive = roll < 5 ? wanted[random.Next(wanted.Count)]
                    : roll < 9 ? standard[random.Next(standard.Count)]
                    : new UnrecognizedPassiveSkill("FuturePassive" + random.Next(2));
                if (!passives.Contains(passive))
                    passives.Add(passive);
            }
            owned.Add(new PalInstance
            {
                OwnerPlayerId = "player" + random.Next(3),
                Pal = pal,
                Gender = random.Next(2) == 0 ? PalGender.MALE : PalGender.FEMALE,
                PassiveSkills = passives,
                ActiveSkills = [],
                EquippedActiveSkills = [],
                Level = random.Next(1, 50),
                IV_HP = random.Next(101),
                IV_Shot = random.Next(101),
                IV_Defense = random.Next(101),
                Location = new PalLocation { ContainerId = "box", Type = Locations[random.Next(Locations.Length)], Index = i },
            });
        }

        var allowedWild = pals.Where(_ => random.Next(3) == 0).ToList();
        var multipleFarms = random.Next(2) == 0;
        var multipleIncubators = random.Next(3) != 0;
        var maxBreedingSteps = random.Next(2, 4);
        var maxSolverIterations = random.Next(3, 8);
        var maxWildPals = random.Next(0, 3);
        var banned = random.Next(4) == 0 ? near.Take(2).ToList() : [];
        var maxInputIrrelevant = random.Next(0, 4);
        var maxBredIrrelevant = random.Next(0, 3);
        var maxEffort = random.Next(6) == 0 ? TimeSpan.FromHours(random.Next(2, 48)) : TimeSpan.FromDays(7);
        var cakes = random.Next(2) == 0 ? SpecialCakePolicy.Never : SpecialCakePolicy.AttackInheritanceOnly;
        var trainPals = random.Next(2) == 0;

        return threads => new BreedingSolverRequest(target, new BreedingSolverSettings(
            db: DB,
            breedingDB: BreedingDB,
            gameSettings: new GameSettings
            {
                MultipleBreedingFarms = multipleFarms,
                MultipleIncubators = multipleIncubators,
            },
            ownedPals: owned,
            resultPruning: ResultPruningPolicy.Default,
            maxBreedingSteps: maxBreedingSteps,
            maxSolverIterations: maxSolverIterations,
            maxWildPals: maxWildPals,
            allowedWildPals: allowedWild,
            bannedBredPals: banned,
            maxInputIrrelevantPassives: maxInputIrrelevant,
            maxBredIrrelevantPassives: maxBredIrrelevant,
            maxEffort: maxEffort,
            maxThreads: threads,
            maxSurgeryCost: 0,
            allowedSurgeryPassives: [],
            skipSurgeryPassivesDuringSearch: false,
            useGenderReversers: false,
            specialCakePolicy: cakes,
            trainPals: trainPals));
    }

    [TestMethod]
    public void RustMatchesTheCSharpSolver()
    {
        var random = new Random(3303);
        int scenarios = 0, withPaths = 0, withBredPaths = 0, bredChecked = 0, csharpVaries = 0;
        var problems = new List<string>();

        for (var s = 0; s < 100; s++)
        {
            var scenario = RandomScenario(random);
            var request = scenario(1);
            var target = request.Target;
            var settings = request.Settings;

            var csharp = new BreedingSolver().Solve(request, new SolverStateController()).Results;
            var rust = new RustBreedingSolver().Solve(request, new SolverStateController());
            var again = new RustBreedingSolver().Solve(request, new SolverStateController());
            scenarios++;

            // 3. Repeatable.
            if (rust.RawJson != again.RawJson)
                problems.Add($"Scenario {s}: two identical Rust searches gave different lists.");

            // 1. Same best path time; paths found exactly when C# finds them.
            TimeSpan? Best(IEnumerable<IPalReference> results) =>
                results.Any() ? results.Min(r => r.BreedingEffort) : null;
            var (csharpBest, rustBest) = (Best(csharp), Best(rust.Results));
            if (csharpBest != rustBest && Best(new BreedingSolver().Solve(scenario(0), new SolverStateController()).Results) == rustBest)
                csharpVaries++;
            else if (csharpBest != rustBest)
                problems.Add($"Scenario {s} ({target}): best path C# {csharpBest}, Rust {rustBest} (C# {csharp.Count} paths, Rust {rust.Results.Count}).");

            if (rust.Results.Count > 0)
                withPaths++;
            if (rust.Results.Any(r => r.NumTotalBreedingSteps > 0))
                withBredPaths++;

            // 2. Every result is real.
            using var doc = JsonDocument.Parse(rust.RawJson);
            var nodes = doc.RootElement.GetProperty("results").EnumerateArray().ToList();
            for (var i = 0; i < nodes.Count; i++)
            {
                var result = rust.Results[i];
                if (!target.IsSatisfiedBy(result))
                    problems.Add($"Scenario {s}: Rust result {i} doesn't meet the target.");
                // Like C#, a required gender's extra eggs or catches are added after the time
                // limit is checked, so only either-gender paths must stay within it.
                var overTime = result.BreedingEffort > settings.MaxEffort && target.RequiredGender == PalGender.WILDCARD;
                if (overTime || result.NumTotalWildPals > settings.MaxWildPals || result.NumTotalBreedingSteps > settings.MaxBreedingSteps)
                    problems.Add($"Scenario {s}: Rust result {i} breaks a limit: {result.BreedingEffort} (max {settings.MaxEffort}), {result.NumTotalWildPals} wild (max {settings.MaxWildPals}), {result.NumTotalBreedingSteps} steps (max {settings.MaxBreedingSteps}).");
                bredChecked += CheckBredTimes(nodes[i], target, settings, $"Scenario {s} result {i}", problems);
            }

            if (problems.Count >= 10)
                break;
        }

        Assert.IsEmpty(problems, string.Join("\n", problems));
        Assert.IsLessThanOrEqualTo(3, csharpVaries, $"C# itself gave a different best path with more threads in {csharpVaries} of {scenarios} searches.");
        // Enough real breeding happened for this to mean something.
        Assert.IsGreaterThan(30, withPaths, $"paths in {withPaths} of {scenarios}");
        Assert.IsGreaterThan(25, withBredPaths, $"bred paths in {withBredPaths} of {scenarios}");
        Assert.IsGreaterThan(200, bredChecked, $"bred Pals checked: {bredChecked}");
    }

    [TestMethod]
    public void AnyThreadCountGivesTheSameList()
    {
        // Rust splits the work across threads but finishes it in a fixed order, so unlike
        // C# its list must not depend on the thread count (0 = every core).
        var random = new Random(3304);
        int compared = 0, withBred = 0;
        var problems = new List<string>();
        for (var s = 0; s < 40; s++)
        {
            var scenario = RandomScenario(random);
            var one = new RustBreedingSolver().Solve(scenario(1), new SolverStateController());
            if (one.Results.Any(r => r.NumTotalBreedingSteps > 0))
                withBred++;
            foreach (var threads in new[] { 2, 4, 0 })
            {
                var other = new RustBreedingSolver().Solve(scenario(threads), new SolverStateController()).RawJson;
                compared++;
                if (other != one.RawJson)
                    problems.Add($"Scenario {s}: {threads} threads gave a different list than 1 thread.");
            }
        }
        Assert.IsEmpty(problems, string.Join("\n", problems));
        Assert.IsGreaterThan(10, withBred, $"bred paths in {withBred} of 40 scenarios");
    }

    /// <summary>
    /// For each bred Pal in the tree: C#, rebuilding it from Rust's odds and egg count,
    /// works out exactly the time Rust reported. Returns how many were checked.
    /// </summary>
    private static int CheckBredTimes(JsonElement node, PalSpecifier target, BreedingSolverSettings settings, string where, List<string> problems)
    {
        if (node.GetProperty("kind").GetString() != "bred")
            return 0;
        var rebuilt = RustResultReader.ReadNode(node, target, settings, Data);
        var rustTicks = node.GetProperty("effortTicks").GetInt64();
        if (rebuilt.BreedingEffort.Ticks != rustTicks)
            problems.Add($"{where}: {rebuilt} takes {rebuilt.BreedingEffort} in C#, {TimeSpan.FromTicks(rustTicks)} in Rust.");
        return 1
            + CheckBredTimes(node.GetProperty("parent1"), target, settings, where, problems)
            + CheckBredTimes(node.GetProperty("parent2"), target, settings, where, problems);
    }
}
