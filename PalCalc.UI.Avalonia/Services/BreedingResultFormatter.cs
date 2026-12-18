using System.Globalization;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.Utils;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Formats one solver result the way the ranked-paths table shows it: a clock
/// for effort, the breeding-step and cake counts, and a compact line of where
/// the source pals live.
/// </summary>
public static class BreedingResultFormatter
{
    /// <summary>
    /// Effort as <c>hh:mm:ss</c>, rounded to the nearest second. Hours can pass
    /// 24 because a long path is still one duration, not a time of day.
    /// </summary>
    public static string FormatEffortClock(TimeSpan effort)
    {
        var rounded = TimeSpan.FromSeconds(Math.Max(0, (int)Math.Round(effort.TotalSeconds)));
        var hours = (int)rounded.TotalHours;
        return string.Create(
            CultureInfo.InvariantCulture,
            $"{hours:00}:{rounded.Minutes:00}:{rounded.Seconds:00}");
    }

    public static string FormatSteps(int steps) =>
        Math.Max(0, steps).ToString(CultureInfo.InvariantCulture);

    /// <summary>
    /// Cakes are the eggs the whole path expects to breed. Owned pals, wild
    /// catches, and surgery add none; each bred child adds its own egg count
    /// plus both parents.
    /// </summary>
    public static string FormatCakes(int eggs) =>
        Math.Max(0, eggs).ToString(CultureInfo.InvariantCulture);

    /// <summary>
    /// Groups owned source pals by container, then adds a wild-catch count.
    /// Dimensional Pal Storage uses the short "Dim. Storage" label so the
    /// sidebar column stays readable.
    /// </summary>
    public static string FormatInputLocations(IPalReference pal)
    {
        ArgumentNullException.ThrowIfNull(pal);

        var parts = pal
            .AllReferences()
            .Where(reference => reference is OwnedPalReference or CompositeOwnedPalReference)
            .SelectMany(LocationsOf)
            .GroupBy(location => location.Type)
            .OrderBy(group => LocationOrder(group.Key))
            .Select(group =>
                $"{group.Count().ToString(CultureInfo.InvariantCulture)} in {ShortLocation(group.Key)}")
            .ToList();

        var wild = pal.AllReferences().Count(reference => reference is WildPalReference);
        if (wild > 0)
            parts.Add($"{wild.ToString(CultureInfo.InvariantCulture)} Wild");

        return parts.Count == 0 ? "none" : string.Join(", ", parts);
    }

    public static string FormatResultsHeader(int count) => count switch
    {
        1 => "1 Result",
        _ => $"{Math.Max(0, count).ToString(CultureInfo.InvariantCulture)} Results",
    };

    private static IEnumerable<PalLocation> LocationsOf(IPalReference reference) => reference switch
    {
        OwnedPalReference owned when owned.UnderlyingInstance?.Location is PalLocation location => [location],
        CompositeOwnedPalReference composite => CompositeLocations(composite),
        _ => [],
    };

    private static IEnumerable<PalLocation> CompositeLocations(CompositeOwnedPalReference composite)
    {
        if (composite.Male?.UnderlyingInstance?.Location is PalLocation male)
            yield return male;
        if (composite.Female?.UnderlyingInstance?.Location is PalLocation female)
            yield return female;
    }

    private static int LocationOrder(LocationType type) => type switch
    {
        LocationType.Palbox => 0,
        LocationType.DimensionalPalStorage => 1,
        LocationType.Base => 2,
        LocationType.ViewingCage => 3,
        LocationType.PlayerParty => 4,
        LocationType.GlobalPalStorage => 5,
        LocationType.Custom => 6,
        _ => 7,
    };

    private static string ShortLocation(LocationType type) => type switch
    {
        LocationType.Palbox => "Palbox",
        LocationType.DimensionalPalStorage => "Dim. Storage",
        LocationType.Base => "Base",
        LocationType.ViewingCage => "Viewing Cage",
        LocationType.PlayerParty => "Party",
        LocationType.GlobalPalStorage => "Global Palbox",
        LocationType.Custom => "(Custom)",
        _ => type.ToString(),
    };
}
