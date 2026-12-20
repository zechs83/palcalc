using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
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
    /// A random save, target, and settings. Owned Pals are mostly a step or two from the target so searches find
    /// something. With <paramref name="attacks"/>, the target also requires attacks, and
    /// owned Pals know some (without, the random numbers drawn are the same as before
    /// attacks were supported). With <paramref name="passiveCakes"/>, Special Cakes for
    /// passives are allowed and the target wants at least one passive. With
    /// <paramref name="reversers"/>, Gender Reversers are allowed. With <paramref name="surgery"/>,
    /// the surgery table can add passives and the target wants at least one it can add
    /// (without, the random numbers drawn are the same as before surgery was supported).
    /// </summary>
    private static Func<int, BreedingSolverRequest> RandomScenario(Random random, bool attacks = false, bool passiveCakes = false, bool reversers = false, bool surgery = false)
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

        // Attacks the target's possible parents (and the target) learn, so some can be bred in.
        var attackPool = near.Append(targetPal)
            .SelectMany(p => p.AttackLeveling(DB).Select(x => x.Attack))
            .Distinct()
            .ToList();
        if (attackPool.Count == 0)
            attackPool = DB.ActiveSkills.ToList();
        if (attacks)
        {
            var inheritable = attackPool.Where(a => a.CanInherit).ToList();
            if (inheritable.Count == 0)
                inheritable = DB.ActiveSkills.Where(a => a.CanInherit).ToList();
            target.RequiredAttacks = Enumerable.Range(0, random.Next(2) == 0 ? 2 : 1)
                .Select(_ => random.Next(6) == 0 ? attackPool[random.Next(attackPool.Count)] : inheritable[random.Next(inheritable.Count)])
                .Distinct()
                .ToList();
            // Without wanted passives, cakes for passives act as cakes for attacks only.
            if (random.Next(3) == 0 && !passiveCakes)
            {
                target.RequiredPassives = [];
                target.OptionalPassives = [];
            }
        }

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
                // Known attacks beyond leveling (e.g. from skill fruit), sometimes a wanted one.
                ActiveSkills = attacks
                    ? Enumerable.Range(0, random.Next(0, 3))
                        .Select(_ => random.Next(3) != 0 ? target.RequiredAttacks[random.Next(target.RequiredAttacks.Count)] : attackPool[random.Next(attackPool.Count)])
                        .Distinct()
                        .ToList()
                    : [],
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
        // Attack searches allow Special Cakes more often, since cakes only matter for attacks.
        var cakes = (attacks ? random.Next(5) == 0 : random.Next(2) == 0) ? SpecialCakePolicy.Never : SpecialCakePolicy.AttackInheritanceOnly;
        if (attacks && cakes != SpecialCakePolicy.Never && !target.DesiredPassives.Any() && random.Next(2) == 0)
            cakes = SpecialCakePolicy.AttacksAndPassives;
        if (passiveCakes)
        {
            cakes = SpecialCakePolicy.AttacksAndPassives;
            if (!target.DesiredPassives.Any())
                target.RequiredPassives = [wanted[0]];
        }
        var trainPals = random.Next(2) == 0;

        List<PassiveSkill> surgeryPassives = [];
        var maxSurgeryCost = 0;
        var skipSurgeryPassives = false;
        if (surgery)
        {
            var all = DB.StandardPassiveSkills.Where(p => p.SupportsSurgery).ToList();
            // Usually every passive is allowed at the surgery table; sometimes only some.
            surgeryPassives = random.Next(3) == 0 ? all.Where(_ => random.Next(2) == 0).ToList() : all;
            if (surgeryPassives.Count == 0)
                surgeryPassives = all;
            if (!target.DesiredPassives.Any(surgeryPassives.Contains))
            {
                // Sometimes one that speeds up breeding, which is bred for even when skipped.
                var extra = random.Next(4) == 0 && surgeryPassives.FirstOrDefault(p => p.TrackedEffects.Count > 0) is { } effect
                    ? effect
                    : surgeryPassives[random.Next(surgeryPassives.Count)];
                if (random.Next(3) != 0 && target.RequiredPassives.Count < 3)
                    target.RequiredPassives = [.. target.RequiredPassives, extra];
                else
                    target.OptionalPassives = [.. target.OptionalPassives, extra];
            }
            maxSurgeryCost = random.Next(5) switch { 0 => 0, 1 => 10_000, 2 => 50_000, _ => 120_000 };
            skipSurgeryPassives = random.Next(2) == 0;
        }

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
            maxSurgeryCost: maxSurgeryCost,
            allowedSurgeryPassives: surgeryPassives,
            skipSurgeryPassivesDuringSearch: skipSurgeryPassives,
            useGenderReversers: reversers,
            specialCakePolicy: cakes,
            trainPals: trainPals));
    }

    [TestMethod]
    public void RustMatchesTheCSharpSolver()
    {
        var (scenarios, withPaths, withBredPaths, bredChecked, csharpVaries, _, problems) = Compare(new Random(3303), 100, attacks: false);
        Assert.IsEmpty(problems, string.Join("\n", problems));
        Assert.IsLessThanOrEqualTo(3, csharpVaries, $"C# itself gave a different best path with more threads in {csharpVaries} of {scenarios} searches.");
        // Enough real breeding happened for this to mean something.
        Assert.IsGreaterThan(30, withPaths, $"paths in {withPaths} of {scenarios}");
        Assert.IsGreaterThan(25, withBredPaths, $"bred paths in {withBredPaths} of {scenarios}");
        Assert.IsGreaterThan(200, bredChecked, $"bred Pals checked: {bredChecked}");
    }

    [TestMethod]
    public void RustMatchesTheCSharpSolverWithRequiredAttacks()
    {
        // Also compares the fewest Special Cakes any path needs, and checks every parent's
        // loadout uses attacks it knows.
        var (scenarios, withPaths, withBredPaths, bredChecked, csharpVaries, withCakes, problems) = Compare(new Random(3401), 100, attacks: true);
        Assert.IsEmpty(problems, string.Join("\n", problems));
        Assert.IsLessThanOrEqualTo(3, csharpVaries, $"C# itself gave a different best path with more threads in {csharpVaries} of {scenarios} searches.");
        Assert.IsGreaterThan(25, withPaths, $"paths in {withPaths} of {scenarios}");
        Assert.IsGreaterThan(20, withBredPaths, $"bred paths in {withBredPaths} of {scenarios}");
        Assert.IsGreaterThan(1000, bredChecked, $"bred Pals checked: {bredChecked}");
        Assert.IsGreaterThan(3, withCakes, $"paths with Special Cakes in {withCakes} of {scenarios}");
    }

    [TestMethod]
    public void RustMatchesTheCSharpSolverWithSpecialCakesForPassives()
    {
        // Every search allows Special Cakes for passives; every other one also requires attacks.
        var (scenarios, withPaths, withBredPaths, bredChecked, csharpVaries, withCakes, problems) =
            Compare(new Random(3501), 60, attacks: false, passiveCakes: true, alternateAttacks: true);
        Assert.IsEmpty(problems, string.Join("\n", problems));
        Assert.IsLessThanOrEqualTo(3, csharpVaries, $"C# itself gave a different best path with more threads in {csharpVaries} of {scenarios} searches.");
        Assert.IsGreaterThan(15, withPaths, $"paths in {withPaths} of {scenarios}");
        Assert.IsGreaterThan(12, withBredPaths, $"bred paths in {withBredPaths} of {scenarios}");
        Assert.IsGreaterThan(1000, bredChecked, $"bred Pals checked: {bredChecked}");
        Assert.IsGreaterThan(10, withCakes, $"paths with Special Cakes in {withCakes} of {scenarios}");
    }

    [TestMethod]
    public void RustMatchesTheCSharpSolverWithGenderReversers()
    {
        // Every search allows Gender Reversers; a third also require attacks, a third allow
        // Special Cakes for passives.
        var (scenarios, withPaths, withBredPaths, bredChecked, csharpVaries, _, problems) =
            Compare(new Random(3601), 60, attacks: false, passiveCakes: false, alternateAttacks: false, reversers: true, reversed: out var withReversed);
        Assert.IsEmpty(problems, string.Join("\n", problems));
        Assert.IsLessThanOrEqualTo(3, csharpVaries, $"C# itself gave a different best path with more threads in {csharpVaries} of {scenarios} searches.");
        Assert.IsGreaterThan(15, withPaths, $"paths in {withPaths} of {scenarios}");
        Assert.IsGreaterThan(12, withBredPaths, $"bred paths in {withBredPaths} of {scenarios}");
        Assert.IsGreaterThan(1000, bredChecked, $"bred Pals checked: {bredChecked}");
        Assert.IsGreaterThan(5, withReversed, $"paths using a Gender Reverser on an owned Pal in {withReversed} of {scenarios}");
    }

    [TestMethod]
    public void RustMatchesTheCSharpSolverWithSurgery()
    {
        // Every search allows surgery; a quarter also require attacks, a quarter allow
        // Special Cakes for passives, a quarter allow Gender Reversers.
        var (scenarios, withPaths, withBredPaths, bredChecked, csharpVaries, _, problems) =
            Compare(new Random(3701), 60, attacks: false, passiveCakes: false, alternateAttacks: false, reversers: false, surgery: true, out _, out var withSurgery);
        Assert.IsEmpty(problems, string.Join("\n", problems));
        Assert.IsLessThanOrEqualTo(3, csharpVaries, $"C# itself gave a different best path with more threads in {csharpVaries} of {scenarios} searches.");
        Assert.IsGreaterThan(15, withPaths, $"paths in {withPaths} of {scenarios}");
        Assert.IsGreaterThan(12, withBredPaths, $"bred paths in {withBredPaths} of {scenarios}");
        Assert.IsGreaterThan(500, bredChecked, $"bred Pals checked: {bredChecked}");
        Assert.IsGreaterThan(10, withSurgery, $"paths using surgery in {withSurgery} of {scenarios}");
    }

    private static (int Scenarios, int WithPaths, int WithBredPaths, int BredChecked, int CSharpVaries, int WithCakes, List<string> Problems) Compare(
        Random random, int count, bool attacks, bool passiveCakes = false, bool alternateAttacks = false, bool reversers = false)
        => Compare(random, count, attacks, passiveCakes, alternateAttacks, reversers, surgery: false, out _, out _);

    private static (int Scenarios, int WithPaths, int WithBredPaths, int BredChecked, int CSharpVaries, int WithCakes, List<string> Problems) Compare(
        Random random, int count, bool attacks, bool passiveCakes, bool alternateAttacks, bool reversers, out int reversed)
        => Compare(random, count, attacks, passiveCakes, alternateAttacks, reversers, surgery: false, out reversed, out _);

    /// <param name="reversed">Searches whose paths change an owned Pal's gender with a Gender Reverser.</param>
    /// <param name="withSurgery">Searches with a path that ends in surgery.</param>
    private static (int Scenarios, int WithPaths, int WithBredPaths, int BredChecked, int CSharpVaries, int WithCakes, List<string> Problems) Compare(
        Random random, int count, bool attacks, bool passiveCakes, bool alternateAttacks, bool reversers, bool surgery, out int reversed, out int withSurgery)
    {
        reversed = 0;
        withSurgery = 0;
        int scenarios = 0, withPaths = 0, withBredPaths = 0, bredChecked = 0, csharpVaries = 0, withCakes = 0;
        var problems = new List<string>();

        for (var s = 0; s < count; s++)
        {
            var scenario = surgery
                ? RandomScenario(random, attacks: s % 4 == 1, passiveCakes: s % 4 == 2, reversers: s % 4 == 3, surgery: true)
                : reversers
                ? RandomScenario(random, attacks: s % 3 == 1, passiveCakes: s % 3 == 2, reversers: true)
                : RandomScenario(random, attacks || (alternateAttacks && s % 2 == 1), passiveCakes);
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

            // 1. Same best path: its time, the fewest Special Cakes and the least surgery gold
            //    at that time, and the fewest cakes any path needs. Paths are found exactly
            //    when C# finds them.
            (TimeSpan, int, int, int)? Best(IEnumerable<IPalReference> results)
            {
                if (!results.Any())
                    return null;
                var fastest = results.Min(r => r.BreedingEffort);
                return (fastest,
                    results.Where(r => r.BreedingEffort == fastest).Min(r => r.ExpectedSpecialCakes),
                    results.Min(r => r.ExpectedSpecialCakes),
                    results.Where(r => r.BreedingEffort == fastest).Min(r => r.TotalCost));
            }
            var (csharpBest, rustBest) = (Best(csharp), Best(rust.Results));
            // C# breaks ties between equally good Pals in an order that changes with each launch
            // and thread count, and with required attacks a tie can hide a path that turns out
            // faster once loadouts are picked. Running C# on more threads reorders those ties.
            if (csharpBest != rustBest && new[] { 2, 4, 0 }.Any(threads =>
                    Best(new BreedingSolver().Solve(scenario(threads), new SolverStateController()).Results) == rustBest))
                csharpVaries++;
            else if (csharpBest != rustBest)
                problems.Add($"Scenario {s} ({target}): best path C# {csharpBest}, Rust {rustBest} (C# {csharp.Count} paths, Rust {rust.Results.Count}).");

            if (rust.Results.Count > 0)
                withPaths++;
            if (rust.Results.Any(r => r.NumTotalBreedingSteps > 0))
                withBredPaths++;
            if (rust.Results.Any(r => r.ExpectedSpecialCakes > 0))
                withCakes++;
            if (rust.Results.Any(r => r is SurgeryTablePalReference))
                withSurgery++;
            using (var reply = JsonDocument.Parse(rust.RawJson))
            {
                if (reply.RootElement.GetProperty("nodes").EnumerateArray()
                        .Any(n => n.GetProperty("kind").GetString() == "owned" && n.TryGetProperty("gender", out _)))
                    reversed++;
            }

            // 2. Every result is real.
            for (var i = 0; i < rust.Results.Count; i++)
            {
                var result = rust.Results[i];
                if (!target.IsSatisfiedBy(result))
                    problems.Add($"Scenario {s}: Rust result {i} doesn't meet the target.");
                // Like C#, a required gender's extra eggs or catches are added after the time
                // limit is checked, so only either-gender paths must stay within it.
                var overTime = result.BreedingEffort > settings.MaxEffort && target.RequiredGender == PalGender.WILDCARD;
                // (C# counts the required passives' gold twice when it adds optional ones on top,
                // so `TotalCost` can be over the limit; the gold actually spent can't.)
                if (result is SurgeryTablePalReference surgeryResult && surgeryResult.Operations.Sum(o => o.GoldCost) > settings.MaxSurgeryCost)
                    problems.Add($"Scenario {s}: Rust result {i} spends {surgeryResult.Operations.Sum(o => o.GoldCost)} gold on surgery (max {settings.MaxSurgeryCost}).");
                if (overTime || result.NumTotalWildPals > settings.MaxWildPals || result.NumTotalBreedingSteps > settings.MaxBreedingSteps)
                    problems.Add($"Scenario {s}: Rust result {i} breaks a limit: {result.BreedingEffort} (max {settings.MaxEffort}), {result.NumTotalWildPals} wild (max {settings.MaxWildPals}), {result.NumTotalBreedingSteps} steps (max {settings.MaxBreedingSteps}).");
            }
            bredChecked += CheckBredPals(rust.RawJson, target, settings, $"Scenario {s}", problems);

            if (problems.Count >= 10)
                break;
        }
        return (scenarios, withPaths, withBredPaths, bredChecked, csharpVaries, withCakes, problems);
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
            // A third of the searches require attacks, a third allow Special Cakes for
            // passives; every other one allows Gender Reversers, every fourth surgery.
            var scenario = RandomScenario(random, attacks: s % 3 == 1, passiveCakes: s % 3 == 2, reversers: s % 2 == 1, surgery: s % 4 == 3);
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
    /// For each bred Pal in Rust's node list: C#, rebuilding it from Rust's odds and egg
    /// count, works out exactly the time and cakes Rust reported. For each surgery Pal, C#
    /// gets the same passives and gold. Also checks each Pal is sent only once. Returns how
    /// many bred Pals were checked.
    /// </summary>
    private static int CheckBredPals(string json, PalSpecifier target, BreedingSolverSettings settings, string scenario, List<string> problems)
    {
        using var doc = JsonDocument.Parse(json);
        var nodes = doc.RootElement.GetProperty("nodes").EnumerateArray().ToList();
        var rebuilt = RustResultReader.ReadNodes(doc.RootElement, target, settings, Data);
        var distinct = nodes.Select(n => n.GetRawText()).Distinct().Count();
        if (distinct != nodes.Count)
            problems.Add($"{scenario}: {nodes.Count - distinct} Pals were sent more than once.");
        var checkedCount = 0;
        for (var i = 0; i < nodes.Count; i++)
        {
            if (nodes[i].GetProperty("kind").GetString() == "bred")
            {
                CheckBredPal(nodes[i], rebuilt[i], settings, $"{scenario} node {i}", problems);
                checkedCount++;
            }
            else if (nodes[i].GetProperty("kind").GetString() == "surgery")
            {
                CheckSurgeryPal(nodes[i], rebuilt[i], $"{scenario} node {i}", problems);
            }
        }
        return checkedCount;
    }

    private static void CheckSurgeryPal(JsonElement node, IPalReference rebuilt, string where, List<string> problems)
    {
        var rustGold = node.GetProperty("gold").GetInt32();
        if (rebuilt.TotalCost != rustGold)
            problems.Add($"{where}: {rebuilt} costs {rebuilt.TotalCost} gold in C#, {rustGold} in Rust.");
        static string Names(IEnumerable<string?> names) => string.Join(",", names.Select(n => n ?? "random").Order(StringComparer.Ordinal));
        var rust = Names(node.GetProperty("passives").EnumerateArray()
            .Select(p => p.ValueKind == JsonValueKind.Null ? null : Data.PassiveAt(p.GetInt32()).InternalName));
        var csharp = Names(rebuilt.EffectivePassives.Select(p => p is RandomPassiveSkill ? null : p.InternalName));
        if (rust != csharp)
            problems.Add($"{where}: {rebuilt} has passives [{csharp}] in C#, [{rust}] in Rust.");
    }

    private static void CheckBredPal(JsonElement node, IPalReference rebuilt, BreedingSolverSettings settings, string where, List<string> problems)
    {
        var rustTicks = node.GetProperty("effortTicks").GetInt64();
        if (rebuilt.BreedingEffort.Ticks != rustTicks)
            problems.Add($"{where}: {rebuilt} takes {rebuilt.BreedingEffort} in C#, {TimeSpan.FromTicks(rustTicks)} in Rust.");
        var rustCakes = node.GetProperty("expectedCakes").GetInt32();
        if (rebuilt.ExpectedSpecialCakes != rustCakes)
            problems.Add($"{where}: {rebuilt} needs {rebuilt.ExpectedSpecialCakes} Special Cakes in C#, {rustCakes} in Rust.");
        // Each parent's loadout only uses attacks it knows, and the attack odds follow from
        // the loadouts: a parent equipping one attack that can't be passed on makes the other
        // parent's attack certain.
        if (rebuilt is BredPalReference { MaterializedAttackInheritance: { } picked } bred)
        {
            if (picked.Mode == AttackInheritanceMode.Normal)
            {
                static bool Filler(IReadOnlyList<ActiveSkill> loadout) =>
                    loadout is [{ } only] && only is not RandomActiveSkill && !only.CanInherit;
                var odds = PalCalc.Solver.Probabilities.Attacks.ProbabilityInheritedTargetAttack(
                    picked.Parent1Loadout.Any(picked.InheritedAttacks.Contains),
                    picked.Parent2Loadout.Any(picked.InheritedAttacks.Contains),
                    Filler(picked.Parent1Loadout),
                    Filler(picked.Parent2Loadout));
                if (odds != picked.AttackProbability)
                    problems.Add($"{where}: {bred} loadouts [{string.Join(", ", picked.Parent1Loadout)}] + [{string.Join(", ", picked.Parent2Loadout)}] give odds {odds}, but Rust used {picked.AttackProbability}.");
            }
            foreach (var (parent, loadout) in new[] { (bred.Parent1, picked.Parent1Loadout), (bred.Parent2, picked.Parent2Loadout) })
            {
                var known = RustResultReader.LearnedAttacks(parent, settings).ToList();
                if (loadout.Any(a => a is not RandomActiveSkill && !known.Contains(a)))
                    problems.Add($"{where}: {parent} equips {string.Join(", ", loadout)} but knows {string.Join(", ", known)}.");
            }
        }
    }
}
