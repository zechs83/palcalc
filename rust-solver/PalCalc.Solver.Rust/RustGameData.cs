using System.Buffers;
using System.Runtime.CompilerServices;
using System.Text.Json;
using PalCalc.Model;

namespace PalCalc.Solver.Rust;

/// <summary>
/// Game data loaded into the Rust library: Pals, passives, attacks, and the breeding table,
/// each given an index. Requests and results use those indexes (see PROTOCOL.md).
/// Built once per <see cref="PalDB"/> + <see cref="PalBreedingDB"/> pair through <see cref="For"/>,
/// since the breeding table is ~10 MB of JSON and shouldn't be resent for every search.
/// </summary>
public sealed class RustGameData : IDisposable
{
    // Keyed on both databases; ConditionalWeakTable lets them (and this) be collected together.
    private static readonly ConditionalWeakTable<PalDB, ConditionalWeakTable<PalBreedingDB, RustGameData>> Cache = new();
    private static readonly Lock CacheLock = new();

    private readonly Dictionary<Pal, int> palIndex;
    private readonly Dictionary<string, int> passiveIndex;
    private readonly Dictionary<string, int> attackIndex;
    private long handle;

    private RustGameData(PalDB db, long handle, Dictionary<Pal, int> pals, Dictionary<string, int> passives, Dictionary<string, int> attacks)
    {
        DB = db;
        this.handle = handle;
        palIndex = pals;
        passiveIndex = passives;
        attackIndex = attacks;
    }

    ~RustGameData() => Release();

    public PalDB DB { get; }

    /// <summary>The Rust-side handle, as sent in each request.</summary>
    public ulong Handle => (ulong)Interlocked.Read(ref handle);

    /// <summary>
    /// The loaded game data for these databases, loading it on first use.
    /// Throws <see cref="RustSolverException"/> if the library rejects it.
    /// </summary>
    public static RustGameData For(PalDB db, PalBreedingDB breedingDB)
    {
        ArgumentNullException.ThrowIfNull(db);
        ArgumentNullException.ThrowIfNull(breedingDB);

        lock (CacheLock)
        {
            var byBreeding = Cache.GetOrCreateValue(db);
            if (!byBreeding.TryGetValue(breedingDB, out var data))
            {
                data = Load(db, breedingDB);
                byBreeding.Add(breedingDB, data);
            }
            return data;
        }
    }

    /// <summary>Loads a fresh copy, bypassing the cache. The caller must dispose it.</summary>
    public static RustGameData Load(PalDB db, PalBreedingDB breedingDB)
    {
        ArgumentNullException.ThrowIfNull(db);
        ArgumentNullException.ThrowIfNull(breedingDB);

        var pals = db.Pals.OrderBy(p => p.InternalIndex).ThenBy(p => p.InternalName, StringComparer.Ordinal).ToList();
        var palIndex = pals.Select((pal, i) => (pal, i)).ToDictionary(x => x.pal, x => x.i);

        // First entry wins if the database lists an internal name twice.
        var passiveIndex = new Dictionary<string, int>(StringComparer.Ordinal);
        var passives = new List<PassiveSkill>();
        foreach (var passive in db.PassiveSkills.Where(p => p.InternalName is not null))
        {
            if (passiveIndex.TryAdd(passive.InternalName, passives.Count))
                passives.Add(passive);
        }

        var attackIndex = new Dictionary<string, int>(StringComparer.Ordinal);
        var attacks = new List<ActiveSkill>();
        foreach (var attack in db.ActiveSkills.Where(a => a.InternalName is not null))
        {
            if (attackIndex.TryAdd(attack.InternalName, attacks.Count))
                attacks.Add(attack);
        }

        var buffer = new ArrayBufferWriter<byte>(16 * 1024 * 1024);
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();

            var mechanics = db.BreedingMechanics;
            json.WriteStartObject("mechanics");
            json.WriteStartArray("ivInheritanceWeights");
            foreach (var weight in mechanics.IVInheritanceWeights)
                json.WriteNumberValue(weight);
            json.WriteEndArray();
            WriteWeights(json, "passiveInheritanceWeights", mechanics.PassiveInheritanceWeights);
            WriteWeights(json, "passiveRandomWeights", mechanics.PassiveRandomWeights);
            json.WriteEndObject();

            json.WriteStartArray("pals");
            foreach (var pal in pals)
            {
                json.WriteStartObject();
                json.WriteString("internalName", pal.InternalName);
                json.WriteString("name", pal.Name);
                json.WriteStartArray("attackLeveling");
                foreach (var entry in pal.InternalAttackLeveling)
                {
                    // An attack the database doesn't list can't be a target, so it's left out.
                    if (entry.AttackInternalId is not null && attackIndex.TryGetValue(entry.AttackInternalId, out var a))
                    {
                        json.WriteStartArray();
                        json.WriteNumberValue(a);
                        json.WriteNumberValue(entry.Level);
                        json.WriteEndArray();
                    }
                }
                json.WriteEndArray();
                json.WriteStartArray("guaranteedPassives");
                foreach (var id in pal.GuaranteedPassivesInternalIds)
                {
                    if (passiveIndex.TryGetValue(id, out var p))
                        json.WriteNumberValue(p);
                }
                json.WriteEndArray();
                if (pal.MinWildLevel is int minWild)
                    json.WriteNumber("minWildLevel", minWild);
                else
                    json.WriteNull("minWildLevel");
                json.WriteNumber("price", pal.Price);
                json.WriteBoolean("isVariant", pal.Id?.IsVariant ?? false);
                json.WriteString("eggSize", ProtocolNames.EggSize(pal.EggSize));
                // Floats are written shortest-round-trip, so Rust reads back the same f32.
                var genderOdds = db.BreedingGenderProbability.GetValueOrDefault(pal);
                json.WriteNumber("maleProbability", genderOdds?.GetValueOrDefault(PalGender.MALE, 0.5f) ?? 0.5f);
                json.WriteNumber("femaleProbability", genderOdds?.GetValueOrDefault(PalGender.FEMALE, 0.5f) ?? 0.5f);
                json.WriteEndObject();
            }
            json.WriteEndArray();

            json.WriteStartArray("passives");
            foreach (var passive in passives)
            {
                json.WriteStartObject();
                json.WriteString("internalName", passive.InternalName);
                json.WriteString("name", passive.Name);
                json.WriteBoolean("supportsSurgery", passive.SupportsSurgery);
                json.WriteNumber("surgeryCost", passive.SurgeryCost);
                json.WriteStartArray("effects");
                foreach (var effect in passive.TrackedEffects ?? [])
                {
                    if (effect?.InternalName is { } effectName)
                        json.WriteStringValue(effectName);
                }
                json.WriteEndArray();
                json.WriteEndObject();
            }
            json.WriteEndArray();

            json.WriteStartArray("attacks");
            foreach (var attack in attacks)
            {
                json.WriteStartObject();
                json.WriteString("internalName", attack.InternalName);
                json.WriteString("name", attack.Name);
                json.WriteBoolean("canInherit", attack.CanInherit);
                json.WriteEndObject();
            }
            json.WriteEndArray();

            json.WriteStartArray("breeding");
            foreach (var row in breedingDB.Breeding)
            {
                json.WriteStartObject();
                json.WriteNumber("parent1", palIndex[row.Parent1.Pal]);
                json.WriteString("parent1Gender", ProtocolNames.Gender(row.Parent1.Gender));
                json.WriteNumber("parent2", palIndex[row.Parent2.Pal]);
                json.WriteString("parent2Gender", ProtocolNames.Gender(row.Parent2.Gender));
                json.WriteNumber("child", palIndex[row.Child]);
                json.WriteEndObject();
            }
            json.WriteEndArray();

            json.WriteEndObject();
        }

