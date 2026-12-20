using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Owns the five screens. Load save keeps the pals and the game timers, Filters
/// chooses source pals and allowed parents, Target builds a PalSpecifier, Solve
/// runs BreedingSolver, and Breeding Dashboard &amp; Tree is the all-in-one workspace that
/// binds those same objects and draws the selected path.
/// Filters, Target, Solve, and Breeding Dashboard &amp; Tree stay hidden until a save loads, so
/// a new window only offers Load save. Each stepped tab can jump forward with
/// Next once that step is ready. Target Pals is the saved list the
/// Breeding Dashboard &amp; Tree sidebar shows.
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
        TargetPals = new TargetPalListViewModel(target, solve, database);
        BreedingTree = new BreedingTreeViewModel(loadSave, target, solve, database, TargetPals);

        LoadSave.PropertyChanged += OnLoadSaveChanged;
        Target.PropertyChanged += OnTargetChanged;
        Solve.PropertyChanged += OnSolveChanged;
        Filters.SettingsChanged += (_, _) => RefreshNextButtons();
        Solve.Settings.SettingsChanged += (_, _) => RefreshNextButtons();
        Solve.Surgery.SettingsChanged += (_, _) => Target.RefreshPassiveAvailability();
        Solve.OpenBreedingTreeRequested += (_, _) => ShowBreedingTree();
        Target.AttachAvailability(Filters, Solve.Surgery, Solve.Settings);
        _showOtherTabs = LoadSave.HasSave;
        RefreshNextButtons();
    }

    public LoadSaveViewModel LoadSave { get; }

    public FiltersViewModel Filters { get; }

    public TargetSelectionViewModel Target { get; }

    public SolverResultsViewModel Solve { get; }

    public BreedingTreeViewModel BreedingTree { get; }

    /// <summary>
    /// The dashboard's Target Pals list, saved between sessions. The editor
    /// itself (what the Target tab shows) is never saved, so each launch starts
    /// with an empty target and no card selected. Target and Solve stay the
    /// shared editors those cards load into.
    /// </summary>
    public TargetPalListViewModel TargetPals { get; }

    /// <summary>
    /// Whether Filters, Target, Solve, and Breeding Dashboard &amp; Tree are on screen. False until
    /// a save loads, and false again when a load fails and nothing is left loaded.
    /// </summary>
    public bool HasLoadedSave => _showOtherTabs;

    /// <summary>
    /// 0 is Load save, 1 is Filters, 2 is Target, 3 is Solve, 4 is Breeding Dashboard &amp; Tree.
    /// A hidden tab is never left selected.
    /// </summary>
    [ObservableProperty]
    public partial int SelectedTabIndex { get; set; }

    /// <summary>Load save shows Next: Filters once a save has loaded cleanly.</summary>
    [ObservableProperty]
    public partial bool ShowNextFromLoadSave { get; private set; }

    /// <summary>
    /// Filters shows Next: Target while the solver still has owned pals, or wild
    /// catches it is allowed to add.
    /// </summary>
    [ObservableProperty]
    public partial bool ShowNextFromFilters { get; private set; }

    /// <summary>Target shows Next: Solve once the specifier is valid.</summary>
    [ObservableProperty]
    public partial bool ShowNextFromTarget { get; private set; }

    /// <summary>Solve shows Next: Breeding Dashboard &amp; Tree once at least one path exists.</summary>
    [ObservableProperty]
    public partial bool ShowNextFromSolve { get; private set; }

    /// <summary>
    /// One Next button sits on the tab bar. On Solve it is only a red status
    /// until paths exist, then it hides. Hidden on Breeding Dashboard &amp; Tree.
    /// </summary>
    [ObservableProperty]
    public partial bool ShowNextButton { get; private set; }

    /// <summary>
    /// True when the current stepped tab can advance. False paints the button red
    /// and makes the click a no-op.
    /// </summary>
    [ObservableProperty]
    public partial bool NextButtonReady { get; private set; }

    /// <summary>
    /// Green label such as <c>Next: Filters</c>, or a red status such as
    /// <c>No Save Loaded</c>.
    /// </summary>
    [ObservableProperty]
    public partial string NextButtonLabel { get; private set; } = "";

    /// <summary>
    /// Selects the Breeding Dashboard &amp; Tree tab. Does nothing before a save has loaded,
    /// because that tab is not on screen yet.
    /// </summary>
    public void ShowBreedingTree()
    {
        if (!HasLoadedSave)
            return;

        SelectedTabIndex = BreedingTreeTab;
    }

    /// <summary>
    /// Runs once at launch, after remembered settings are restored. With "Start here
    /// next time" checked and a remembered save, it loads that save and opens the
    /// dashboard. A failed load stays on Load save, which shows the error.
    /// </summary>
    public async Task StartAsync()
    {
        if (!LoadSave.StartOnDashboard || string.IsNullOrWhiteSpace(LoadSave.SavePath))
            return;
        if (!LoadSave.LoadCommand.CanExecute(null))
            return;

        await LoadSave.LoadCommand.ExecuteAsync(null);
        if (LoadSave.HasSave)
            ShowBreedingTree();
    }

    /// <summary>
    /// Asks the user to confirm a reset. The window sets this to show a dialog; it
    /// returns true only when the user chose to reset. Left null, nothing resets.
    /// </summary>
    public Func<Task<bool>>? ConfirmResetAsync { get; set; }

    public const string ResetConfirmTitle = "Reset all settings?";

    public const string ResetConfirmMessage =
        "This puts Game Settings, the solver and surgery settings, Filters (containers, allowed Pals, and guild and player checks), and Start here next time back to their defaults.\n\n" +
        "Your Target Pals, their breeding paths, your Passive Skill Presets, and your recent saves are kept.";

    /// <summary>The reset button shows on Breeding Dashboard &amp; Tree, where Next would be.</summary>
    [ObservableProperty]
    public partial bool ShowResetSettings { get; private set; }

    /// <summary>
    /// Top-right button on the dashboard. Asks first; does nothing unless the user confirms.
    /// Unavailable while a search runs, because the settings are locked then.
    /// </summary>
    [RelayCommand(CanExecute = nameof(CanResetAllSettings))]
    private async Task ResetAllSettingsAsync()
    {
        if (ConfirmResetAsync is null || !await ConfirmResetAsync())
            return;

        ResetSettingsToDefaults();
    }

    private bool CanResetAllSettings() => !Solve.IsRunning;

    /// <summary>
    /// Puts every setting back to a new window's defaults.
    /// Target Pals, their solves, Passive Skill Presets, the Target editor, the loaded
    /// save, and the recent-saves list are not touched.
    /// The settings file is rewritten through the usual change events.
    /// </summary>
    public void ResetSettingsToDefaults()
    {
        var gameDefaults = new GameSettingsViewModel();
        var game = LoadSave.GameSettings;
        game.BreedingTimeSecondsText = gameDefaults.BreedingTimeSecondsText;
        game.MassiveEggIncubationMinutesText = gameDefaults.MassiveEggIncubationMinutesText;
        game.MultipleBreedingFarms = gameDefaults.MultipleBreedingFarms;
        game.PalboxTabWidthText = gameDefaults.PalboxTabWidthText;
        game.PalboxTabHeightText = gameDefaults.PalboxTabHeightText;

        var solverDefaults = new SolverSettingsViewModel();
        var solver = Solve.Settings;
        // Solver steps first: lowering breeding steps never bumps it, so the default sticks.
        solver.MaxSolverIterationsText = solverDefaults.MaxSolverIterationsText;
        solver.MaxBreedingStepsText = solverDefaults.MaxBreedingStepsText;
        solver.MaxWildPalsText = solverDefaults.MaxWildPalsText;
        solver.MaxThreadsText = solverDefaults.MaxThreadsText;
        solver.MaxEffortDaysText = solverDefaults.MaxEffortDaysText;
        solver.MaxInputIrrelevantPassivesText = solverDefaults.MaxInputIrrelevantPassivesText;
        solver.MaxBredIrrelevantPassivesText = solverDefaults.MaxBredIrrelevantPassivesText;
        solver.AllowSpecialCakesForPassives = solverDefaults.AllowSpecialCakesForPassives;
        solver.SolverIndex = solverDefaults.SolverIndex; // RUST-SOLVER

        var surgery = Solve.Surgery;
        surgery.UseGenderReversers = false;
        surgery.SkipSurgerySearch = false;
        surgery.MaxGoldCostText = "0";
        surgery.ResetToDefaultsCommand.Execute(null);

        Filters.ResetToDefaults();
        LoadSave.StartOnDashboard = false;
    }

    [RelayCommand]
    private void GoToFilters()
    {
        if (ShowNextFromLoadSave)
            SelectedTabIndex = FiltersTab;
    }

    [RelayCommand]
    private void GoToTarget()
    {
        if (ShowNextFromFilters)
            SelectedTabIndex = TargetTab;
    }

    [RelayCommand]
    private void GoToSolve()
    {
        if (ShowNextFromTarget)
            SelectedTabIndex = SolveTab;
    }

    [RelayCommand]
    private void GoToBreedingTree()
    {
        if (ShowNextFromSolve)
            SelectedTabIndex = BreedingTreeTab;
    }

    /// <summary>
    /// The Solve tab should scroll to Run Solver. Raised only when the red
    /// button says <c>Run Solver First</c>.
    /// </summary>
    public event EventHandler? ScrollSolveToRunRequested;

    /// <summary>
    /// Advances from the current stepped tab. A red click does nothing, except
    /// <c>Run Solver First</c>, which scrolls the Solve tab to the Run button.
    /// </summary>
    [RelayCommand]
    private void GoNext()
    {
        if (!ShowNextButton)
            return;

        if (!NextButtonReady)
        {
            if (SelectedTabIndex == SolveTab && NextButtonLabel == "Run Solver First")
                ScrollSolveToRunRequested?.Invoke(this, EventArgs.Empty);
            return;
        }

        SelectedTabIndex = SelectedTabIndex switch
        {
            LoadSaveTab => FiltersTab,
            FiltersTab => TargetTab,
            TargetTab => SolveTab,
            _ => SelectedTabIndex,
        };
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

        RefreshNextButtons();
    }

    private void OnTargetChanged(object? sender, PropertyChangedEventArgs args)
    {
        if (args.PropertyName is nameof(TargetSelectionViewModel.IsValid)
            or nameof(TargetSelectionViewModel.HasSpecies)
            or nameof(TargetSelectionViewModel.HasValidationMessage))
        {
            RefreshNextButtons();
        }
    }

    private void OnSolveChanged(object? sender, PropertyChangedEventArgs args)
    {
        if (args.PropertyName is nameof(SolverResultsViewModel.HasSolutions)
            or nameof(SolverResultsViewModel.IsRunning))
        {
            RefreshNextButtons();
        }

        if (args.PropertyName is nameof(SolverResultsViewModel.IsRunning))
            ResetAllSettingsCommand.NotifyCanExecuteChanged();
    }

    partial void OnSelectedTabIndexChanged(int value)
    {
        if (!HasLoadedSave && value != 0)
            SelectedTabIndex = 0;

        RefreshNextChrome();
    }

    private void RefreshNextButtons()
    {
        ShowNextFromLoadSave = HasLoadedSave;
        ShowNextFromFilters = HasLoadedSave && HasUsableSources();
        ShowNextFromTarget = HasLoadedSave && Target.IsValid;
        ShowNextFromSolve = HasLoadedSave && Solve.HasSolutions;
        RefreshNextChrome();
    }

    private void RefreshNextChrome()
    {
        // Solve only shows the red status until paths exist. After that its own green
        // View in Breeding Dashboard & Tree button under the steps is the way forward,
        // so there is no green Next there. The dashboard is the last tab.
        ShowResetSettings = HasLoadedSave && SelectedTabIndex == BreedingTreeTab;
        if (SelectedTabIndex == BreedingTreeTab || (SelectedTabIndex == SolveTab && ShowNextFromSolve))
        {
            ShowNextButton = false;
            NextButtonReady = false;
            NextButtonLabel = "";
            return;
        }

        ShowNextButton = true;
        (NextButtonReady, NextButtonLabel) = SelectedTabIndex switch
        {
            LoadSaveTab when ShowNextFromLoadSave => (true, "Next: Filters"),
            LoadSaveTab => (false, "No Save Loaded"),
            FiltersTab when ShowNextFromFilters => (true, "Next: Target"),
            FiltersTab => (false, "Select a Source"),
            TargetTab when ShowNextFromTarget => (true, "Next: Solve"),
            TargetTab when Target.HasSpecies && Target.HasValidationMessage => (false, "Fix Target Settings"),
            TargetTab => (false, "Choose a Target Pal"),
            SolveTab when Solve.IsRunning => (false, "Solver Running"),
            SolveTab => (false, "Run Solver First"),
            _ => (false, ""),
        };
    }

    /// <summary>
    /// Owned pals that survived the guild, player, and container filters, or
    /// wild catches the solver may still add. Zero of both means the search
    /// has nothing to start from.
    /// </summary>
    private bool HasUsableSources()
    {
        var players = Filters.Guilds.SelectMany(guild => guild.Players).ToList();
        // Global Palbox pals can stay in SourcePals even when every guild is
        // unchecked. Next still waits until the user picks a guild or player.
        var ownedReady = players.Count == 0
            ? Filters.SourcePals.Count > 0
            : players.Any(player => player.IsChecked) && Filters.SourcePals.Count > 0;
        if (ownedReady)
            return true;

        if (!Solve.Settings.TryReadLimits(out var limits, out _))
            return false;

        return limits.MaxWildPals > 0 && Filters.WildPals.AllowedPals.Count > 0;
    }
}
