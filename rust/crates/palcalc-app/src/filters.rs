//! What the Filters tab shows and how its boxes behave (`GuildFilterNode`,
//! `PlayerFilterNode`, `SourceContainerOption`, `PalAllowListViewModel`, and
//! `PalAllowOption`). A world with no saved checks starts with every guild and
//! player checked. A saved list, including an empty one, is kept as saved.
//!
//! The remembered parts (containers, the two Pal checklists, the checked players per
//! world) live in [`FilterChoices`]; the guild and player tree is rebuilt from the loaded
//! world each time with [`build_tree`].

use palcalc_data::{GameData, PalIdx, PassiveEffect, PassiveIdx, PassiveRef};
use palcalc_savegame::{GuildInstance, LocationType, PlayerInstance, WorldContents};

use crate::load_save::contains_ignore_case;
use crate::remembered::{
    CONTAINER_KEYS, FilterChoices, MAX_REMEMBERED_WORLDS, PlayerChecks, SolverBoxes, dotnet_trim,
    eq_ignore_case, is_blank, ordinal_ignore_case, same_path, wild_pal_allowed_by_default,
};
use crate::sources::{SourceFilter, count_expedition, count_in, included_pals};

/// The guild the save reader makes for players without one (C# `"__NO_GUILD__"` /
/// `"__UNKNOWN_ID__"`).
const NO_GUILD_NAME: &str = "__NO_GUILD__";
const NO_GUILD_ID: &str = "__UNKNOWN_ID__";

// ---------------------------------------------------------------------------------------
// Guilds and players

/// One player's box under a guild.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerNode {
    pub id: String,
    pub label: String,
    pub checked: bool,
}

/// One guild's box and its players' boxes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuildNode {
    pub id: String,
    pub label: String,
    pub players: Vec<PlayerNode>,
}

impl GuildNode {
    /// `Some(true)` when every player is checked (or there are none), `Some(false)` when
    /// none are, and `None` (a partly filled box) when only some are.
    pub fn state(&self) -> Option<bool> {
        if self.players.iter().all(|p| p.checked) {
            Some(true)
        } else if self.players.iter().all(|p| !p.checked) {
            Some(false)
        } else {
            None
        }
    }

    /// Every player is checked, and there is at least one.
    pub fn fully_checked(&self) -> bool {
        !self.players.is_empty() && self.players.iter().all(|p| p.checked)
    }

    /// A click on the guild's box: unchecks every player when all are checked, otherwise
    /// checks every player. It never leaves the box partly filled.
    pub fn click(&mut self) {
        let next = !self.players.iter().all(|p| p.checked);
        for p in &mut self.players {
            p.checked = next;
        }
    }
}

/// The guild and player tree for a world (C# `RebuildGuilds`): guilds by name ignoring
/// case (the reader's no-guild placeholder last), each with its known members by name
/// then ID, guilds without known members left out, and players no guild lists under a
/// final "(No Guild)". A player's box is checked when `checked(id)` says so.
pub fn build_tree(world: Option<&WorldContents>, checked: &dyn Fn(&str) -> bool) -> Vec<GuildNode> {
    let Some(world) = world else {
        return Vec::new();
    };

    // One player per ID ignoring case (the first), in the order first seen.
    let mut players: Vec<&PlayerInstance> = Vec::new();
    for p in &world.players {
        if !is_blank(&p.player_id)
            && !players
                .iter()
                .any(|q| eq_ignore_case(&q.player_id, &p.player_id))
        {
            players.push(p);
        }
    }
    let find = |id: &str| {
        players
            .iter()
            .copied()
            .find(|p| eq_ignore_case(&p.player_id, id))
    };

    let mut guilds: Vec<&GuildInstance> = world.guilds.iter().collect();
    guilds.sort_by(|a, b| guild_sort_key(a).cmp_with(&guild_sort_key(b)));

    let mut tree = Vec::new();
    let mut placed: Vec<&str> = Vec::new();
    for guild in guilds {
        let mut members: Vec<&PlayerInstance> = guild
            .member_ids
            .iter()
            .filter(|id| !is_blank(id))
            .filter_map(|id| find(id))
            .collect();
        if members.is_empty() {
            continue;
        }
        members.sort_by(|a, b| {
            ordinal_ignore_case(&a.name, &b.name)
                .then_with(|| ordinal_ignore_case(&a.player_id, &b.player_id))
        });
        tree.push(guild_node(&guild.id, guild_label(guild), &members, checked));
        placed.extend(members.iter().map(|m| m.player_id.as_str()));
    }

    let mut leftover: Vec<&PlayerInstance> = players
        .iter()
        .copied()
        .filter(|p| !placed.iter().any(|id| eq_ignore_case(id, &p.player_id)))
        .collect();
    if !leftover.is_empty() {
        leftover.sort_by(|a, b| ordinal_ignore_case(&a.name, &b.name));
        tree.push(guild_node(
            NO_GUILD_ID,
            "(No Guild)".into(),
            &leftover,
            checked,
        ));
    }
    tree
}

