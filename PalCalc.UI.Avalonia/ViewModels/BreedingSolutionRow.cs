using PalCalc.Solver.PalReference;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One row in the results list. The strings are already formatted so the view
/// doesn't need converters, and <see cref="Effort"/> keeps the sort order testable.
/// <see cref="Reference"/> is the same object the Breeding tree draws, so the
/// list and the diagram stay on one plan.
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
}
