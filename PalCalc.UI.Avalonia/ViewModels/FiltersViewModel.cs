using System.Collections.ObjectModel;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Player, container, wild-parent, and bred-parent filters. The Load save tab
/// binds the player picker, the Filters tab binds the rest, and Solve reads
/// <see cref="SourcePals"/> plus the two pal lists. PR #8 can bind this same
/// object on the all-in-one Breeding tree workspace.
/// </summary>
public partial class FiltersViewModel : ViewModelBase
{
    private readonly LoadSaveViewModel _loadSave;
    private readonly List<SourceContainerOption> _containers;
    private List<PalInstance> _sourcePals = [];
    private bool _ready;
    private bool _rewritingPlayers;

    public FiltersViewModel(LoadSaveViewModel loadSave, PalDB db)
    {
        ArgumentNullException.ThrowIfNull(loadSave);
        ArgumentNullException.ThrowIfNull(db);

        _loadSave = loadSave;
        WildPals = new PalAllowListViewModel(db, wildParents: true);
        BredPals = new PalAllowListViewModel(db, wildParents: false);
        WildPals.SettingsChanged += (_, _) => Publish();
        BredPals.SettingsChanged += (_, _) => Publish();

        _containers =
        [
            new("palbox", "Palbox", "Pals stored in a player's Palbox.", true, LocationType.Palbox, OnContainerEdited),
            new("party", "Party", "Pals in a player's party.", true, LocationType.PlayerParty, OnContainerEdited),
            new("base", "Base", "Workers assigned to a guild base.", true, LocationType.Base, OnContainerEdited),
            new("cages", "Viewing cages", "Pals sitting in viewing cages.", true, LocationType.ViewingCage, OnContainerEdited),
            new("dps", "Dimensional Pal Storage", "Pals in Dimensional Pal Storage.", true, LocationType.DimensionalPalStorage, OnContainerEdited),
            new("gps", "Global Palbox", "Pals in Global Pal Storage, which can come from another world.", true, LocationType.GlobalPalStorage, OnContainerEdited),
            new("custom", "Custom containers", "Pals PalCalc keeps outside the save. This window has none yet.", true, LocationType.Custom, OnContainerEdited),
            new("expedition", "Expedition", "Pals currently away on an expedition.", true, null, OnContainerEdited),
        ];
        foreach (var container in _containers)
            Containers.Add(container);

        PlayerChoices.Add(PlayerFilterChoice.AllPlayers);
        SelectedPlayer = PlayerFilterChoice.AllPlayers;

        _loadSave.PropertyChanged += (_, args) =>
        {
            if (args.PropertyName is nameof(LoadSaveViewModel.HasSave)
                or nameof(LoadSaveViewModel.Pals)
                or nameof(LoadSaveViewModel.CurrentSave)
                or nameof(LoadSaveViewModel.IsLoading))
            {
                ReloadFromSave();
            }
        };

        _ready = true;
        ReloadFromSave();
    }

    /// <summary>
    /// Raised when the included source pals or the allowed wild/bred lists change.
    /// </summary>
    public event EventHandler? SettingsChanged;

    public PalAllowListViewModel WildPals { get; }

    public PalAllowListViewModel BredPals { get; }

    public ObservableCollection<PlayerFilterChoice> PlayerChoices { get; } = [];

    public ObservableCollection<SourceContainerOption> Containers { get; } = [];

    /// <summary>
    /// Owned pals that survive the player and container filters. Solve passes
    /// this list to BreedingSolver instead of every pal in the save.
    /// </summary>
    public IReadOnlyList<PalInstance> SourcePals => _sourcePals;

    [ObservableProperty]
    public partial PlayerFilterChoice? SelectedPlayer { get; set; }

    [ObservableProperty]
    public partial string IncludedSummary { get; private set; } = "";

    [ObservableProperty]
    public partial string PlayerHelp { get; private set; } = "";

    [ObservableProperty]
    public partial bool HasSave { get; private set; }

    public bool IsEditingEnabled
    {
        get => WildPals.IsEditingEnabled;
        set
        {
            WildPals.IsEditingEnabled = value;
            BredPals.IsEditingEnabled = value;
            OnPropertyChanged();
        }
    }

    public SourceFilterSelection CurrentSelection()
    {
        bool Included(string key) => _containers.First(container => container.Key == key).IsIncluded;

        return new SourceFilterSelection
        {
            PlayerId = SelectedPlayer?.PlayerId,
            IncludePalboxPals = Included("palbox"),
            IncludePartyPals = Included("party"),
            IncludeBasePals = Included("base"),
            IncludeCagedPals = Included("cages"),
            IncludeDimensionalStoragePals = Included("dps"),
            IncludeGlobalStoragePals = Included("gps"),
            IncludeCustomPals = Included("custom"),
            IncludeExpeditionPals = Included("expedition"),
        };
    }

