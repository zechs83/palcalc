//! What the **Load save** screen shows (C# `LoadSaveViewModel`, `SaveChoice`,
//! `PalRowViewModel`, `RecentSaveList`), worked out without the screen: the save dropdown,
//! the Load / Reload button, the save summary, and the Pal list with its search box. The
//! screen (the `rusty-palcalc` program) only lays these out. Locked by
//! `tests/load_save_parity.rs`.
//!
//! Dates are written the way the C# app writes them with US English settings (`5/1/2026
//! 2:07 PM`, local time); the C# app follows the computer's language settings.

use std::time::SystemTime;

use palcalc_data::{GameData, Gender};
use palcalc_savegame::{LoadedWorld, PalInstance, WorldContents};

use crate::dotnet_path::file_name;
use crate::files::{DateTime, RecentSaveEntry};
use crate::location::{Grids, format_location};
use crate::remembered::{MAX_RECENT_SAVES, dotnet_trim, is_blank, ordinal_ignore_case, same_path};
use crate::saves::{DetectedSave, normalize_save_path};

/// Where a dropdown entry came from.
pub const SOURCE_RECENT: &str = "Recent";
pub const SOURCE_STEAM: &str = "Steam save";
pub const SOURCE_CHOSEN: &str = "Chosen file";

/// One entry in the save dropdown (C# `SaveChoice`).
#[derive(Debug, Clone, PartialEq)]
pub struct SaveChoice {
    /// The world folder.
    pub path: String,
    /// World name and day when known, otherwise the folder's name.
    pub label: String,
    /// [`SOURCE_RECENT`], [`SOURCE_STEAM`], or [`SOURCE_CHOSEN`].
    pub source: &'static str,
    pub last_modified: Option<SystemTime>,
}

impl SaveChoice {
    pub fn new(
        path: &str,
        label: &str,
        source: &'static str,
        last_modified: Option<SystemTime>,
    ) -> SaveChoice {
        SaveChoice {
            path: path.to_owned(),
            label: if is_blank(label) {
                file_name(path).to_owned()
            } else {
                dotnet_trim(label).to_owned()
            },
            source,
            last_modified,
        }
    }

    /// The second line: where it came from, when it was saved, and the folder.
    pub fn detail(&self) -> String {
        match self.last_modified {
            Some(t) => format!(
                "{} · saved {} · {}",
                self.source,
                general_date(t),
                self.path
            ),
            None => format!("{} · {}", self.source, self.path),
        }
    }
}

/// The dropdown: the save in the box first when it's in neither list, then recent saves
/// (with a detected world's newer label), then Steam saves not already listed. Also which
/// entry is the box's (none when the box is empty).
pub fn save_choices(
    recent: &[RecentSaveEntry],
    detected: &[DetectedSave],
    save_path: &str,
) -> (Vec<SaveChoice>, Option<usize>) {
    let mut choices = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut add_seen = |path: &str| -> bool {
        if seen.iter().any(|s| same_path(s, path)) {
            false
        } else {
            seen.push(path.to_owned());
            true
        }
    };
    for entry in recent {
        let path = entry.path.as_deref().unwrap_or_default();
        if !add_seen(path) {
            continue;
        }
        match detected.iter().find(|d| same_path(&d.world_folder, path)) {
            Some(d) => choices.push(SaveChoice::new(
                path,
                &d.label,
                SOURCE_RECENT,
                d.last_modified,
            )),
            None => choices.push(SaveChoice::new(
                path,
                entry.label.as_deref().unwrap_or_default(),
                SOURCE_RECENT,
                None,
            )),
        }
    }
    for d in detected {
        if add_seen(&d.world_folder) {
            choices.push(SaveChoice::new(
                &d.world_folder,
                &d.label,
                SOURCE_STEAM,
                d.last_modified,
            ));
        }
    }
    let current = dotnet_trim(save_path);
    if !current.is_empty() && add_seen(current) {
        let name = file_name(current.trim_end_matches(['/', '\\']));
        choices.insert(0, SaveChoice::new(current, name, SOURCE_CHOSEN, None));
    }
    let selected = if current.is_empty() {
        None
    } else {
        choices.iter().position(|c| same_path(&c.path, current))
    };
    (choices, selected)
}

