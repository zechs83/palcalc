using PalCalc.Solver;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.Processing;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// One finished search. Partial results are kept on <see cref="Results"/> even when
/// <see cref="IsCanceled"/> is set; the view model decides whether to show them.
/// </summary>
public sealed class SolverRunResult
{
    public static SolverRunResult Canceled { get; } = new()
    {
        Results = [],
        IsCanceled = true,
    };

    public required IReadOnlyList<IPalReference> Results { get; init; }

    public required bool IsCanceled { get; init; }

    // RUST-SOLVER: set when the search ran in another solver than the one picked
    // (see SelectableSolverEngine). Remove with the C# bridge (see rust/README.md).
    /// <summary>A sentence to show beside the outcome, or <c>null</c>.</summary>
    public string? Notice { get; init; }
}

/// <summary>
/// Runs one breeding search. Implementations may call <paramref name="onStatus"/>
/// on a background thread.
/// </summary>
public interface IBreedingSolverEngine
{
    SolverRunResult Solve(
        BreedingSolverRequest request,
        SolverStateController controller,
        Action<SolverStatus> onStatus);
}

/// <summary>
/// The real <see cref="BreedingSolver"/>. Pause and cancel go through
/// <see cref="SolverStateController"/>, which the breeding loop checks between batches.
/// </summary>
public sealed class BreedingSolverEngine : IBreedingSolverEngine
{
    public SolverRunResult Solve(
        BreedingSolverRequest request,
        SolverStateController controller,
        Action<SolverStatus> onStatus)
    {
        ArgumentNullException.ThrowIfNull(request);
        ArgumentNullException.ThrowIfNull(controller);
        ArgumentNullException.ThrowIfNull(onStatus);

        var solver = new BreedingSolver
        {
            // Same cadence as the WPF solver job: often enough to feel live,
            // not so often that the window spends its time redrawing.
            StatusUpdateInterval = TimeSpan.FromMilliseconds(100),
        };
        solver.StatusUpdated += onStatus;

        var result = solver.Solve(request, controller);
        return new SolverRunResult
        {
            Results = result.Results,
            IsCanceled = result.IsCanceled,
        };
    }
}
