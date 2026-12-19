using System.Buffers;
using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.Probabilities;
using PalCalc.Solver.Utils;

namespace PalCalc.Solver.Rust.Tests;

/// <summary>
/// Phase 3.1: every breeding formula ported to Rust gives exactly the C# answer (same float
/// bits, same ticks) over thousands of inputs, using the real game data. Each test sends one
/// batch to Rust's test-only <c>pcs_check_math</c> and compares call by call.
/// </summary>
[TestClass]
public sealed class MathParityTests
{
    private static readonly PalDB DB = PalDB.LoadEmbedded();
    private static readonly PalBreedingDB BreedingDB = PalBreedingDB.LoadEmbedded(DB);
    private static readonly RustGameData Data = RustGameData.For(DB, BreedingDB);
    private static BreedingMechanics Mechanics => DB.BreedingMechanics;

    /// <summary>Game settings worth checking: defaults, each switch, and odd times that stress rounding.</summary>
    private static IEnumerable<GameSettings> SettingsVariants()
    {
        yield return new GameSettings();
        yield return new GameSettings { MultipleBreedingFarms = true };
        yield return new GameSettings { MultipleIncubators = false };
        yield return new GameSettings { MultipleBreedingFarms = true, MultipleIncubators = false };
        yield return new GameSettings
        {
            BreedingTime = TimeSpan.FromTicks(4_333_333_337),
            MassiveEggIncubationTime = TimeSpan.FromTicks(77_777_777_777),
        };
        yield return new GameSettings { BreedingTime = TimeSpan.FromSeconds(1), MassiveEggIncubationTime = TimeSpan.FromMinutes(1) };
    }

    /// <summary>One formula call: its JSON for Rust, and the C# answer it must equal.</summary>
    private sealed record Check(string Label, Action<Utf8JsonWriter> Write, long? Expected);

    private static long? Bits(float value) => (uint)BitConverter.SingleToInt32Bits(value);

    private static void RunBatch(GameSettings settings, IReadOnlyList<Check> checks)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteNumber("gameData", Data.Handle);
            json.WriteStartObject("gameSettings");
            SolveRequestWriter.WriteGameSettings(json, settings);
            json.WriteEndObject();
            json.WriteStartArray("calls");
            foreach (var check in checks)
            {
                json.WriteStartObject();
                check.Write(json);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }

        var reply = RustSolverLibrary.CheckMath(buffer.WrittenSpan);
        Assert.IsTrue(reply.IsSuccess, reply.Error);
        var actual = JsonSerializer.Deserialize<long?[]>(reply.Json!)!;
        Assert.HasCount(checks.Count, actual);

