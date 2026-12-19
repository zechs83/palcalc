namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// The Solve tab's last finished search for one Target Pal. Switching cards
/// puts these rows and the selected path back without running the solver again.
/// </summary>
public sealed class SolverSessionSnapshot
{
    public static SolverSessionSnapshot Empty { get; } = new();

    public IReadOnlyList<BreedingSolutionRow> Solutions { get; init; } = [];

    public BreedingSolutionRow? Selected { get; init; }

    public string OutcomeMessage { get; init; } = "";

    public bool HasOutcome { get; init; }

    public bool OutcomeIsError { get; init; }

    public string StatusMessage { get; init; } = "";

    public string ElapsedLabel { get; init; } = "";

    public double OverallProgress { get; init; }
}
