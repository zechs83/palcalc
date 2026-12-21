//! Which of a save's Pals a search may use (C# `SourcePalFilter`), and the owner shown
//! beside each Pal (C# `PalOwnerFormatter`), with the same rules.
//!
//! IDs are compared ignoring case, and blank IDs never match anything.

use palcalc_savegame::{
    BaseInstance, ContainerKind, GuildInstance, LocationType, PalInstance, PlayerInstance,
    WorldContents,
};

use crate::remembered::{dotnet_trim, eq_ignore_case, is_blank};

/// The Filters screen's choices (C# `SourceFilterSelection`). Containers start included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFilter {
    /// Every player is checked, so Pals without an owner count too.
    pub include_all_players: bool,
    /// Players whose party, Palbox, and Dimensional Pal Storage Pals count, plus base and
    /// viewing-cage Pals of their guild (for a guild that's only partly checked).
    pub selected_player_ids: Vec<String>,
    /// Guilds whose box is fully checked: their members' Pals count.
    pub fully_selected_guild_ids: Vec<String>,
    pub palbox: bool,
    pub party: bool,
    pub base: bool,
    pub cages: bool,
    pub dimensional_storage: bool,
    pub global_storage: bool,
    pub custom: bool,
    pub expedition: bool,
}

impl Default for SourceFilter {
    fn default() -> Self {
        SourceFilter {
            include_all_players: true,
            selected_player_ids: Vec::new(),
            fully_selected_guild_ids: Vec::new(),
            palbox: true,
            party: true,
            base: true,
            cages: true,
            dimensional_storage: true,
            global_storage: true,
            custom: true,
            expedition: true,
        }
    }
}

/// The places (in `world.pals`) of the Pals the filter lets through, in save order.
pub fn included_pals(world: Option<&WorldContents>, filter: &SourceFilter) -> Vec<usize> {
    let Some(world) = world else {
        return Vec::new();
    };
    (0..world.pals.len())
        .filter(|&i| matches(world, &world.pals[i], filter))
        .collect()
}

/// The guild and player checks only (the Load save list ignores the container boxes).
/// Global Palbox and custom Pals always pass.
pub fn matches_guild_or_player(
    world: Option<&WorldContents>,
    pal: &PalInstance,
    filter: &SourceFilter,
) -> bool {
    let Some(world) = world else {
        return true;
    };
    match pal.location.location_type {
        LocationType::GlobalPalStorage | LocationType::Custom => true,
        _ => matches_guild_or_player_core(world, pal, filter),
    }
}

/// How many Pals in `location_type` pass the guild and player checks (shown beside the
/// container's box, so a box that's off still shows what it would add).
pub fn count_in(
    world: Option<&WorldContents>,
    filter: &SourceFilter,
    location_type: LocationType,
) -> usize {
    let Some(w) = world else { return 0 };
    w.pals
        .iter()
        .filter(|p| p.location.location_type == location_type)
        .filter(|p| matches_guild_or_player(world, p, filter))
        .count()
}

/// How many Pals on an expedition pass the guild and player checks.
pub fn count_expedition(world: Option<&WorldContents>, filter: &SourceFilter) -> usize {
    let Some(w) = world else { return 0 };
    w.pals
        .iter()
        .filter(|p| p.is_on_expedition)
        .filter(|p| matches_guild_or_player(world, p, filter))
        .count()
}

fn matches(world: &WorldContents, pal: &PalInstance, f: &SourceFilter) -> bool {
    let t = pal.location.location_type;
    // Global Palbox and custom Pals follow their own boxes, not the players.
    match t {
        LocationType::GlobalPalStorage => return f.global_storage,
        LocationType::Custom => return f.custom,
        _ => {}
    }
    if !matches_guild_or_player_core(world, pal, f) {
        return false;
    }
    if !f.expedition && pal.is_on_expedition {
        return false;
    }
    match t {
        LocationType::Palbox => f.palbox,
        LocationType::PlayerParty => f.party,
        LocationType::Base => f.base,
        LocationType::ViewingCage => f.cages,
        LocationType::DimensionalPalStorage => f.dimensional_storage,
        LocationType::GlobalPalStorage | LocationType::Custom => true,
    }
}