        var mismatches = checks
            .Select((check, i) => (check, actual: actual[i]))
            .Where(x => x.check.Expected != x.actual)
            .Select(x => $"{x.check.Label}: C# {x.check.Expected}, Rust {x.actual}")
            .ToList();
        Assert.IsEmpty(mismatches, $"{mismatches.Count} of {checks.Count} differ, e.g.:\n" + string.Join("\n", mismatches.Take(10)));
    }

    private static int PalIndex(Pal pal) => Data.IndexOf(pal);

    [TestMethod]
    public void OddsTablesMatch()
    {
        var checks = new List<Check>();
        void Table(string table, int index, float expected) =>
            checks.Add(new($"{table}[{index}]", j => { j.WriteString("fn", "mechanics"); j.WriteString("table", table); j.WriteNumber("index", index); }, Bits(expected)));

        for (var i = 0; i <= 4; i++)
        {
            Table("direct", i, Mechanics.PassiveProbabilityDirect[i]);
            Table("randomAdded", i, Mechanics.PassiveRandomAddedProbability[i]);
            Table("wildAtMostN", i, Mechanics.PassivesWildAtMostN[i]);
            Table("randomAddedAtLeastN", i, Mechanics.PassiveRandomAddedAtLeastN[i]);
            if (i >= 1)
                Table("atLeastN", i, Mechanics.PassiveProbabilityAtLeastN[i]);
        }
        for (var bits = 0; bits < 8; bits++)
            Table("ivDesired", bits, Mechanics.ProbabilityOfInheritingDesiredIVs((bits & 1) != 0, (bits & 2) != 0, (bits & 4) != 0));

        RunBatch(new GameSettings(), checks);
    }

    [TestMethod]
    public void PassiveOddsMatch()
    {
        // Stand-ins: only the list sizes matter to these formulas.
        var pool = Enumerable.Range(0, 12).Select(i => new PassiveSkill($"P{i}", $"P{i}", 0)).ToList();
        var checks = new List<Check>();

        for (var n = 0; n <= 12; n++)
            for (var k = 0; k <= 12; k++)
            {
                int nn = n, kk = k;
                checks.Add(new($"choose({n},{k})", j => { j.WriteString("fn", "choose"); j.WriteNumber("n", nn); j.WriteNumber("k", kk); }, Passives.Choose(n, k)));
            }

        for (var parents = 0; parents <= 8; parents++)
            for (var desired = 0; desired <= Math.Min(parents, 4); desired++)
                for (var final = 0; final <= 4; final++)
                {
                    int p = parents, d = desired, f = final;
                    var parentList = pool.Take(p).ToList();
                    var desiredList = pool.Take(d).ToList();
                    checks.Add(new($"passives(p={p},d={d},n={f})",
                        j => { j.WriteString("fn", "passives"); j.WriteNumber("parentCount", p); j.WriteNumber("desiredCount", d); j.WriteNumber("numFinal", f); },
                        Bits(Passives.ProbabilityInheritedTargetPassives(Mechanics, parentList, desiredList, f))));

                    for (var over = 0; over <= 5; over++)
                    {
                        int o = over;
                        long? expected;
                        try { expected = Bits(Passives.ProbabilityInheritedTargetPassivesForOverride(Mechanics, parentList, desiredList, f, o)); }
                        catch (ArgumentOutOfRangeException) { expected = null; }
                        checks.Add(new($"override(p={p},d={d},n={f},o={o})",
                            j => { j.WriteString("fn", "passivesOverride"); j.WriteNumber("parentCount", p); j.WriteNumber("desiredCount", d); j.WriteNumber("numFinal", f); j.WriteNumber("overrideCount", o); },
                            expected));
                    }
                }

        RunBatch(new GameSettings(), checks);
    }

    [TestMethod]
    public void IvAndAttackOddsMatch()
    {
        static IV_Value Iv(bool relevant) => new(relevant, 50, 50);
        var checks = new List<Check>();

        for (var a = 0; a < 8; a++)
            for (var b = 0; b < 8; b++)
            {
                int aa = a, bb = b;
                var setA = new IV_Set(Iv((a & 1) != 0), Iv((a & 2) != 0), Iv((a & 4) != 0));
                var setB = new IV_Set(Iv((b & 1) != 0), Iv((b & 2) != 0), Iv((b & 4) != 0));
                checks.Add(new($"ivs({a},{b})", j =>
                {
                    j.WriteString("fn", "ivs");
                    j.WriteStartArray("a"); j.WriteBooleanValue((aa & 1) != 0); j.WriteBooleanValue((aa & 2) != 0); j.WriteBooleanValue((aa & 4) != 0); j.WriteEndArray();
                    j.WriteStartArray("b"); j.WriteBooleanValue((bb & 1) != 0); j.WriteBooleanValue((bb & 2) != 0); j.WriteBooleanValue((bb & 4) != 0); j.WriteEndArray();
                }, Bits(IVs.ProbabilityInheritedTargetIVs(Mechanics, setA, setB))));
            }

        for (var bits = 0; bits < 16; bits++)
        {
            bool t1 = (bits & 1) != 0, t2 = (bits & 2) != 0, n1 = (bits & 4) != 0, n2 = (bits & 8) != 0;
            checks.Add(new($"attack({bits})", j =>
            {
                j.WriteString("fn", "attack"); j.WriteBoolean("p1Target", t1); j.WriteBoolean("p2Target", t2); j.WriteBoolean("p1Noop", n1); j.WriteBoolean("p2Noop", n2);
            }, Bits(Attacks.ProbabilityInheritedTargetAttack(t1, t2, n1, n2))));
        }

        RunBatch(new GameSettings(), checks);
    }

    [TestMethod]
    public void TimesMatchForEveryPal()
    {
        foreach (var settings in SettingsVariants())
        {
            var checks = new List<Check>();
            foreach (var pal in DB.Pals)
            {
                var i = PalIndex(pal);
                checks.Add(new($"incubation({pal.Name})", j => { j.WriteString("fn", "incubation"); j.WriteNumber("pal", i); },
                    pal.EggSize.IncubationTime(settings).Ticks));
                checks.Add(new($"catch({pal.Name})", j => { j.WriteString("fn", "catchTime"); j.WriteNumber("pal", i); },
                    Mechanics.TimeToCatch(pal).Ticks));

                var guaranteed = pal.GuaranteedPassiveSkills(DB).ToList();
                for (var random = 0; random + guaranteed.Count <= GameConstants.MaxTotalPassives; random++)
                {
                    int r = random, total = random + guaranteed.Count;
                    var wild = new WildPalReference(pal, guaranteed, random, Mechanics, AttackProfile.Inactive, null);
                    checks.Add(new($"wild({pal.Name},{random})", j => { j.WriteString("fn", "wildEffort"); j.WriteNumber("pal", i); j.WriteNumber("numRandom", r); j.WriteNumber("totalPassives", total); },
                        wild.SelfBreedingEffort.Ticks));
                }

                foreach (var (f1, f2) in new[] { (1f, 1f), (0.5f, 1f), (0.5f, 0.5f) })
                    foreach (var required in new[] { 1, 2, 3, 7, 50, 1001, 123_457 })
                    {
                        int req = required;
                        checks.Add(new($"self({pal.Name},{f1},{f2},{required})", j =>
                        {
                            j.WriteString("fn", "selfEffort"); j.WriteNumber("pal", i); j.WriteNumber("factor1", f1); j.WriteNumber("factor2", f2); j.WriteNumber("required", req);
                        }, BredPalReferenceEffort.CalculateSelfBreedingEffort(settings, pal, f1, f2, required).Ticks));
                    }
            }
            RunBatch(settings, checks);
        }
    }

    [TestMethod]
    public void CombinedParentTimesMatch()
    {
        var random = new Random(31);
        var pals = DB.Pals.ToList();

        foreach (var settings in SettingsVariants())
        {
            var checks = new List<Check>();
            for (var n = 0; n < 3000; n++)
            {
                var pal1 = pals[random.Next(pals.Count)];
                var pal2 = pals[random.Next(pals.Count)];
                // Mostly bred parents (the interesting case), sometimes owned.
                var bred1 = random.Next(4) != 0;
                var bred2 = random.Next(4) != 0;
                var effort1 = TimeSpan.FromTicks(random.NextInt64(0, 2_000_000_000_000));
                var effort2 = TimeSpan.FromTicks(random.NextInt64(0, 2_000_000_000_000));
                IPalReference parent1 = bred1 ? Bred(pal1, settings) : Owned(pal1);
                IPalReference parent2 = bred2 ? Bred(pal2, settings) : Owned(pal2);
                int i1 = PalIndex(pal1), i2 = PalIndex(pal2);

                checks.Add(new($"combine({pal1.Name}{(bred1 ? "*" : "")},{pal2.Name}{(bred2 ? "*" : "")})", j =>
                {
                    j.WriteString("fn", "combineEffort");
                    if (bred1) j.WriteNumber("p1", i1); else j.WriteNull("p1");
                    j.WriteNumber("p1Effort", effort1.Ticks);
                    if (bred2) j.WriteNumber("p2", i2); else j.WriteNull("p2");
                    j.WriteNumber("p2Effort", effort2.Ticks);
                }, BredPalReferenceEffort.CombineParentEffort(settings, parent1, effort1, parent2, effort2).Ticks));
            }
            RunBatch(settings, checks);
        }
    }

    [TestMethod]
    public void RequiredEggCountsMatch()
    {
        var random = new Random(7);
        var settings = new GameSettings();
        var anubis = "Anubis".ToPal(DB);
        var checks = new List<Check>();
        var tooLongForCSharp = 0;

        // Probabilities that show up in real searches: exact fractions, tiny chances, and random values.
        var probabilities = new List<float> { 1f, 0.5f, 0.25f, 0.1f, 1f / 3, 0.75f, 1e-3f, 1e-5f, 3e-7f };
        for (var n = 0; n < 400; n++)
            probabilities.Add((float)Math.Pow(random.NextDouble(), 3) + 1e-7f);

        foreach (var p in probabilities)
            foreach (var q in probabilities.Take(40))
            {
                float pp = p, qq = q;
                BredPalReference bred;
                try
                {
                    bred = new BredPalReference(settings, anubis, PalGender.WILDCARD, Owned(anubis), Owned(anubis), null, [],
                        new BreedingOutcome(BreedingMethod.Ordinary, p), RandomIVs, q, AttackProfile.Inactive, null, null);
                }
                catch (OverflowException)
                {
                    // So many eggs that C#'s TimeSpan can't hold the time. The C# solver never gets
                    // here (the effort limit cuts such paths first); Rust caps the time instead.
                    tooLongForCSharp++;
                    continue;
                }
                checks.Add(new($"required({p},{q})", j => { j.WriteString("fn", "requiredBreedings"); j.WriteNumber("passivesProbability", pp); j.WriteNumber("ivsProbability", qq); },
                    bred.AvgRequiredBreedings));
            }

        Assert.IsLessThan(checks.Count / 10, tooLongForCSharp, "Too few cases left to compare.");
        RunBatch(settings, checks);
    }

    [TestMethod]
    public void GenderEggCountsMatchForEveryPal()
    {
        var checks = new List<Check>();
        foreach (var pal in DB.Pals)
        {
            var i = PalIndex(pal);
            foreach (var gender in new[] { PalGender.MALE, PalGender.FEMALE, PalGender.WILDCARD, PalGender.OPPOSITE_WILDCARD })
                foreach (var reverser in new[] { false, true })
                    foreach (var baseCount in new[] { 1, 2, 3, 10, 77, 1_000_003 })
                    {
                        var genderName = ProtocolNames.Gender(gender);
                        checks.Add(new($"gender({pal.Name},{gender},{reverser},{baseCount})", j =>
                        {
                            j.WriteString("fn", "guaranteedGender"); j.WriteNumber("pal", i); j.WriteNumber("base", baseCount);
                            j.WriteString("gender", genderName); j.WriteBoolean("useReverser", reverser);
                        }, BredPalReferenceEffort.WithGuaranteedGender(DB, pal, baseCount, gender, reverser)));
                    }
        }
        RunBatch(new GameSettings(), checks);
    }

    [TestMethod]
    public void BreedSpeedPassivesMatch()
    {
        var checks = new List<Check>
        {
            new("timeFactor([])", j => { j.WriteString("fn", "timeFactor"); j.WriteStartArray("passives"); j.WriteEndArray(); }, Bits(new List<PassiveSkill>().ToTimeFactor())),
        };
        foreach (var passive in DB.PassiveSkills)
        {
            if (Data.IndexOf(passive) is not int index)
                continue;
            checks.Add(new($"timeFactor({passive.Name})", j =>
            {
                j.WriteString("fn", "timeFactor"); j.WriteStartArray("passives"); j.WriteNumberValue(index); j.WriteEndArray();
            }, Bits(new List<PassiveSkill> { passive }.ToTimeFactor())));
        }

        // At least one passive (Philanthropist) must actually change the factor, or this test proves little.
        Assert.IsTrue(DB.PassiveSkills.Any(p => new List<PassiveSkill> { p }.ToTimeFactor() != 1f));
        RunBatch(new GameSettings(), checks);
    }

    private static readonly IV_Set RandomIVs = new(IV_Value.Random, IV_Value.Random, IV_Value.Random);

    private static OwnedPalReference Owned(Pal pal) =>
        new(new PalInstance
        {
            Pal = pal,
            Gender = PalGender.MALE,
            PassiveSkills = [],
            ActiveSkills = [],
            EquippedActiveSkills = [],
            Location = new PalLocation { ContainerId = "math", Type = LocationType.Palbox, Index = 0 },
        }, [], RandomIVs, AttackProfile.Inactive);

    private static BredPalReference Bred(Pal pal, GameSettings settings) =>
        new(settings, pal, PalGender.WILDCARD, Owned(pal), Owned(pal), 1, [],
            new BreedingOutcome(BreedingMethod.Ordinary, 1f), RandomIVs, 1f, AttackProfile.Inactive, null, null);
}
