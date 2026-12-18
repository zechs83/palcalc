using System.Collections.ObjectModel;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Searchable checklist of pals the solver may use as wild catches or bred
/// parents. Select All, Clear, and Reset to defaults match the surgery list.
/// </summary>
public partial class PalAllowListViewModel : ViewModelBase
{
    private readonly List<PalAllowOption> _pals;
    private readonly string _noun;
    private bool _ready;

    public PalAllowListViewModel(PalDB db, bool wildParents)
    {
        ArgumentNullException.ThrowIfNull(db);

        WildParents = wildParents;
        _noun = wildParents ? "wild pal" : "bred pal";
        _pals = PalAllowDefaults.Catalog(db)
            .Select(pal => new PalAllowOption(
                pal,
                wildParents ? PalAllowDefaults.IsWildAllowedByDefault(pal) : PalAllowDefaults.IsBredAllowedByDefault(pal),
                () => IsEditingEnabled,
                OnPalEdited))
            .ToList();

        foreach (var option in _pals)
        {
            if (option.Matches(Query))
                FilteredPals.Add(option);
        }

        _ready = true;
        RefreshSummary();
    }

    /// <summary>
    /// Raised when a checkbox or a bulk command changes the allowed set.
    /// </summary>
    public event EventHandler? SettingsChanged;

    public bool WildParents { get; }

    public ObservableCollection<PalAllowOption> FilteredPals { get; } = [];

    public IReadOnlyList<PalAllowOption> Pals => _pals;

    public IReadOnlyList<Pal> AllowedPals =>
        _pals.Where(option => option.IsAllowed).Select(option => option.Pal).ToList();

    public IReadOnlyList<Pal> BannedPals =>
        _pals.Where(option => !option.IsAllowed).Select(option => option.Pal).ToList();

    [ObservableProperty]
    public partial bool IsEditingEnabled { get; set; } = true;

    [ObservableProperty]
    public partial string Query { get; set; } = "";

    [ObservableProperty]
    public partial string FilterStatus { get; private set; } = "";

    [ObservableProperty]
    public partial string SelectionSummary { get; private set; } = "";

    public string Stamp()
    {
        var names = string.Join(",", AllowedPals.Select(pal => pal.InternalName));
        return names;
    }

    [RelayCommand(CanExecute = nameof(IsEditingEnabled))]
    private void SelectAll()
    {
        foreach (var option in _pals)
            option.IsAllowed = true;
    }

    [RelayCommand(CanExecute = nameof(IsEditingEnabled))]
    private void Clear()
    {
        foreach (var option in _pals)
            option.IsAllowed = false;
    }

    [RelayCommand(CanExecute = nameof(IsEditingEnabled))]
    private void ResetToDefaults()
    {
        foreach (var option in _pals)
            option.IsAllowed = option.IsDefaultAllowed;
    }

    partial void OnIsEditingEnabledChanged(bool value)
    {
        SelectAllCommand?.NotifyCanExecuteChanged();
        ClearCommand?.NotifyCanExecuteChanged();
        ResetToDefaultsCommand?.NotifyCanExecuteChanged();
    }

    partial void OnQueryChanged(string value)
    {
        if (!_ready)
            return;

        RefreshFilter();
    }

    private void OnPalEdited()
    {
        if (!_ready)
            return;

        RefreshSummary();
        SettingsChanged?.Invoke(this, EventArgs.Empty);
    }

    private void RefreshFilter()
    {
        FilteredPals.Clear();
        foreach (var option in _pals)
        {
            if (option.Matches(Query))
                FilteredPals.Add(option);
        }

        RefreshSummary();
    }

    private void RefreshSummary()
    {
        var allowed = _pals.Count(option => option.IsAllowed);
        var total = _pals.Count;
        SelectionSummary = total == 0
            ? $"This game data has no {_noun}s."
            : $"{allowed.ToString(CultureInfo.InvariantCulture)} of {total.ToString(CultureInfo.InvariantCulture)} {_noun}s allowed.";

        if (total == 0)
            FilterStatus = SelectionSummary;
        else if (FilteredPals.Count == 0)
            FilterStatus = $"No {_noun}s match that search.";
        else if (FilteredPals.Count == total)
            FilterStatus = SelectionSummary;
        else
            FilterStatus = $"Showing {FilteredPals.Count.ToString(CultureInfo.InvariantCulture)} of {total.ToString(CultureInfo.InvariantCulture)}. {SelectionSummary}";
    }
}
