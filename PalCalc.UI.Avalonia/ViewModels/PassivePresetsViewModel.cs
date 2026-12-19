using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One saved Passive Skill Preset: a name plus up to four required and four
/// optional passives. Presets hold passives only, like the original app.
/// </summary>
public sealed partial class PassivePresetViewModel : ViewModelBase
{
    public PassivePresetViewModel(
        string name,
        IReadOnlyList<PassiveSkill> required,
        IReadOnlyList<PassiveSkill> optional,
        PassivePresetListViewModel owner)
    {
        ArgumentNullException.ThrowIfNull(owner);
        Name = name;
        Required = required;
        Optional = optional;
        ApplyCommand = new RelayCommand(() => owner.Apply(this));
        RenameCommand = new AsyncRelayCommand(() => owner.RenameAsync(this));
        OverwriteCommand = new AsyncRelayCommand(() => owner.OverwriteAsync(this));
        DeleteCommand = new AsyncRelayCommand(() => owner.DeleteAsync(this));
    }

    [ObservableProperty]
    public partial string Name { get; set; }

    public IReadOnlyList<PassiveSkill> Required { get; private set; }

    public IReadOnlyList<PassiveSkill> Optional { get; private set; }

    /// <summary>The passives in the preset, shown under its name and as its tooltip.</summary>
    public string Summary
    {
        get
        {
            var required = Required.Select(NameOf).ToList();
            var optional = Optional.Select(NameOf).ToList();
            if (required.Count == 0 && optional.Count == 0)
                return "No passives";

            var parts = new List<string>();
            if (required.Count > 0)
                parts.Add("Required: " + string.Join(", ", required));
            if (optional.Count > 0)
                parts.Add("Optional: " + string.Join(", ", optional));
            return string.Join(" · ", parts);
        }
    }

    public IRelayCommand ApplyCommand { get; }

    public IAsyncRelayCommand RenameCommand { get; }

    public IAsyncRelayCommand OverwriteCommand { get; }

    public IAsyncRelayCommand DeleteCommand { get; }

    public override string ToString() => Name;

    internal void SetPassives(IReadOnlyList<PassiveSkill> required, IReadOnlyList<PassiveSkill> optional)
    {
        Required = required;
        Optional = optional;
        OnPropertyChanged(nameof(Required));
        OnPropertyChanged(nameof(Optional));
        OnPropertyChanged(nameof(Summary));
    }

    private static string NameOf(PassiveSkill skill) =>
        string.IsNullOrWhiteSpace(skill.Name) ? skill.InternalName ?? "" : skill.Name;
}

/// <summary>
/// The Presets menu beside the passive tabs, working like the original app's:
/// click a preset to fill the Required and Optional passives, save the current
/// passives as a new preset, or rename, overwrite, and delete one. Presets are
/// kept in <c>data/presets.json</c>, so they're there on both the Target tab and
/// the dashboard, every launch. Applying one only fills the editor.
/// </summary>
public sealed partial class PassivePresetListViewModel : ViewModelBase
{
    public const string NewPresetTitle = "New Preset Name";
    public const string NameLabel = "Name";

    private readonly TargetSelectionViewModel _target;

    public PassivePresetListViewModel(TargetSelectionViewModel target)
    {
        ArgumentNullException.ThrowIfNull(target);
        _target = target;
        Presets.CollectionChanged += (_, _) => OnPropertyChanged(nameof(HasPresets));
    }

    /// <summary>Alphabetical, like the original app's menu.</summary>
    public ObservableCollection<PassivePresetViewModel> Presets { get; } = [];

    public bool HasPresets => Presets.Count > 0;

    /// <summary>Raised after a preset is added, renamed, overwritten, or deleted.</summary>
    public event EventHandler? PresetsChanged;

    /// <summary>Asks yes or no (title, message, confirm button). Set by the window.</summary>
    public Func<string, string, string, Task<bool>>? ConfirmAsync { get; set; }

    /// <summary>
    /// Asks for a name (title, label, starting text, validator). The validator returns
    /// an error message, or empty when the name can be used. Returns null on Cancel.
    /// Set by the window.
    /// </summary>
    public Func<string, string, string, Func<string, string>, Task<string?>>? AskNameAsync { get; set; }

