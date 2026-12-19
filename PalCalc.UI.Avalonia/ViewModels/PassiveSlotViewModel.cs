using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One of the four Required or Optional passive pickers. The parent form owns
/// the catalog and rejects a skill that is already in another slot.
/// </summary>
public sealed partial class PassiveSlotViewModel : ViewModelBase
{
    private readonly IReadOnlyList<PassiveSkillOption> _catalog;
    private readonly Action<PassiveSlotViewModel> _onChanged;
    private bool _ready;
    private bool _rewriting;

    public PassiveSlotViewModel(
        IReadOnlyList<PassiveSkillOption> catalog,
        bool required,
        Action<PassiveSlotViewModel> onChanged)
    {
        ArgumentNullException.ThrowIfNull(catalog);
        ArgumentNullException.ThrowIfNull(onChanged);

        _catalog = catalog;
        IsRequired = required;
        _onChanged = onChanged;
        RefreshFilter();
        _ready = true;
    }

    public bool IsRequired { get; }

    public ObservableCollection<PassiveSkillOption> FilteredOptions { get; } = [];

    [ObservableProperty]
    public partial string Query { get; set; } = "";

    [ObservableProperty]
    public partial PassiveSkillOption? Selected { get; set; }

    public PassiveSkill? Skill => Selected?.Skill;

    public void SetSkillQuietly(PassiveSkill? skill)
    {
        _rewriting = true;
        try
        {
            Selected = skill is null
                ? null
                : _catalog.FirstOrDefault(option =>
                    option.Skill.Equals(skill)
                    || string.Equals(option.Skill.InternalName, skill.InternalName, StringComparison.OrdinalIgnoreCase));
            // Blank slots stay empty. A chosen skill shows its name, not a None label.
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
        // Clearing the box is how the user empties a slot. A partial search
        // leaves the current skill in place until they pick another one.
        if (string.IsNullOrWhiteSpace(value) && Selected is not null)
        {
            Selected = null;
            return;
        }

        if (Selected is not null
            && !string.Equals(value?.Trim(), Selected.Name, StringComparison.OrdinalIgnoreCase)
            && _catalog.Any(option => string.Equals(option.Name, value?.Trim(), StringComparison.OrdinalIgnoreCase)))
        {
            var match = _catalog.First(option =>
                string.Equals(option.Name, value!.Trim(), StringComparison.OrdinalIgnoreCase));
            if (!ReferenceEquals(Selected, match))
                Selected = match;
        }
    }

    partial void OnSelectedChanged(PassiveSkillOption? oldValue, PassiveSkillOption? newValue)
    {
        if (!_ready || _rewriting)
            return;

        // AutoCompleteBox writes null while the typed text is only a filter.
        // Keep the previous skill until the box is cleared or a new skill is picked.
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
        // When the box still shows the chosen name, the dropdown should list
        // every skill so a click can replace it. A partial search filters.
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
