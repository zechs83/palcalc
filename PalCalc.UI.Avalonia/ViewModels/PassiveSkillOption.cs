using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One standard passive the user can add. Partner-skill effects stay off this list;
/// they aren't traits you breed for on <see cref="PalCalc.Solver.PalSpecifier"/>.
/// </summary>
public partial class PassiveSkillOption : ViewModelBase
{
    private readonly Action<PassiveSkillOption> _add;

    public PassiveSkillOption(PassiveSkill skill, Action<PassiveSkillOption> add)
    {
        ArgumentNullException.ThrowIfNull(skill);
        ArgumentNullException.ThrowIfNull(add);

        Skill = skill;
        _add = add;
        AddCommand = new RelayCommand(() => _add(this), CanAdd);
    }

    public PassiveSkill Skill { get; }

    public string Name => string.IsNullOrWhiteSpace(Skill.Name) ? Skill.InternalName : Skill.Name;

    public string Detail => $"Rank {Skill.Rank}";

    public override string ToString() => Name;

    [ObservableProperty]
    public partial bool IsAvailable { get; private set; } = true;

    [ObservableProperty]
    public partial string WarningText { get; private set; } = "";

    public bool HasWarning => !IsAvailable && WarningText.Length > 0;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(AddLabel))]
    public partial bool IsAdded { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(AddLabel))]
    public partial bool ListIsFull { get; private set; }

    public string AddLabel
    {
        get
        {
            if (IsAdded)
                return "Added";
            if (ListIsFull)
                return "Full";
            return "Add";
        }
    }

    public IRelayCommand AddCommand { get; }

    public bool Matches(string? query)
    {
        if (string.IsNullOrWhiteSpace(query))
            return true;

        return Name.Contains(query.Trim(), StringComparison.OrdinalIgnoreCase);
    }

    public void Refresh(bool added, bool listIsFull)
    {
        IsAdded = added;
        ListIsFull = listIsFull;
        AddCommand.NotifyCanExecuteChanged();
    }

    public void RefreshAvailability(bool available, string warning)
    {
        IsAvailable = available;
        WarningText = available ? "" : warning;
        OnPropertyChanged(nameof(HasWarning));
    }

    private bool CanAdd() => !IsAdded && !ListIsFull;
}
