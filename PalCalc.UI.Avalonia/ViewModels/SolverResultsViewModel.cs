using System.Collections.ObjectModel;
using System.Diagnostics;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.PalReference;
using PalCalc.Solver.Processing;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Runs <see cref="BreedingSolver"/> against the loaded save, the current target,
/// the Load save tab's <see cref="GameSettingsViewModel"/>, <see cref="Filters"/>,
/// <see cref="Settings"/>, and <see cref="Surgery"/>.
/// The search itself never runs on the UI thread. View in Breeding Dashboard &amp; Tree asks the
/// window to show the diagram for <see cref="SelectedSolution"/>.
/// </summary>
public partial class SolverResultsViewModel : ViewModelBase
{
    // Caps keep a typo like "99" from starting a search the window can't finish.
    // The defaults underneath them match a new WPF window plus the CLI's 7-day cap.
    public const int MinBreedingSteps = SolverSettingsViewModel.MinBreedingSteps;
    public const int MaxBreedingStepsLimit = SolverSettingsViewModel.MaxBreedingStepsLimit;
    public const int MinWildPals = SolverSettingsViewModel.MinWildPals;
    public const int MaxWildPalsLimit = SolverSettingsViewModel.MaxWildPalsLimit;
    public const int MinEffortDays = SolverSettingsViewModel.MinEffortDays;
    public const int MaxEffortDaysLimit = SolverSettingsViewModel.MaxEffortDaysLimit;

    // The solver can return hundreds of near-duplicates. The list stays readable
    // if we keep the fastest ones; the outcome text says when some were hidden.
    public const int MaxDisplayedSolutions = 40;

    private readonly LoadSaveViewModel _loadSave;
    private readonly TargetSelectionViewModel _target;
    private readonly PalDB _db;
    private readonly IBreedingSolverEngine _engine;
    private readonly IUiThread _ui;

    private SolverSearchLimits _limits;
    private GameSettings _runSettings = new();
    private CancellationTokenSource? _cts;
    private SolverStateController? _controller;
    private int _runId;
    private bool _acceptStatus;
    private bool _ready;
    private string _capturedSave = "";
    private string _capturedTarget = "";
    private string _capturedSettings = "";
    private Stopwatch? _runClock;
    private Timer? _elapsedTimer;

    public SolverResultsViewModel(
        LoadSaveViewModel loadSave,
        TargetSelectionViewModel target,
        PalDB db,
        IBreedingSolverEngine? engine = null,
        IUiThread? uiThread = null,
        FiltersViewModel? filters = null,
        SolverSettingsViewModel? settings = null)
    {
        ArgumentNullException.ThrowIfNull(loadSave);
        ArgumentNullException.ThrowIfNull(target);
        ArgumentNullException.ThrowIfNull(db);

        _loadSave = loadSave;
        _target = target;
        _db = db;
        _engine = engine ?? new BreedingSolverEngine();
        _ui = uiThread ?? new AvaloniaUiThread();
        // Tests that only build Solve still get a Filters object wired to the same save.
        Filters = filters ?? loadSave.Filters ?? new FiltersViewModel(loadSave, db);
        if (loadSave.Filters is null)
            loadSave.AttachFilters(Filters);
        Settings = settings ?? new SolverSettingsViewModel();
        ProcessorCount = Settings.ProcessorCount;
        Surgery = new SurgerySettingsViewModel(db);

        _loadSave.PropertyChanged += (_, args) =>
        {
            if (args.PropertyName is nameof(LoadSaveViewModel.HasSave)
                or nameof(LoadSaveViewModel.PalCount)
                or nameof(LoadSaveViewModel.WorldName)
                or nameof(LoadSaveViewModel.Pals))
                RefreshInputs();
        };
        _target.PropertyChanged += (_, args) =>
        {
            // Emptying the Pal box or Reset Target drops HasSpecies. Clear the
            // last search immediately so Solve and Breeding Dashboard & Tree never keep a
            // path that belonged to the previous pal.
            if (args.PropertyName is nameof(TargetSelectionViewModel.HasSpecies) && !_target.HasSpecies)
                ClearBecauseTargetWasCleared();

            if (args.PropertyName is nameof(TargetSelectionViewModel.IsValid)
                or nameof(TargetSelectionViewModel.Summary)
                or nameof(TargetSelectionViewModel.PalSpecifier)
                or nameof(TargetSelectionViewModel.HasSpecies))
                RefreshInputs();
        };
        _loadSave.GameSettings.SettingsChanged += (_, _) => OnOutsideSettingsChanged();
        Surgery.SettingsChanged += (_, _) => OnOutsideSettingsChanged();
        Filters.SettingsChanged += (_, _) => OnOutsideSettingsChanged();
        Settings.SettingsChanged += (_, _) => OnOutsideSettingsChanged();
        Settings.PropertyChanged += (_, args) =>
        {
            if (args.PropertyName is nameof(SolverSettingsViewModel.MaxBreedingStepsText)
                or nameof(SolverSettingsViewModel.MaxWildPalsText)
                or nameof(SolverSettingsViewModel.MaxSolverIterationsText)
                or nameof(SolverSettingsViewModel.MaxThreadsText)
                or nameof(SolverSettingsViewModel.MaxEffortDaysText)
                or nameof(SolverSettingsViewModel.MaxInputIrrelevantPassivesText)
                or nameof(SolverSettingsViewModel.MaxBredIrrelevantPassivesText)
                or nameof(SolverSettingsViewModel.AllowSpecialCakesForPassives)
                or nameof(SolverSettingsViewModel.SolverIndex) // RUST-SOLVER
                or nameof(SolverSettingsViewModel.SettingsAreValid)
                or nameof(SolverSettingsViewModel.SettingsHelp))
            {
                OnPropertyChanged(args.PropertyName);
                OnPropertyChanged(nameof(SettingsAreValid));
                OnPropertyChanged(nameof(SettingsHelp));
            }
        };

        // Property initializers can run the text setters before this body, and those
        // setters would refresh commands that don't exist yet. Recompute once we're ready.
        _ready = true;
        RefreshTimeAssumption();
        RecomputeSettings();
        RefreshInputs();
    }

