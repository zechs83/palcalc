using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;
using PalCalc.Solver.PalReference;
using PalCalc.UI.Avalonia.BreedingTree;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// The all-in-one Breeding Dashboard &amp; Tree tab. It watches the Solve tab's selected path
/// and redraws that same pal, so the list and the diagram never disagree about
/// which plan is open. Target, Filters, solver knobs, and Run all bind the
/// same objects the stepped tabs use. Zoom and the scroll offset live here
/// too, so a test can fit the tree without a window. The view copies those
/// numbers onto the ScrollViewer.
/// </summary>
public partial class BreedingTreeViewModel : ViewModelBase
{
    private readonly LoadSaveViewModel _loadSave;
    private readonly TargetSelectionViewModel _target;
    private readonly SolverResultsViewModel _solve;
    private readonly PalDB? _database;
    private double _viewportWidth;
    private double _viewportHeight;
    private bool _needsFit = true;
    // Once the user zooms or pans, a later resize must not throw that away.
    // Opening the tab, changing path, and Reset view clear this and fit again.
    private bool _userAdjusted;

    public BreedingTreeViewModel(
        LoadSaveViewModel loadSave,
        TargetSelectionViewModel target,
        SolverResultsViewModel solve,
        PalDB? database = null,
        TargetPalListViewModel? targetPals = null)
    {
        ArgumentNullException.ThrowIfNull(loadSave);
        ArgumentNullException.ThrowIfNull(target);
        ArgumentNullException.ThrowIfNull(solve);

        _loadSave = loadSave;
        _target = target;
        _solve = solve;
        _database = database;
        // Tests that only build the tree still get a list wired to the same
        // Target and Solve objects. The window passes the shared list.
        TargetPals = targetPals ?? new TargetPalListViewModel(target, solve, database);

        _solve.PropertyChanged += OnSolveChanged;
        _solve.Solutions.CollectionChanged += OnSolutionsChanged;
        _loadSave.GameSettings.SettingsChanged += (_, _) => Rebuild();
        _target.PropertyChanged += OnTargetChanged;
        Rebuild();
    }

    /// <summary>
    /// Same target form as the Target tab. Editing species, passives, gender,
    /// or IVs here updates that tab immediately.
    /// </summary>
    public TargetSelectionViewModel Target => _target;

    /// <summary>
    /// Same solver, results, and Run/Pause/Cancel commands as the Solve tab.
    /// </summary>
    public SolverResultsViewModel Solve => _solve;

    /// <summary>
    /// Same guild, container, wild, and bred filters as the Filters tab.
    /// </summary>
    public FiltersViewModel Filters => _solve.Filters;

    /// <summary>
    /// Same breeding-step, wild-pal, cake, and thread knobs as the Solve tab.
    /// </summary>
    public SolverSettingsViewModel Settings => _solve.Settings;

    /// <summary>
    /// Same Gender Reverser and Surgery Table choices as the Solve tab.
    /// </summary>
    public SurgerySettingsViewModel Surgery => _solve.Surgery;

    /// <summary>
    /// Loaded save name and Game Settings for the left sidebar. The settings
    /// object is the same one Load save edits.
    /// </summary>
    public LoadSaveViewModel LoadSave => _loadSave;

    /// <summary>
    /// Breeding time, incubation, farms, and Palbox size. Same object as Load save.
    /// </summary>
    public GameSettingsViewModel GameSettings => _loadSave.GameSettings;

    /// <summary>
    /// In-session Target Pals cards. Selecting a card reloads that specifier
    /// and its last solve onto Target and Solve.
    /// </summary>
    public TargetPalListViewModel TargetPals { get; }

    /// <summary>
    /// Game Settings on the left sidebar starts collapsed so Target Pals stay in view.
    /// </summary>
    [ObservableProperty]
    public partial bool LeftGameSettingsExpanded { get; set; }

    public ObservableCollection<BreedingSolutionRow> Paths => _solve.Solutions;

    public BreedingSolutionRow? SelectedPath
    {
        get => _solve.SelectedSolution;
        set
        {
            if (ReferenceEquals(_solve.SelectedSolution, value))
                return;

            _solve.SelectedSolution = value;
        }
    }

    public string EmptyTitle => "No breeding path yet";

    public string EmptyMessage =>
        "Pick a Target Pal on the right and press Run. The fastest path opens here when the search finishes.";

    public bool HasPath => Nodes.Count > 0;

    public bool HasResults => Paths.Count > 0;

