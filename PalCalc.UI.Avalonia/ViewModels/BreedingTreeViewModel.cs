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
/// The Breeding tree tab. It watches the Solve tab's selected path and redraws
/// that same pal, so the list and the diagram never disagree about which plan
/// is open. Pan and zoom live here too, so a test can fit the tree without a window.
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

    public BreedingTreeViewModel(
        LoadSaveViewModel loadSave,
        TargetSelectionViewModel target,
        SolverResultsViewModel solve,
        PalDB? database = null)
    {
        ArgumentNullException.ThrowIfNull(loadSave);
        ArgumentNullException.ThrowIfNull(target);
        ArgumentNullException.ThrowIfNull(solve);

        _loadSave = loadSave;
        _target = target;
        _solve = solve;
        _database = database;

        _solve.PropertyChanged += OnSolveChanged;
        _solve.Solutions.CollectionChanged += OnSolutionsChanged;
        _loadSave.GameSettings.SettingsChanged += (_, _) => Rebuild();
        _target.PropertyChanged += OnTargetChanged;
        Rebuild();
    }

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
        "Run the solver on the Solve tab and select a path. Open in Breeding tree on that tab switches straight to this drawing.";

    public bool HasPath => Nodes.Count > 0;

    public string ZoomLabel =>
        $"{Math.Round(Zoom * 100).ToString("0", CultureInfo.InvariantCulture)}%";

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

    [ObservableProperty]
    public partial double OffsetX { get; private set; }

    [ObservableProperty]
    public partial double OffsetY { get; private set; }

    public void SetViewport(double width, double height)
    {
        if (width <= 1 || height <= 1)
            return;

        _viewportWidth = width;
        _viewportHeight = height;
        if (_needsFit)
            ApplyFit();
    }

    public void ZoomAt(double factor, double anchorX, double anchorY)
    {
        if (!HasPath)
            return;

        Apply(Current.ZoomAt(factor, anchorX, anchorY));
    }

    public void PanBy(double deltaX, double deltaY)
    {
        if (!HasPath)
            return;

        Apply(Current.Pan(deltaX, deltaY));
    }

    [RelayCommand(CanExecute = nameof(HasPath))]
    private void ResetView()
    {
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

    partial void OnZoomChanged(double value) => OnPropertyChanged(nameof(ZoomLabel));

    private BreedingTreeViewState Current => new(Zoom, OffsetX, OffsetY);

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

    private void OnSolutionsChanged(object? sender, NotifyCollectionChangedEventArgs args) =>
        NotifyPathCommands();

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
            spec?.OptionalPassives);

        Nodes = layout.Nodes;
        Edges = layout.Edges;
        ContentWidth = layout.Width;
        ContentHeight = layout.Height;
        Summary = Summarize(pal, layout);
        _needsFit = true;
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
        OffsetX = state.OffsetX;
        OffsetY = state.OffsetY;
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