fn matches_guild_or_player_core(
    world: &WorldContents,
    pal: &PalInstance,
    f: &SourceFilter,
) -> bool {
    if f.include_all_players {
        return true;
    }
    if let Some(guild) = guild_id_of(world, pal.owner_player_id.as_deref())
        && !is_blank(guild)
        && f.fully_selected_guild_ids
            .iter()
            .any(|id| same_id(Some(id), Some(guild)))
    {
        return true;
    }
    f.selected_player_ids.iter().any(|id| {
        find_player(world, Some(id)).is_some_and(|player| matches_player(world, pal, player))
    })
}

fn matches_player(world: &WorldContents, pal: &PalInstance, player: &PlayerInstance) -> bool {
    let owner = pal.owner_player_id.as_deref();
    let me = Some(player.player_id.as_str());
    match pal.location.location_type {
        LocationType::PlayerParty | LocationType::Palbox => same_id(owner, me),
        LocationType::DimensionalPalStorage => {
            same_id(
                Some(&pal.location.container_id),
                player.dimensional_pal_storage_container_id.as_deref(),
            ) || same_id(owner, me)
        }
        LocationType::Base => matches_in(world, pal, player, &base_container_ids(world, player)),
        LocationType::ViewingCage => {
            matches_in(world, pal, player, &cage_container_ids(world, player))
        }
        LocationType::Custom | LocationType::GlobalPalStorage => false,
    }
}

/// In one of the guild's containers; or, for a save without bases, owned by the player
/// or someone in the player's guild.
fn matches_in(
    world: &WorldContents,
    pal: &PalInstance,
    player: &PlayerInstance,
    container_ids: &[&str],
) -> bool {
    if !container_ids.is_empty() {
        return container_ids
            .iter()
            .any(|id| eq_ignore_case(id, &pal.location.container_id));
    }
    let owner = pal.owner_player_id.as_deref();
    same_id(owner, Some(&player.player_id)) || same_guild(world, owner, Some(&player.player_id))
}

fn base_container_ids<'a>(world: &'a WorldContents, player: &PlayerInstance) -> Vec<&'a str> {
    guild_bases(world, player)
        .filter_map(|b| b.container_id.as_deref())
        .filter(|id| !is_blank(id))
        .collect()
}

fn cage_container_ids<'a>(world: &'a WorldContents, player: &PlayerInstance) -> Vec<&'a str> {
    let bases: Vec<&BaseInstance> = guild_bases(world, player).collect();
    let mut ids: Vec<&str> = bases
        .iter()
        .flat_map(|b| b.viewing_cage_ids.iter().map(String::as_str))
        .filter(|id| !is_blank(id))
        .collect();
    for c in &world.containers {
        if let ContainerKind::ViewingCage { base_id } = &c.kind
            && !is_blank(&c.id)
            && bases.iter().any(|b| {
                b.id.as_deref()
                    .is_some_and(|id| !is_blank(id) && eq_ignore_case(id, base_id))
            })
        {
            ids.push(&c.id);
        }
    }
    ids
}

fn guild_bases<'a>(
    world: &'a WorldContents,
    player: &PlayerInstance,
) -> impl Iterator<Item = &'a BaseInstance> {
    let guild = guild_id_of(world, Some(&player.player_id)).filter(|g| !is_blank(g));
    world
        .bases
        .iter()
        .filter(move |b| guild.is_some() && same_id(Some(&b.owner_guild_id), guild))
}

fn same_guild(world: &WorldContents, owner: Option<&str>, player: Option<&str>) -> bool {
    let owner_guild = guild_id_of(world, owner);
    owner_guild.is_some_and(|g| !is_blank(g)) && same_id(owner_guild, guild_id_of(world, player))
}

