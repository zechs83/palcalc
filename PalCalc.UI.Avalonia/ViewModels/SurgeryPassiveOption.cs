using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One passive the Surgery Table can apply. <see cref="IsAllowed"/> is the checkbox.
/// While a search is running the parent refuses edits, and this row puts the check back.
/// </summary>
public partial class SurgeryPassiveOption : ViewModelBase
{
    private readonly Func<bool> _canEdit;
    private readonly Action _onChanged;
    private bool _committed;
    private bool _ready;

    public SurgeryPassiveOption(PassiveSkill skill, bool allowedByDefault, Func<bool> canEdit, Action onChanged)
    {
        ArgumentNullException.ThrowIfNull(skill);
        ArgumentNullException.ThrowIfNull(canEdit);
        ArgumentNullException.ThrowIfNull(onChanged);

        Skill = skill;
        IsDefaultAllowed = allowedByDefault;
        _canEdit = canEdit;
        _onChanged = onChanged;
        _committed = allowedByDefault;

        var name = string.IsNullOrWhiteSpace(skill.Name) ? skill.InternalName : skill.Name;
        Name = string.IsNullOrWhiteSpace(name) ? "Unnamed passive" : name.Trim();
        Detail = Describe(skill, allowedByDefault);

        // The first assignment is the default, not a user edit, so it stays quiet.
        IsAllowed = allowedByDefault;
        _ready = true;
    }

    public PassiveSkill Skill { get; }

    public string Name { get; }

    public string Detail { get; }

    /// <summary>True when a new window leaves this passive checked.</summary>
    public bool IsDefaultAllowed { get; }

    [ObservableProperty]
    public partial bool IsAllowed { get; set; }

    public bool Matches(string? query)
    {
        if (string.IsNullOrWhiteSpace(query))
            return true;

        var trimmed = query.Trim();
        if (Name.Contains(trimmed, StringComparison.OrdinalIgnoreCase))
            return true;

        return Skill.InternalName is not null
            && Skill.InternalName.Contains(trimmed, StringComparison.OrdinalIgnoreCase);
    }

    partial void OnIsAllowedChanged(bool value)
    {
        if (!_ready)
            return;

        if (!_canEdit())
        {
            if (value == _committed)
                return;

            _ready = false;
            IsAllowed = _committed;
            _ready = true;
            return;
        }

        if (value == _committed)
            return;

        _committed = value;
        _onChanged();
    }

    private static string Describe(PassiveSkill skill, bool allowedByDefault)
    {
        var cost = skill.SurgeryCost <= 0
            ? "No gold"
            : $"{skill.SurgeryCost.ToString("N0", CultureInfo.InvariantCulture)} gold";
        if (!string.IsNullOrWhiteSpace(skill.SurgeryRequiredItem))
            cost += $" · needs {skill.SurgeryRequiredItem.Trim()}";
        if (!allowedByDefault)
            cost += " · off by default (disposable implant)";
        return cost;
    }
}
