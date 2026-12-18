namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Owns the three screens. Load save keeps the pals and the game timers, Target builds
/// a PalSpecifier, and Solve runs BreedingSolver with both plus surgery and Gender Reversers.
/// </summary>
public sealed class MainWindowViewModel : ViewModelBase
{
    public MainWindowViewModel(
        LoadSaveViewModel loadSave,
        TargetSelectionViewModel target,
        SolverResultsViewModel solve)
    {
        ArgumentNullException.ThrowIfNull(loadSave);
        ArgumentNullException.ThrowIfNull(target);
        ArgumentNullException.ThrowIfNull(solve);

        LoadSave = loadSave;
        Target = target;
        Solve = solve;
    }

    public LoadSaveViewModel LoadSave { get; }

    public TargetSelectionViewModel Target { get; }

    public SolverResultsViewModel Solve { get; }
}