fn guild_node(
    id: &str,
    label: String,
    members: &[&PlayerInstance],
    checked: &dyn Fn(&str) -> bool,
) -> GuildNode {
    GuildNode {
        id: id.to_owned(),
        label,
        players: members
            .iter()
            .map(|p| PlayerNode {
                id: p.player_id.clone(),
                label: player_label(p),
                checked: checked(&p.player_id),
            })
            .collect(),
    }
}

fn is_no_guild(guild: &GuildInstance) -> bool {
    guild.internal_name == NO_GUILD_NAME || guild.id == NO_GUILD_ID
}

/// C# `GuildSortName`: the no-guild placeholder sorts as `"\uFFFF"`, after every other
/// name.
enum SortKey<'a> {
    Name(&'a str),
    Last,
}

impl SortKey<'_> {
    fn cmp_with(&self, other: &SortKey) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self, other) {
            (SortKey::Name(a), SortKey::Name(b)) => ordinal_ignore_case(a, b),
            (SortKey::Name(_), SortKey::Last) => Ordering::Less,
            (SortKey::Last, SortKey::Name(_)) => Ordering::Greater,
            (SortKey::Last, SortKey::Last) => Ordering::Equal,
        }
    }
}

fn guild_sort_key(guild: &GuildInstance) -> SortKey<'_> {
    if is_no_guild(guild) {
        return SortKey::Last;
    }
    match guild.name.as_deref() {
        Some(name) if !is_blank(name) => SortKey::Name(name),
        _ => SortKey::Name(&guild.internal_name),
    }
}

fn guild_label(guild: &GuildInstance) -> String {
    if is_no_guild(guild) {
        return "(No Guild)".into();
    }
    match guild.name.as_deref() {
        Some(name) if !is_blank(name) => dotnet_trim(name).to_owned(),
        _ if !is_blank(&guild.internal_name) => guild.internal_name.clone(),
        _ => "Unnamed guild".into(),
    }
}

fn player_label(player: &PlayerInstance) -> String {
    if !is_blank(&player.name) {
        dotnet_trim(&player.name).to_owned()
    } else if !is_blank(&player.player_id) {
        player.player_id.clone()
    } else {
        "Unnamed player".into()
    }
}

/// The checked players' IDs, in tree order.
pub fn checked_ids(tree: &[GuildNode]) -> Vec<String> {
    tree.iter()
        .flat_map(|g| &g.players)
        .filter(|p| p.checked && !is_blank(&p.id))
        .map(|p| p.id.clone())
        .collect()
}

/// The players remembered as checked for a world folder. `None` means this world
/// has no saved entry, so a fresh tree checks everyone. `Some` with an empty list
/// means the user unchecked every player, and those boxes stay off.
pub fn remembered_checks(
    choices: &FilterChoices,
    world_folder: Option<&str>,
) -> Option<Vec<String>> {
    let folder = world_folder.filter(|f| !is_blank(f))?;
    choices
        .players_by_world
        .iter()
        .find(|w| same_path(&w.world_folder, folder))
        .map(|w| w.player_ids.clone())
}

/// A tree for a world just loaded: the boxes remembered for its folder, or every
/// player checked when this world has never been saved.
pub fn fresh_tree(
    world: Option<&WorldContents>,
    world_folder: Option<&str>,
    choices: &FilterChoices,
) -> Vec<GuildNode> {
    match remembered_checks(choices, world_folder) {
        Some(ids) => build_tree(world, &|id| ids.iter().any(|x| eq_ignore_case(x, id))),
        None => build_tree(world, &|_| true),
    }
}

