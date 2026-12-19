using PalCalc.Model;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Which owned pals the solver may use. Containers start included. Guild and
/// player checks start off, so a new Filters screen includes no owned world
/// pals until the user picks a source. Global Palbox and custom containers
/// still follow their own checkboxes.
/// </summary>
public sealed class SourceFilterSelection
{
    /// <summary>
    /// True when every player is checked, including pals with no owner.
    /// </summary>
    public bool IncludeAllPlayers { get; init; } = true;

    /// <summary>
    /// Players whose party, Palbox, and Dimensional Pal Storage pals stay in,
    /// plus base and viewing-cage pals that belong to that player's guild.
    /// Used when a guild is only partly checked.
    /// </summary>
    public IReadOnlyCollection<string> SelectedPlayerIds { get; init; } = [];

    /// <summary>
    /// Guilds whose checkbox is fully on. Those pals match by the owner's guild,
    /// the same way PalCalc.UI's guild tree node does.
    /// </summary>
    public IReadOnlyCollection<string> FullySelectedGuildIds { get; init; } = [];

    public bool IncludePalboxPals { get; init; } = true;

    public bool IncludePartyPals { get; init; } = true;

    public bool IncludeBasePals { get; init; } = true;

    public bool IncludeCagedPals { get; init; } = true;

    public bool IncludeDimensionalStoragePals { get; init; } = true;

    public bool IncludeGlobalStoragePals { get; init; } = true;

    public bool IncludeCustomPals { get; init; } = true;

    public bool IncludeExpeditionPals { get; init; } = true;
}

/// <summary>
/// Applies the guild/player and container filters the same way PalCalc.UI's
/// PalSourceViewModel and player tree do, using the lists SaveReader already filled.
/// </summary>
public static class SourcePalFilter
{
    public static IReadOnlyList<PalInstance> Apply(LoadedSave? save, SourceFilterSelection selection)
    {
        ArgumentNullException.ThrowIfNull(selection);
        if (save?.Pals is null)
            return [];

        var included = new List<PalInstance>();
        foreach (var pal in save.Pals)
        {
            if (pal is null)
                continue;
            if (Matches(save, pal, selection))
                included.Add(pal);
        }

        return included;
    }

    /// <summary>
    /// Guild/player match only. The Load save list uses this so container toggles
    /// on the Filters tab don't hide pals from the save browser.
    /// </summary>
    public static bool MatchesGuildOrPlayer(LoadedSave? save, PalInstance pal, SourceFilterSelection selection)
    {
        ArgumentNullException.ThrowIfNull(pal);
        ArgumentNullException.ThrowIfNull(selection);
        if (save is null)
            return true;

        var type = pal.Location?.Type ?? LocationType.Custom;
        if (type is LocationType.GlobalPalStorage or LocationType.Custom)
            return true;

        return MatchesGuildOrPlayerCore(save, pal, selection);
    }

    public static int CountIn(LoadedSave? save, SourceFilterSelection selection, LocationType type)
    {
        ArgumentNullException.ThrowIfNull(selection);
        if (save?.Pals is null)
            return 0;

        var count = 0;
        foreach (var pal in save.Pals)
        {
            if (pal?.Location?.Type != type)
                continue;
            // Count uses the guild/player filter only, so a turned-off container
            // still shows how many pals that checkbox would add back.
            if (MatchesGuildOrPlayer(save, pal, selection))
                count++;
        }

        return count;
    }

    public static int CountExpedition(LoadedSave? save, SourceFilterSelection selection)
    {
        ArgumentNullException.ThrowIfNull(selection);
        if (save?.Pals is null)
            return 0;

        var count = 0;
        foreach (var pal in save.Pals)
        {
            if (pal is null || !pal.IsOnExpedition)
                continue;
            if (MatchesGuildOrPlayer(save, pal, selection))
                count++;
        }

        return count;
    }

    private static bool Matches(LoadedSave save, PalInstance pal, SourceFilterSelection selection)
    {
        var type = pal.Location?.Type ?? LocationType.Custom;

        // Global Palbox and custom containers aren't owned the same way as world
        // pals. WPF includes them from their own checkboxes, not the player tree.
        if (type == LocationType.GlobalPalStorage)
            return selection.IncludeGlobalStoragePals;

        if (type == LocationType.Custom)
            return selection.IncludeCustomPals;

        if (!MatchesGuildOrPlayerCore(save, pal, selection))
            return false;

        if (!selection.IncludeExpeditionPals && pal.IsOnExpedition)
            return false;

        return type switch
        {
            LocationType.Palbox => selection.IncludePalboxPals,
            LocationType.PlayerParty => selection.IncludePartyPals,
            LocationType.Base => selection.IncludeBasePals,
            LocationType.ViewingCage => selection.IncludeCagedPals,
            LocationType.DimensionalPalStorage => selection.IncludeDimensionalStoragePals,
            _ => true,
        };
    }