/// The recent list with `entry` first, an older entry for the same folder dropped, and
/// cut to [`MAX_RECENT_SAVES`] (C# `RecentSaveList.Add`).
pub fn add_recent(list: &[RecentSaveEntry], entry: RecentSaveEntry) -> Vec<RecentSaveEntry> {
    let path = entry.path.clone().unwrap_or_default();
    let mut out = vec![entry];
    out.extend(
        list.iter()
            .filter(|other| !same_path(other.path.as_deref().unwrap_or_default(), &path))
            .cloned(),
    );
    out.truncate(MAX_RECENT_SAVES);
    out
}

/// The recent-list entry for a world just loaded: its name (or folder name) and day.
pub fn recent_entry(world: &LoadedWorld, now: DateTime) -> RecentSaveEntry {
    let folder = world.world_folder.to_string_lossy().into_owned();
    let mut label = if is_blank(&world.world_name) {
        file_name(&folder).to_owned()
    } else {
        dotnet_trim(&world.world_name).to_owned()
    };
    if let Some(day) = world.in_game_day {
        label.push_str(&format!(" (Day {day})"));
    }
    RecentSaveEntry {
        path: Some(folder),
        label: Some(label),
        last_opened_utc: now,
    }
}

/// Whether the box names the save on screen, so the button reads Reload: the cleaned-up
/// box matches the path last loaded or the world folder it gave.
pub fn is_showing_selected_save(
    has_save: bool,
    save_path: &str,
    loaded_path: &str,
    world_folder: &str,
    home: &str,
) -> bool {
    if !has_save {
        return false;
    }
    let current = normalize_save_path(Some(save_path), home);
    (!loaded_path.is_empty() && same_path(&current, loaded_path))
        || (!world_folder.is_empty() && same_path(&current, world_folder))
}

/// The Load button's label and tooltip.
pub fn load_button(showing_selected: bool) -> (&'static str, &'static str) {
    if showing_selected {
        (
            "Reload",
            "Read this save again to pick up changes made in the game since it was loaded. Filters and Target Pals stay as they are.",
        )
    } else {
        ("Load", "Read the chosen save.")
    }
}

/// The save summary card, and the dashboard's save label.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Summary {
    pub world_name: String,
    pub world_folder: String,
    /// Host or dedicated server, and the day; empty when neither is known.
    pub detail_line: String,
    pub counts_line: String,
    pub players_line: String,
    pub guilds_line: String,
    /// "Available" or "Not found" for `GlobalPalStorage.sav`.
    pub global_palbox: &'static str,
    /// The Detected Players list: each player and which of their files are there.
    pub player_files: Vec<PlayerFiles>,
    /// A note when a player's file is missing (so their Dimensional Pal Storage can't be
    /// read); empty otherwise. The original only shows "Not found".
    pub missing_files: String,
    pub modified_line: String,
    pub pal_count: usize,
    pub player_count: usize,
    pub guild_count: usize,
    /// The world name (or "Loaded save") and day, for the dashboard; never the path.
    pub save_panel_label: String,
}

/// One row of the Detected Players list (C# `SavePlayerDetails`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerFiles {
    pub name: String,
    /// "Available" or "Not found".
    pub player_file: &'static str,
    /// "Available" or "Not found".
    pub dps_file: &'static str,
}

pub const FILE_AVAILABLE: &str = "Available";
pub const FILE_NOT_FOUND: &str = "Not found";
pub const NO_PLAYERS: &str = "No players detected";
pub const MISSING_PLAYER_FILES: &str = "Some player files are missing, so those players' Dimensional Pal Storage can't be read. If you copied this save from a server, copy the whole world folder, including the Players folder and LevelMeta.sav.";

