using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// A passive already on the target. Required goes to <c>PalSpecifier.RequiredPassives</c>;
/// optional goes to <c>OptionalPassives</c>, which the solver keeps when there's room
/// but does not demand.
/// </summary>
public partial class SelectedPassiveViewModel : ViewModelBase
{
    private readonly Action _onChanged;
    private readonly Action<SelectedPassiveViewModel> _onRemove;
    private bool _ready;

    public SelectedPassiveViewModel(
        PassiveSkill skill,
        Action onChanged,
        Action<SelectedPassiveViewModel> onRemove)
    {
        ArgumentNullException.ThrowIfNull(skill);
        ArgumentNullException.ThrowIfNull(onChanged);
        ArgumentNullException.ThrowIfNull(onRemove);

        Skill = skill;
        _onChanged = onChanged;
        _onRemove = onRemove;
        RemoveCommand = new RelayCommand(() => _onRemove(this));
        ToggleRequiredCommand = new RelayCommand(() => IsRequired = !IsRequired);

        // Default is required. The first assignment happens before _ready, so it
        // doesn't refresh the parent while this row is still being added.
        IsRequired = true;
        _ready = true;
    }

    public PassiveSkill Skill { get; }

    public string Name => string.IsNullOrWhiteSpace(Skill.Name) ? Skill.InternalName : Skill.Name;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(RequirementLabel))]
    public partial bool IsRequired { get; set; }

    public string RequirementLabel => IsRequired ? "Required" : "Optional";

    public IRelayCommand RemoveCommand { get; }

    public IRelayCommand ToggleRequiredCommand { get; }

    partial void OnIsRequiredChanged(bool value)
    {
        // The constructor sets the default before _ready, and that first write isn't a user edit.
        if (_ready)
            _onChanged();
    }
}
