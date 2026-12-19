using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One of the six Attack Skills pickers. It behaves like a passive slot: typing
/// filters the list, picking a row fills the slot, and clearing the box empties it.
/// The parent form rejects an attack that is already in another slot.
/// </summary>
public sealed partial class AttackSlotViewModel : ViewModelBase
{
    private readonly IReadOnlyList<AttackSkillOption> _catalog;
    private readonly Action<AttackSlotViewModel> _onChanged;
    private bool _ready;
    private bool _rewriting;

    public AttackSlotViewModel(IReadOnlyList<AttackSkillOption> catalog, Action<AttackSlotViewModel> onChanged)
    {
        ArgumentNullException.ThrowIfNull(catalog);
        ArgumentNullException.ThrowIfNull(onChanged);

        _catalog = catalog;
        _onChanged = onChanged;
        RefreshFilter();
        _ready = true;
    }

    public ObservableCollection<AttackSkillOption> FilteredOptions { get; } = [];

    [ObservableProperty]
    public partial string Query { get; set; } = "";

    [ObservableProperty]
    public partial AttackSkillOption? Selected { get; set; }

    public ActiveSkill? Skill => Selected?.Skill;

    public void SetSkillQuietly(ActiveSkill? skill)
    {
        _rewriting = true;
        try
        {
            Selected = skill is null
                ? null
                : _catalog.FirstOrDefault(option =>
                    option.Skill.Equals(skill)
                    || string.Equals(option.Skill.InternalName, skill.InternalName, StringComparison.OrdinalIgnoreCase));
            Query = Selected?.Name ?? "";
            RefreshFilter();
        }
        finally
        {
            _rewriting = false;
        }
    }

    partial void OnQueryChanged(string value)
    {
        if (!_ready || _rewriting)
            return;

        RefreshFilter();
        // Clearing the box empties the slot. A partial search keeps the current
        // attack until another one is picked.
        if (string.IsNullOrWhiteSpace(value) && Selected is not null)
        {
            Selected = null;
            return;
        }

        var typed = value?.Trim();
        var match = _catalog.FirstOrDefault(option => string.Equals(option.Name, typed, StringComparison.OrdinalIgnoreCase));
        if (Selected is not null && match is not null && !ReferenceEquals(Selected, match))
            Selected = match;
    }

    partial void OnSelectedChanged(AttackSkillOption? oldValue, AttackSkillOption? newValue)
    {
        if (!_ready || _rewriting)
            return;

        // The dropdown writes null while the typed text is only a filter.
        if (newValue is null
            && oldValue is not null
            && !string.IsNullOrWhiteSpace(Query)
            && !string.Equals(Query.Trim(), oldValue.Name, StringComparison.OrdinalIgnoreCase))
        {
            _rewriting = true;
            Selected = oldValue;
            _rewriting = false;
            return;
        }

        if (newValue is not null && !string.Equals(Query, newValue.Name, StringComparison.Ordinal))
        {
            _rewriting = true;
            Query = newValue.Name;
            _rewriting = false;
        }

        _onChanged(this);
    }

    private void RefreshFilter()
    {
        var query = Query?.Trim() ?? "";
        // While the box shows the chosen name, list every attack so a click can replace it.
        var filter = Selected is not null && string.Equals(query, Selected.Name, StringComparison.OrdinalIgnoreCase)
            ? ""
            : query;
        FilteredOptions.Clear();
        foreach (var option in _catalog)
        {
            if (option.Matches(filter))
                FilteredOptions.Add(option);
        }
    }
}