    /// <summary>
    /// Player, container, and allowed-parent filters. Solve reads
    /// <see cref="FiltersViewModel.SourcePals"/> instead of every pal in the save.
    /// </summary>
    public FiltersViewModel Filters { get; }

    /// <summary>
    /// Breeding-step, wild-pal, thread, cake, and irrelevant-passive knobs.
    /// The Solve tab and the Breeding Dashboard &amp; Tree workspace bind this same object.
    /// </summary>
    public SolverSettingsViewModel Settings { get; }

    /// <summary>
    /// Surgery Table and Gender Reverser choices. Editing is turned off for the whole
    /// group while a search is running or paused, same as the step and thread boxes.
    /// </summary>
    public SurgerySettingsViewModel Surgery { get; }

    public int ProcessorCount { get; }

    public ObservableCollection<BreedingSolutionRow> Solutions { get; } = [];

    [ObservableProperty]
    public partial string TimeAssumption { get; private set; } = "";

    // These forward to Settings so existing tests and the Solve tab can keep the old names.
    public string MaxBreedingStepsText
    {
        get => Settings.MaxBreedingStepsText;
        set => Settings.MaxBreedingStepsText = value;
    }

    public string MaxWildPalsText
    {
        get => Settings.MaxWildPalsText;
        set => Settings.MaxWildPalsText = value;
    }

    public string MaxSolverIterationsText
    {
        get => Settings.MaxSolverIterationsText;
        set => Settings.MaxSolverIterationsText = value;
    }

    public string MaxThreadsText
    {
        get => Settings.MaxThreadsText;
        set => Settings.MaxThreadsText = value;
    }

    public string MaxEffortDaysText
    {
        get => Settings.MaxEffortDaysText;
        set => Settings.MaxEffortDaysText = value;
    }

    public string MaxInputIrrelevantPassivesText
    {
        get => Settings.MaxInputIrrelevantPassivesText;
        set => Settings.MaxInputIrrelevantPassivesText = value;
    }

    public string MaxBredIrrelevantPassivesText
    {
        get => Settings.MaxBredIrrelevantPassivesText;
        set => Settings.MaxBredIrrelevantPassivesText = value;
    }

    public bool AllowSpecialCakesForPassives
    {
        get => Settings.AllowSpecialCakesForPassives;
        set => Settings.AllowSpecialCakesForPassives = value;
    }

    [ObservableProperty]
    public partial string SaveSummary { get; private set; } = "";

    [ObservableProperty]
    public partial string TargetSummary { get; private set; } = "";

