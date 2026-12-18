using PalCalc.Model;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Owner label for the Load save pal list. Party, Palbox, and Dimensional Pal
/// Storage pals use the player name. Base and viewing-cage pals use the guild
/// that owns the base, matching how those pals belong to the guild.
/// </summary>
public static class PalOwnerFormatter
{
    public static string Format(PalInstance pal, LoadedSave? save)
    {
        ArgumentNullException.ThrowIfNull(pal);

        var type = pal.Location?.Type;
        if (type is LocationType.Base or LocationType.ViewingCage)
        {
            var guild = GuildForContainer(save, pal) ?? GuildForPlayer(save, pal.OwnerPlayerId);
            if (guild is not null)
                return GuildLabel(guild);
        }

        var player = PlayerFor(save, pal.OwnerPlayerId);
        if (player is not null)
            return PlayerLabel(player);

        if (!string.IsNullOrWhiteSpace(pal.OwnerPlayerId))
            return pal.OwnerPlayerId;

        if (type == LocationType.GlobalPalStorage)
            return "Global Palbox";

        return "—";
    }

    private static PlayerInstance? PlayerFor(LoadedSave? save, string? playerId)
    {
        if (save?.Players is null || string.IsNullOrWhiteSpace(playerId))
            return null;

        return save.Players.FirstOrDefault(player =>
            player is not null
            && string.Equals(player.PlayerId, playerId, StringComparison.OrdinalIgnoreCase));
    }

    private static GuildInstance? GuildForPlayer(LoadedSave? save, string? playerId)
    {
        if (save?.Guilds is null || string.IsNullOrWhiteSpace(playerId))
            return null;

        return save.Guilds.FirstOrDefault(guild =>
            guild?.MemberIds is not null
            && guild.MemberIds.Any(id => string.Equals(id, playerId, StringComparison.OrdinalIgnoreCase)));
    }

    private static GuildInstance? GuildForContainer(LoadedSave? save, PalInstance pal)
    {
        if (save is null || string.IsNullOrWhiteSpace(pal.Location?.ContainerId))
            return null;

        var containerId = pal.Location.ContainerId;
        foreach (var basis in save.Bases ?? [])
        {
            if (basis is null)
                continue;
            if (string.Equals(basis.Container?.Id, containerId, StringComparison.OrdinalIgnoreCase)
                || (basis.ViewingCages ?? []).Any(cage =>
                    string.Equals(cage.Id, containerId, StringComparison.OrdinalIgnoreCase)))
            {
                return (save.Guilds ?? []).FirstOrDefault(guild =>
                    guild is not null
                    && string.Equals(guild.Id, basis.OwnerGuildId, StringComparison.OrdinalIgnoreCase));
            }
        }

        return null;
    }

    private static string PlayerLabel(PlayerInstance player)
    {
        if (!string.IsNullOrWhiteSpace(player.Name))
            return player.Name.Trim();
        if (!string.IsNullOrWhiteSpace(player.PlayerId))
            return player.PlayerId;
        return "Unnamed player";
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
