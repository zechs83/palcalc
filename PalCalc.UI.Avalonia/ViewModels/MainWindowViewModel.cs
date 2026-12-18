using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Owns the three screens. Load save keeps the pals and the game timers, Target builds
/// a PalSpecifier, and Solve runs BreedingSolver with both plus surgery and Gender Reversers.
/// Target and Solve stay hidden until a save loads, so a new window only offers Load save.
/// </summary>
public sealed partial class MainWindowViewModel : ViewModelBase
{
    // Survives the HasSave=false that starts every load, so a reload doesn't hide
    // Target and Solve for the whole time the read is running.
    private bool _showOtherTabs;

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

        LoadSave.PropertyChanged += OnLoadSaveChanged;
        _showOtherTabs = LoadSave.HasSave;
    }

    public LoadSaveViewModel LoadSave { get; }

    public TargetSelectionViewModel Target { get; }

    public SolverResultsViewModel Solve { get; }

    /// <summary>
    /// Whether Target and Solve are on screen. False until a save loads, and false
    /// again when a load fails and nothing is left loaded.
    /// </summary>
    public bool HasLoadedSave => _showOtherTabs;

    /// <summary>
    /// 0 is Load save, 1 is Target, 2 is Solve. A hidden tab is never left selected.
    /// </summary>
    [ObservableProperty]
    public partial int SelectedTabIndex { get; set; }

    private void OnLoadSaveChanged(object? sender, PropertyChangedEventArgs args)
    {
        if (args.PropertyName is not (nameof(LoadSaveViewModel.HasSave) or nameof(LoadSaveViewModel.IsLoading)))
            return;

        // HasSave drops at the start of a load, before the read finishes. Keep the
        // other tabs up through that gap when a save was already showing.
        var show = LoadSave.HasSave || (LoadSave.IsLoading && _showOtherTabs);
        if (show != _showOtherTabs)
        {
            _showOtherTabs = show;
            OnPropertyChanged(nameof(HasLoadedSave));
        }

        // A failed first load, or a failed reload that cleared the save, must not
        // leave the window sitting on a tab that just disappeared.
        if (!_showOtherTabs && SelectedTabIndex != 0)
            SelectedTabIndex = 0;
    }

    partial void OnSelectedTabIndexChanged(int value)
    {
        if (!HasLoadedSave && value != 0)
            SelectedTabIndex = 0;
    }
}