        var reply = RustSolverLibrary.LoadGameData(buffer.WrittenSpan);
        if (!reply.IsSuccess)
            throw new RustSolverException(reply.Error!);

        using var doc = JsonDocument.Parse(reply.Json!);
        var handle = doc.RootElement.GetProperty("handle").GetUInt64();
        return new RustGameData(db, (long)handle, palIndex, passiveIndex, attackIndex);
    }

    private static void WriteWeights(Utf8JsonWriter json, string name, Dictionary<int, int> weights)
    {
        // [count, weight] pairs; Rust's MechanicsData reads them as tuples.
        json.WriteStartArray(name);
        foreach (var (count, weight) in weights.OrderBy(kv => kv.Key))
        {
            json.WriteStartArray();
            json.WriteNumberValue(count);
            json.WriteNumberValue(weight);
            json.WriteEndArray();
        }
        json.WriteEndArray();
    }

    internal int IndexOf(Pal pal) =>
        palIndex.TryGetValue(pal, out var i)
            ? i
            : throw new RustSolverException($"{pal?.Name ?? "A Pal"} isn't in the game data sent to the Rust solver.");

    /// <summary>Null for a passive the game data doesn't list (e.g. from a newer game version).</summary>
    internal int? IndexOf(PassiveSkill passive) =>
        passive?.InternalName is { } name && passiveIndex.TryGetValue(name, out var i) ? i : null;

    internal int? IndexOf(ActiveSkill attack) =>
        attack?.InternalName is { } name && attackIndex.TryGetValue(name, out var i) ? i : null;

    public void Dispose()
    {
        Release();
        GC.SuppressFinalize(this);
    }

    private void Release()
    {
        var old = Interlocked.Exchange(ref handle, 0);
        if (old != 0)
            RustSolverLibrary.UnloadGameData((ulong)old);
    }
}

/// <summary>A failure reported by, or about, the Rust solver, with a readable message.</summary>
public sealed class RustSolverException(string message) : Exception(message);

/// <summary>Enum spellings shared with palcalc-solver-rs/src/protocol.rs.</summary>
internal static class ProtocolNames
{
    public static string Gender(PalGender gender) => gender switch
    {
        PalGender.MALE => "male",
        PalGender.FEMALE => "female",
        PalGender.WILDCARD => "wildcard",
        PalGender.OPPOSITE_WILDCARD => "oppositeWildcard",
        _ => throw new ArgumentOutOfRangeException(nameof(gender), gender, null),
    };

    public static string EggSize(EggSize size) => size switch
    {
        Model.EggSize.None => "none",
        Model.EggSize.Normal => "normal",
        Model.EggSize.Large => "large",
        Model.EggSize.Huge => "huge",
        _ => throw new ArgumentOutOfRangeException(nameof(size), size, null),
    };

    public static string CakePolicy(SpecialCakePolicy policy) => policy switch
    {
        SpecialCakePolicy.Never => "never",
        SpecialCakePolicy.AttackInheritanceOnly => "attackInheritanceOnly",
        SpecialCakePolicy.AttacksAndPassives => "attacksAndPassives",
        _ => throw new ArgumentOutOfRangeException(nameof(policy), policy, null),
    };
}
