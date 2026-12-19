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
        };
    }

    internal static IPalReference ReadNode(JsonElement node, PalSpecifier target, BreedingSolverSettings settings, RustGameData data)
    {
        var kind = node.GetProperty("kind").GetString();
        return kind switch
        {
            "owned" => ReadOwned(node, target, settings),
            "compositeOwned" => new CompositeOwnedPalReference(
                ReadOwned(node.GetProperty("male"), target, settings),
                ReadOwned(node.GetProperty("female"), target, settings)),
            "wild" => ReadWild(node, settings, data),
            _ => throw new RustSolverException($"The Rust solver sent a result of an unknown kind '{kind}'."),
        };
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