    [ObservableProperty]
    public partial string Readiness { get; private set; } = "";

    [ObservableProperty]
    public partial string SettingsHelp { get; private set; } = "";

    [ObservableProperty]
    public partial bool SettingsAreValid { get; private set; } = true;

    [ObservableProperty]
    public partial string RunningNote { get; private set; } = "";

    [ObservableProperty]
    public partial bool HasRunningNote { get; private set; }

    [ObservableProperty]
    public partial bool IsRunning { get; private set; }

    [ObservableProperty]
    public partial bool IsPaused { get; private set; }

    [ObservableProperty]
    public partial string StatusMessage { get; private set; } = "";

    /// <summary>
    /// Clock time since this search started, as <c>hh:mm:ss</c>. Empty until
    /// the first Run, then it keeps the last duration after the search ends.
    /// </summary>
    [ObservableProperty]
    public partial string ElapsedLabel { get; private set; } = "";

    [ObservableProperty]
    public partial string StepDetail { get; private set; } = "";

    [ObservableProperty]
    public partial double OverallProgress { get; private set; }

    [ObservableProperty]
    public partial double StepProgress { get; private set; }

    [ObservableProperty]
    public partial bool ShowStepProgress { get; private set; }

    [ObservableProperty]
    public partial string OutcomeMessage { get; private set; } = "";

    [ObservableProperty]
    public partial bool HasOutcome { get; private set; }

    [ObservableProperty]
    public partial bool OutcomeIsError { get; private set; }

    [ObservableProperty]
    public partial BreedingSolutionRow? SelectedSolution { get; set; }

    public bool CanEditSettings => !IsRunning;

    /// <summary>
    /// True when Run can start a search. The Solve and Breeding Dashboard &amp; Tree Run buttons
    /// paint green from this, and stay on the default look when it is false.
    /// </summary>
    public bool CanRunSolver => CanRun();

    public bool HasSolutions => Solutions.Count > 0;

    public bool HasSelection => SelectedSolution is not null;

    /// <summary>Run stays on the toolbar; Pause replaces it only while a search is moving.</summary>
    public bool ShowRun => !IsRunning;

    public bool ShowPause => IsRunning && !IsPaused;

    public bool ShowResume => IsRunning && IsPaused;

    public bool ShowCancel => IsRunning;

    public bool ShowProgress => IsRunning || ElapsedLabel.Length > 0;

    /// <summary>
    /// The main window switches to the Breeding Dashboard &amp; Tree tab. The button stays on this
    /// screen because the path it opens is the one selected here.
    /// </summary>
    public event EventHandler? OpenBreedingTreeRequested;

    /// <summary>
    /// Raised after a search finishes, is canceled, or fails, so the Target Pals
    /// list can store those rows on the card that started the search.
    /// </summary>
    public event EventHandler? SessionChanged;

    /// <summary>
    /// Raised when a search finishes with at least one path, after the list is filled.
    /// The Solve tab scrolls down to Breeding steps. Not raised for a cancel, an error,
    /// or a search that found nothing.
    /// </summary>
    public event EventHandler? RunFinishedWithPaths;

    public bool ShowOutcomeInfo => HasOutcome && !OutcomeIsError;

    public string SelectedPathText =>
        SelectedSolution?.PathText
        ?? (HasSolutions ? "Select a path to see each breeding step." : "");