/// After a box changes: this world's checked players move to the front of the remembered
/// list (C# `RememberCheckedPlayers`). Nothing is remembered without a world folder.
pub fn remember_checked(
    choices: &mut FilterChoices,
    world_folder: Option<&str>,
    tree: &[GuildNode],
) {
    let Some(folder) = world_folder.filter(|f| !is_blank(f)) else {
        return;
    };
    let mut ids: Vec<String> = Vec::new();
    for id in checked_ids(tree) {
        if !ids.iter().any(|x| eq_ignore_case(x, &id)) {
            ids.push(id);
        }
    }
    let mut list = vec![PlayerChecks {
        world_folder: folder.to_owned(),
        player_ids: ids,
    }];
    list.extend(
        choices
            .players_by_world
            .drain(..)
            .filter(|w| !same_path(&w.world_folder, folder)),
    );
    list.truncate(MAX_REMEMBERED_WORLDS);
    choices.players_by_world = list;
}

// ---------------------------------------------------------------------------------------
// Containers and the selection

/// The containers' labels and hover text, in [`CONTAINER_KEYS`] order.
pub const CONTAINERS: [(&str, &str); 8] = [
    ("Palbox", "Pals stored in a player's Palbox."),
    ("Party", "Pals in a player's party."),
    ("Base", "Workers assigned to a guild base."),
    ("Viewing cages", "Pals sitting in viewing cages."),
    (
        "Dimensional Pal Storage",
        "Pals in Dimensional Pal Storage.",
    ),
    (
        "Global Palbox",
        "Pals in Global Pal Storage, which can come from another world.",
    ),
    (
        "Custom containers",
        "Pals kept outside the save. This window has none yet.",
    ),
    ("Expedition", "Pals currently away on an expedition."),
];

fn container_type(key: &str) -> Option<LocationType> {
    match key {
        "palbox" => Some(LocationType::Palbox),
        "party" => Some(LocationType::PlayerParty),
        "base" => Some(LocationType::Base),
        "cages" => Some(LocationType::ViewingCage),
        "dps" => Some(LocationType::DimensionalPalStorage),
        "gps" => Some(LocationType::GlobalPalStorage),
        "custom" => Some(LocationType::Custom),
        _ => None,
    }
}

fn included(choices: &FilterChoices, key: &str) -> bool {
    choices
        .containers
        .iter()
        .find(|(k, _)| *k == key)
        .is_none_or(|(_, on)| *on)
}

/// The filter the boxes add up to (C# `CurrentSelection`).
pub fn selection(tree: &[GuildNode], choices: &FilterChoices) -> SourceFilter {
    let players: Vec<&PlayerNode> = tree.iter().flat_map(|g| &g.players).collect();
    SourceFilter {
        include_all_players: players.is_empty() || players.iter().all(|p| p.checked),
        selected_player_ids: checked_ids(tree),
        fully_selected_guild_ids: tree
            .iter()
            .filter(|g| g.fully_checked() && !is_blank(&g.id))
            .map(|g| g.id.clone())
            .collect(),
        palbox: included(choices, "palbox"),
        party: included(choices, "party"),
        base: included(choices, "base"),
        cages: included(choices, "cages"),
        dimensional_storage: included(choices, "dps"),
        global_storage: included(choices, "gps"),
        custom: included(choices, "custom"),
        expedition: included(choices, "expedition"),
    }
}

/// One container's box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerRow {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub included: bool,
    /// How many Pals in it pass the guild and player boxes ("1 pal", "3 pals").
    pub count_label: String,
}

pub fn container_rows(
    world: Option<&WorldContents>,
    filter: &SourceFilter,
    choices: &FilterChoices,
) -> Vec<ContainerRow> {
    CONTAINER_KEYS
        .iter()
        .zip(CONTAINERS)
        .map(|(&key, (label, hint))| {
            let count = match container_type(key) {
                Some(t) => count_in(world, filter, t),
                None => count_expedition(world, filter),
            };
            ContainerRow {
                key,
                label,
                hint,
                included: included(choices, key),
                count_label: if count == 1 {
                    "1 pal".into()
                } else {
                    format!("{count} pals")
                },
            }
        })
        .collect()
}

