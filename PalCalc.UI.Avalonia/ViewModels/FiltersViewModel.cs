using System.Collections.ObjectModel;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Guild/player, container, wild-parent, and bred-parent filters. The Load save
/// tab binds the guild tree, the Filters tab binds the same tree plus containers
/// and pal lists, Solve reads <see cref="SourcePals"/>, and the Breeding tree
/// workspace binds this same object so a checkbox there stays in sync.
/// </summary>
public partial class FiltersViewModel : ViewModelBase
{
    private readonly LoadSaveViewModel _loadSave;
    private readonly List<SourceContainerOption> _containers;
    private List<PalInstance> _sourcePals = [];
    private bool _ready;
    private bool _rewritingTree;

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
            new("custom", "Custom containers", "Pals kept outside the save. This window has none yet.", true, LocationType.Custom, OnContainerEdited),
            new("expedition", "Expedition", "Pals currently away on an expedition.", true, null, OnContainerEdited),
        ];
        foreach (var container in _containers)
            Containers.Add(container);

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

    public ObservableCollection<GuildFilterNode> Guilds { get; } = [];

    public ObservableCollection<SourceContainerOption> Containers { get; } = [];

    /// <summary>
    /// Owned pals that survive the guild/player and container filters. Solve
    /// passes this list to BreedingSolver instead of every pal in the save.
    /// </summary>
    public IReadOnlyList<PalInstance> SourcePals => _sourcePals;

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

        var players = Guilds.SelectMany(guild => guild.Players).ToList();
        var selectedPlayers = players
            .Where(player => player.IsChecked && !string.IsNullOrWhiteSpace(player.PlayerId))
            .Select(player => player.PlayerId)
            .ToList();
        var fullGuilds = Guilds
            .Where(guild => guild.IsFullyChecked && !string.IsNullOrWhiteSpace(guild.GuildId))
            .Select(guild => guild.GuildId)
            .ToList();

        return new SourceFilterSelection
        {
            IncludeAllPlayers = players.Count == 0 || players.All(player => player.IsChecked),
            SelectedPlayerIds = selectedPlayers,
            FullySelectedGuildIds = fullGuilds,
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

    /// <summary>
    /// Whether the Load save pal list should show this pal under the current
    /// guild/player checks. Container toggles stay on the Filters tab.
    /// </summary>
    public bool IncludesInPalList(PalInstance pal)
    {
        ArgumentNullException.ThrowIfNull(pal);
        return SourcePalFilter.MatchesGuildOrPlayer(_loadSave.CurrentSave, pal, CurrentSelection());
    }

    public string Stamp()
    {
        var selection = CurrentSelection();
        return string.Join(
            "|",
            selection.IncludeAllPlayers,
            string.Join(",", selection.SelectedPlayerIds.OrderBy(id => id, StringComparer.OrdinalIgnoreCase)),
            string.Join(",", selection.FullySelectedGuildIds.OrderBy(id => id, StringComparer.OrdinalIgnoreCase)),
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

    private void ReloadFromSave()
    {
        HasSave = _loadSave.HasSave;
        RebuildGuilds();
        RecomputeSources();
        Publish();
    }

    private void RebuildGuilds()
    {
        var previouslyChecked = Guilds
            .SelectMany(guild => guild.Players)
            .Where(player => player.IsChecked && !string.IsNullOrWhiteSpace(player.PlayerId))
            .Select(player => player.PlayerId)
            .ToHashSet(StringComparer.OrdinalIgnoreCase);
        var hadTree = Guilds.Count > 0;

        _rewritingTree = true;
        Guilds.Clear();

        var save = _loadSave.CurrentSave;
        if (save is not null)
        {
            var playersById = (save.Players ?? [])
                .Where(player => player is not null && !string.IsNullOrWhiteSpace(player.PlayerId))
                .GroupBy(player => player.PlayerId, StringComparer.OrdinalIgnoreCase)
                .ToDictionary(group => group.Key, group => group.First(), StringComparer.OrdinalIgnoreCase);

            var placed = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var guild in (save.Guilds ?? [])
                .Where(guild => guild is not null)
                .OrderBy(guild => GuildSortName(guild), StringComparer.OrdinalIgnoreCase))
            {
                var members = (guild.MemberIds ?? [])
                    .Where(id => !string.IsNullOrWhiteSpace(id) && playersById.ContainsKey(id))
                    .Select(id => playersById[id])
                    .OrderBy(player => player.Name ?? "", StringComparer.OrdinalIgnoreCase)
                    .ThenBy(player => player.PlayerId ?? "", StringComparer.OrdinalIgnoreCase)
                    .ToList();
                if (members.Count == 0)
                    continue;

                Guilds.Add(MakeGuild(guild, members, previouslyChecked, hadTree));
                foreach (var member in members)
                    placed.Add(member.PlayerId);
            }

            // Players the reader didn't put in a guild still need a checkbox.
            var leftover = playersById.Values
                .Where(player => !placed.Contains(player.PlayerId))
                .OrderBy(player => player.Name ?? "", StringComparer.OrdinalIgnoreCase)
                .ToList();
            if (leftover.Count > 0)
            {
                var orphanGuild = new GuildInstance
                {
                    Id = "__UNKNOWN_ID__",
                    InternalName = "__NO_GUILD__",
                    Name = "(No Guild)",
                    MemberIds = leftover.Select(player => player.PlayerId).ToList(),
                };
                Guilds.Add(MakeGuild(orphanGuild, leftover, previouslyChecked, hadTree));
            }
        }

        _rewritingTree = false;
    }

    private GuildFilterNode MakeGuild(
        GuildInstance guild,
        IReadOnlyList<PlayerInstance> members,
        HashSet<string> previouslyChecked,
        bool hadTree)
    {
        var nodes = members.Select(player =>
        {
            var node = new PlayerFilterNode(player, OnTreeEdited);
            // A new save starts with every player checked. A rebuild of the same
            // tree keeps the boxes the user already set.
            if (hadTree && !previouslyChecked.Contains(player.PlayerId))
                node.SetCheckedQuietly(false);
            return node;
        });
        return new GuildFilterNode(guild, nodes, OnTreeEdited);
    }

    private void OnTreeEdited()
    {
        if (!_ready || _rewritingTree)
            return;

        RecomputeSources();
        Publish();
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
            PlayerHelp = "After a save loads, check the guilds and players whose pals should be included.";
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
            return "This save has one player, so every guild and player starts checked.";

        return "Check a guild to include every player in it, or pick any combination of players. Base pals follow the guild.";
    }

    private void Publish()
    {
        if (!_ready)
            return;

        SettingsChanged?.Invoke(this, EventArgs.Empty);
    }

    private static string GuildSortName(GuildInstance guild)
    {
        if (guild.InternalName == "__NO_GUILD__" || guild.Id == "__UNKNOWN_ID__")
            return "\uFFFF";
        if (!string.IsNullOrWhiteSpace(guild.Name))
            return guild.Name;
        return guild.InternalName ?? "";
    }

    private static string Plural(int count, string word) => count == 1 ? word : word + "s";
}
