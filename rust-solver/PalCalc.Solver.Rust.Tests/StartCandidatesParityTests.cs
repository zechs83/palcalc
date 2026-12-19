using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.Processing;
using PalCalc.Solver.Processing.Attacks;
using PalCalc.Solver.ResultPruning;

namespace PalCalc.Solver.Rust.Tests;

/// <summary>
/// Phase 3.2: the Pals Rust starts a search from match the C# solver's
/// <c>InitialPalBuilder.Build</c>, entry by entry and in the same order, over many random
/// saves, targets, and settings. Also checks the values Rust worked out itself (passives,
/// IVs, catch time) against the C# objects.
/// </summary>
[TestClass]
public sealed class StartCandidatesParityTests
{
    private static readonly PalDB DB = PalDB.LoadEmbedded();
    private static readonly PalBreedingDB BreedingDB = PalBreedingDB.LoadEmbedded(DB);
    private static readonly RustGameData Data = RustGameData.For(DB, BreedingDB);

    private static readonly LocationType[] Locations = Enum.GetValues<LocationType>();

    /// <summary>A random save, target, and settings. Owned Pals are mostly near the target so the lists aren't trivial.</summary>
    private static BreedingSolverRequest RandomScenario(Random random)
    {
        var pals = DB.Pals.Where(p => BreedingDB.MinBreedingSteps.ContainsKey(p)).ToList();
        var targetPal = pals[random.Next(pals.Count)];
        var near = pals.Where(p => BreedingDB.MinBreedingSteps[p][targetPal] <= 2).ToList();
        if (near.Count == 0)
            near = pals;

        var standard = DB.StandardPassiveSkills.ToList();
        var wanted = Enumerable.Range(0, 6).Select(_ => standard[random.Next(standard.Count)]).Distinct().ToList();

        var inheritable = DB.ActiveSkills.Where(a => a.CanInherit).ToList();
        var targetAttacks = targetPal.AttackLeveling(DB).Select(x => x.Attack).Where(a => a is not UnrecognizedActiveSkill).Distinct().ToList();
        var requiredAttacks = random.Next(3) == 0
            ? []
            : Enumerable.Range(0, random.Next(1, 4))
                .Select(_ => random.Next(2) == 0 && targetAttacks.Count > 0 ? targetAttacks[random.Next(targetAttacks.Count)] : inheritable[random.Next(inheritable.Count)])
                .Distinct().ToList();

        var target = new PalSpecifier
        {
            Pal = targetPal,
            RequiredGender = random.Next(4) switch { 0 => PalGender.MALE, 1 => PalGender.FEMALE, _ => PalGender.WILDCARD },
            RequiredPassives = wanted.Take(random.Next(0, 4)).ToList(),
            OptionalPassives = wanted.Skip(3).Take(random.Next(0, 3)).ToList(),
            RequiredAttacks = requiredAttacks,
            IV_HP = random.Next(3) == 0 ? random.Next(1, 100) : 0,
            IV_Attack = random.Next(4) == 0 ? random.Next(1, 100) : 0,
            IV_Defense = random.Next(4) == 0 ? random.Next(1, 100) : 0,
        };

        var owned = new List<PalInstance>();
        var count = random.Next(0, 60);
        for (var i = 0; i < count; i++)
        {
            // Sometimes copy an earlier Pal with the other gender or another spot, to exercise merging and pairing.
            if (owned.Count > 0 && random.Next(4) == 0)
            {
                var copy = owned[random.Next(owned.Count)];
                owned.Add(Instance(random, copy.Pal, random.Next(2) == 0 ? PalGender.MALE : PalGender.FEMALE,
                    copy.PassiveSkills.ToList(), copy.ActiveSkills.ToList(), random.Next(2) == 0 ? copy.Level : random.Next(1, 60),
                    random.Next(2) == 0 ? (copy.IV_HP, copy.IV_Attack, copy.IV_Defense) : (random.Next(101), random.Next(101), random.Next(101))));
                continue;
            }

            var pal = random.Next(4) == 0 ? pals[random.Next(pals.Count)] : near[random.Next(near.Count)];
            var passives = new List<PassiveSkill>();
            var numPassives = random.Next(0, 5);
            for (var p = 0; p < numPassives; p++)
            {
                var roll = random.Next(10);
                var passive = roll < 5 ? wanted[random.Next(wanted.Count)]
                    : roll < 9 ? standard[random.Next(standard.Count)]
                    : new UnrecognizedPassiveSkill("FuturePassive" + random.Next(3));
                if (!passives.Contains(passive))
                    passives.Add(passive);
            }
            var attacks = new List<ActiveSkill>();
            if (random.Next(2) == 0 && requiredAttacks.Count > 0)
                attacks.Add(requiredAttacks[random.Next(requiredAttacks.Count)]);
            if (random.Next(6) == 0)
                attacks.Add(new UnrecognizedActiveSkill("FutureAttack"));
            if (random.Next(4) == 0)
                attacks.Add(DB.ActiveSkills[random.Next(DB.ActiveSkills.Count)]);

            owned.Add(Instance(random, pal, random.Next(2) == 0 ? PalGender.MALE : PalGender.FEMALE, passives, attacks,
                random.Next(1, 60), (random.Next(101), random.Next(101), random.Next(101))));
        }

        var wildPool = pals.Where(p => p.InternalName is not ("PlantSlime_Flower" or "ChickenPal_Gold")).ToList();
        var allowedWild = random.Next(3) == 0 ? wildPool.Where(_ => random.Next(3) == 0).ToList() : wildPool;

        var settings = new BreedingSolverSettings(
            db: DB,
            breedingDB: BreedingDB,
            gameSettings: new GameSettings(),
            ownedPals: owned,
            resultPruning: ResultPruningPolicy.Default,
            maxBreedingSteps: random.Next(1, 7),
            maxSolverIterations: 20,
            maxWildPals: random.Next(0, 4),
            allowedWildPals: allowedWild,
            bannedBredPals: [],
            maxInputIrrelevantPassives: random.Next(0, 4),
            maxBredIrrelevantPassives: 1,
            // Sometimes short enough to drop slow catches.
            maxEffort: random.Next(4) == 0 ? TimeSpan.FromMinutes(random.Next(3, 30)) : TimeSpan.FromDays(7),
            maxThreads: 1,
            maxSurgeryCost: 0,
            allowedSurgeryPassives: [],
            skipSurgeryPassivesDuringSearch: false,
            useGenderReversers: false,
            specialCakePolicy: SpecialCakePolicy.AttackInheritanceOnly,
            trainPals: random.Next(4) != 0);

        return new BreedingSolverRequest(target, settings);
    }