    public string ResultsHeader => BreedingResultFormatter.FormatResultsHeader(Paths.Count);

    public string ZoomLabel =>
        $"{Math.Round(Zoom * 100).ToString("0", CultureInfo.InvariantCulture)}%";

    /// <summary>Zoom pill text, including the "Zoom:" prefix the overlay shows.</summary>
    public string ZoomOverlayLabel => $"Zoom: {ZoomLabel}";

    [ObservableProperty]
    public partial IReadOnlyList<BreedingTreeNode> Nodes { get; private set; } = [];

    [ObservableProperty]
    public partial IReadOnlyList<BreedingTreeEdge> Edges { get; private set; } = [];

    [ObservableProperty]
    public partial double ContentWidth { get; private set; }

    [ObservableProperty]
    public partial double ContentHeight { get; private set; }

    [ObservableProperty]
    public partial string Summary { get; private set; } = "";

    [ObservableProperty]
    public partial double Zoom { get; private set; } = 1;

    /// <summary>Horizontal scroll offset. The view copies this onto the ScrollViewer.</summary>
    [ObservableProperty]
    public partial double ScrollX { get; private set; }

    /// <summary>Vertical scroll offset. The view copies this onto the ScrollViewer.</summary>
    [ObservableProperty]
    public partial double ScrollY { get; private set; }

    /// <summary>
    /// Last measured viewport. The centering grid uses it as a minimum size so a
    /// tree smaller than the tab sits in the middle instead of the corner.
    /// </summary>
    [ObservableProperty]
    public partial double ViewportWidth { get; private set; }

    [ObservableProperty]
    public partial double ViewportHeight { get; private set; }

    public void SetViewport(double width, double height)
    {
        // A hidden tab reports 0×0. Fitting then would zoom to nonsense, and the
        // tree would still be wrong when the real size arrives.
        if (width <= 1 || height <= 1)
            return;

        var changed = Math.Abs(width - _viewportWidth) > 0.5 || Math.Abs(height - _viewportHeight) > 0.5;
        _viewportWidth = width;
        _viewportHeight = height;
        ViewportWidth = width;
        ViewportHeight = height;
        if (!changed && !_needsFit)
            return;

        if (_needsFit || !_userAdjusted)
            ApplyFit();
        else
            Apply(Current.ClampTo(ContentWidth, ContentHeight, _viewportWidth, _viewportHeight));
    }

    public void SetScroll(double x, double y)
    {
        if (Math.Abs(x - ScrollX) < 0.5 && Math.Abs(y - ScrollY) < 0.5)
            return;

        ScrollX = x;
        ScrollY = y;
        _userAdjusted = true;
    }

    public void ZoomAt(double factor, double anchorX, double anchorY)
    {
        if (!HasPath || _viewportWidth <= 1 || _viewportHeight <= 1)
            return;

        Apply(Current.ZoomAt(factor, anchorX, anchorY, ContentWidth, ContentHeight, _viewportWidth, _viewportHeight));
        _userAdjusted = true;
        _needsFit = false;
    }

    public void PanBy(double deltaX, double deltaY)
    {
        if (!HasPath || _viewportWidth <= 1 || _viewportHeight <= 1)
            return;

        Apply(Current.Pan(deltaX, deltaY, ContentWidth, ContentHeight, _viewportWidth, _viewportHeight));
        _userAdjusted = true;
        _needsFit = false;
    }

    [RelayCommand(CanExecute = nameof(HasPath))]
    private void ResetView()
    {
        _userAdjusted = false;
        _needsFit = true;
        ApplyFit();
    }

    [RelayCommand(CanExecute = nameof(HasPath))]
    private void ZoomIn() => ZoomAt(1.15, _viewportWidth / 2, _viewportHeight / 2);

    [RelayCommand(CanExecute = nameof(HasPath))]
    private void ZoomOut() => ZoomAt(1 / 1.15, _viewportWidth / 2, _viewportHeight / 2);

    [RelayCommand(CanExecute = nameof(CanGoPrevious))]
    private void PreviousPath()
    {
        var index = SelectedIndex;
        if (index > 0)
            SelectedPath = Paths[index - 1];
    }

    [RelayCommand(CanExecute = nameof(CanGoNext))]
    private void NextPath()
    {
        var index = SelectedIndex;
        if (index >= 0 && index < Paths.Count - 1)
            SelectedPath = Paths[index + 1];
    }

    partial void OnZoomChanged(double value)
    {
        OnPropertyChanged(nameof(ZoomLabel));
        OnPropertyChanged(nameof(ZoomOverlayLabel));
    }