/// Turns a container on or off.
pub fn set_container(choices: &mut FilterChoices, key: &str, on: bool) {
    if let Some(entry) = choices.containers.iter_mut().find(|(k, _)| *k == key) {
        entry.1 = on;
    }
}

/// The lines over the tab: how many Pals are included, and the guild box help.
pub struct Summary {
    pub included: String,
    pub player_help: String,
}

pub fn summary(world: Option<&WorldContents>, included: usize) -> Summary {
    let Some(world) = world else {
        return Summary {
            included: "Load a save to choose which pals the solver may use.".into(),
            player_help:
                "After a save loads, check the guilds and players whose pals should be included."
                    .into(),
        };
    };
    let total = world.pals.len();
    let player_help = if world.players.len() <= 1 {
        "This save has one player. Check that guild or player to include their pals."
    } else {
        "Check a guild to include every player in it, or pick any combination of players. Base pals follow the guild. Guilds and players start checked."
    }
    .to_owned();
    let included = if total == 0 {
        "This save has no pals. Wild pals can still be used if you allow them.".to_owned()
    } else if included == total {
        format!(
            "{included} {} included as source pals.",
            if included == 1 { "pal" } else { "pals" }
        )
    } else {
        format!("{included} of {total} pals included as source pals.")
    };
    Summary {
        included,
        player_help,
    }
}

/// The places (in `world.pals`) of the Pals a search may start from.
pub fn source_pals(
    world: Option<&WorldContents>,
    tree: &[GuildNode],
    choices: &FilterChoices,
) -> Vec<usize> {
    included_pals(world, &selection(tree, choices))
}

/// Whether a passive makes breeding faster (Philanthropist), told by its effect.
pub fn speeds_breeding(db: &GameData, skill: PassiveIdx) -> bool {
    db.passive(skill)
        .tracked_effects
        .iter()
        .any(|effect| effect.internal_name == PassiveEffect::BREED_SPEED)
}

/// Whether this search leaves out Philanthropist Pals: the box is on, and the target
/// doesn't want the passive itself (`wanted`: its required and optional passives).
pub fn avoids_philanthropist(db: &GameData, solver: &SolverBoxes, wanted: &[PassiveIdx]) -> bool {
    solver.avoid_philanthropist && !wanted.iter().any(|&skill| speeds_breeding(db, skill))
}

/// [`source_pals`], without the Philanthropist Pals when `avoid` is on. The search, the
/// Solve tab's count, and the skill warnings all use this, so they agree.
pub fn search_pals(
    db: &GameData,
    world: Option<&WorldContents>,
    tree: &[GuildNode],
    choices: &FilterChoices,
    avoid: bool,
) -> Vec<usize> {
    let mut places = source_pals(world, tree, choices);
    if let Some(world) = world.filter(|_| avoid) {
        places.retain(|&i| {
            !world.pals[i]
                .passives
                .iter()
                .any(|p| matches!(p, PassiveRef::Known(skill) if speeds_breeding(db, *skill)))
        });
    }
    places
}

/// Whether the Filters tab's Next button is ready (C# `HasUsableSources`): owned Pals
/// passed the filters, and a guild or player is checked when there are any; or else
/// wild Pals may be caught (`max_wild_pals` is the Solve tab's limit, `None` while that
/// box can't be read).
pub fn has_usable_sources(
    tree: &[GuildNode],
    source_count: usize,
    max_wild_pals: Option<i32>,
    wild_allowed: usize,
) -> bool {
    let mut players = tree.iter().flat_map(|g| &g.players).peekable();
    let owned = if players.peek().is_none() {
        source_count > 0
    } else {
        players.any(|p| p.checked) && source_count > 0
    };
    owned || max_wild_pals.is_some_and(|n| n > 0) && wild_allowed > 0
}

// ---------------------------------------------------------------------------------------
// Allowed wild and bred Pals

/// One Pal in a checklist, as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowOption {
    pub pal: PalIdx,
    pub name: String,
    /// The Paldeck number as C# writes it ("12", or "12.1" for a variant).
    pub dex: String,
    /// "#12  Lamball".
    pub display: String,
    /// The internal name, the variant hint, and "off as a wild parent by default" when so.
    pub detail: String,
    pub variant_hint: &'static str,
    pub internal_name: String,
}