    private static bool MatchesGuildOrPlayerCore(LoadedSave save, PalInstance pal, SourceFilterSelection selection)
    {
        if (selection.IncludeAllPlayers)
            return true;

        var ownerGuild = GuildIdOf(save, pal.OwnerPlayerId);
        if (!string.IsNullOrWhiteSpace(ownerGuild)
            && selection.FullySelectedGuildIds.Any(id => SameId(id, ownerGuild)))
        {
            return true;
        }

        foreach (var playerId in selection.SelectedPlayerIds)
        {
            var player = FindPlayer(save, playerId);
            if (player is not null && MatchesPlayer(save, pal, player))
                return true;
        }

        return false;
    }

    private static bool MatchesPlayer(LoadedSave save, PalInstance pal, PlayerInstance player)
    {
        var type = pal.Location?.Type ?? LocationType.Custom;
        return type switch
        {
            LocationType.PlayerParty => SameId(pal.OwnerPlayerId, player.PlayerId),
            LocationType.Palbox => SameId(pal.OwnerPlayerId, player.PlayerId),
            LocationType.DimensionalPalStorage =>
                SameId(pal.Location?.ContainerId, player.DimensionalPalStorageContainerId)
                || SameId(pal.OwnerPlayerId, player.PlayerId),
            LocationType.Base => MatchesBase(save, pal, player),
            LocationType.ViewingCage => MatchesCage(save, pal, player),
            LocationType.Custom => false,
            LocationType.GlobalPalStorage => false,
            _ => SameId(pal.OwnerPlayerId, player.PlayerId),
        };
    }

    private static bool MatchesBase(LoadedSave save, PalInstance pal, PlayerInstance player)
    {
        var containerIds = BaseContainerIds(save, player);
        if (containerIds.Count > 0)
            return pal.Location?.ContainerId is string id && containerIds.Contains(id);

        // A fake or partial save may have no base list. Owner or guild still
        // lets a player filter hide someone else's workers.
        return SameId(pal.OwnerPlayerId, player.PlayerId) || SameGuild(save, pal.OwnerPlayerId, player.PlayerId);
    }

    private static bool MatchesCage(LoadedSave save, PalInstance pal, PlayerInstance player)
    {
        var containerIds = CageContainerIds(save, player);
        if (containerIds.Count > 0)
            return pal.Location?.ContainerId is string id && containerIds.Contains(id);

        return SameId(pal.OwnerPlayerId, player.PlayerId) || SameGuild(save, pal.OwnerPlayerId, player.PlayerId);
    }

    private static HashSet<string> BaseContainerIds(LoadedSave save, PlayerInstance player)
    {
        var ids = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var basis in GuildBases(save, player))
        {
            if (!string.IsNullOrWhiteSpace(basis.Container?.Id))
                ids.Add(basis.Container.Id);
        }

        return ids;
    }

    private static HashSet<string> CageContainerIds(LoadedSave save, PlayerInstance player)
    {
        var ids = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var bases = GuildBases(save, player);
        var baseIds = new HashSet<string>(
            bases.Select(basis => basis.Id).Where(id => !string.IsNullOrWhiteSpace(id))!,
            StringComparer.OrdinalIgnoreCase);

        foreach (var basis in bases)
        {
            foreach (var cage in basis.ViewingCages ?? [])
            {
                if (!string.IsNullOrWhiteSpace(cage.Id))
                    ids.Add(cage.Id);
            }
        }

        foreach (var container in save.PalContainers ?? [])
        {
            if (container is ViewingCageContainer cage
                && !string.IsNullOrWhiteSpace(cage.Id)
                && cage.BaseId is string baseId
                && baseIds.Contains(baseId))
            {
                ids.Add(cage.Id);
            }
        }

        return ids;
    }

    private static List<BaseInstance> GuildBases(LoadedSave save, PlayerInstance player)
    {
        var guildId = GuildIdOf(save, player.PlayerId);
        if (string.IsNullOrWhiteSpace(guildId))
            return [];

        return (save.Bases ?? [])
            .Where(basis => basis is not null && SameId(basis.OwnerGuildId, guildId))
            .ToList();
    }

    private static bool SameGuild(LoadedSave save, string? ownerPlayerId, string? playerId)
    {
        var ownerGuild = GuildIdOf(save, ownerPlayerId);
        var playerGuild = GuildIdOf(save, playerId);
        return !string.IsNullOrWhiteSpace(ownerGuild)
            && SameId(ownerGuild, playerGuild);
    }

    private static string? GuildIdOf(LoadedSave save, string? playerId)
    {
        if (string.IsNullOrWhiteSpace(playerId))
            return null;

        foreach (var guild in save.Guilds ?? [])
        {
            if (guild?.MemberIds is null)
                continue;
            if (guild.MemberIds.Any(id => SameId(id, playerId)))
                return guild.Id;
        }

        return null;
    }

    private static PlayerInstance? FindPlayer(LoadedSave save, string? playerId)
    {
        if (string.IsNullOrWhiteSpace(playerId))
            return null;

        return (save.Players ?? []).FirstOrDefault(player => player is not null && SameId(player.PlayerId, playerId));
    }

    private static bool SameId(string? left, string? right) =>
        !string.IsNullOrWhiteSpace(left)
        && !string.IsNullOrWhiteSpace(right)
        && string.Equals(left, right, StringComparison.OrdinalIgnoreCase);
}