fn availability(found: bool) -> &'static str {
    if found {
        FILE_AVAILABLE
    } else {
        FILE_NOT_FOUND
    }
}

/// The Detected Players list, like the original's save page: every player in `Level.sav`
/// plus any player file that names someone else, sorted by name. Palworld names a player's
/// file after their ID without dashes, which matches a file it couldn't read.
fn player_files(world: &LoadedWorld) -> Vec<PlayerFiles> {
    let bare = |id: &str| id.replace('-', "").to_ascii_lowercase();
    let mut used = vec![false; world.player_files.len()];
    // (the "Unknown (…)" stand-ins for owner IDs without a player character aren't
    // listed, as the original reads names from the player characters only)
    let mut rows: Vec<PlayerFiles> = world
        .contents
        .players
        .iter()
        .filter(|p| !p.instance_id.starts_with("__UNKNOWNID_"))
        .map(|p| {
            let file = world.player_files.iter().position(|f| {
                f.player_id.as_deref() == Some(p.player_id.as_str())
                    || bare(&f.stem) == bare(&p.player_id)
            });
            if let Some(i) = file {
                used[i] = true;
            }
            PlayerFiles {
                name: if is_blank(&p.name) {
                    p.player_id.clone()
                } else {
                    p.name.clone()
                },
                player_file: availability(file.is_some()),
                dps_file: availability(file.is_some_and(|i| world.player_files[i].has_dps)),
            }
        })
        .collect();
    for (f, _) in world.player_files.iter().zip(&used).filter(|(_, u)| !**u) {
        rows.push(PlayerFiles {
            name: f.player_id.clone().unwrap_or_else(|| f.stem.clone()),
            player_file: FILE_AVAILABLE,
            dps_file: availability(f.has_dps),
        });
    }
    rows.sort_by(|a, b| ordinal_ignore_case(&a.name, &b.name));
    rows
}

/// The summary for a loaded world.
pub fn summary(world: &LoadedWorld) -> Summary {
    let c = &world.contents;
    let mut players: Vec<_> = c.players.iter().collect();
    players.sort_by(|a, b| ordinal_ignore_case(&a.name, &b.name));
    let mut guilds: Vec<_> = c
        .guilds
        .iter()
        .filter(|g| g.internal_name != "__NO_GUILD__" && g.id != "__UNKNOWN_ID__")
        .collect();
    let guild_key = |g: &palcalc_savegame::GuildInstance| -> String {
        g.name.clone().unwrap_or_else(|| g.internal_name.clone())
    };
    guilds.sort_by(|a, b| ordinal_ignore_case(&guild_key(a), &guild_key(b)));

    let player_labels: Vec<String> = players
        .iter()
        .map(|p| {
            if !is_blank(&p.name) {
                p.name.clone()
            } else if !is_blank(&p.player_id) {
                p.player_id.clone()
            } else {
                "Unnamed player".to_owned()
            }
        })
        .collect();
    let guild_labels: Vec<String> = guilds
        .iter()
        .map(|g| match &g.name {
            Some(name) if !is_blank(name) => name.clone(),
            _ if !is_blank(&g.internal_name) => g.internal_name.clone(),
            _ => "Unnamed guild".to_owned(),
        })
        .collect();

    let (pal_count, player_count, guild_count) = (c.pals.len(), players.len(), guilds.len());
    let files = player_files(world);
    let name = if is_blank(&world.world_name) {
        "Loaded save".to_owned()
    } else {
        dotnet_trim(&world.world_name).to_owned()
    };
    Summary {
        world_name: world.world_name.clone(),
        world_folder: world.world_folder.to_string_lossy().into_owned(),
        detail_line: detail_line(world),
        counts_line: format!(
            "{pal_count} {} · {player_count} {} · {guild_count} {}",
            plural(pal_count, "pal"),
            plural(player_count, "player"),
            plural(guild_count, "guild")
        ),
        players_line: format!("Players: {}", join_names(&player_labels)),
        guilds_line: format!("Guilds: {}", join_names(&guild_labels)),
        global_palbox: availability(world.has_global_palbox),
        missing_files: if files.iter().any(|f| f.player_file == FILE_NOT_FOUND) {
            MISSING_PLAYER_FILES.to_owned()
        } else {
            String::new()
        },
        player_files: files,
        modified_line: format!("Last written {}", general_date(world.last_modified)),
        pal_count,
        player_count,
        guild_count,
        save_panel_label: match world.in_game_day {
            Some(day) => format!("{name} (Day {day})"),
            None => name,
        },
    }
}

