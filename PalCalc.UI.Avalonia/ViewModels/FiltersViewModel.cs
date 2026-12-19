using System.Collections.ObjectModel;
using System.Globalization;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// Guild/player, container, wild-parent, and bred-parent filters. The Filters
/// tab binds the guild tree, containers, and pal lists. Solve reads
/// <see cref="SourcePals"/>, and the Breeding Dashboard &amp; Tree workspace binds this same
/// object so a checkbox there stays in sync. Load save shows every pal.
/// </summary>
public partial class FiltersViewModel : ViewModelBase
{
    private readonly LoadSaveViewModel _loadSave;
    private readonly List<SourceContainerOption> _containers;
    private List<PalInstance> _sourcePals = [];
    private bool _ready;
    private bool _rewritingTree;
    // Checked players per world folder, newest first. A reload clears the tree
    // before the new read lands, so the boxes come back from here instead.
    // The settings file keeps this list between runs.
    private List<WorldPlayerSelection> _playersByWorld = [];
    public const int MaxRememberedWorlds = 20;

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

    /// <summary>
    /// Checked players for each world the user has filtered, newest first.
    /// </summary>
    public IReadOnlyList<WorldPlayerSelection> PlayersByWorld => _playersByWorld;

    /// <summary>
    /// Puts back remembered player checks. They apply the next time that world loads,
    /// or right away if it is already loaded and nothing is checked yet.
    /// </summary>
    public void RestorePlayersByWorld(IEnumerable<WorldPlayerSelection>? selections)
    {
        _playersByWorld = (selections ?? [])
            .Where(item => item is not null && !string.IsNullOrWhiteSpace(item.WorldFolder))
            .GroupBy(item => item.WorldFolder, SaveLocator.PathComparer)
            .Select(group => new WorldPlayerSelection
            {
                WorldFolder = group.Key,
                PlayerIds = (group.First().PlayerIds ?? []).Where(id => !string.IsNullOrWhiteSpace(id)).Distinct(StringComparer.OrdinalIgnoreCase).ToList(),
            })
            .Take(MaxRememberedWorlds)
            .ToList();

        if (_loadSave.CurrentSave is not null && !Guilds.SelectMany(guild => guild.Players).Any(player => player.IsChecked))
        {
            // Drop the all-unchecked tree so the rebuild reads the remembered boxes.
            _rewritingTree = true;
            Guilds.Clear();
            _rewritingTree = false;
            ReloadFromSave();
        }
    }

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

            if (!hadTree)
            {
                // A fresh tree for this world: use the boxes remembered for it.
                previouslyChecked = RememberedPlayers(save.WorldFolder);
                hadTree = previouslyChecked.Count > 0;
            }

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
            // A new save starts with every player unchecked. A rebuild of the same
            // tree, or a reload of a world checked before, keeps the boxes the user set.
            if (hadTree && previouslyChecked.Contains(player.PlayerId))
                node.SetCheckedQuietly(true);
            return node;
        });
        return new GuildFilterNode(guild, nodes, OnTreeEdited);
    }

    private void OnTreeEdited()
    {
        if (!_ready || _rewritingTree)
            return;

        RememberCheckedPlayers();
        RecomputeSources();
        Publish();
    }

    /// <summary>
    /// Puts every filter back to a new window's defaults: default containers, the
    /// default wild and bred allow lists, and every guild and player unchecked,
    /// including the checks remembered for other saves.
    /// </summary>
    public void ResetToDefaults()
    {
        foreach (var container in _containers)
            container.IsIncluded = container.IsDefaultIncluded;

        WildPals.ResetToDefaultsCommand.Execute(null);
        BredPals.ResetToDefaultsCommand.Execute(null);

        // With nothing remembered and no tree to copy from, the rebuild starts every
        // guild and player unchecked, the same as a save loaded for the first time.
        _playersByWorld = [];
        _rewritingTree = true;
        Guilds.Clear();
        _rewritingTree = false;
        ReloadFromSave();
    }

    private HashSet<string> RememberedPlayers(string? worldFolder)
    {
        var match = string.IsNullOrWhiteSpace(worldFolder)
            ? null
            : _playersByWorld.FirstOrDefault(item => SaveLocator.PathComparer.Equals(item.WorldFolder, worldFolder));
        return (match?.PlayerIds ?? []).ToHashSet(StringComparer.OrdinalIgnoreCase);
    }

    private void RememberCheckedPlayers()
    {
        var folder = _loadSave.CurrentSave?.WorldFolder;
        if (string.IsNullOrWhiteSpace(folder))
            return;

        var ids = Guilds
            .SelectMany(guild => guild.Players)
            .Where(player => player.IsChecked && !string.IsNullOrWhiteSpace(player.PlayerId))
            .Select(player => player.PlayerId)
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .ToList();
        var rest = _playersByWorld.Where(item => !SaveLocator.PathComparer.Equals(item.WorldFolder, folder));
        _playersByWorld = new[] { new WorldPlayerSelection { WorldFolder = folder, PlayerIds = ids } }
            .Concat(rest)
            .Take(MaxRememberedWorlds)
            .ToList();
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
            return "This save has one player. Check that guild or player to include their pals.";

        return "Check a guild to include every player in it, or pick any combination of players. Base pals follow the guild. Guilds and players start unchecked.";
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
