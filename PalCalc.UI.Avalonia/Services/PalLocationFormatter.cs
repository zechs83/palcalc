using PalCalc.Model;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Prints a pal's container the same way <see cref="PalLocation.ToString"/> does,
/// except the Palbox tab uses the width and height from the Load save screen.
/// The model method always reads <see cref="GameSettings.Defaults"/>, which would
/// ignore a modded tab size.
/// </summary>
public static class PalLocationFormatter
{
    public static string Format(PalLocation? location, GameSettings? settings)
    {
        if (location is null)
            return "Unknown";

        if (location.Type == LocationType.PlayerParty)
            return $"{location.Type} (Slot #{(location.Index + 1).ToString(System.Globalization.CultureInfo.InvariantCulture)})";

        var grid = UsableGrid(settings, location.Type) ?? UsableGrid(GameSettings.Defaults, location.Type);
        if (grid is null)
            return $"{location.Type} (Slot #{(location.Index + 1).ToString(System.Globalization.CultureInfo.InvariantCulture)})";

        var coord = PalDisplayCoord.FromLocation(grid, location);
        return $"{location.Type} ({coord})";
    }

    // FromLocation divides by the column count. A 0-wide tab would throw, so we
    // only hand it a grid that can actually place a slot.
    private static GameSettings? UsableGrid(GameSettings? settings, LocationType type)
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
