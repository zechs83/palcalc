using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Owns the five screens. Load save keeps the pals and the game timers, Filters
/// chooses source pals and allowed parents, Target builds a PalSpecifier, Solve
/// runs BreedingSolver, and Breeding tree is the all-in-one workspace that
/// binds those same objects and draws the selected path.
/// Filters, Target, Solve, and Breeding tree stay hidden until a save loads, so
/// a new window only offers Load save.
/// </summary>
public sealed partial class MainWindowViewModel : ViewModelBase
{
    public const int LoadSaveTab = 0;
    public const int FiltersTab = 1;
    public const int TargetTab = 2;
    public const int SolveTab = 3;
    public const int BreedingTreeTab = 4;

    // Survives the HasSave=false that starts every load, so a reload doesn't hide
    // the other tabs for the whole time the read is running.
    private bool _showOtherTabs;

    public MainWindowViewModel(
        LoadSaveViewModel loadSave,
        TargetSelectionViewModel target,
        SolverResultsViewModel solve,
        PalDB? database = null,
        FiltersViewModel? filters = null)
    {
        ArgumentNullException.ThrowIfNull(loadSave);
        ArgumentNullException.ThrowIfNull(target);
        ArgumentNullException.ThrowIfNull(solve);

        LoadSave = loadSave;
        Target = target;
        Solve = solve;
        Filters = filters ?? solve.Filters;
        if (LoadSave.Filters is null)
            LoadSave.AttachFilters(Filters);
        BreedingTree = new BreedingTreeViewModel(loadSave, target, solve, database);

        LoadSave.PropertyChanged += OnLoadSaveChanged;
        Solve.OpenBreedingTreeRequested += (_, _) => ShowBreedingTree();
        _showOtherTabs = LoadSave.HasSave;
    }

    public LoadSaveViewModel LoadSave { get; }

    public FiltersViewModel Filters { get; }

    public TargetSelectionViewModel Target { get; }

    public SolverResultsViewModel Solve { get; }

    public BreedingTreeViewModel BreedingTree { get; }

    /// <summary>
    /// Whether Filters, Target, Solve, and Breeding tree are on screen. False until
    /// a save loads, and false again when a load fails and nothing is left loaded.
    /// </summary>
    public bool HasLoadedSave => _showOtherTabs;

    /// <summary>
    /// 0 is Load save, 1 is Filters, 2 is Target, 3 is Solve, 4 is Breeding tree.
    /// A hidden tab is never left selected.
    /// </summary>
    [ObservableProperty]
    public partial int SelectedTabIndex { get; set; }

    /// <summary>
    /// Selects the Breeding tree tab. Does nothing before a save has loaded,
    /// because that tab is not on screen yet.
    /// </summary>
    public void ShowBreedingTree()
    {
        if (!HasLoadedSave)
            return;

        SelectedTabIndex = BreedingTreeTab;
    }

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
