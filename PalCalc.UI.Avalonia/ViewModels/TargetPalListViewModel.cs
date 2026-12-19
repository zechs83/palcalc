using System.Collections.ObjectModel;
using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// In-memory Target Pals list for this session. New starts a fresh editor
/// without dropping the card that was already configured. Clicking a card
/// reloads that specifier and its last solve. The cards (not their solves)
/// are saved to <c>data/targets.json</c> through <see cref="CardsChanged"/> and
/// come back with <see cref="Restore"/>. No card is selected at launch, so the
/// shared Target editor, and the Target tab, still start empty.
/// </summary>
public sealed partial class TargetPalListViewModel : ViewModelBase
{
    private readonly TargetSelectionViewModel _target;
    private readonly SolverResultsViewModel _solve;
    private bool _syncing;
    // The search that is running belongs to this card, even if the user later
    // clicks another target. Publish writes the results back onto this id.
    private string? _runningTargetId;

    public TargetPalListViewModel(
        TargetSelectionViewModel target,
        SolverResultsViewModel solve,
        PalDB? database = null)
    {
        ArgumentNullException.ThrowIfNull(target);
        ArgumentNullException.ThrowIfNull(solve);

        _target = target;
        _solve = solve;
        _ = database;

        _target.PropertyChanged += OnTargetChanged;
        _solve.PropertyChanged += OnSolveChanged;
        _solve.SessionChanged += OnSolveSessionChanged;
        // New and card switches leave a running search alone; it still belongs to its card.
        _solve.IsSearchForAnotherTarget = () =>
            _runningTargetId is not null && _runningTargetId != SelectedTarget?.Id;
    }

    public ObservableCollection<SavedTargetPalViewModel> Targets { get; } = [];

    /// <summary>
    /// Raised when a card is added, removed, or edited, so the list can be saved.
    /// </summary>
    public event EventHandler? CardsChanged;

    /// <summary>
    /// Puts saved cards back at startup. Nothing is selected and the editor is not
    /// touched; clicking a card loads it, the same as any other card.
    /// </summary>
    public void Restore(IEnumerable<TargetPalSnapshot> snapshots)
    {
        ArgumentNullException.ThrowIfNull(snapshots);

        _syncing = true;
        try
        {
            SetSelected(null);
            Targets.Clear();
            foreach (var snapshot in snapshots)
            {
                if (snapshot is null || !snapshot.HasSpecies || Targets.Any(card => card.Id == snapshot.Id))
                    continue;

                var card = new SavedTargetPalViewModel(snapshot.Id, Delete);
                card.ApplySnapshot(snapshot);
                Targets.Add(card);
            }
        }
        finally
        {
            _syncing = false;
        }

        OnPropertyChanged(nameof(HasTargets));
    }

    private void NotifyCards() => CardsChanged?.Invoke(this, EventArgs.Empty);

    [ObservableProperty]
    public partial SavedTargetPalViewModel? SelectedTarget { get; set; }

    public bool HasTargets => Targets.Count > 0;

    /// <summary>
    /// Starts a fresh target. The card that was open stays in the list with
    /// its last edits and solve, matching New in the original window: work
    /// already on a card is kept, and the editor is cleared for the next pal.
    /// A running search keeps going, and its paths land on the card that started it.
    /// </summary>
    [RelayCommand]
    public void New()
    {
        if (_syncing)
            return;

        RememberCurrent();
        // A species picked before any card existed still needs a home, or New
        // would throw that work away.
        if (SelectedTarget is null && _target.HasSpecies)
            AddFromEditor();

        _syncing = true;
        try
        {
            SetSelected(null);
            _target.ResetTargetCommand.Execute(null);
            _solve.ClearSession();
        }
        finally
        {
            _syncing = false;
        }
    }

    [RelayCommand]
    public void Select(SavedTargetPalViewModel? card)
    {
        if (card is null || !Targets.Contains(card))
            return;
        if (ReferenceEquals(SelectedTarget, card))
            return;

        RememberCurrent();
        LoadCard(card);
    }

    [RelayCommand]
    public void Delete(SavedTargetPalViewModel? card)
    {
        if (card is null)
            return;

        var index = Targets.IndexOf(card);
        if (index < 0)
            return;

        // A search for this card has nowhere to put its paths anymore. It's stopped
        // last, after the editor moves on, so the "stopped" note stays on screen.
        var stopSearch = card.Id == _runningTargetId;
        try
        {
            RemoveCard(card, index);
        }
        finally
        {
            if (stopSearch)
            {
                _runningTargetId = null;
                _solve.StopSearchWithoutResults();
            }
        }
    }