fn detail_line(world: &LoadedWorld) -> String {
    let mut parts = Vec::new();
    if world.is_server_save {
        parts.push("Dedicated server".to_owned());
    } else if let Some(host) = world.host_player_name.as_deref().filter(|h| !is_blank(h)) {
        parts.push(match world.host_player_level {
            Some(level) => format!("Host {host}, level {level}"),
            None => format!("Host {host}"),
        });
    }
    if let Some(day) = world.in_game_day {
        parts.push(format!("Day {day}"));
    }
    parts.join(" · ")
}

fn join_names(names: &[String]) -> String {
    const MAX_SHOWN: usize = 12;
    if names.is_empty() {
        "none found".to_owned()
    } else if names.len() <= MAX_SHOWN {
        names.join(", ")
    } else {
        format!(
            "{} and {} more",
            names[..MAX_SHOWN].join(", "),
            names.len() - MAX_SHOWN
        )
    }
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        word.to_owned()
    } else {
        format!("{word}s")
    }
}

/// One row of the Pal list (C# `PalRowViewModel`).
#[derive(Debug, Clone, PartialEq)]
pub struct PalRow {
    /// Where the Pal is in the world's list.
    pub pal_index: usize,
    pub species: String,
    pub nickname: String,
    pub gender: &'static str,
    pub level: i32,
    pub passives: String,
    pub hp: i32,
    pub attack: i32,
    pub defense: i32,
    pub owner: String,
    pub location: String,
}

/// The rows for every Pal, by species, then nickname (both ignoring case), then highest
/// level first.
pub fn pal_rows(world: &WorldContents, db: &GameData, grids: &Grids) -> Vec<PalRow> {
    let mut rows: Vec<PalRow> = world
        .pals
        .iter()
        .enumerate()
        .map(|(i, p)| pal_row(i, p, world, db, grids))
        .collect();
    rows.sort_by(|a, b| {
        ordinal_ignore_case(&a.species, &b.species)
            .then_with(|| ordinal_ignore_case(&a.nickname, &b.nickname))
            .then_with(|| b.level.cmp(&a.level))
    });
    rows
}

fn pal_row(
    index: usize,
    p: &PalInstance,
    world: &WorldContents,
    db: &GameData,
    grids: &Grids,
) -> PalRow {
    let species = &db.pal(p.pal).name;
    let passives: Vec<String> = p
        .passives
        .iter()
        .map(|s| db.passive_ref_name(s))
        .filter(|n| !is_blank(n))
        .collect();
    PalRow {
        pal_index: index,
        species: if is_blank(species) {
            "Unknown pal".to_owned()
        } else {
            species.clone()
        },
        nickname: match p.nickname.as_deref() {
            Some(n) if !is_blank(n) => n.to_owned(),
            _ => "—".to_owned(),
        },
        gender: match p.gender {
            Gender::Male => "Male",
            Gender::Female => "Female",
            Gender::None => "Unknown",
            Gender::Wildcard => "WILDCARD",
            Gender::OppositeWildcard => "OPPOSITE_WILDCARD",
        },
        level: p.level,
        passives: if passives.is_empty() {
            "—".to_owned()
        } else {
            passives.join(", ")
        },
        hp: p.iv_hp,
        attack: p.iv_shot,
        defense: p.iv_defense,
        owner: crate::sources::format_owner(p, Some(world)),
        location: format_location(&p.location, grids),
    }
}

