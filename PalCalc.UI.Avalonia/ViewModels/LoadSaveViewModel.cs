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

    public LoadSaveViewModel(ISaveLoadService saves, ISaveFilePicker files)
    {
        _saves = saves;
        _files = files;
        // The same object the Solve tab reads when it builds BreedingSolverSettings.
        // Location labels subscribe here so a Palbox size edit renumbers the list.
        GameSettings = new GameSettingsViewModel();
        GameSettings.SettingsChanged += (_, _) => ApplyPalboxLabels();
    }

    public GameSettingsViewModel GameSettings { get; }

    /// <summary>
    /// Shared source filters. Load save no longer edits the guild/player tree;
    /// Filters and the Breeding tree Source Pals pane do. The object stays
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
    /// Save panel text for the Breeding tree sidebar. Uses the world name and,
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
            Show(save);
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
            if (folder.Length > 0)
                SavePath = folder;
        }
        catch (SaveLoadException ex)
        {
            ErrorMessage = ex.Message;
        }
        catch (Exception ex)
        {
            ErrorMessage = "Couldn't open the file picker. Paste the save path instead. " + ex.Message;
        }
    }

    private bool CanLoad() => !IsLoading && !string.IsNullOrWhiteSpace(SavePath);

    private bool CanBrowse() => !IsLoading;

    partial void OnSavePathChanged(string value) => LoadCommand?.NotifyCanExecuteChanged();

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

    partial void OnHasSaveChanged(bool value) => NotifyChrome();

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
