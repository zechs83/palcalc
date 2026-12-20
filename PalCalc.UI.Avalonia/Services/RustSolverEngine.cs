// RUST-SOLVER: this whole file. It lets searches run in the Rust solver (rust-solver/),
// with the C# solver as the fallback. Delete it with that folder (see rust-solver/README.md).
using PalCalc.Solver;
using PalCalc.Solver.Processing;
using PalCalc.Solver.Rust;
using Serilog;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>The Rust solver, used through the same interface as the C# one.</summary>
public sealed class RustSolverEngine : IBreedingSolverEngine
{
    private static readonly Lazy<string?> UnavailableReasonCache = new(() =>
        RustSolverLibrary.TryLoad(out _, out var error) ? null : error);

    /// <summary>
    /// Why the Rust solver library can't be used on this computer, or <c>null</c> when it
    /// loads. Checked once per run of the app.
    /// </summary>
    public static string? UnavailableReason => UnavailableReasonCache.Value;

    public SolverRunResult Solve(
        BreedingSolverRequest request,
        SolverStateController controller,
        Action<SolverStatus> onStatus)
    {
        ArgumentNullException.ThrowIfNull(request);
        ArgumentNullException.ThrowIfNull(controller);
        ArgumentNullException.ThrowIfNull(onStatus);

        var solver = new RustBreedingSolver
        {
            // Same cadence as the C# solver's updates.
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

/// <summary>
/// Runs each search in the solver picked in the settings. The Rust solver is the default;
/// if its library can't be loaded, or a search fails in it, that search runs in the C#
/// solver instead and the result carries a <see cref="SolverRunResult.Notice"/> saying so.
/// </summary>
public sealed class SelectableSolverEngine : IBreedingSolverEngine
{
    private static readonly ILogger Logger = Log.ForContext<SelectableSolverEngine>();

    private readonly Func<bool> _useRust;
    private readonly IBreedingSolverEngine _rust;
    private readonly IBreedingSolverEngine _csharp;
    private readonly Func<string?> _rustUnavailableReason;

    /// <param name="useRust">Read at the start of each search.</param>
    /// <param name="rust">The Rust solver; tests pass a stand-in.</param>
    /// <param name="csharp">The C# solver; tests pass a stand-in.</param>
    /// <param name="rustUnavailableReason">Why Rust can't be used, or <c>null</c>; tests pass a stand-in.</param>
    public SelectableSolverEngine(
        Func<bool> useRust,
        IBreedingSolverEngine? rust = null,
        IBreedingSolverEngine? csharp = null,
        Func<string?>? rustUnavailableReason = null)
    {
        ArgumentNullException.ThrowIfNull(useRust);
        _useRust = useRust;
        _rust = rust ?? new RustSolverEngine();
        _csharp = csharp ?? new BreedingSolverEngine();
        _rustUnavailableReason = rustUnavailableReason ?? (() => RustSolverEngine.UnavailableReason);
    }

    public const string UnavailableNotice =
        "This search used the C# solver because the Rust solver couldn't be loaded on this computer. Details are in data/log.txt.";

    public const string FailedNotice =
        "The Rust solver hit an error, so this search ran again in the C# solver. Details are in data/log.txt.";

    public SolverRunResult Solve(
        BreedingSolverRequest request,
        SolverStateController controller,
        Action<SolverStatus> onStatus)
    {
        if (!_useRust())
            return _csharp.Solve(request, controller, onStatus);

        if (_rustUnavailableReason() is { } reason)
        {
            Logger.Warning("Using the C# solver: {Reason}", reason);
            return WithNotice(_csharp.Solve(request, controller, onStatus), UnavailableNotice);
        }

        try
        {
            return _rust.Solve(request, controller, onStatus);
        }
        catch (Exception ex) when (ex is not OperationCanceledException)
        {
            Logger.Error(ex, "The Rust solver failed; running the search again in the C# solver");
            if (controller.CancellationToken.IsCancellationRequested)
                return SolverRunResult.Canceled;
            return WithNotice(_csharp.Solve(request, controller, onStatus), FailedNotice);
        }
    }

    private static SolverRunResult WithNotice(SolverRunResult result, string notice) => new()
    {
        Results = result.Results,
        IsCanceled = result.IsCanceled,
        Notice = notice,
    };
}
