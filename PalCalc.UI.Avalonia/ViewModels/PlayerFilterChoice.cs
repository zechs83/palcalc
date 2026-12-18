namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One row in the player filter. <see cref="PlayerId"/> is null for "All players".
/// </summary>
public sealed class PlayerFilterChoice
{
    public static PlayerFilterChoice AllPlayers { get; } = new(null, "All players");

    public PlayerFilterChoice(string? playerId, string label)
    {
        PlayerId = playerId;
        Label = string.IsNullOrWhiteSpace(label) ? "Unnamed player" : label.Trim();
    }

    public string? PlayerId { get; }

    public string Label { get; }

    public bool IsAllPlayers => string.IsNullOrWhiteSpace(PlayerId);
}
