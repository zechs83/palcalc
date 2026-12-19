using PalCalc.Solver.PalReference;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One row in the results list. The strings are already formatted so the view
/// doesn't need converters, and <see cref="Effort"/> keeps the sort order testable.
/// <see cref="Reference"/> is the same object the Breeding Dashboard &amp; Tree draws, so the
/// list and the diagram stay on one plan. The table columns on the all-in-one
/// Breeding Dashboard &amp; Tree tab read the same row: clock effort, step count, cake count,
/// passives, and source locations.
/// </summary>
public sealed class BreedingSolutionRow
{
    public required string TitleLine { get; init; }

    public required string EffortLabel { get; init; }

    public required string StepsLabel { get; init; }

    public required string WildLabel { get; init; }

    public required string PassivesLabel { get; init; }

    public required string IvsLabel { get; init; }

    public required string PathText { get; init; }

    public required IPalReference Reference { get; init; }

    // One string per line so the list template doesn't need Run bindings.
    // Those are easy to get wrong with compiled bindings, and a blank line
    // would hide the step count.
    public string MetaLine => $"{StepsLabel} · {WildLabel}";

    public string PassivesLine => $"Passives: {PassivesLabel}";

    public string IvsLine => $"IVs: {IvsLabel}";

    public TimeSpan Effort { get; init; }

    /// <summary>Effort as <c>hh:mm:ss</c> for the ranked-paths table.</summary>
    public string EffortClock => BreedingResultFormatter.FormatEffortClock(Effort);

    /// <summary>Breeding steps as a plain number for the ranked-paths table.</summary>
    public string StepsCount => BreedingResultFormatter.FormatSteps(Reference.NumTotalBreedingSteps);

    /// <summary>
    /// Expected eggs for the whole path. Owned pals and wild catches add none.
    /// </summary>
    public string CakesCount => BreedingResultFormatter.FormatCakes(Reference.NumTotalEggs);

    /// <summary>
    /// Where the source pals live, such as <c>1 in Palbox, 2 in Dim. Storage</c>.
    /// </summary>
    public string InputLocationsLabel => BreedingResultFormatter.FormatInputLocations(Reference);
}