    private void RemoveCard(SavedTargetPalViewModel card, int index)
    {
        var wasSelected = ReferenceEquals(SelectedTarget, card);
        Targets.RemoveAt(index);
        OnPropertyChanged(nameof(HasTargets));
        NotifyCards();

        if (!wasSelected)
            return;

        if (Targets.Count == 0)
        {
            _syncing = true;
            try
            {
                SetSelected(null);
                _target.ResetTargetCommand.Execute(null);
                _solve.ClearSession();
            }
            finally
            {
                _syncing = false;
            }

            return;
        }

        // Prefer the card that slid into this slot; otherwise the one above it.
        var neighbor = index < Targets.Count ? Targets[index] : Targets[^1];
        LoadCard(neighbor);
    }

    /// <summary>
    /// Makes sure the current editor has a card before a search starts, so the
    /// finished paths have somewhere to land.
    /// </summary>
    public void EnsureCardForCurrentTarget()
    {
        if (!_target.HasSpecies)
            return;

        if (SelectedTarget is null)
            AddFromEditor();
        else
        {
            SelectedTarget.ApplySnapshot(_target.CaptureSnapshot(SelectedTarget.Id));
            NotifyCards();
        }
    }

    partial void OnSelectedTargetChanged(SavedTargetPalViewModel? value)
    {
        foreach (var card in Targets)
            card.IsSelected = ReferenceEquals(card, value);
    }

    private void OnTargetChanged(object? sender, PropertyChangedEventArgs args)
    {
        if (_syncing)
            return;

        if (args.PropertyName is not (
            nameof(TargetSelectionViewModel.PalSpecifier)
            or nameof(TargetSelectionViewModel.IsValid)
            or nameof(TargetSelectionViewModel.HasSpecies)
            or nameof(TargetSelectionViewModel.Summary)
            or nameof(TargetSelectionViewModel.SelectedSpecies)
            or nameof(TargetSelectionViewModel.SelectedGender)
            or nameof(TargetSelectionViewModel.MinHpText)
            or nameof(TargetSelectionViewModel.MinAttackText)
            or nameof(TargetSelectionViewModel.MinDefenseText)))
        {
            return;
        }

        if (SelectedTarget is not null)
        {
            SelectedTarget.ApplySnapshot(_target.CaptureSnapshot(SelectedTarget.Id));
            NotifyCards();
            return;
        }

        // First species pick with no card selected starts a new saved target,
        // so the list shows the pal the user is configuring.
        if (_target.HasSpecies)
            AddFromEditor();
    }

    private void OnSolveChanged(object? sender, PropertyChangedEventArgs args)
    {
        if (args.PropertyName is nameof(SolverResultsViewModel.IsRunning) && _solve.IsRunning)
        {
            EnsureCardForCurrentTarget();
            _runningTargetId = SelectedTarget?.Id;
        }
    }

    private void OnSolveSessionChanged(object? sender, EventArgs args)
    {
        if (_syncing)
            return;

        // A search's paths go to the card that started it. Without a search they
        // belong to the card on screen.
        var owner = _runningTargetId is null ? SelectedTarget : FindCard(_runningTargetId);
        _runningTargetId = null;
        if (owner is not null)
            owner.Session = _solve.CaptureSession();

        // If the user switched away (or pressed New) while the search ran, put the
        // visible Solve tab back on the card they are looking at now.
        if (!ReferenceEquals(owner, SelectedTarget))
            _solve.RestoreSession(SelectedTarget?.Session);
    }

    private void AddFromEditor()
    {
        var card = new SavedTargetPalViewModel(Guid.NewGuid().ToString("N"), Delete);
        card.ApplySnapshot(_target.CaptureSnapshot(card.Id));
        Targets.Add(card);
        OnPropertyChanged(nameof(HasTargets));
        SetSelected(card);
        NotifyCards();
    }

    private void LoadCard(SavedTargetPalViewModel card)
    {
        _syncing = true;
        try
        {
            SetSelected(card);
            _target.ApplySnapshot(card.Snapshot);
            _solve.RestoreSession(card.Session);
        }
        finally
        {
            _syncing = false;
        }
    }

    private void RememberCurrent()
    {
        if (SelectedTarget is null)
            return;

        SelectedTarget.ApplySnapshot(_target.CaptureSnapshot(SelectedTarget.Id));
        SelectedTarget.Session = _solve.CaptureSession();
        NotifyCards();
    }

    private void SetSelected(SavedTargetPalViewModel? card)
    {
        SelectedTarget = card;
        foreach (var item in Targets)
            item.IsSelected = ReferenceEquals(item, card);
    }

    private SavedTargetPalViewModel? FindCard(string? id) =>
        id is null ? null : Targets.FirstOrDefault(card => card.Id == id);
}
