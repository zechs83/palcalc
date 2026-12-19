using System.Collections.ObjectModel;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Gender Reversers and the Surgery Table, matching a new WPF solver window:
/// reversers off, gold cap 0, surgery still considered at the end of the search,
/// and disposable-implant passives unchecked.
/// </summary>
public partial class SurgerySettingsViewModel : ViewModelBase
{
    private readonly List<SurgeryPassiveOption> _passives;
    private int _gold;
    private string _committedGoldText = "0";
    private bool _committedReversers;
    private bool _committedSkip;
    private bool _ready;
    private bool _rewriting;

    public SurgerySettingsViewModel(PalDB db)
    {
        ArgumentNullException.ThrowIfNull(db);

        // Game-data order matches the WPF checklist, which walks SurgeryPassiveSkills.
        _passives = SurgeryPassiveDefaults.Catalog(db)
            .Select(skill => new SurgeryPassiveOption(
                skill,
                SurgeryPassiveDefaults.IsAllowedByDefault(skill),
                () => IsEditingEnabled,
                OnPassiveEdited))
            .ToList();

        Help =
            "Gender Reversers let a pal count as the other gender. " +
            $"Max gold is the most a path may spend at the surgery table ({SurgeryPassiveDefaults.MinGoldCost.ToString(CultureInfo.InvariantCulture)} to {SurgeryPassiveDefaults.MaxGoldCost.ToString("N0", CultureInfo.InvariantCulture)}). " +
            "0 blocks paid surgery. Simplify Surgery Search applies those passives only after the search, which is faster and can miss a parent that already has one. " +
            "Disposable implants start turned off.";

        MaxGoldCostText = "0";
        foreach (var option in _passives)
        {
            if (option.Matches(PassiveQuery))
                FilteredPassives.Add(option);
        }

        _ready = true;
        RefreshSummary();
    }

    /// <summary>
    /// Raised when a checkbox, the gold cap, or the allowed list changes.
    /// A rejected edit made while a search is running does not raise it.
    /// </summary>
    public event EventHandler? SettingsChanged;

    public string Help { get; }

    public ObservableCollection<SurgeryPassiveOption> FilteredPassives { get; } = [];

    public IReadOnlyList<SurgeryPassiveOption> Passives => _passives;

    [ObservableProperty]
    public partial bool IsEditingEnabled { get; set; } = true;

    [ObservableProperty]
    public partial bool UseGenderReversers { get; set; }

    [ObservableProperty]
    public partial bool SkipSurgerySearch { get; set; }

    [ObservableProperty]
    public partial string MaxGoldCostText { get; set; } = "0";

    [ObservableProperty]
    public partial string PassiveQuery { get; set; } = "";

    [ObservableProperty]
    public partial string ValidationMessage { get; private set; } = "";

    [ObservableProperty]
    public partial string SelectionSummary { get; private set; } = "";

    [ObservableProperty]
    public partial string FilterStatus { get; private set; } = "";

    public bool IsValid { get; private set; } = true;

    public bool HasValidationMessage => ValidationMessage.Length > 0;

    public int MaxGoldCost => _gold;

    public IReadOnlyList<PassiveSkill> AllowedPassives =>
        _passives.Where(option => option.IsAllowed).Select(option => option.Skill).ToList();

    public SurgerySearchOptions ToOptions() => new(
        UseGenderReversers,
        _gold,
        SkipSurgerySearch,
        AllowedPassives);

    /// <summary>
    /// A stable line for "did the user change settings during this search?".
    /// Internal names stay in catalog order so the same checks compare equal.
    /// </summary>
    public string Stamp()
    {
        var names = string.Join(",", AllowedPassives.Select(skill => skill.InternalName));
        return $"{UseGenderReversers}|{_gold}|{SkipSurgerySearch}|{names}";
    }

    [RelayCommand(CanExecute = nameof(IsEditingEnabled))]
    private void SelectAll()
    {
        foreach (var option in _passives)
            option.IsAllowed = true;
    }

    [RelayCommand(CanExecute = nameof(IsEditingEnabled))]
    private void Clear()
    {
        foreach (var option in _passives)
            option.IsAllowed = false;
    }