    [RelayCommand(CanExecute = nameof(CanRun))]
    private async Task RunAsync()
    {
        if (!CanRun())
            return;

        var spec = _target.BuildPalSpecifier();
        if (spec is null || !TryReadLimits(out var limits, out _))
            return;

        // Snapshot the sentences now. If the user loads a different save while
        // this search is in flight, the note can say we kept the original inputs.
        RefreshInputs();
        _capturedSave = SaveSummary;
        _capturedTarget = TargetSummary;
        _capturedSettings = SettingsStamp();

        var runId = ++_runId;
        _cts = new CancellationTokenSource();
        _controller = new SolverStateController(_cts.Token);
        _acceptStatus = true;
        IsPaused = false;
        IsRunning = true;
        ClearOutcome();
        ClearSolutions();
        StatusMessage = "Starting the search...";
        StepDetail = "";
        OverallProgress = 0;
        StepProgress = 0;
        ShowStepProgress = false;
        StartElapsedClock();

        var controller = _controller;
        SolverRunResult result;
        try
        {
            // Snapshot the timers and the surgery list now. ToModel and ToOptions each
            // return a new object, so edits after Run don't change this search.
            var gameSettings = _loadSave.GameSettings.ToModel();
            _runSettings = gameSettings;
            var parents = new ParentAllowLists(Filters.WildPals.AllowedPals, Filters.BredPals.BannedPals);
            var request = new BreedingSolverRequest(
                spec,
                SolverSettingsFactory.Create(_db, Filters.SourcePals, limits, gameSettings, Surgery.ToOptions(), parents));
            result = await Task.Run(() => _engine.Solve(request, controller, status => OnStatus(runId, status)));
        }
        catch (OperationCanceledException)
        {
            result = SolverRunResult.Canceled;
        }
        catch (Exception ex)
        {
            if (runId == _runId)
                PublishError(ex);
            return;
        }

        if (runId != _runId)
            return;

        try
        {
            Publish(result);
        }
        catch (Exception ex)
        {
            // A path we can't describe shouldn't leave the Run button disabled.
            PublishError(ex);
        }
    }

    [RelayCommand(CanExecute = nameof(CanCancel))]
    private void Cancel()
    {
        // Resume first. A paused loop is blocked inside the controller, and it
        // only notices the cancel token after it is allowed to run again.
        _controller?.Resume();
        _cts?.Cancel();
        if (IsRunning)
            StatusMessage = "Canceling the search...";
    }

    [RelayCommand(CanExecute = nameof(CanPause))]
    private void Pause()
    {
        _controller?.Pause();
        IsPaused = true;
        StatusMessage = "Paused. Resume to keep searching, or cancel to stop.";
    }

    [RelayCommand(CanExecute = nameof(CanResume))]
    private void Resume()
    {
        _controller?.Resume();
        IsPaused = false;
        StatusMessage = "Searching again...";
    }

    [RelayCommand(CanExecute = nameof(CanOpenInBreedingTree))]
    private void OpenInBreedingTree() => OpenBreedingTreeRequested?.Invoke(this, EventArgs.Empty);

    /// <summary>
    /// Copies the current results list and the selected path. Switching Target
    /// Pals stores this on the card that was open.
    /// </summary>
    public SolverSessionSnapshot CaptureSession() => new()
    {
        Solutions = Solutions.ToList(),
        Selected = SelectedSolution,
        OutcomeMessage = OutcomeMessage,
        HasOutcome = HasOutcome,
        OutcomeIsError = OutcomeIsError,
        StatusMessage = StatusMessage,
        ElapsedLabel = ElapsedLabel,
        OverallProgress = OverallProgress,
    };

    /// <summary>
    /// Puts a saved search back on this screen. Does not raise
    /// <see cref="SessionChanged"/>, so restoring a card cannot overwrite itself.
    /// </summary>
    public void RestoreSession(SolverSessionSnapshot? session)
    {
        session ??= SolverSessionSnapshot.Empty;
        Solutions.Clear();
        foreach (var row in session.Solutions)
            Solutions.Add(row);

        SelectedSolution = session.Selected is not null && Solutions.Contains(session.Selected)
            ? session.Selected
            : Solutions.FirstOrDefault();
        OutcomeMessage = session.OutcomeMessage;
        HasOutcome = session.HasOutcome;
        OutcomeIsError = session.OutcomeIsError;
        StatusMessage = session.StatusMessage;
        ElapsedLabel = session.ElapsedLabel;
        OverallProgress = session.OverallProgress;
        StepDetail = "";
        ShowStepProgress = false;
        NotifySolutionChrome();
        OnPropertyChanged(nameof(ShowProgress));
    }

    /// <summary>
    /// Drops the visible results. Used when New starts a fresh target or the
    /// last card is deleted.
    /// </summary>
    public void ClearSession() => RestoreSession(SolverSessionSnapshot.Empty);

    /// <summary>
    /// Set by the Target Pals list. True when the running search belongs to a
    /// card other than the one in the editor, for example after New or after
    /// switching cards. Clearing the editor then leaves that search running.
    /// </summary>
    public Func<bool>? IsSearchForAnotherTarget { get; set; }

