using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;

namespace PalCalc.UI.Avalonia.ViewModels;

public partial class LoadSaveViewModel : ViewModelBase
{
    private readonly ISaveLoadService _saves;
    private readonly ISaveFilePicker _files;
    private readonly List<PalRowViewModel> _allPals = [];
    // The solver needs the model objects, not the formatted rows. Replacing the list
    // (instead of clearing it) keeps a search that already copied the old pals stable.
    private List<PalInstance> _pals = [];
    // PlayerId to display name, so the breeding tree can say "Owned by …".
    private Dictionary<string, string> _ownerNames = new(StringComparer.OrdinalIgnoreCase);
    // Filters reads this snapshot for players, bases, and containers. Replacing
    // it (instead of mutating) keeps a search that already copied pals stable.
    private LoadedSave? _currentSave;
    // int.MinValue so the first real size always counts as a change, even if it is 6×5.
    private int _appliedPalboxWidth = int.MinValue;
    private int _appliedPalboxHeight = int.MinValue;
    private readonly Func<IReadOnlyList<DetectedSave>> _detectSaves;
    // Saves opened before, newest first. The settings file keeps this list.
    private List<RecentSaveEntry> _recent = [];
    private IReadOnlyList<DetectedSave> _detected = [];
    // True while SaveChoices is rebuilt, so the ComboBox clearing its selection
    // doesn't count as the user picking something.
    private bool _rebuildingChoices;
    // The cleaned path the current save was read from. Reload compares the box to
    // this and to WorldFolder, since a parent folder can resolve to a world inside it.
    private string _loadedPath = "";

    /// <param name="detectSaves">Finds Steam saves on this computer. Defaults to none, so tests
    /// never scan the real disk; the app passes <see cref="SaveLocator.FindAll()"/>.</param>
    public LoadSaveViewModel(
        ISaveLoadService saves,
        ISaveFilePicker files,
        Func<IReadOnlyList<DetectedSave>>? detectSaves = null)
    {
        _saves = saves;
        _files = files;
        _detectSaves = detectSaves ?? (() => []);
        // The same object the Solve tab reads when it builds BreedingSolverSettings.
        // Location labels subscribe here so a Palbox size edit renumbers the list.
        GameSettings = new GameSettingsViewModel();
        GameSettings.SettingsChanged += (_, _) => ApplyPalboxLabels();
    }

    public GameSettingsViewModel GameSettings { get; }

    /// <summary>
    /// Shared source filters. Load save no longer edits the guild/player tree;
    /// Filters and the Breeding Dashboard &amp; Tree Source Pals pane do. The object stays
    /// attached so a load still rebuilds those checkboxes.
    /// </summary>
    public FiltersViewModel? Filters { get; private set; }

    /// <summary>
    /// Game Settings starts collapsed so the save path and pal list stay in view.
    /// </summary>
    [ObservableProperty]
    public partial bool GameSettingsExpanded { get; set; }

    /// <summary>
    /// Lets the window share one <see cref="FiltersViewModel"/> with this screen.
    /// </summary>
    public void AttachFilters(FiltersViewModel filters)
    {
        ArgumentNullException.ThrowIfNull(filters);
        Filters = filters;
        OnPropertyChanged(nameof(Filters));
        RefreshFilter();
    }

    [ObservableProperty]
    public partial string SavePath { get; set; } = "";

    /// <summary>
    /// The Load save dropdown: recent saves first, then Steam saves found on this
    /// computer, plus the browsed file when it is in neither list.
    /// </summary>
    public ObservableCollection<SaveChoice> SaveChoices { get; } = [];

    [ObservableProperty]
    public partial SaveChoice? SelectedSaveChoice { get; set; }

    /// <summary>
    /// A problem reading or writing the settings files, shown under the save row. Empty when fine.
    /// </summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(HasSettingsNotice))]
    public partial string SettingsNotice { get; set; } = "";

    public bool HasSettingsNotice => !string.IsNullOrWhiteSpace(SettingsNotice);

    /// <summary>Saves opened before, newest first, for the settings file.</summary>
    public IReadOnlyList<RecentSaveEntry> RecentSaves => _recent;

    /// <summary>
    /// Raised after a load succeeds, so the remembered save path and recent list can be written.
    /// </summary>
    public event EventHandler? RememberedSavesChanged;

    /// <summary>
    /// "Start here next time" on the dashboard's top bar. When true, the next launch
    /// loads the last save on its own and opens Breeding Dashboard &amp; Tree. Loading
    /// a save by hand never changes tabs. Saved in <c>data/settings.json</c>.
    /// </summary>
    [ObservableProperty]
    public partial bool StartOnDashboard { get; set; }