    [RelayCommand(CanExecute = nameof(IsEditingEnabled))]
    private void ResetToDefaults()
    {
        foreach (var option in _passives)
            option.IsAllowed = option.IsDefaultAllowed;
    }

    partial void OnIsEditingEnabledChanged(bool value)
    {
        SelectAllCommand?.NotifyCanExecuteChanged();
        ClearCommand?.NotifyCanExecuteChanged();
        ResetToDefaultsCommand?.NotifyCanExecuteChanged();
    }

    partial void OnUseGenderReversersChanged(bool value)
    {
        if (!_ready)
            return;
        if (!AcceptEdit(value, _committedReversers, reverted => UseGenderReversers = reverted))
            return;

        _committedReversers = value;
        Publish();
    }

    partial void OnSkipSurgerySearchChanged(bool value)
    {
        if (!_ready)
            return;
        if (!AcceptEdit(value, _committedSkip, reverted => SkipSurgerySearch = reverted))
            return;

        _committedSkip = value;
        Publish();
    }

    partial void OnMaxGoldCostTextChanged(string value)
    {
        if (!_ready || _rewriting)
            return;

        if (!IsEditingEnabled)
        {
            RevertGoldText();
            return;
        }

        var read = WholeNumberReading.Read(value, SurgeryPassiveDefaults.MinGoldCost, SurgeryPassiveDefaults.MaxGoldCost);
        if (!read.Parsed)
        {
            IsValid = false;
            ValidationMessage = "Max gold cost needs a whole number from 0 to 1,000,000.";
            Publish();
            return;
        }

        _gold = read.Value;
        if (read.WasClamped)
        {
            _committedGoldText = read.Value.ToString(CultureInfo.InvariantCulture);
            _rewriting = true;
            MaxGoldCostText = _committedGoldText;
            _rewriting = false;
        }
        else
        {
            _committedGoldText = value;
        }

        IsValid = true;
        ValidationMessage = "";
        Publish();
    }

    partial void OnPassiveQueryChanged(string value)
    {
        // The generated setter can run while field initializers are still going.
        if (!_ready)
            return;

        RefreshFilter();
    }

    private void OnPassiveEdited()
    {
        if (!_ready)
            return;

        RefreshSummary();
        Publish();
    }

    private bool AcceptEdit(bool incoming, bool committed, Action<bool> write)
    {
        if (IsEditingEnabled)
            return true;
        if (incoming == committed)
            return false;

        _ready = false;
        write(committed);
        _ready = true;
        return false;
    }

    private void RevertGoldText()
    {
        if (MaxGoldCostText == _committedGoldText)
            return;

        _rewriting = true;
        MaxGoldCostText = _committedGoldText;
        _rewriting = false;
    }

    private void RefreshFilter()
    {
        FilteredPassives.Clear();
        foreach (var option in _passives)
        {
            if (option.Matches(PassiveQuery))
                FilteredPassives.Add(option);
        }

        RefreshSummary();
    }

    private void RefreshSummary()
    {
        var allowed = _passives.Count(option => option.IsAllowed);
        SelectionSummary = _passives.Count == 0
            ? "This game data has no surgery passives."
            : $"{allowed.ToString(CultureInfo.InvariantCulture)} of {_passives.Count.ToString(CultureInfo.InvariantCulture)} surgery passives allowed.";

        if (_passives.Count == 0)
            FilterStatus = SelectionSummary;
        else if (FilteredPassives.Count == 0)
            FilterStatus = "No surgery passives match that search.";
        else if (FilteredPassives.Count == _passives.Count)
            FilterStatus = SelectionSummary;
        else
            FilterStatus = $"Showing {FilteredPassives.Count.ToString(CultureInfo.InvariantCulture)} of {_passives.Count.ToString(CultureInfo.InvariantCulture)}. {SelectionSummary}";
    }

    private void Publish()
    {
        OnPropertyChanged(nameof(IsValid));
        OnPropertyChanged(nameof(HasValidationMessage));
        OnPropertyChanged(nameof(MaxGoldCost));
        SettingsChanged?.Invoke(this, EventArgs.Empty);
    }
}
