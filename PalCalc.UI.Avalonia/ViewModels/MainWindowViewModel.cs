namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Owns the two screens in the window. They don't share state yet: loading a save
/// doesn't change the breeding target, and the target doesn't need a save until a
/// later screen runs the solver.
/// </summary>
public sealed class MainWindowViewModel : ViewModelBase
{
    public MainWindowViewModel(LoadSaveViewModel loadSave, TargetSelectionViewModel target)
    {
        ArgumentNullException.ThrowIfNull(loadSave);
        ArgumentNullException.ThrowIfNull(target);

        LoadSave = loadSave;
        Target = target;
    }

    public LoadSaveViewModel LoadSave { get; }

    public TargetSelectionViewModel Target { get; }
}
