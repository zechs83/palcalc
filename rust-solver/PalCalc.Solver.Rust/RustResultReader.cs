using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.Utils;

namespace PalCalc.Solver.Rust;

/// <summary>
/// Rebuilds Rust result nodes (<c>ResultNode</c> in protocol.rs, see PROTOCOL.md) into the
/// C# solver's <see cref="IPalReference"/> types, built the same way the C# solver builds them,
/// so screens can show them unchanged.
/// </summary>
internal static class RustResultReader
{
    public static RustSolverResult Read(string json, BreedingSolverRequest request, RustGameData data)
    {
        using var doc = JsonDocument.Parse(json);
        var root = doc.RootElement;
        var target = request.Target;

        var results = new List<IPalReference>();
        foreach (var node in root.GetProperty("results").EnumerateArray())
            results.Add(ReadNode(node, target, request.Settings, data));

        return new RustSolverResult
        {
            Results = results,
            IsCanceled = root.GetProperty("isCanceled").GetBoolean(),
            RawJson = json,
        };
    }

    internal static IPalReference ReadNode(JsonElement node, PalSpecifier target, BreedingSolverSettings settings, RustGameData data)
    {
        var kind = node.GetProperty("kind").GetString();
        IPalReference reference = kind switch
        {
            "owned" => ReadOwned(node, target, settings),
            "compositeOwned" => new CompositeOwnedPalReference(
                ReadOwned(node.GetProperty("male"), target, settings),
                ReadOwned(node.GetProperty("female"), target, settings)),
            "wild" => ReadWild(node, settings, data),
            "bred" => ReadBred(node, target, settings, data),
            _ => throw new RustSolverException($"The Rust solver sent a result of an unknown kind '{kind}'."),
        };

        // A gender other than "either" is applied the way the C# solver does, so C#
        // works out the extra eggs or catches itself.
        return kind != "owned" && ReadGender(node) is PalGender gender
            ? reference.WithGuaranteedGender(settings.DB, gender, settings.UseGenderReversers)
            : reference;
    }

    private static PalGender? ReadGender(JsonElement node) =>
        node.TryGetProperty("gender", out var gender)
            ? ProtocolNames.ParseGender(gender.GetString())
            : null;

    /// <summary>
    /// The <see cref="BredPalReference"/> for a bred node, as the C# solver builds it:
    /// either gender first, with Rust's egg count; C# then works out the time.
    /// </summary>
    private static BredPalReference ReadBred(JsonElement node, PalSpecifier target, BreedingSolverSettings settings, RustGameData data)
    {
        var passives = node.GetProperty("passives").EnumerateArray()
            .Select(p => p.ValueKind == JsonValueKind.Null ? new RandomPassiveSkill() : data.PassiveAt(p.GetInt32()))
            .ToList();
        var ivs = node.GetProperty("ivs").EnumerateArray()
            .Select(iv => iv.EnumerateArray().Select(x => x.GetInt32()).ToArray())
            .Select(iv => new IV_Value(iv[0] != 0, iv[1], iv[2]))
            .ToArray();
        return new BredPalReference(
            settings.GameSettings,
            data.PalAt(node.GetProperty("pal").GetInt32()),
            PalGender.WILDCARD,
            ReadNode(node.GetProperty("parent1"), target, settings, data),
            ReadNode(node.GetProperty("parent2"), target, settings, data),
            avgRequiredBreedings: node.GetProperty("avgRequiredBreedings").GetInt32(),
            passives,
            new BreedingOutcome(BreedingMethod.Ordinary, node.GetProperty("passivesProbability").GetSingle()),
            new IV_Set(ivs[0], ivs[1], ivs[2]),
            node.GetProperty("ivsProbability").GetSingle(),
            AttackProfile.Inactive,
            materializedAttackInheritance: null,
            recordedSpecialCakes: null);
    }

    private static OwnedPalReference ReadOwned(JsonElement node, PalSpecifier target, BreedingSolverSettings settings)
    {
        var pal = settings.OwnedPals[node.GetProperty("owned").GetInt32()];
        return Owned(pal, target, ReadAttacks(node), ReadTraining(node));
    }

    /// <summary>
    /// The <see cref="OwnedPalReference"/> the C# solver builds for an owned Pal
    /// (InitialPalBuilder.Build): wanted passives kept, others "random"; exact IVs.
    /// </summary>
    internal static OwnedPalReference Owned(PalInstance pal, PalSpecifier target, AttackProfile attacks, LevelRequirements? training)
    {
        static IV_Value MakeIV(int minValue, int value) =>
            new(IsRelevant: minValue != 0 && value >= minValue, Min: value, Max: value);

        return new OwnedPalReference(
            instance: pal,
            effectivePassives: pal.PassiveSkills.ToDedicatedPassives(target.DesiredPassives),
            effectiveIVs: new IV_Set
            {
                HP = MakeIV(target.IV_HP, pal.IV_HP),
                Attack = MakeIV(target.IV_Attack, pal.IV_Attack),
                Defense = MakeIV(target.IV_Defense, pal.IV_Defense),
            },
            attackProfile: attacks,
            levelRequirements: training);
    }

    private static WildPalReference ReadWild(JsonElement node, BreedingSolverSettings settings, RustGameData data)
    {
        var pal = data.PalAt(node.GetProperty("pal").GetInt32());
        return new WildPalReference(
            pal,
            pal.GuaranteedPassiveSkills(settings.DB),
            node.GetProperty("randomPassives").GetInt32(),
            settings.DB.BreedingMechanics,
            ReadAttacks(node),
            ReadTraining(node));
    }

    /// <summary>Absent means attacks aren't part of the search (<see cref="AttackProfile.Inactive"/>).</summary>
    private static AttackProfile ReadAttacks(JsonElement node)
    {
        if (!node.TryGetProperty("attacks", out var attacks))
            return AttackProfile.Inactive;
        var masks = attacks.GetProperty("masks").EnumerateArray().Select(m => m.GetByte()).ToArray();
        return new AttackProfile(attacks.GetProperty("noop").GetBoolean(), masks);
    }

    private static LevelRequirements? ReadTraining(JsonElement node) =>
        node.TryGetProperty("training", out var t)
            ? new LevelRequirements(t.GetProperty("from").GetInt32(), t.GetProperty("to").GetInt32())
            : null;
}
