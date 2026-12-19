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
            Query = "";
            RefreshFilter();
            Selected = skill is null
                ? null
                : _catalog.FirstOrDefault(option =>
                    option.Skill.Equals(skill)
                    || string.Equals(option.Skill.InternalName, skill.InternalName, StringComparison.OrdinalIgnoreCase));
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
    }

    partial void OnSelectedChanged(PassiveSkillOption? value)
    {
        if (!_ready || _rewriting)
            return;

        _onChanged(this);
    }

    private void RefreshFilter()
    {
        var query = Query?.Trim() ?? "";
        FilteredOptions.Clear();
        foreach (var option in _catalog)
        {
            if (option.Matches(query))
                FilteredOptions.Add(option);
        }

        // A search that hides the chosen row must not write null back and clear the slot.
        if (Selected is not null && !FilteredOptions.Contains(Selected) && Selected.Matches(query) == false)
            return;
    }
}