    /// <summary>
    /// "Reload" when the box names the save already on screen, otherwise "Load".
    /// </summary>
    public string LoadButtonLabel => IsShowingSelectedSave ? "Reload" : "Load";

    public string LoadButtonTip => IsShowingSelectedSave
        ? "Read this save again to pick up changes made in the game since it was loaded. Filters and Target Pals stay as they are."
        : "Read the chosen save.";

    public bool HasSaveChoices => SaveChoices.Count > 0;

    private bool IsShowingSelectedSave
    {
        get
        {
            if (!HasSave)
                return false;

            var current = SaveFolderResolver.NormalizeSavePath(SavePath);
            return (_loadedPath.Length > 0 && SaveLocator.PathComparer.Equals(current, _loadedPath))
                || (WorldFolder.Length > 0 && SaveLocator.PathComparer.Equals(current, WorldFolder));
        }
    }

    /// <summary>
    /// Puts the remembered save path and recent list back, without loading anything.
    /// </summary>
    public void RestoreRemembered(string? lastSavePath, IEnumerable<RecentSaveEntry>? recent)
    {
        _recent = (recent ?? [])
            .Where(entry => entry is not null && !string.IsNullOrWhiteSpace(entry.Path))
            .GroupBy(entry => entry.Path, SaveLocator.PathComparer)
            .Select(group => group.OrderByDescending(entry => entry.LastOpenedUtc).First())
            .OrderByDescending(entry => entry.LastOpenedUtc)
            .Take(RecentSaveList.MaxEntries)
            .ToList();

        if (!string.IsNullOrWhiteSpace(lastSavePath))
            SavePath = lastSavePath.Trim();

        RebuildChoices();
    }

    /// <summary>
    /// Looks for Steam saves in the background and adds them to the dropdown.
    /// When nothing was remembered, the most recently played world is put in the
    /// box, so a first run needs only one click on Load.
    /// </summary>
    public async Task DetectSavesAsync()
    {
        IReadOnlyList<DetectedSave> found;
        try
        {
            found = await Task.Run(_detectSaves);
        }
        catch (Exception)
        {
            // Detection is a convenience. Browse still works if it fails.
            found = [];
        }

        _detected = found ?? [];
        if (string.IsNullOrWhiteSpace(SavePath) && !IsLoading && _detected.Count > 0)
            SavePath = _detected[0].WorldFolder;

        RebuildChoices();
    }
    [ObservableProperty]
    public partial string SearchText { get; set; } = "";

    [ObservableProperty]
    public partial bool IsLoading { get; private set; }

    [ObservableProperty]
    public partial string? ErrorMessage { get; private set; }

    [ObservableProperty]
    public partial bool HasSave { get; private set; }

    [ObservableProperty]
    public partial string WorldName { get; private set; } = "";

    /// <summary>
    /// Save panel text for the Breeding Dashboard &amp; Tree sidebar. Uses the world name and,
    /// when LevelMeta has it, the in-game day. Never includes the filesystem path.
    /// </summary>
    public string SavePanelLabel
    {
        get
        {
            if (!HasSave)
                return "";

            var name = string.IsNullOrWhiteSpace(WorldName) ? "Loaded save" : WorldName.Trim();
            return CurrentSave?.InGameDay is int day
                ? $"{name} (Day {day})"
                : name;
        }
    }

    [ObservableProperty]
    public partial string WorldFolder { get; private set; } = "";

    [ObservableProperty]
    public partial string DetailLine { get; private set; } = "";

    [ObservableProperty]
    public partial string CountsLine { get; private set; } = "";

    [ObservableProperty]
    public partial string PlayersLine { get; private set; } = "";

    [ObservableProperty]
    public partial string GuildsLine { get; private set; } = "";

    [ObservableProperty]
    public partial string ModifiedLine { get; private set; } = "";

    [ObservableProperty]
    public partial string ListStatus { get; private set; } = "";

    [ObservableProperty]
    public partial int PalCount { get; private set; }

    [ObservableProperty]
    public partial int PlayerCount { get; private set; }

    [ObservableProperty]
    public partial int GuildCount { get; private set; }

    public ObservableCollection<PalRowViewModel> FilteredPals { get; } = [];

    /// <summary>
    /// Pals from the loaded save, in save order. The search box filters
    /// <see cref="FilteredPals"/>. Guild, player, and container checks live on
    /// Filters and do not hide rows here. Solve reads
    /// <see cref="FiltersViewModel.SourcePals"/>.
    /// </summary>
    public IReadOnlyList<PalInstance> Pals => _pals;

