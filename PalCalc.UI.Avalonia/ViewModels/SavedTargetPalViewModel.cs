using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;
using PalCalc.UI.Avalonia.BreedingTree;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One card in the Target Pals list. The snapshot is the specifier; Session
/// holds the last solve for this card so switching targets is instant.
/// Display strings update whenever the selected card's editor changes.
/// </summary>
public sealed partial class SavedTargetPalViewModel : ViewModelBase
{
    private readonly Action<SavedTargetPalViewModel> _delete;

    public SavedTargetPalViewModel(string id, Action<SavedTargetPalViewModel> delete)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(id);
        ArgumentNullException.ThrowIfNull(delete);

        Id = id;
        _delete = delete;
        DeleteCommand = new RelayCommand(() => _delete(this));
        Snapshot = new TargetPalSnapshot { Id = id };
        RefreshDisplay();
    }

    public string Id { get; }

    public IRelayCommand DeleteCommand { get; }

    /// <summary>
    /// Last specifier captured from the Target form. RememberedSettings saves
    /// its InternalName fields to <c>data/targets.json</c>.
    /// </summary>
    public TargetPalSnapshot Snapshot { get; private set; }

    /// <summary>
    /// Last finished search for this card, or empty when it has not been solved
    /// in this session.
    /// </summary>
    public SolverSessionSnapshot Session { get; set; } = SolverSessionSnapshot.Empty;

    [ObservableProperty]
    public partial bool IsSelected { get; set; }

    [ObservableProperty]
    public partial string SpeciesName { get; private set; } = "No species yet";

    [ObservableProperty]
    public partial string PassivesSummary { get; private set; } = "No passives";

    [ObservableProperty]
    public partial string Initials { get; private set; } = "?";

    [ObservableProperty]
    public partial string? IconUri { get; private set; }

    [ObservableProperty]
    public partial bool HasIcon { get; private set; }

    public void ApplySnapshot(TargetPalSnapshot snapshot)
    {
        ArgumentNullException.ThrowIfNull(snapshot);
        Snapshot = snapshot;
        RefreshDisplay();
    }

    private void RefreshDisplay()
    {
        var pal = Snapshot.Species;
        var name = pal is null
            ? (string.IsNullOrWhiteSpace(Snapshot.SpeciesInternalName) ? "No species yet" : Snapshot.SpeciesInternalName)
            : (string.IsNullOrWhiteSpace(pal.Name) ? pal.InternalName ?? "Unknown pal" : pal.Name);
        SpeciesName = name ?? "No species yet";

        var required = Snapshot.RequiredPassives
            .Select(PassiveName)
            .Where(text => text.Length > 0)
            .ToList();
        var optional = Snapshot.OptionalPassives
            .Select(PassiveName)
            .Where(text => text.Length > 0)
            .ToList();
        var names = required.Concat(optional).ToList();
        if (names.Count > 0)
        {
            PassivesSummary = "Passives: " + string.Join(", ", names);
        }
        else
        {
            var ivs = IvHint(Snapshot.IvHp, Snapshot.IvAttack, Snapshot.IvDefense);
            PassivesSummary = ivs is null ? "No passives" : "No passives · " + ivs;
        }

        var attacks = Snapshot.RequiredAttacks
            .Select(skill => string.IsNullOrWhiteSpace(skill.Name) ? skill.InternalName ?? "" : skill.Name)
            .Where(text => text.Length > 0)
            .ToList();
        if (attacks.Count > 0)
            PassivesSummary += " · Attacks: " + string.Join(", ", attacks);

        var match = PalIconLookup.Match(pal?.InternalName ?? Snapshot.SpeciesInternalName, SpeciesName, PalIconCatalog.FileNames);
        Initials = match.Initials;
        IconUri = match.ResourceUri;
        HasIcon = match.HasIcon;
    }

    private static string PassiveName(PassiveSkill skill) =>
        string.IsNullOrWhiteSpace(skill.Name) ? skill.InternalName ?? "" : skill.Name;

    private static string? IvHint(int hp, int attack, int defense)
    {
        var parts = new List<string>();
        if (hp > 0)
            parts.Add("HP " + hp.ToString(CultureInfo.InvariantCulture));
        if (attack > 0)
            parts.Add("Attack " + attack.ToString(CultureInfo.InvariantCulture));
        if (defense > 0)
            parts.Add("Defense " + defense.ToString(CultureInfo.InvariantCulture));
        return parts.Count == 0 ? null : "IVs " + string.Join(", ", parts);
    }
}