/// "Flower Gumoss" and "Gold Chikipi", which share a name with the ordinary Pal.
pub fn variant_hint(internal_name: &str) -> &'static str {
    match internal_name {
        "PlantSlime_Flower" => "Flower Gumoss",
        "ChickenPal_Gold" => "Gold Chikipi",
        _ => "",
    }
}

/// The checklist's entries, in the order of `list` (the remembered checklist).
pub fn allow_options(db: &GameData, list: &[(PalIdx, bool)], wild: bool) -> Vec<AllowOption> {
    list.iter()
        .map(|&(idx, _)| {
            let pal = db.pal(idx);
            let raw = if is_blank(&pal.name) {
                &pal.internal_name
            } else {
                &pal.name
            };
            let name = if is_blank(raw) {
                "Unknown pal".to_owned()
            } else {
                dotnet_trim(raw).to_owned()
            };
            let dex = pal.id.to_string();
            let hint = variant_hint(&pal.internal_name);
            let by_default = !wild || wild_pal_allowed_by_default(&pal.internal_name);
            let mut parts: Vec<&str> = Vec::new();
            if !is_blank(&pal.internal_name) {
                parts.push(&pal.internal_name);
            }
            if !hint.is_empty() {
                parts.push(hint);
            }
            if !by_default {
                parts.push("off as a wild parent by default");
            }
            AllowOption {
                pal: idx,
                display: format!("#{dex}  {name}"),
                detail: parts.join(" · "),
                name,
                dex,
                variant_hint: hint,
                internal_name: pal.internal_name.clone(),
            }
        })
        .collect()
}

impl AllowOption {
    /// The search box's rule (C# `PalAllowOption.Matches`): the name, the "#12  Name"
    /// text, the variant hint, or the internal name contains the text (ignoring case), or
    /// the Paldeck number starts with it (a leading `#` is dropped).
    pub fn matches(&self, query: &str) -> bool {
        if is_blank(query) {
            return true;
        }
        let text = dotnet_trim(query);
        if contains_ignore_case(&self.name, text)
            || contains_ignore_case(&self.display, text)
            || (!self.variant_hint.is_empty() && contains_ignore_case(self.variant_hint, text))
            || contains_ignore_case(&self.internal_name, text)
        {
            return true;
        }
        let typed = text.strip_prefix('#').unwrap_or(text);
        !self.dex.is_empty() && !typed.is_empty() && self.dex.starts_with(typed)
    }
}

/// The line over a checklist (C# `FilterStatus`). `wild` picks "wild pal" or "bred pal".
pub fn allow_status(wild: bool, allowed: usize, total: usize, shown: usize) -> String {
    let noun = if wild { "wild pal" } else { "bred pal" };
    let summary = if total == 0 {
        format!("This game data has no {noun}s.")
    } else {
        format!("{allowed} of {total} {noun}s allowed.")
    };
    if total == 0 || shown == total {
        summary
    } else if shown == 0 {
        format!("No {noun}s match that search.")
    } else {
        format!("Showing {shown} of {total}. {summary}")
    }
}

/// What a checklist button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bulk {
    SelectAll,
    Clear,
    ResetToDefaults,
}

/// Select all, Clear, or Reset to defaults on one checklist (every Pal, not only those
/// the search shows).
pub fn bulk(db: &GameData, list: &mut [(PalIdx, bool)], wild: bool, what: Bulk) {
    for (idx, on) in list.iter_mut() {
        *on = match what {
            Bulk::SelectAll => true,
            Bulk::Clear => false,
            Bulk::ResetToDefaults => {
                !wild || wild_pal_allowed_by_default(&db.pal(*idx).internal_name)
            }
        };
    }
}