    /// <summary>
    /// The last successful load, including players, guilds, bases, and containers.
    /// Null when nothing is loaded.
    /// </summary>
    public LoadedSave? CurrentSave => _currentSave;

    /// <summary>
    /// Names for pal owners in the loaded save. Empty until a save loads.
    /// </summary>
    public IReadOnlyDictionary<string, string> OwnerNames => _ownerNames;

    public bool HasError => !string.IsNullOrWhiteSpace(ErrorMessage);

    public bool HasDetail => HasSave && !string.IsNullOrEmpty(DetailLine);

    public bool CanEditPath => !IsLoading;

    public bool CanFilter => HasSave && !IsLoading;

    public bool ShowWelcome => !HasSave && !IsLoading && !HasError;

    [RelayCommand(CanExecute = nameof(CanLoad))]
    private async Task LoadAsync()
    {
        IsLoading = true;
        ErrorMessage = null;
        ClearLoaded();

        try
        {
            // Browse and the text box both accept Level.sav, another file in that folder,
            // or the folder itself. Normalize first so the read gets the folder and the
            // box drops quotes, extra spaces, and the file name.
            var path = SaveFolderResolver.NormalizeSavePath(SavePath);
            if (!string.Equals(path, SavePath, StringComparison.Ordinal))
                SavePath = path;

            // Level.sav is decompressed and walked on this call. Doing that on the UI
            // thread freezes the window, so the parse runs in the background and we
            // only touch these properties after the await (back on the UI thread).
            var save = await Task.Run(() => _saves.Load(path));
            _loadedPath = path;
            Show(save);
            Remember(save);
        }
        catch (SaveLoadException ex)
        {
            ErrorMessage = ex.Message;
        }
        catch (Exception ex)
        {
            ErrorMessage = "Something went wrong while loading that save. " + ex.Message;
        }
        finally
        {
            IsLoading = false;
        }
    }

    [RelayCommand(CanExecute = nameof(CanBrowse))]
    private async Task BrowseAsync()
    {
        try
        {
            var picked = await _files.PickSaveFileAsync();
            if (string.IsNullOrWhiteSpace(picked))
                return;

            // The dialog returns Level.sav (or another file). The box stores the save folder.
            var folder = SaveFolderResolver.NormalizeSavePath(picked);
            if (folder.Length == 0)
                return;

            SavePath = folder;
            RebuildChoices();
            // Picking Level.sav is the whole step. Load it right away.
            if (LoadCommand.CanExecute(null))
                await LoadCommand.ExecuteAsync(null);
        }
        catch (SaveLoadException ex)
        {
            ErrorMessage = ex.Message;
        }
        catch (Exception ex)
        {
            ErrorMessage = "Couldn't open the file picker. Pick a save from the list instead. " + ex.Message;
        }
    }

    private bool CanLoad() => !IsLoading && !string.IsNullOrWhiteSpace(SavePath);

    private bool CanBrowse() => !IsLoading;

    partial void OnSavePathChanged(string value)
    {
        LoadCommand?.NotifyCanExecuteChanged();
        OnPropertyChanged(nameof(LoadButtonLabel));
        OnPropertyChanged(nameof(LoadButtonTip));
    }

    partial void OnSelectedSaveChoiceChanged(SaveChoice? value)
    {
        if (_rebuildingChoices || value is null)
            return;
        if (SaveLocator.PathComparer.Equals(value.Path, SavePath) && (HasSave || IsLoading))
            return;

        // Choosing a save from the list loads it, the same as Browse.
        SavePath = value.Path;
        if (LoadCommand.CanExecute(null))
            LoadCommand.Execute(null);
    }

    private void Remember(LoadedSave save)
    {
        var label = string.IsNullOrWhiteSpace(save.WorldName) ? Path.GetFileName(save.WorldFolder) : save.WorldName.Trim();
        if (save.InGameDay is int day)
            label += $" (Day {day})";

        _recent = RecentSaveList.Add(_recent, new RecentSaveEntry
        {
            Path = save.WorldFolder,
            Label = label,
            LastOpenedUtc = DateTime.UtcNow,
        });
        RebuildChoices();
        RememberedSavesChanged?.Invoke(this, EventArgs.Empty);
    }