    /// <summary>
    /// Stops a search if one is running, then clears Solve and the tree. Called
    /// when the Pal species is emptied or the target is reset. A search that
    /// belongs to another Target Pal keeps going; only the paths on screen clear.
    /// </summary>
    public void ClearBecauseTargetWasCleared()
    {
        if (!_ready)
            return;

        if (IsRunning && IsSearchForAnotherTarget?.Invoke() == true)
        {
            // No SessionChanged: the running search still owns its card, and
            // its results are written there when it finishes.
            ClearSolutions();
            ClearOutcome();
            return;
        }

        AbandonRun();
        ClearSession();
        SessionChanged?.Invoke(this, EventArgs.Empty);
    }

    /// <summary>
    /// Stops the running search and drops whatever it would have found. Used when
    /// the Target Pal it belongs to is deleted, so its paths can't land on another card.
    /// </summary>
    public void StopSearchWithoutResults()
    {
        if (!IsRunning)
            return;

        AbandonRun();
        StatusMessage = "Search stopped because its Target Pal was deleted.";
        StepDetail = "";
        ShowStepProgress = false;
    }

    private bool CanRun() => !IsRunning && _loadSave.HasSave && _target.IsValid && SettingsAreValid;

    private bool CanOpenInBreedingTree() => HasSelection;

    private bool CanCancel() => IsRunning;

    private bool CanPause() => IsRunning && !IsPaused;

    private bool CanResume() => IsRunning && IsPaused;

    partial void OnIsRunningChanged(bool value)
    {
        // Paused still counts as running, so the surgery checks stay locked until the search ends.
        Surgery.IsEditingEnabled = !value;
        Settings.IsEditingEnabled = !value;
        Filters.IsEditingEnabled = !value;
        OnPropertyChanged(nameof(CanEditSettings));
        NotifyRunChrome();
        RefreshInputs();
        NotifyCommands();
    }

    partial void OnIsPausedChanged(bool value)
    {
        NotifyRunChrome();
        NotifyCommands();
    }

    partial void OnElapsedLabelChanged(string value) => OnPropertyChanged(nameof(ShowProgress));

    partial void OnSettingsAreValidChanged(bool value) => NotifyCommands();

    partial void OnHasOutcomeChanged(bool value) => OnPropertyChanged(nameof(ShowOutcomeInfo));

    partial void OnOutcomeIsErrorChanged(bool value) => OnPropertyChanged(nameof(ShowOutcomeInfo));

    partial void OnSelectedSolutionChanged(BreedingSolutionRow? value)
    {
        OnPropertyChanged(nameof(HasSelection));
        OnPropertyChanged(nameof(SelectedPathText));
        OpenInBreedingTreeCommand?.NotifyCanExecuteChanged();
    }

    private void OnStatus(int runId, SolverStatus status)
    {
        // StatusUpdated fires on the solver thread. Post, then drop the tick if
        // this run already finished or a newer one has started.
        _ui.Post(() =>
        {
            if (runId != _runId || !_acceptStatus)
                return;

            ApplyStatus(status);
            RefreshElapsed();
        });
    }

    private void ApplyStatus(SolverStatus status)
    {
        if (status.IsCanceled)
        {
            StatusMessage = "Canceling the search...";
            return;
        }

        // A status snapshot can be older than the Pause button. Trust the controller
        // when it already says paused, so the button doesn't flicker back to Resume.
        if (status.IsPaused || _controller?.IsPaused == true)
            IsPaused = true;
        else
            IsPaused = false;

        var span = Math.Max(1, status.TargetSteps);
        switch (status.CurrentPhase)
        {
            case SolverPhase.Initializing:
                StatusMessage = "Getting the search ready...";
                StepDetail = "";
                ShowStepProgress = false;
                OverallProgress = 0;
                StepProgress = 0;
                break;

            case SolverPhase.Breeding:
                var stepNumber = status.CurrentStepIndex + 1;
                StatusMessage = $"Searching breeding step {stepNumber.ToString(CultureInfo.InvariantCulture)} of {span.ToString(CultureInfo.InvariantCulture)}.";
                if (status.CurrentWorkSize > 0)
                {
                    var done = status.WorkProcessedCount.ToString("N0", CultureInfo.InvariantCulture);
                    var total = status.CurrentWorkSize.ToString("N0", CultureInfo.InvariantCulture);
                    StepDetail = $"Checked {done} of {total} pairings.";
                    StepProgress = 100.0 * status.WorkProcessedCount / status.CurrentWorkSize;
                    ShowStepProgress = true;
                }
                else
                {
                    StepDetail = "Looking for parent pairs...";
                    StepProgress = 0;
                    ShowStepProgress = false;
                }

                // One extra slot in the bar is the "getting ready" pass, matching the WPF job.
                OverallProgress = 100.0 * stepNumber / (span + 1);
                break;

            case SolverPhase.Finalizing:
                StatusMessage = "Tidying up the best paths...";
                StepDetail = "";
                ShowStepProgress = false;
                OverallProgress = 100;
                StepProgress = 100;
                break;

            case SolverPhase.Finished:
                // Publish writes the real outcome. A finished tick would wipe that text.
                break;
        }
    }