    /// <summary>
    /// Empty when <paramref name="name"/> can be used: not blank, and not the name of
    /// another preset. <paramref name="except"/> is the preset being renamed.
    /// </summary>
    public string ValidateName(string? name, PassivePresetViewModel? except = null)
    {
        var trimmed = name?.Trim() ?? "";
        if (trimmed.Length == 0)
            return "Enter a name.";

        var taken = Presets.Any(preset =>
            !ReferenceEquals(preset, except)
            && string.Equals(preset.Name, trimmed, StringComparison.OrdinalIgnoreCase));
        return taken ? $"There's already a preset named \"{trimmed}\"." : "";
    }

    /// <summary>"Save passives as new preset...": names the editor's current passives.</summary>
    [RelayCommand]
    private async Task SaveNewAsync()
    {
        if (AskNameAsync is null)
            return;

        var name = await AskNameAsync(NewPresetTitle, NameLabel, "", text => ValidateName(text));
        if (name is null || ValidateName(name).Length > 0)
            return;

        Add(name.Trim(), _target.CurrentRequiredPassives, _target.CurrentOptionalPassives);
    }

    /// <summary>Adds a preset in alphabetical order and saves. Used by Save new and by tests.</summary>
    public PassivePresetViewModel Add(string name, IEnumerable<PassiveSkill> required, IEnumerable<PassiveSkill> optional)
    {
        var preset = new PassivePresetViewModel(name, Clean(required), Clean(optional), this);
        Insert(preset);
        PresetsChanged?.Invoke(this, EventArgs.Empty);
        return preset;
    }

    /// <summary>Fills Required and Optional with the preset's passives. Species, gender, IVs, and attacks stay.</summary>
    public void Apply(PassivePresetViewModel preset)
    {
        ArgumentNullException.ThrowIfNull(preset);
        _target.ApplyPassives(preset.Required, preset.Optional);
    }

    public async Task RenameAsync(PassivePresetViewModel preset)
    {
        if (AskNameAsync is null)
            return;

        var name = await AskNameAsync($"Rename Preset '{preset.Name}'", NameLabel, preset.Name, text => ValidateName(text, preset));
        if (name is null || ValidateName(name, preset).Length > 0)
            return;

        preset.Name = name.Trim();
        Presets.Remove(preset);
        Insert(preset);
        PresetsChanged?.Invoke(this, EventArgs.Empty);
    }

    /// <summary>Replaces the preset's passives with the editor's, after a confirm.</summary>
    public async Task OverwriteAsync(PassivePresetViewModel preset)
    {
        if (ConfirmAsync is null)
            return;

        var ok = await ConfirmAsync(
            "Overwrite Preset",
            $"Overwrite the preset '{preset.Name}' with the current selection of required and optional passive skills?",
            "Overwrite");
        if (!ok)
            return;

        preset.SetPassives(Clean(_target.CurrentRequiredPassives), Clean(_target.CurrentOptionalPassives));
        PresetsChanged?.Invoke(this, EventArgs.Empty);
    }

    public async Task DeleteAsync(PassivePresetViewModel preset)
    {
        if (ConfirmAsync is null)
            return;

        var ok = await ConfirmAsync("Delete Preset", $"Delete the preset '{preset.Name}'?", "Delete");
        if (!ok)
            return;

        Presets.Remove(preset);
        PresetsChanged?.Invoke(this, EventArgs.Empty);
    }

    /// <summary>Loads saved presets at startup without raising <see cref="PresetsChanged"/>.</summary>
    public void Restore(IEnumerable<(string Name, IReadOnlyList<PassiveSkill> Required, IReadOnlyList<PassiveSkill> Optional)> presets)
    {
        Presets.Clear();
        foreach (var (name, required, optional) in presets)
        {
            var trimmed = name?.Trim() ?? "";
            if (ValidateName(trimmed).Length > 0)
                continue;
            Insert(new PassivePresetViewModel(trimmed, Clean(required), Clean(optional), this));
        }
    }

    private void Insert(PassivePresetViewModel preset)
    {
        var index = 0;
        while (index < Presets.Count
            && string.Compare(Presets[index].Name, preset.Name, StringComparison.CurrentCultureIgnoreCase) <= 0)
        {
            index++;
        }
        Presets.Insert(index, preset);
    }

    private static List<PassiveSkill> Clean(IEnumerable<PassiveSkill>? skills) =>
        (skills ?? [])
            .Where(skill => skill is not null)
            .Distinct()
            .Take(GameConstants.MaxTotalPassives)
            .ToList();
}