    private void RebuildChoices()
    {
        var choices = new List<SaveChoice>();
        var seen = new HashSet<string>(SaveLocator.PathComparer);
        var detectedByPath = _detected
            .GroupBy(save => save.WorldFolder, SaveLocator.PathComparer)
            .ToDictionary(group => group.Key, group => group.First(), SaveLocator.PathComparer);

        foreach (var entry in _recent)
        {
            if (!seen.Add(entry.Path))
                continue;

            // A detected world has the current day; the recent entry has the day it was opened.
            if (detectedByPath.TryGetValue(entry.Path, out var detected))
                choices.Add(new SaveChoice(entry.Path, detected.Label, "Recent", detected.LastModified));
            else
                choices.Add(new SaveChoice(entry.Path, entry.Label, "Recent"));
        }

        foreach (var detected in _detected)
        {
            if (seen.Add(detected.WorldFolder))
                choices.Add(new SaveChoice(detected.WorldFolder, detected.Label, "Steam save", detected.LastModified));
        }

        var current = SavePath?.Trim() ?? "";
        if (current.Length > 0 && seen.Add(current))
            choices.Insert(0, new SaveChoice(current, Path.GetFileName(current.TrimEnd('/', '\\')), "Chosen file"));

        _rebuildingChoices = true;
        try
        {
            SaveChoices.Clear();
            foreach (var choice in choices)
                SaveChoices.Add(choice);
            SelectedSaveChoice = current.Length == 0
                ? null
                : SaveChoices.FirstOrDefault(choice => SaveLocator.PathComparer.Equals(choice.Path, current));
        }
        finally
        {
            _rebuildingChoices = false;
        }

        OnPropertyChanged(nameof(HasSaveChoices));
        OnPropertyChanged(nameof(RecentSaves));
    }

    partial void OnIsLoadingChanged(bool value)
    {
        LoadCommand?.NotifyCanExecuteChanged();
        BrowseCommand?.NotifyCanExecuteChanged();
        NotifyChrome();
    }

    partial void OnErrorMessageChanged(string? value)
    {
        OnPropertyChanged(nameof(HasError));
        NotifyChrome();
    }

    partial void OnHasSaveChanged(bool value)
    {
        NotifyChrome();
        OnPropertyChanged(nameof(LoadButtonLabel));
        OnPropertyChanged(nameof(LoadButtonTip));
    }

    partial void OnSearchTextChanged(string value)
    {
        // The generated setter can run while field initializers are still going.
        if (_allPals is null || FilteredPals is null)
            return;

        RefreshFilter();
    }

    private void Show(LoadedSave save)
    {
        var players = save.Players
            .OrderBy(player => player.Name ?? "", StringComparer.OrdinalIgnoreCase)
            .ToList();
        var guilds = RealGuilds(save)
            .OrderBy(guild => guild.Name ?? guild.InternalName ?? "", StringComparer.OrdinalIgnoreCase)
            .ToList();

        WorldFolder = save.WorldFolder;
        WorldName = save.WorldName;
        DetailLine = BuildDetail(save);
        PlayerCount = players.Count;
        GuildCount = guilds.Count;
        PalCount = save.Pals.Count;
        CountsLine = $"{PalCount} {Plural(PalCount, "pal")} · {PlayerCount} {Plural(PlayerCount, "player")} · {GuildCount} {Plural(GuildCount, "guild")}";
        PlayersLine = "Players: " + JoinNames(players.Select(PlayerLabel).ToList());
        GuildsLine = "Guilds: " + JoinNames(guilds.Select(GuildLabel).ToList());
        ModifiedLine = "Last written " + save.LastModified.ToString("g");

        var settings = GameSettings.ToModel();
        RememberPalbox(settings);
        _allPals.Clear();
        _allPals.AddRange(save.Pals
            .Select(pal => PalRowViewModel.From(pal, settings, save))
            .OrderBy(row => row.Species, StringComparer.OrdinalIgnoreCase)
            .ThenBy(row => row.Nickname, StringComparer.OrdinalIgnoreCase)
            .ThenByDescending(row => row.Level));

        _pals = (save.Pals ?? []).Where(pal => pal is not null).ToList();
        _currentSave = save;
        _ownerNames = players
            .Where(player => !string.IsNullOrWhiteSpace(player.PlayerId) && !string.IsNullOrWhiteSpace(player.Name))
            .GroupBy(player => player.PlayerId, StringComparer.OrdinalIgnoreCase)
            .ToDictionary(group => group.Key, group => group.First().Name, StringComparer.OrdinalIgnoreCase);
        OnPropertyChanged(nameof(Pals));
        OnPropertyChanged(nameof(CurrentSave));
        OnPropertyChanged(nameof(OwnerNames));
        OnPropertyChanged(nameof(SavePanelLabel));

        // Set this before the filter so an empty save still counts as loaded.
        HasSave = true;
        RefreshFilter();
    }

