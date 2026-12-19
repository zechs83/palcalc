using System.Text.Json;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.PalReference.Properties;
using PalCalc.Solver.Utils;

namespace PalCalc.Solver.Rust;

/// <summary>
/// Rebuilds the Rust solver's result tree (<c>SolveResponse</c> in protocol.rs) into the
/// C# solver's <see cref="IPalReference"/> types, so screens can show them unchanged.
/// Phase 2 has only "owned" nodes.
/// </summary>
internal static class RustResultReader
{
    public static RustSolverResult Read(string json, BreedingSolverRequest request)
    {
        using var doc = JsonDocument.Parse(json);
        var root = doc.RootElement;
        var target = request.Target;
        var owned = request.Settings.OwnedPals;

        var results = new List<IPalReference>();
        foreach (var node in root.GetProperty("results").EnumerateArray())
            results.Add(ReadNode(node, target, owned, request.Settings.DB));

        return new RustSolverResult
        {
            Results = results,
            IsCanceled = root.GetProperty("isCanceled").GetBoolean(),
        };
    }

    private static IPalReference ReadNode(JsonElement node, PalSpecifier target, IReadOnlyList<PalInstance> owned, PalDB db)
    {
        var kind = node.GetProperty("kind").GetString();
        return kind switch
        {
            "owned" => Owned(owned[node.GetProperty("owned").GetInt32()], target, db),
            _ => throw new RustSolverException($"The Rust solver sent a result of an unknown kind '{kind}'."),
        };
    }

    /// <summary>
    /// The same <see cref="OwnedPalReference"/> the C# solver builds for an owned Pal
    /// (InitialPalBuilder.Build), minus level-up training, which Phase 3 adds.
    /// </summary>
    internal static OwnedPalReference Owned(PalInstance pal, PalSpecifier target, PalDB db)
    {
        static IV_Value MakeIV(int minValue, int value) =>
            new(IsRelevant: minValue != 0 && value >= minValue, Min: value, Max: value);

        AttackProfile profile = AttackProfile.Inactive;
        if (target.RequiredAttacks.Count > 0)
        {
            var learned = pal.AvailableActiveSkills(db).ToArray();
            profile = new AttackProfile(learned.Any(attack => !attack.CanInherit), AttackMask(target, learned));
        }

        return new OwnedPalReference(
            instance: pal,
            effectivePassives: pal.PassiveSkills.ToDedicatedPassives(target.DesiredPassives),
            effectiveIVs: new IV_Set
            {
                HP = MakeIV(target.IV_HP, pal.IV_HP),
                Attack = MakeIV(target.IV_Attack, pal.IV_Attack),
                Defense = MakeIV(target.IV_Defense, pal.IV_Defense),
            },
            attackProfile: profile);
    }

    /// <summary>Bit i is set when the Pal knows required attack i (C# AttackTargetContext.MaskOf).</summary>
    private static byte AttackMask(PalSpecifier target, IEnumerable<ActiveSkill> attacks)
    {
        byte mask = 0;
        foreach (var attack in attacks)
        {
            var index = target.RequiredAttacks.IndexOf(attack);
            if (index >= 0)
                mask |= (byte)(1 << index);
        }
        return mask;
    }
}