/// The ID of the first guild with this player as a member.
fn guild_id_of<'a>(world: &'a WorldContents, player_id: Option<&str>) -> Option<&'a str> {
    let player_id = player_id.filter(|p| !is_blank(p))?;
    world
        .guilds
        .iter()
        .find(|g| {
            g.member_ids
                .iter()
                .any(|m| same_id(Some(m), Some(player_id)))
        })
        .map(|g| g.id.as_str())
}

fn find_player<'a>(
    world: &'a WorldContents,
    player_id: Option<&str>,
) -> Option<&'a PlayerInstance> {
    let player_id = player_id.filter(|p| !is_blank(p))?;
    world
        .players
        .iter()
        .find(|p| same_id(Some(&p.player_id), Some(player_id)))
}

fn same_id(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => !is_blank(a) && !is_blank(b) && eq_ignore_case(a, b),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------
// PalOwnerFormatter

/// Who a Pal belongs to, as the Load save list shows it: the guild for base and
/// viewing-cage Pals, otherwise the player's name (or ID); "Global Palbox"; or "—".
pub fn format_owner(pal: &PalInstance, world: Option<&WorldContents>) -> String {
    let t = pal.location.location_type;
    if matches!(t, LocationType::Base | LocationType::ViewingCage)
        && let Some(guild) = guild_for_container(world, pal)
            .or_else(|| guild_for_player(world, pal.owner_player_id.as_deref()))
    {
        return guild_label(guild);
    }
    if let Some(player) = player_for(world, pal.owner_player_id.as_deref()) {
        return player_label(player);
    }
    if let Some(owner) = pal.owner_player_id.as_deref().filter(|o| !is_blank(o)) {
        return owner.to_owned();
    }
    if t == LocationType::GlobalPalStorage {
        return "Global Palbox".into();
    }
    "—".into()
}

fn player_for<'a>(
    world: Option<&'a WorldContents>,
    id: Option<&str>,
) -> Option<&'a PlayerInstance> {
    let id = id.filter(|i| !is_blank(i))?;
    world?
        .players
        .iter()
        .find(|p| eq_ignore_case(&p.player_id, id))
}

fn guild_for_player<'a>(
    world: Option<&'a WorldContents>,
    id: Option<&str>,
) -> Option<&'a GuildInstance> {
    let id = id.filter(|i| !is_blank(i))?;
    world?
        .guilds
        .iter()
        .find(|g| g.member_ids.iter().any(|m| eq_ignore_case(m, id)))
}

/// The guild owning the first base whose container (or one of whose cages) holds the
/// Pal; `None` if no base does, or that base's guild isn't listed.
fn guild_for_container<'a>(
    world: Option<&'a WorldContents>,
    pal: &PalInstance,
) -> Option<&'a GuildInstance> {
    let world = world?;
    let container = &pal.location.container_id;
    if is_blank(container) {
        return None;
    }
    let base = world.bases.iter().find(|b| {
        b.container_id
            .as_deref()
            .is_some_and(|c| eq_ignore_case(c, container))
            || b.viewing_cage_ids
                .iter()
                .any(|c| eq_ignore_case(c, container))
    })?;
    world
        .guilds
        .iter()
        .find(|g| eq_ignore_case(&g.id, &base.owner_guild_id))
}

fn player_label(player: &PlayerInstance) -> String {
    if !is_blank(&player.name) {
        return dotnet_trim(&player.name).to_owned();
    }
    if !is_blank(&player.player_id) {
        return player.player_id.clone();
    }
    "Unnamed player".into()
}

fn guild_label(guild: &GuildInstance) -> String {
    if guild.internal_name == "__NO_GUILD__" || guild.id == "__UNKNOWN_ID__" {
        return "(No Guild)".into();
    }
    if let Some(name) = guild.name.as_deref().filter(|n| !is_blank(n)) {
        return dotnet_trim(name).to_owned();
    }
    if !is_blank(&guild.internal_name) {
        return guild.internal_name.clone();
    }
    "Unnamed guild".into()
}