    private void Publish(SolverRunResult result)
    {
        _acceptStatus = false;

        if (result.IsCanceled)
        {
            ClearSolutions();
            OutcomeIsError = false;
            OutcomeMessage = "Search canceled. No breeding path was kept.";
            HasOutcome = true;
            StatusMessage = "Canceled.";
            StepDetail = "";
            ShowStepProgress = false;
        }
        else if (result.Results is null || result.Results.Count == 0)
        {
            ClearSolutions();
            OutcomeIsError = false;
            OutcomeMessage = "No breeding path was found. Raise the breeding-step limit, allow a wild pal, or pick an easier target.";
            AppendNotice(result); // RUST-SOLVER
            HasOutcome = true;
            StatusMessage = "Finished with no path.";
            StepDetail = "";
            ShowStepProgress = false;
        }
        else
        {
            var ordered = result.Results
                .Where(pal => pal is not null)
                .OrderBy(pal => pal.BreedingEffort)
                .ThenBy(pal => pal.NumTotalBreedingSteps)
                .ThenBy(pal => pal.NumTotalWildPals)
                .ThenBy(pal => pal.TotalCost)
                .ThenBy(pal => pal.Pal?.Name ?? "", StringComparer.OrdinalIgnoreCase)
                .ToList();

            var shown = ordered.Take(MaxDisplayedSolutions).ToList();
            Solutions.Clear();
            SelectedSolution = null;
            var rank = 1;
            foreach (var pal in shown)
                Solutions.Add(MakeRow(pal, rank++));

            SelectedSolution = Solutions.FirstOrDefault();
            NotifySolutionChrome();

            OutcomeIsError = false;
            OutcomeMessage = ordered.Count == shown.Count
                ? $"Found {shown.Count.ToString(CultureInfo.InvariantCulture)} breeding {Plural(shown.Count, "path")}, fastest first."
                : $"Found {ordered.Count.ToString(CultureInfo.InvariantCulture)} breeding paths. Showing the {shown.Count.ToString(CultureInfo.InvariantCulture)} fastest.";
            AppendNotice(result); // RUST-SOLVER
            HasOutcome = true;
            StatusMessage = "Finished.";
            StepDetail = "";
            ShowStepProgress = false;
            OverallProgress = 100;
        }

        FinishRun();
        var firstFound = Solutions.FirstOrDefault();
        SessionChanged?.Invoke(this, EventArgs.Empty);
        // SessionChanged can swap the screen back to another Target Pal's paths when
        // the user moved on during the search. Only scroll for this search's own paths.
        if (firstFound is not null && ReferenceEquals(Solutions.FirstOrDefault(), firstFound))
            RunFinishedWithPaths?.Invoke(this, EventArgs.Empty);
    }

    // RUST-SOLVER: says when the search ran in the C# solver instead of the Rust one.
    private void AppendNotice(SolverRunResult result)
    {
        if (!string.IsNullOrWhiteSpace(result.Notice))
            OutcomeMessage += " " + result.Notice;
    }

    private void PublishError(Exception ex)
    {
        _acceptStatus = false;
        ClearSolutions();
        OutcomeIsError = true;
        var detail = string.IsNullOrWhiteSpace(ex.Message) ? "It didn't say why." : ex.Message.Trim();
        OutcomeMessage = "The solver hit an error and stopped. " + detail;
        HasOutcome = true;
        StatusMessage = "Stopped because of an error.";
        StepDetail = "";
        ShowStepProgress = false;
        FinishRun();
        SessionChanged?.Invoke(this, EventArgs.Empty);
    }

    private void FinishRun()
    {
        StopElapsedClock();
        IsPaused = false;
        IsRunning = false;
        _cts?.Dispose();
        _cts = null;
        _controller = null;
    }