    private static PalInstance Instance(Random random, Pal pal, PalGender gender, List<PassiveSkill> passives, List<ActiveSkill> attacks, int level, (int Hp, int Attack, int Defense) ivs) =>
        new()
        {
            OwnerPlayerId = "parity",
            Pal = pal,
            Gender = gender,
            PassiveSkills = passives,
            ActiveSkills = attacks,
            EquippedActiveSkills = [],
            Level = level,
            IV_HP = ivs.Hp,
            IV_Shot = ivs.Attack,
            IV_Defense = ivs.Defense,
            Location = new PalLocation { ContainerId = "parity", Type = Locations[random.Next(Locations.Length)], Index = random.Next(1000) },
        };

    private static string Passives(IPalReference r) =>
        string.Join(",", r.EffectivePassives.Select(p => p is RandomPassiveSkill ? "*" : p.InternalName).Order(StringComparer.Ordinal));

    private static string Attacks(AttackProfile a) => $"{(a.HasNoopAttack ? "noop" : "")}[{string.Join(",", a.Masks)}]";

    private static string Canonical(IPalReference r, IReadOnlyList<PalInstance> owned) => r switch
    {
        CompositeOwnedPalReference c =>
            $"pair[{Canonical(c.Male, owned)}][{Canonical(c.Female, owned)}] {c.Gender} {Passives(c)} {c.IVs}",
        OwnedPalReference o =>
            $"owned#{IndexOf(owned, o.UnderlyingInstance)} {o.Gender} {Passives(o)} {o.IVs} {Attacks(o.AttackProfile)} {o.LevelRequirements}",
        WildPalReference w =>
            $"wild {w.Pal.InternalName} {w.Gender} {Passives(w)} {Attacks(w.AttackProfile)} {w.LevelRequirements} {w.SelfBreedingEffort.Ticks} {w.BreedingEffort.Ticks}",
        _ => throw new InvalidOperationException($"Unexpected {r.GetType().Name}"),
    };

