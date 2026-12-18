using PalCalc.Model;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Which surgery passives a new window allows. This copies the disposable-implant
/// list on <c>PalCalc.UI</c>'s <c>SerializableSolverSettings</c> (as of the 8/2026
/// list). Those passives need a crafted implant, and a fresh PalCalc install leaves
/// them unchecked even when their gold cost is 0. We keep the names here because
/// the Avalonia project does not reference the Windows-only WPF project.
/// </summary>
public static class SurgeryPassiveDefaults
{
    public const int MinGoldCost = 0;
    public const int MaxGoldCost = 1_000_000;

    public static readonly string[] BannedInternalNames =
    [
        "SwimSpeed_up_3", // King of the Waves
        "Vampire", // Vampiric
        "WorldTree_ATK", // Twin-Edged Holy Blade
        "MoveSpeed_up_3", // Swift
        "RideJumpCount_Increase2", // Sky Strider
        "WorldTree_DEF", // Sanctified Meat Shield
        "CraftSpeed_up3", // Remarkable Craftsmanship
        "PAL_FullStomach_Down_3", // Mastery of Fasting
        "MutationPal_Immortal", // Immortality
        "MutationPal_Mutant", // Idiosyncratic
        "WorldTree_Sanity", // Hermit Sage
        "MutationPal_ExplosionResist", // Heavily Armored
        "PAL_Sanity_Down_3", // Heart of the Immovable King
        "WorldTree_ATK_DEF", // God of Destruction
        "WorldTree_FullStomach", // World Tree's Bounty
        "Stamina_Up_3", // Eternal Engine
        "WorldTree_MoveSpeed", // Dimensional Leap
        "Deffence_up3", // Diamond Body
        "Demon's Hand", // Demon's Hand
        "MutationPal_Babysitter", // Babysitter
        "PAL_ALLAttack_up3", // Demon God
    ];

    // Built after the array so the names exist. OrdinalIgnoreCase matches how the WPF
    // settings compare internal names when a save spells one differently.
    private static readonly HashSet<string> Banned = new(BannedInternalNames, StringComparer.OrdinalIgnoreCase);

    public static bool IsAllowedByDefault(PassiveSkill? skill)
    {
        if (skill?.InternalName is not string name || name.Length == 0)
            return false;

        return !Banned.Contains(name);
    }

    /// <summary>
    /// Surgery passives in game-data order, skipping the implant defaults.
    /// A database with no passive list yields an empty sequence instead of throwing.
    /// </summary>
    public static IReadOnlyList<PassiveSkill> DefaultAllowed(PalDB db)
    {
        ArgumentNullException.ThrowIfNull(db);
        return Catalog(db).Where(IsAllowedByDefault).ToList();
    }

    public static IReadOnlyList<PassiveSkill> Catalog(PalDB db)
    {
        ArgumentNullException.ThrowIfNull(db);
        if (db.PassiveSkills is null)
            return [];

        return db.SurgeryPassiveSkills.Where(skill => skill is not null).ToList();
    }
}
