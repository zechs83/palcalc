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

    private readonly List<Pal> palList;
    private readonly List<PassiveSkill> passiveList;
    private readonly List<ActiveSkill> attackList;

    private RustGameData(PalDB db, long handle, List<Pal> pals, List<PassiveSkill> passives, List<ActiveSkill> attacks, Dictionary<string, int> passiveIndex, Dictionary<string, int> attackIndex)
    {
        DB = db;
        this.handle = handle;
        palList = pals;
        passiveList = passives;
        attackList = attacks;
        palIndex = pals.Select((pal, i) => (pal, i)).ToDictionary(x => x.pal, x => x.i);
        this.passiveIndex = passiveIndex;
        this.attackIndex = attackIndex;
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
        var data = Prepare(db, breedingDB, out var json);
        var reply = RustSolverLibrary.LoadGameData(json);
        if (!reply.IsSuccess)
            throw new RustSolverException(reply.Error!);

        using var doc = JsonDocument.Parse(reply.Json!);
        Interlocked.Exchange(ref data.handle, (long)doc.RootElement.GetProperty("handle").GetUInt64());
        return data;
    }

    /// <summary>
    /// The game data and its JSON, not yet sent to the Rust library (<see cref="Handle"/> is 0).
    /// rust/parity/PalCalc.ParityDump uses this to show what C# sends, without the library.
    /// </summary>
    internal static RustGameData Prepare(PalDB db, PalBreedingDB breedingDB, out byte[] gameDataJson)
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

        // Pals can name attacks and passives the database doesn't list. C# turns those into
        // "unrecognized" placeholders (an unrecognized attack can't be inherited), so they
        // are added here too, after the listed ones, so Rust treats them the same way.
        int AttackIndexOf(string internalId)
        {
            var attack = internalId.InternalToActive(db);
            if (!attackIndex.TryGetValue(attack.InternalName, out var i))
            {
                i = attacks.Count;
                attackIndex.Add(attack.InternalName, i);
                attacks.Add(attack);
            }
            return i;
        }
        int PassiveIndexOf(string internalId)
        {
            var passive = internalId.InternalToStandardPassive(db);
            if (!passiveIndex.TryGetValue(passive.InternalName, out var i))
            {
                i = passives.Count;
                passiveIndex.Add(passive.InternalName, i);
                passives.Add(passive);
            }
            return i;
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
                // With isVariant, orders Pals like PalId (the search sorts by it).
                json.WriteNumber("dexNo", pal.Id?.PalDexNo ?? 0);
                json.WriteStartArray("attackLeveling");
                foreach (var entry in pal.InternalAttackLeveling)
                {
                    if (entry.AttackInternalId is null)
                        continue;
                    json.WriteStartArray();
                    json.WriteNumberValue(AttackIndexOf(entry.AttackInternalId));
                    json.WriteNumberValue(entry.Level);
                    json.WriteEndArray();
                }
                json.WriteEndArray();
                json.WriteStartArray("guaranteedPassives");
                foreach (var id in pal.GuaranteedPassivesInternalIds)
                {
                    if (id is not null)
                        json.WriteNumberValue(PassiveIndexOf(id));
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

            // Fewest breedings from each Pal to each other Pal (PalBreedingDB.MinBreedingSteps).
            json.WriteStartArray("minBreedingSteps");
            foreach (var from in pals)
            {
                var row = breedingDB.MinBreedingSteps.GetValueOrDefault(from);
                json.WriteStartArray();
                foreach (var to in pals)
                    json.WriteNumberValue(row?.GetValueOrDefault(to, PalBreedingDB.NotReachableBreedingSteps) ?? PalBreedingDB.NotReachableBreedingSteps);
                json.WriteEndArray();
            }
            json.WriteEndArray();

            json.WriteEndObject();
        }

        gameDataJson = buffer.WrittenSpan.ToArray();
        return new RustGameData(db, 0, pals, passives, attacks, passiveIndex, attackIndex);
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

    internal Pal PalAt(int index) => palList[index];

    internal PassiveSkill PassiveAt(int index) => passiveList[index];

    internal ActiveSkill AttackAt(int index) => attackList[index];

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

/// <summary>Enum spellings shared with crates/palcalc-solver/src/protocol.rs.</summary>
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

    public static PalGender ParseGender(string? name) => name switch
    {
        "male" => PalGender.MALE,
        "female" => PalGender.FEMALE,
        "wildcard" => PalGender.WILDCARD,
        "oppositeWildcard" => PalGender.OPPOSITE_WILDCARD,
        _ => throw new RustSolverException($"The Rust solver sent an unknown gender '{name}'."),
    };

    public static string Location(LocationType type) => type switch
    {
        LocationType.PlayerParty => "playerParty",
        LocationType.Palbox => "palbox",
        LocationType.Base => "base",
        LocationType.ViewingCage => "viewingCage",
        LocationType.Custom => "custom",
        LocationType.DimensionalPalStorage => "dimensionalPalStorage",
        LocationType.GlobalPalStorage => "globalPalStorage",
        _ => throw new ArgumentOutOfRangeException(nameof(type), type, null),
    };

    public static string CakePolicy(SpecialCakePolicy policy) => policy switch
    {
        SpecialCakePolicy.Never => "never",
        SpecialCakePolicy.AttackInheritanceOnly => "attackInheritanceOnly",
        SpecialCakePolicy.AttacksAndPassives => "attacksAndPassives",
        _ => throw new ArgumentOutOfRangeException(nameof(policy), policy, null),
    };
}
