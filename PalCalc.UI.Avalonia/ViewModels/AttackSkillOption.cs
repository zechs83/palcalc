using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One attack skill the target can require. Only attacks that can be passed down
/// by breeding are listed, the same as the original app.
/// </summary>
public partial class AttackSkillOption : ViewModelBase
{
    public AttackSkillOption(ActiveSkill skill)
    {
        ArgumentNullException.ThrowIfNull(skill);
        Skill = skill;
    }

    public ActiveSkill Skill { get; }

    public string Name => string.IsNullOrWhiteSpace(Skill.Name) ? Skill.InternalName : Skill.Name;

    /// <summary>The attack's element, such as Fire or Water. Empty when the data has none.</summary>
    public string ElementName => Skill.Element?.Name ?? "";

    public bool HasElement => ElementName.Length > 0;

    public override string ToString() => Name;

    [ObservableProperty]
    public partial bool IsAvailable { get; private set; } = true;

    [ObservableProperty]
    public partial string WarningText { get; private set; } = "";

    public bool HasWarning => !IsAvailable && WarningText.Length > 0;

    public bool Matches(string? query)
    {
        if (string.IsNullOrWhiteSpace(query))
            return true;

        var text = query.Trim();
        return Name.Contains(text, StringComparison.OrdinalIgnoreCase)
            || ElementName.Contains(text, StringComparison.OrdinalIgnoreCase);
    }

    public void RefreshAvailability(bool available, string warning)
    {
        IsAvailable = available;
        WarningText = available ? "" : warning;
        OnPropertyChanged(nameof(HasWarning));
    }
}