    public string Stamp()
    {
        var selection = CurrentSelection();
        return string.Join(
            "|",
            selection.PlayerId ?? "all",
            selection.IncludePalboxPals,
            selection.IncludePartyPals,
            selection.IncludeBasePals,
            selection.IncludeCagedPals,
            selection.IncludeDimensionalStoragePals,
            selection.IncludeGlobalStoragePals,
            selection.IncludeCustomPals,
            selection.IncludeExpeditionPals,
            WildPals.Stamp(),
            BredPals.Stamp());
    }

    partial void OnSelectedPlayerChanged(PlayerFilterChoice? value)
    {
        if (!_ready || _rewritingPlayers)
            return;

        if (value is null)
        {
            _rewritingPlayers = true;
            SelectedPlayer = PlayerChoices.FirstOrDefault() ?? PlayerFilterChoice.AllPlayers;
            _rewritingPlayers = false;
        }

        RecomputeSources();
        Publish();
    }

    private void ReloadFromSave()
    {
        HasSave = _loadSave.HasSave;
        RebuildPlayers();
        RecomputeSources();
        Publish();
    }

    private void RebuildPlayers()
    {
        var previousId = SelectedPlayer?.PlayerId;
        _rewritingPlayers = true;
        PlayerChoices.Clear();
        PlayerChoices.Add(PlayerFilterChoice.AllPlayers);

        var save = _loadSave.CurrentSave;
        if (save is not null)
        {
            foreach (var player in save.Players
                .Where(player => player is not null)
                .OrderBy(player => player.Name ?? "", StringComparer.OrdinalIgnoreCase)
                .ThenBy(player => player.PlayerId ?? "", StringComparer.OrdinalIgnoreCase))
            {
                PlayerChoices.Add(new PlayerFilterChoice(player.PlayerId, PlayerLabel(player)));
            }
        }

        // A reload starts from All players so a single-player save needs no extra click.
        // If the same world still has the previously chosen player, keep that choice
        // only when the id is still present; otherwise fall back to everyone.
        SelectedPlayer = PlayerChoices.FirstOrDefault(choice =>
                !choice.IsAllPlayers
                && previousId is not null
                && string.Equals(choice.PlayerId, previousId, StringComparison.OrdinalIgnoreCase))
            ?? PlayerFilterChoice.AllPlayers;
        _rewritingPlayers = false;
    }

    private void OnContainerEdited()
    {
        if (!_ready)
            return;

        RecomputeSources();
        Publish();
    }

    private void RecomputeSources()
    {
        var save = _loadSave.CurrentSave;
        var selection = CurrentSelection();
        _sourcePals = SourcePalFilter.Apply(save, selection).ToList();
        OnPropertyChanged(nameof(SourcePals));

        foreach (var container in _containers)
        {
            container.PalCount = container.LocationType is LocationType type
                ? SourcePalFilter.CountIn(save, selection, type)
                : SourcePalFilter.CountExpedition(save, selection);
        }

        var included = _sourcePals.Count;
        var total = save?.Pals?.Count ?? 0;
        if (!_loadSave.HasSave)
        {
            IncludedSummary = "Load a save to choose which pals the solver may use.";
            PlayerHelp = "After a save loads, pick All players or one player from that world.";
        }
        else if (total == 0)
        {
            IncludedSummary = "This save has no pals. Wild pals can still be used if you allow them.";
            PlayerHelp = PlayerHelpText(save);
        }
        else if (included == total)
        {
            IncludedSummary = $"{included.ToString(CultureInfo.InvariantCulture)} {Plural(included, "pal")} included as source pals.";
            PlayerHelp = PlayerHelpText(save);
        }
        else
        {
            IncludedSummary =
                $"{included.ToString(CultureInfo.InvariantCulture)} of {total.ToString(CultureInfo.InvariantCulture)} pals included as source pals.";
            PlayerHelp = PlayerHelpText(save);
        }
    }

    private string PlayerHelpText(LoadedSave? save)
    {
        var players = save?.Players?.Count ?? 0;
        if (players <= 1)
            return "This save has one player, so All players already includes every owned pal.";

        return "Pick All players, or one player, to choose whose pals the solver may use. Base pals follow that player's guild.";
    }

    private void Publish()
    {
        if (!_ready)
            return;

        SettingsChanged?.Invoke(this, EventArgs.Empty);
    }

    private static string PlayerLabel(PlayerInstance player)
    {
        if (!string.IsNullOrWhiteSpace(player.Name))
            return player.Name.Trim();
        if (!string.IsNullOrWhiteSpace(player.PlayerId))
            return player.PlayerId;
        return "Unnamed player";
    }

    private static string Plural(int count, string word) => count == 1 ? word : word + "s";
}
