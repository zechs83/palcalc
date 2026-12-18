using System.Globalization;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.BreedingTree;

/// <summary>
/// Location lines in the same words as the WPF breeding tree:
/// "Palbox, tab 2 at (1,1)", "A base, slot (1,1)", "Party, slot 1".
/// The Palbox tab uses the size from Load save, not the model default.
/// </summary>
public static class BreedingTreeLocation
{
    public static string Format(PalLocation? location, GameSettings? settings)
    {
        if (location is null)
            return "Unknown place";

        var grid = Usable(settings, location.Type) ?? Usable(GameSettings.Defaults, location.Type);
        return location.Type switch
        {
            LocationType.PlayerParty =>
                $"Party, slot {(location.Index + 1).ToString(CultureInfo.InvariantCulture)}",
            LocationType.Palbox => Tabbed("Palbox", grid, location),
            LocationType.DimensionalPalStorage => Tabbed("Dim. storage", grid, location),
            LocationType.GlobalPalStorage => Tabbed("Global palbox", grid, location),
            LocationType.Base => Slot("A base, slot", grid, location),
            LocationType.ViewingCage => Slot("Viewing cage at", grid, location),
            LocationType.Custom => string.IsNullOrWhiteSpace(location.ContainerId)
                ? "Custom container"
                : $"Custom container {location.ContainerId}",
            _ => location.Type.ToString(),
        };
    }

    private static string Tabbed(string label, GameSettings? grid, PalLocation location)
    {
        if (grid is null)
            return label;

        var coord = PalDisplayCoord.FromLocation(grid, location);
        var tab = coord.Tab?.ToString(CultureInfo.InvariantCulture) ?? "?";
        return $"{label}, tab {tab} at ({coord.X.ToString(CultureInfo.InvariantCulture)},{coord.Y.ToString(CultureInfo.InvariantCulture)})";
    }

    private static string Slot(string label, GameSettings? grid, PalLocation location)
    {
        if (grid is null)
            return label;

        var coord = PalDisplayCoord.FromLocation(grid, location);
        var pair = $"({coord.X.ToString(CultureInfo.InvariantCulture)},{coord.Y.ToString(CultureInfo.InvariantCulture)})";
        return label.EndsWith("at", StringComparison.Ordinal) ? $"{label} {pair}" : $"{label} {pair}";
    }

    private static GameSettings? Usable(GameSettings? settings, LocationType type)
    {
        if (settings?.LocationTypeGridWidths is null || settings.LocationTypeGridHeights is null)
            return null;
        if (!settings.LocationTypeGridWidths.TryGetValue(type, out var columns) || columns <= 0)
            return null;
        if (!settings.LocationTypeGridHeights.TryGetValue(type, out var rows))
            return null;
        if (rows is int height && height <= 0)
            return null;

        return settings;
    }
}