/// Writes each row's location again, after the Palbox size changed.
pub fn relabel(rows: &mut [PalRow], world: &WorldContents, grids: &Grids) {
    for row in rows {
        row.location = format_location(&world.pals[row.pal_index].location, grids);
    }
}

/// Whether a row matches the search box: any column contains the text (ignoring case),
/// except gender, which must start with it so "male" doesn't find "Female".
pub fn row_matches(row: &PalRow, query: &str) -> bool {
    if is_blank(query) {
        return true;
    }
    let query = dotnet_trim(query);
    let contains = |value: &str| value != "—" && contains_ignore_case(value, query);
    contains(&row.species)
        || contains(&row.nickname)
        || contains(&row.passives)
        || contains(&row.location)
        || contains(&row.owner)
        || contains(&row.level.to_string())
        || contains(&row.hp.to_string())
        || contains(&row.attack.to_string())
        || contains(&row.defense.to_string())
        || starts_with_ignore_case(row.gender, query)
}

/// The rows the search box keeps, in order.
pub fn filter_rows<'a>(rows: &'a [PalRow], search: &str) -> Vec<&'a PalRow> {
    let query = dotnet_trim(search);
    rows.iter().filter(|r| row_matches(r, query)).collect()
}

/// The line over the list.
pub fn list_status(pal_count: usize, shown: usize) -> String {
    if pal_count == 0 {
        "This save doesn't contain any pals.".to_owned()
    } else if shown == 0 {
        "No pals match that filter.".to_owned()
    } else if shown == pal_count {
        format!("{pal_count} {}", plural(pal_count, "pal"))
    } else {
        format!(
            "Showing {shown} of {pal_count} {}",
            plural(pal_count, "pal")
        )
    }
}

fn folded(text: &str) -> Vec<char> {
    text.chars().map(crate::remembered::upper).collect()
}

/// C# `Contains(…, StringComparison.OrdinalIgnoreCase)`.
pub fn contains_ignore_case(text: &str, part: &str) -> bool {
    let (t, p) = (folded(text), folded(part));
    p.is_empty() || t.windows(p.len()).any(|w| w == p.as_slice())
}

fn starts_with_ignore_case(text: &str, part: &str) -> bool {
    folded(text).starts_with(&folded(part))
}

/// A time as C# writes it with `"g"` and US English settings, in local time:
/// `M/d/yyyy h:mm AM`. Before AM/PM, .NET puts a narrow no-break space (U+202F) on Linux
/// (its ICU language data) and a plain space on Windows (Windows' own).
pub fn general_date(time: SystemTime) -> String {
    let local: chrono::DateTime<chrono::Local> = time.into();
    let space = if cfg!(windows) { " " } else { "\u{202f}" };
    local
        .format(&format!("%-m/%-d/%Y %-I:%M{space}%p"))
        .to_string()
}

/// Once Steam saves are found: an empty save box gets the most recently played world, so a
/// first launch needs one click on Load (unless a load is already running).
pub fn fill_from_detected(save_path: &mut String, loading: bool, detected: &[DetectedSave]) {
    if is_blank(save_path)
        && !loading
        && let Some(first) = detected.first()
    {
        first.world_folder.clone_into(save_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_name_lists_are_cut_after_twelve() {
        let names: Vec<String> = (1..=13).map(|i| format!("P{i}")).collect();
        assert_eq!(join_names(&names[..12]), names[..12].join(", "));
        assert_eq!(
            join_names(&names),
            format!("{} and 1 more", names[..12].join(", "))
        );
        assert_eq!(join_names(&[]), "none found");
    }

    #[test]
    fn list_line_and_plurals() {
        assert_eq!(list_status(1, 1), "1 pal");
        assert_eq!(list_status(5, 2), "Showing 2 of 5 pals");
        assert_eq!(list_status(5, 0), "No pals match that filter.");
        assert_eq!(list_status(0, 0), "This save doesn't contain any pals.");
    }
}
