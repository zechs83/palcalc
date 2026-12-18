using PalCalc.Model;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Wild and bred parent defaults from a new WPF PalCalc window.
/// Flower Gumoss and Gold Chikipi stay off as wild catches because a normal
/// save can't find them. Every breedable pal starts allowed as a bred parent.
/// </summary>
public static class PalAllowDefaults
{
    // Same InternalNames as PalCalc.UI SerializableSolverSettings.BannedWildPalInternalNames.
    public static readonly string[] BannedWildInternalNames =
    [
        "PlantSlime_Flower",
        "ChickenPal_Gold",
    ];

    public static IReadOnlyList<Pal> Catalog(PalDB db)
    {
        ArgumentNullException.ThrowIfNull(db);
        if (db.PalsById is null)
            return [];

        return db.Pals
            .Where(pal => pal is not null)
            .OrderBy(pal => pal.Id?.PalDexNo ?? int.MaxValue)
            .ThenBy(pal => pal.Id?.IsVariant == true ? 1 : 0)
            .ThenBy(pal => pal.Name ?? pal.InternalName ?? "", StringComparer.OrdinalIgnoreCase)
            .ToList();
    }

    public static bool IsWildAllowedByDefault(Pal pal)
    {
        ArgumentNullException.ThrowIfNull(pal);
        if (string.IsNullOrWhiteSpace(pal.InternalName))
            return true;

        return !BannedWildInternalNames.Contains(pal.InternalName, StringComparer.OrdinalIgnoreCase);
    }

    public static bool IsBredAllowedByDefault(Pal pal)
    {
        ArgumentNullException.ThrowIfNull(pal);
        return true;
    }

    /// <summary>
    /// Flower Gumoss and Gold Chikipi share the English names Gumoss and Chikipi.
    /// The checklist uses this so a beginner can tell the banned variants apart.
    /// </summary>
    public static string VariantHint(Pal pal)
    {
        ArgumentNullException.ThrowIfNull(pal);
        return pal.InternalName switch
        {
            "PlantSlime_Flower" => "Flower Gumoss",
            "ChickenPal_Gold" => "Gold Chikipi",
            _ => "",
        };
    }
}