    private void ClearLoaded()
    {
        // Drop the model list before HasSave flips, but tell listeners after the
        // counts are cleared so they don't read a half-reset save.
        _pals = [];
        _currentSave = null;
        _ownerNames = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        OnPropertyChanged(nameof(OwnerNames));
        OnPropertyChanged(nameof(CurrentSave));
        HasSave = false;
        WorldName = "";
        WorldFolder = "";
        DetailLine = "";
        CountsLine = "";
        PlayersLine = "";
        GuildsLine = "";
        ModifiedLine = "";
        PalCount = 0;
        PlayerCount = 0;
        GuildCount = 0;
        OnPropertyChanged(nameof(Pals));
        OnPropertyChanged(nameof(SavePanelLabel));
        _allPals.Clear();
        RefreshFilter();
    }

    private void ApplyPalboxLabels()
    {
        var settings = GameSettings.ToModel();
        var width = settings.LocationTypeGridWidths[LocationType.Palbox];
        var height = settings.LocationTypeGridHeights[LocationType.Palbox] ?? 0;
        if (width == _appliedPalboxWidth && height == _appliedPalboxHeight)
            return;

        RememberPalbox(settings);
        if (_allPals is null)
            return;

        foreach (var row in _allPals)
            row.ApplyLocation(settings);
    }

    private void RememberPalbox(GameSettings settings)
    {
        _appliedPalboxWidth = settings.LocationTypeGridWidths[LocationType.Palbox];
        _appliedPalboxHeight = settings.LocationTypeGridHeights[LocationType.Palbox] ?? 0;
    }

    private void RefreshFilter()
    {
        if (_allPals is null || FilteredPals is null)
            return;

        FilteredPals.Clear();
        if (!HasSave)
        {
            ListStatus = "";
            return;
        }

        var query = SearchText?.Trim() ?? "";
        foreach (var row in _allPals)
        {
            if (row.Matches(query))
                FilteredPals.Add(row);
        }

        if (PalCount == 0)
            ListStatus = "This save doesn't contain any pals.";
        else if (FilteredPals.Count == 0)
            ListStatus = "No pals match that filter.";
        else if (FilteredPals.Count == PalCount)
            ListStatus = $"{PalCount} {Plural(PalCount, "pal")}";
        else
            ListStatus = $"Showing {FilteredPals.Count} of {PalCount} {Plural(PalCount, "pal")}";
    }

    private void NotifyChrome()
    {
        OnPropertyChanged(nameof(HasDetail));
        OnPropertyChanged(nameof(CanEditPath));
        OnPropertyChanged(nameof(CanFilter));
        OnPropertyChanged(nameof(ShowWelcome));
    }

    private static string BuildDetail(LoadedSave save)
    {
        var parts = new List<string>();
        if (save.IsServerSave)
            parts.Add("Dedicated server");
        else if (!string.IsNullOrWhiteSpace(save.HostPlayerName))
        {
            parts.Add(save.HostPlayerLevel is int level
                ? $"Host {save.HostPlayerName}, level {level}"
                : $"Host {save.HostPlayerName}");
        }

        if (save.InGameDay is int day)
            parts.Add($"Day {day}");

        return string.Join(" · ", parts);
    }

    /// <summary>
    /// The reader adds a "(No Guild)" group so every player belongs somewhere.
    /// That placeholder isn't a guild from the save, so the summary skips it.
    /// </summary>
    private static IEnumerable<GuildInstance> RealGuilds(LoadedSave save) =>
        save.Guilds.Where(guild => guild.InternalName != "__NO_GUILD__" && guild.Id != "__UNKNOWN_ID__");

    private static string PlayerLabel(PlayerInstance player)
    {
        if (!string.IsNullOrWhiteSpace(player.Name))
            return player.Name;
        if (!string.IsNullOrWhiteSpace(player.PlayerId))
            return player.PlayerId;
        return "Unnamed player";
    }

    private static string GuildLabel(GuildInstance guild)
    {
        if (!string.IsNullOrWhiteSpace(guild.Name))
            return guild.Name;
        if (!string.IsNullOrWhiteSpace(guild.InternalName))
            return guild.InternalName;
        return "Unnamed guild";
    }

    private static string JoinNames(IReadOnlyList<string> names)
    {
        const int maxShown = 12;
        if (names.Count == 0)
            return "none found";
        if (names.Count <= maxShown)
            return string.Join(", ", names);

        return string.Join(", ", names.Take(maxShown)) + $" and {names.Count - maxShown} more";
    }

    private static string Plural(int count, string word) => count == 1 ? word : word + "s";
}