    private void AbandonRun()
    {
        if (!IsRunning)
            return;

        // Drop later Publish calls from this search. Canceling alone is not
        // enough, because the worker can still finish after the target is gone.
        _acceptStatus = false;
        _runId++;
        _controller?.Resume();
        _cts?.Cancel();
        FinishRun();
    }

    private void StartElapsedClock()
    {
        StopElapsedClock(keepLabel: false);
        _runClock = Stopwatch.StartNew();
        ElapsedLabel = BreedingResultFormatter.FormatEffortClock(TimeSpan.Zero);
        // Status ticks already refresh the step text. This timer keeps the clock
        // moving during the quiet "getting ready" stretch between those ticks.
        _elapsedTimer = new Timer(
            _ => _ui.Post(RefreshElapsed),
            null,
            TimeSpan.FromSeconds(1),
            TimeSpan.FromSeconds(1));
    }

    private void StopElapsedClock(bool keepLabel = true)
    {
        _elapsedTimer?.Dispose();
        _elapsedTimer = null;
        if (_runClock is not null)
        {
            _runClock.Stop();
            if (keepLabel)
                ElapsedLabel = BreedingResultFormatter.FormatEffortClock(_runClock.Elapsed);
            _runClock = null;
        }
        else if (!keepLabel)
        {
            ElapsedLabel = "";
        }
    }

    private void RefreshElapsed()
    {
        if (_runClock is null)
            return;

        ElapsedLabel = BreedingResultFormatter.FormatEffortClock(_runClock.Elapsed);
    }

    private BreedingSolutionRow MakeRow(IPalReference pal, int rank)
    {
        var palName = pal.Pal?.Name;
        var name = string.IsNullOrWhiteSpace(palName) ? pal.Pal?.InternalName : palName;
        if (string.IsNullOrWhiteSpace(name))
            name = "Unknown pal";

        return new BreedingSolutionRow
        {
            TitleLine = $"{rank.ToString(CultureInfo.InvariantCulture)}. {name}",
            EffortLabel = BreedingPathFormatter.FormatTotalEffort(pal.BreedingEffort, pal.NumTotalBreedingSteps),
            StepsLabel = BreedingPathFormatter.FormatSteps(pal.NumTotalBreedingSteps),
            WildLabel = BreedingPathFormatter.FormatWildPals(pal.NumTotalWildPals),
            PassivesLabel = BreedingPathFormatter.FormatPassives(pal.EffectivePassives),
            IvsLabel = BreedingPathFormatter.FormatIvs(pal.IVs),
            // _runSettings is the snapshot from Run, so a Palbox edit afterward doesn't
            // renumber a path the search already described.
            PathText = BreedingPathFormatter.Format(pal, _runSettings, _db),
            Reference = pal,
            Effort = pal.BreedingEffort,
        };
    }

    private void RefreshInputs()
    {
        if (!_ready)
            return;

        var name = string.IsNullOrWhiteSpace(_loadSave.WorldName) ? "this world" : _loadSave.WorldName.Trim();
        if (!_loadSave.HasSave)
            SaveSummary = "No save loaded yet. The Load save tab reads a world and keeps its pals for this search.";
        else if (_loadSave.PalCount <= 0)
            SaveSummary = $"Save loaded: {name}, but it has no pals. Wild pals can still be used if you allow them.";
        else
        {
            var included = Filters.SourcePals.Count;
            SaveSummary = included == _loadSave.PalCount
                ? $"Save loaded: {name}, {_loadSave.PalCount.ToString(CultureInfo.InvariantCulture)} {Plural(_loadSave.PalCount, "pal")}."
                : $"Save loaded: {name}, {included.ToString(CultureInfo.InvariantCulture)} of {_loadSave.PalCount.ToString(CultureInfo.InvariantCulture)} pals included as source pals.";
        }

        TargetSummary = string.IsNullOrWhiteSpace(_target.Summary)
            ? "No target yet. Choose a Pal on the Target tab."
            : _target.Summary;

        if (!_loadSave.HasSave && !_target.IsValid)
            Readiness = "Load a save and choose a target before running the solver.";
        else if (!_loadSave.HasSave)
            Readiness = "Load a save on the Load save tab.";
        else if (!_target.IsValid)
            Readiness = "Choose a species on the Target tab.";
        else if (!SettingsAreValid)
            Readiness = SettingsHelp;
        else
            Readiness = "Ready to search.";

        var changed = IsRunning && (
            SaveSummary != _capturedSave
            || TargetSummary != _capturedTarget
            || SettingsStamp() != _capturedSettings);
        HasRunningNote = changed;
        RunningNote = changed
            ? "This search is still using the save, target, and settings from when you pressed Run."
            : "";

        NotifyCommands();
    }

