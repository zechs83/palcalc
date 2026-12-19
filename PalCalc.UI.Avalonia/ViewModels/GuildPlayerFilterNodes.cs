using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using PalCalc.Model;

namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One player under a guild. Checking or unchecking this row updates the guild's
/// tri-state box and the shared source-pal filter.
/// </summary>
public partial class PlayerFilterNode : ViewModelBase
{
    private readonly Action _onChanged;
    private bool _ready;
    private bool _suppress;

    public PlayerFilterNode(PlayerInstance player, Action onChanged)
    {
        ArgumentNullException.ThrowIfNull(player);
        ArgumentNullException.ThrowIfNull(onChanged);

        Player = player;
        PlayerId = player.PlayerId ?? "";
        Label = PlayerLabel(player);
        _onChanged = onChanged;
        // Filters starts with every player off so a new save does not silently
        // include pals the user has not chosen yet.
        IsChecked = false;
        _ready = true;
    }

    public PlayerInstance Player { get; }

    public string PlayerId { get; }

    public string Label { get; }

    [ObservableProperty]
    public partial bool IsChecked { get; set; }

    public void SetCheckedQuietly(bool value)
    {
        _suppress = true;
        IsChecked = value;
        _suppress = false;
    }

    partial void OnIsCheckedChanged(bool value)
    {
        if (!_ready || _suppress)
            return;

        _onChanged();
    }

    private static string PlayerLabel(PlayerInstance player)
    {
        if (!string.IsNullOrWhiteSpace(player.Name))
            return player.Name.Trim();
        if (!string.IsNullOrWhiteSpace(player.PlayerId))
            return player.PlayerId;
        return "Unnamed player";
    }
}

/// <summary>
/// One guild in the source filter. Checking it checks every player in the guild,
/// unchecking it unchecks them, and a mixed set of players shows as indeterminate.
/// </summary>
public partial class GuildFilterNode : ViewModelBase
{
    private readonly Action _onChanged;
    private bool _ready;
    private int _suppress;

    public GuildFilterNode(GuildInstance guild, IEnumerable<PlayerFilterNode> players, Action onChanged)
    {
        ArgumentNullException.ThrowIfNull(guild);
        ArgumentNullException.ThrowIfNull(players);
        ArgumentNullException.ThrowIfNull(onChanged);

        Guild = guild;
        GuildId = guild.Id ?? "";
        Label = GuildLabel(guild);
        _onChanged = onChanged;
        foreach (var player in players)
            Players.Add(player);

        foreach (var player in Players)
            player.PropertyChanged += (_, args) =>
            {
                if (args.PropertyName == nameof(PlayerFilterNode.IsChecked))
                    SyncFromPlayers();
            };

        SyncFromPlayers();
        _ready = true;
    }

    public GuildInstance Guild { get; }

    public string GuildId { get; }

    public string Label { get; }

    public ObservableCollection<PlayerFilterNode> Players { get; } = [];

    /// <summary>
    /// True when every player is checked, false when none are, and null when only some are.
    /// </summary>
    [ObservableProperty]
    public partial bool? IsChecked { get; set; }

    public bool IsFullyChecked => Players.Count > 0 && Players.All(player => player.IsChecked);

    partial void OnIsCheckedChanged(bool? value)
    {
        if (!_ready || _suppress > 0)
            return;

        // A guild click never leaves the box indeterminate. Partial state only
        // comes from the player rows. Avalonia 12.2 CheckBox with
        // IsThreeState=False still toggles a bound null to false, so the click
        // cannot trust the incoming value: if every player is checked, uncheck
        // them; otherwise check every player.
        var next = !Players.All(player => player.IsChecked);
        _suppress++;
        try
        {
            foreach (var player in Players)
                player.SetCheckedQuietly(next);
            IsChecked = next;
        }
        finally
        {
            _suppress--;
        }

        _onChanged();
    }

    private void SyncFromPlayers()
    {
        if (_suppress > 0)
            return;

        _suppress++;
        try
        {
            if (Players.Count == 0 || Players.All(player => player.IsChecked))
                IsChecked = true;
            else if (Players.All(player => !player.IsChecked))
                IsChecked = false;
            else
                IsChecked = null;
        }
        finally
        {
            _suppress--;
        }

        if (_ready)
            _onChanged();
    }

    private static string GuildLabel(GuildInstance guild)
    {
        if (guild.InternalName == "__NO_GUILD__" || guild.Id == "__UNKNOWN_ID__")
            return "(No Guild)";
        if (!string.IsNullOrWhiteSpace(guild.Name))
            return guild.Name.Trim();
        if (!string.IsNullOrWhiteSpace(guild.InternalName))
            return guild.InternalName;
        return "Unnamed guild";
    }
}