    private BreedingTreeViewState Current => new(Zoom, ScrollX, ScrollY);

    private int SelectedIndex => SelectedPath is null ? -1 : Paths.IndexOf(SelectedPath);

    private bool CanGoPrevious() => SelectedIndex > 0;

    private bool CanGoNext()
    {
        var index = SelectedIndex;
        return index >= 0 && index < Paths.Count - 1;
    }

    private void OnSolveChanged(object? sender, PropertyChangedEventArgs args)
    {
        if (args.PropertyName is not nameof(SolverResultsViewModel.SelectedSolution))
            return;

        OnPropertyChanged(nameof(SelectedPath));
        Rebuild();
    }

    private void OnSolutionsChanged(object? sender, NotifyCollectionChangedEventArgs args)
    {
        NotifyPathCommands();
        OnPropertyChanged(nameof(HasResults));
        OnPropertyChanged(nameof(ResultsHeader));
    }

    private void OnTargetChanged(object? sender, PropertyChangedEventArgs args)
    {
        // Passives only affect the highlight chips. Rebuilding the whole diagram
        // is cheap next to a solve, and it keeps a required-skill edit in sync.
        if (args.PropertyName is nameof(TargetSelectionViewModel.PalSpecifier))
            Rebuild();
    }

    private void Rebuild()
    {
        var row = _solve.SelectedSolution;
        if (row?.Reference is not IPalReference pal)
        {
            Nodes = [];
            Edges = [];
            ContentWidth = 0;
            ContentHeight = 0;
            Summary = "";
            _needsFit = true;
            _userAdjusted = false;
            Apply(BreedingTreeViewState.Identity);
            NotifyChrome();
            return;
        }

        var spec = _target.PalSpecifier;
        var layout = BreedingTreeLayoutBuilder.Build(
            pal,
            _loadSave.GameSettings.ToModel(),
            _database,
            spec?.RequiredPassives,
            spec?.OptionalPassives,
            ownerNames: _loadSave.OwnerNames,
            requiredAttacks: spec?.RequiredAttacks);

        Nodes = layout.Nodes;
        Edges = layout.Edges;
        ContentWidth = layout.Width;
        ContentHeight = layout.Height;
        Summary = Summarize(pal, layout);
        _needsFit = true;
        _userAdjusted = false;
        ApplyFit();
        NotifyChrome();
    }

    private void ApplyFit()
    {
        if (_viewportWidth <= 1 || _viewportHeight <= 1 || ContentWidth <= 0 || ContentHeight <= 0)
        {
            _needsFit = true;
            return;
        }

        Apply(BreedingTreeViewState.Fit(ContentWidth, ContentHeight, _viewportWidth, _viewportHeight));
        _needsFit = false;
    }

    private void Apply(BreedingTreeViewState state)
    {
        Zoom = state.Zoom;
        ScrollX = state.ScrollX;
        ScrollY = state.ScrollY;
    }

    private void NotifyChrome()
    {
        OnPropertyChanged(nameof(HasPath));
        NotifyPathCommands();
        ResetViewCommand?.NotifyCanExecuteChanged();
        ZoomInCommand?.NotifyCanExecuteChanged();
        ZoomOutCommand?.NotifyCanExecuteChanged();
    }

    private void NotifyPathCommands()
    {
        PreviousPathCommand?.NotifyCanExecuteChanged();
        NextPathCommand?.NotifyCanExecuteChanged();
    }

    private static string Summarize(IPalReference pal, BreedingTreeLayout layout)
    {
        var parts = new List<string>
        {
            BreedingPathFormatter.FormatTotalEffort(pal.BreedingEffort, pal.NumTotalBreedingSteps),
            BreedingPathFormatter.FormatSteps(pal.NumTotalBreedingSteps),
            BreedingPathFormatter.FormatWildPals(pal.NumTotalWildPals),
        };

        var surgeries = layout.Nodes.Count(node => node.Source == BreedingTreeSource.Surgery);
        if (surgeries > 0)
            parts.Add(pal.TotalCost > 0 ? BreedingPathFormatter.FormatGold(pal.TotalCost) : "no gold");

        var reversers = layout.Nodes.Count(node => node.UsesGenderReverser);
        if (reversers == 1)
            parts.Add("1 Gender Reverser");
        else if (reversers > 1)
            parts.Add($"{reversers.ToString(CultureInfo.InvariantCulture)} Gender Reversers");

        return string.Join(" · ", parts);
    }
}