    private void RecomputeSettings()
    {
        SettingsAreValid = TryReadLimits(out _limits, out var error);
        SettingsHelp = SettingsAreValid ? Settings.SettingsHelp : error;
        OnPropertyChanged(nameof(SettingsAreValid));
        OnPropertyChanged(nameof(SettingsHelp));
        // RefreshInputs decides the readiness sentence. A missing save wins over a bad number.
        if (_ready)
            RefreshInputs();
    }

    private bool TryReadLimits(out SolverSearchLimits limits, out string error)
    {
        limits = _limits;
        if (!Settings.TryReadLimits(out limits, out error))
            return false;
        if (!_loadSave.GameSettings.IsValid)
        {
            error = _loadSave.GameSettings.ValidationMessage;
            return false;
        }
        if (!Surgery.IsValid)
        {
            error = Surgery.ValidationMessage;
            return false;
        }

        error = "";
        return true;
    }

    private void OnOutsideSettingsChanged()
    {
        if (!_ready)
            return;

        RefreshTimeAssumption();
        RecomputeSettings();
    }

    private void RefreshTimeAssumption()
    {
        var settings = _loadSave.GameSettings.ToModel();
        var seconds = Math.Max(1, (int)Math.Round(settings.BreedingTime.TotalSeconds));
        var minutes = Math.Max(0, (int)Math.Round(settings.MassiveEggIncubationTime.TotalMinutes));
        var farms = settings.MultipleBreedingFarms
            ? "Multiple breeding farms can run at the same time, so two bred parents overlap."
            : "One breeding farm is assumed, so parent trees happen one after another.";
        TimeAssumption =
            $"Each egg is estimated at {seconds.ToString(CultureInfo.InvariantCulture)} seconds of breeding, then doubled because pals rest overnight. " +
            $"A massive egg takes {minutes.ToString(CultureInfo.InvariantCulture)} {Plural(minutes, "minute")} to incubate. {farms}";
    }

    private string SettingsStamp()
    {
        var game = _loadSave.GameSettings.ToModel();
        var width = game.LocationTypeGridWidths[LocationType.Palbox];
        var height = game.LocationTypeGridHeights[LocationType.Palbox] ?? 0;
        return string.Join(
            "|",
            game.BreedingTime.TotalSeconds.ToString(CultureInfo.InvariantCulture),
            game.MassiveEggIncubationTime.TotalMinutes.ToString(CultureInfo.InvariantCulture),
            game.MultipleBreedingFarms,
            width.ToString(CultureInfo.InvariantCulture),
            height.ToString(CultureInfo.InvariantCulture),
            Surgery.Stamp(),
            Settings.Stamp(),
            Filters.Stamp());
    }

    private void ClearOutcome()
    {
        HasOutcome = false;
        OutcomeIsError = false;
        OutcomeMessage = "";
    }

    private void ClearSolutions()
    {
        Solutions.Clear();
        SelectedSolution = null;
        NotifySolutionChrome();
    }

    private void NotifySolutionChrome()
    {
        OnPropertyChanged(nameof(HasSolutions));
        OnPropertyChanged(nameof(HasSelection));
        OnPropertyChanged(nameof(SelectedPathText));
    }

    private void NotifyCommands()
    {
        OnPropertyChanged(nameof(CanRunSolver));
        RunCommand?.NotifyCanExecuteChanged();
        CancelCommand?.NotifyCanExecuteChanged();
        PauseCommand?.NotifyCanExecuteChanged();
        ResumeCommand?.NotifyCanExecuteChanged();
    }

    private void NotifyRunChrome()
    {
        OnPropertyChanged(nameof(ShowRun));
        OnPropertyChanged(nameof(ShowPause));
        OnPropertyChanged(nameof(ShowResume));
        OnPropertyChanged(nameof(ShowCancel));
        OnPropertyChanged(nameof(ShowProgress));
    }

    private static string Plural(int count, string word) => count == 1 ? word : word + "s";
}