/// Every container on, both checklists back to their defaults, and no remembered
/// players for any world. The caller rebuilds the tree, which checks every player.
pub fn reset_to_defaults(db: &GameData, choices: &mut FilterChoices) {
    for c in &mut choices.containers {
        c.1 = true;
    }
    bulk(db, &mut choices.wild_pals, true, Bulk::ResetToDefaults);
    bulk(db, &mut choices.bred_pals, false, Bulk::ResetToDefaults);
    choices.players_by_world.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(checks: &[bool]) -> GuildNode {
        GuildNode {
            id: "g".into(),
            label: "G".into(),
            players: checks
                .iter()
                .enumerate()
                .map(|(i, &c)| PlayerNode {
                    id: format!("p{i}"),
                    label: format!("P{i}"),
                    checked: c,
                })
                .collect(),
        }
    }

    #[test]
    fn avoiding_philanthropist_pals() {
        use palcalc_data::Gender;
        use palcalc_savegame::{PalInstance, PalLocation};

        let db = GameData::embedded();
        let passive = |name: &str| {
            db.standard_passives()
                .find(|&skill| db.passive(skill).name == name)
                .unwrap()
        };
        let philanthropist = passive("Philanthropist");
        let swift = passive("Swift");
        assert!(speeds_breeding(db, philanthropist));
        assert_eq!(
            db.standard_passives()
                .filter(|&skill| speeds_breeding(db, skill))
                .count(),
            1,
            "Philanthropist is the only one, as the box says"
        );

        // The Global Palbox needs no owner to count.
        let pal = |passives: &[PassiveIdx]| PalInstance {
            pal: db.pal_entries().next().unwrap().0,
            instance_id: None,
            external_container_id: None,
            nickname: None,
            level: 1,
            owner_player_id: None,
            location: PalLocation {
                location_type: LocationType::GlobalPalStorage,
                container_id: String::new(),
                index: 0,
            },
            gender: Gender::Male,
            passives: passives.iter().map(|&p| PassiveRef::Known(p)).collect(),
            rank: 1,
            attacks: Vec::new(),
            equipped_attacks: Vec::new(),
            is_on_expedition: false,
            iv_hp: 0,
            iv_shot: 0,
            iv_defense: 0,
            iv_melee: 0,
        };
        let world = WorldContents {
            pals: vec![
                pal(&[]),
                pal(&[philanthropist]),
                pal(&[swift]),
                pal(&[swift, philanthropist]),
            ],
            ..WorldContents::default()
        };
        let remembered = crate::remembered::Remembered::new(db);
        let mut solver = remembered.solver.clone();
        let used = |solver: &SolverBoxes, wanted: &[PassiveIdx]| {
            let avoid = avoids_philanthropist(db, solver, wanted);
            search_pals(db, Some(&world), &[], &remembered.filters, avoid)
        };
        assert_eq!(used(&solver, &[]), [0, 1, 2, 3], "off by default");
        solver.avoid_philanthropist = true;
        assert_eq!(used(&solver, &[]), [0, 2]);
        assert_eq!(used(&solver, &[swift]), [0, 2]);
        assert_eq!(
            used(&solver, &[swift, philanthropist]),
            [0, 1, 2, 3],
            "a target that wants it gets those Pals back"
        );
        assert!(search_pals(db, None, &[], &remembered.filters, true).is_empty());
    }

    #[test]
    fn guild_box_states_and_clicks() {
        assert_eq!(node(&[]).state(), Some(true));
        assert!(!node(&[]).fully_checked());
        assert_eq!(node(&[true, false]).state(), None);
        let mut g = node(&[true, false]);
        g.click();
        assert_eq!(g.state(), Some(true));
        g.click();
        assert_eq!(g.state(), Some(false));
    }

    #[test]
    fn a_world_with_no_saved_checks_starts_with_every_player_on() {
        let choices = FilterChoices {
            containers: Vec::new(),
            wild_pals: Vec::new(),
            bred_pals: Vec::new(),
            players_by_world: Vec::new(),
        };
        assert_eq!(remembered_checks(&choices, Some("/world")), None);

        let mut saved = choices.clone();
        saved
            .players_by_world
            .push(crate::remembered::PlayerChecks {
                world_folder: "/world".into(),
                player_ids: Vec::new(),
            });
        assert_eq!(remembered_checks(&saved, Some("/world")), Some(Vec::new()));
    }

    #[test]
    fn checklist_lines() {
        assert_eq!(allow_status(true, 3, 10, 10), "3 of 10 wild pals allowed.");
        assert_eq!(
            allow_status(true, 3, 10, 9),
            "Showing 9 of 10. 3 of 10 wild pals allowed."
        );
        assert_eq!(
            allow_status(false, 3, 10, 0),
            "No bred pals match that search."
        );
        assert_eq!(
            allow_status(true, 3, 10, 4),
            "Showing 4 of 10. 3 of 10 wild pals allowed."
        );
        assert_eq!(
            allow_status(true, 0, 0, 0),
            "This game data has no wild pals."
        );
    }
}