    private static int IndexOf(IReadOnlyList<PalInstance> owned, PalInstance instance)
    {
        for (var i = 0; i < owned.Count; i++)
        {
            if (ReferenceEquals(owned[i], instance))
                return i;
        }
        return -1;
    }

    [TestMethod]
    public void StartingPalsMatchTheCSharpBuilder()
    {
        var random = new Random(2024);
        int scenarios = 0, owned = 0, pairs = 0, wild = 0, trained = 0;

        for (var s = 0; s < 400; s++)
        {
            var request = RandomScenario(random);
            var settings = request.Settings;
            var target = request.CapturedTarget;

            var expected = new InitialPalBuilder(settings, DB.BreedingMechanics, BreedingDB, new AttackTargetContext(target, DB))
                .Build(target)
                .Select(r => Canonical(r, settings.OwnedPals))
                .ToList();

            var reply = RustSolverLibrary.StartCandidates(request);
            Assert.IsTrue(reply.IsSuccess, $"Scenario {s}: {reply.Error}");
            using var doc = JsonDocument.Parse(reply.Json!);

            var actual = new List<string>();
            foreach (var candidate in doc.RootElement.GetProperty("candidates").EnumerateArray())
            {
                var rebuilt = RustResultReader.ReadNode(candidate.GetProperty("node"), target, settings, Data);
                actual.Add(Canonical(rebuilt, settings.OwnedPals));
                CheckRustValues(candidate, rebuilt, s);

                switch (rebuilt)
                {
                    case CompositeOwnedPalReference: pairs++; break;
                    case OwnedPalReference o: owned++; if (o.LevelRequirements is not null) trained++; break;
                    case WildPalReference w: wild++; if (w.LevelRequirements is not null) trained++; break;
                }
            }

            var firstDifference = Enumerable.Range(0, Math.Max(expected.Count, actual.Count))
                .FirstOrDefault(i => i >= expected.Count || i >= actual.Count || expected[i] != actual[i], -1);
            Assert.AreEqual(-1, firstDifference,
                $"Scenario {s} ({target}): lists differ at #{firstDifference} (C# {expected.Count}, Rust {actual.Count})\n" +
                $"C#:   {(firstDifference < expected.Count ? expected[firstDifference] : "(end)")}\n" +
                $"Rust: {(firstDifference >= 0 && firstDifference < actual.Count ? actual[firstDifference] : "(end)")}");
            scenarios++;
        }

        // Each kind must show up enough for this test to mean something.
        Assert.IsGreaterThan(1000, owned, $"owned {owned}");
        Assert.IsGreaterThan(50, pairs, $"pairs {pairs}");
        Assert.IsGreaterThan(1000, wild, $"wild {wild}");
        Assert.IsGreaterThan(50, trained, $"trained {trained}");
        Assert.AreEqual(400, scenarios);
    }

    /// <summary>Rust's own passives, IVs, and catch time must equal the rebuilt C# object's.</summary>
    private static void CheckRustValues(JsonElement candidate, IPalReference rebuilt, int scenario)
    {
        var rustPassives = string.Join(",", candidate.GetProperty("passives").EnumerateArray()
            .Select(p => p.ValueKind == JsonValueKind.Null ? "*" : Data.PassiveAt(p.GetInt32()).InternalName)
            .Order(StringComparer.Ordinal));
        Assert.AreEqual(Passives(rebuilt), rustPassives, $"Scenario {scenario}: passives of {rebuilt}");

        var ivs = candidate.GetProperty("ivs").EnumerateArray()
            .Select(iv => iv.EnumerateArray().Select(x => x.GetInt32()).ToArray()).ToArray();
        IV_Value Iv(int i) => new(ivs[i][0] != 0, ivs[i][1], ivs[i][2]);
        Assert.AreEqual(rebuilt.IVs, new IV_Set(Iv(0), Iv(1), Iv(2)), $"Scenario {scenario}: IVs of {rebuilt}");

        Assert.AreEqual(rebuilt.SelfBreedingEffort.Ticks, candidate.GetProperty("effortTicks").GetInt64(), $"Scenario {scenario}: effort of {rebuilt}");
    }
}
