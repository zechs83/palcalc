//! A whole world: C#'s `LevelSaveFile.ReadCharacterData` (putting `Level.sav`, the player
//! files, and the storage files together) and the parts of `StandardSaveGame` and the
//! save-loading rules that find and open a world folder's files.
//!
//! The C# steps are kept in order, with their quirks: unlisted containers are guessed from
//! their size, players only seen as owners or guild members become "Unknown" players,
//! players without a guild get a "(No Guild) (!)" one, and Pals without an owner go to the
//! save's first player. Where C# throws (two containers with one ID, two player files for one
//! player, an owner ID too short for an "Unknown" name), this fails too.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use palcalc_data::GameData;
use palcalc_gvas::{Guid, Vector};

use crate::level::{GuildInstance, RawBase, RawWorld, VIEWING_CAGE_OBJECT_ID};
use crate::{Error, LocationType, PalInstance, PlayerFile, WorldMeta};

/// A player (C# `PlayerInstance`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerInstance {
    pub player_id: String,
    /// The player character's own ID (made up for "Unknown" players).
    pub instance_id: String,
    pub name: String,
    pub level: i32,
    pub party_container_id: Option<String>,
    pub palbox_container_id: Option<String>,
    pub dimensional_pal_storage_container_id: Option<String>,
}

/// What a Pal container is, and whose (C#'s `IPalContainer` classes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainerKind {
    /// `base_id` is missing for a base stored without an ID.
    Base {
        base_id: Option<String>,
    },
    ViewingCage {
        base_id: String,
    },
    PlayerParty {
        player_id: String,
    },
    Palbox {
        player_id: String,
    },
    DimensionalPalStorage {
        player_id: String,
    },
    GlobalPalStorage {
        player_id: String,
    },
}

impl ContainerKind {
    /// Where Pals in it are.
    pub fn location_type(&self) -> LocationType {
        match self {
            ContainerKind::Base { .. } => LocationType::Base,
            ContainerKind::ViewingCage { .. } => LocationType::ViewingCage,
            ContainerKind::PlayerParty { .. } => LocationType::PlayerParty,
            ContainerKind::Palbox { .. } => LocationType::Palbox,
            ContainerKind::DimensionalPalStorage { .. } => LocationType::DimensionalPalStorage,
            ContainerKind::GlobalPalStorage { .. } => LocationType::GlobalPalStorage,
        }
    }

    fn player_id(&self) -> Option<&str> {
        match self {
            ContainerKind::PlayerParty { player_id }
            | ContainerKind::Palbox { player_id }
            | ContainerKind::DimensionalPalStorage { player_id }
            | ContainerKind::GlobalPalStorage { player_id } => Some(player_id),
            _ => None,
        }
    }
}

/// A Pal container (C# `IPalContainer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PalContainer {
    pub id: String,
    pub kind: ContainerKind,
}

/// A base (C# `BaseInstance`).
#[derive(Debug, Clone, PartialEq)]
pub struct BaseInstance {
    pub id: Option<String>,
    pub owner_guild_id: String,
    /// The base's Pal container (one of the world's [`PalContainer`]s), if found.
    pub container_id: Option<String>,
    /// Its viewing cages' containers.
    pub viewing_cage_ids: Vec<String>,
    pub position: Vector,
}

/// The players, guilds, Pals, bases, and containers of a world (C# `LevelSaveData`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WorldContents {
    pub pals: Vec<PalInstance>,
    pub players: Vec<PlayerInstance>,
    pub guilds: Vec<GuildInstance>,
    pub bases: Vec<BaseInstance>,
    pub containers: Vec<PalContainer>,
}

/// A player file read for [`assemble`]: its player, and its Dimensional Pal Storage Pals if
/// it has a `_dps.sav`.
pub struct PlayerData {
    pub player: PlayerFile,
    pub dps_pals: Option<Vec<PalInstance>>,
}

/// The container ID PalCalc gives a player's Dimensional Pal Storage.
pub fn dps_container_id(player_id: &str) -> String {
    format!("{player_id}_DPS")
}

/// The container ID PalCalc gives the Global Pal Storage.
pub const GPS_CONTAINER_ID: &str = "GLOBAL_PAL_STORAGE";

const NULL_REFERENCE: &str = "Object reference not set to an instance of an object.";

/// C#'s "Unable to add an item with the same key" for `Dictionary.Add` / `ToDictionary`.
fn same_key(key: &str) -> Error {
    Error::Data(format!(
        "An item with the same key has already been added. Key: {key}"
    ))
}

/// What container each listed container is (C# `CollectDefiniteContainers`): a base's, a
/// viewing cage's, a party, or a Palbox, in that order of preference; others are left out.
fn definite_containers(world: &RawWorld, players: &[&PlayerFile]) -> Vec<PalContainer> {
    world
        .containers
        .iter()
        .filter_map(|c| {
            let id = c.id.clone();
            let base = world
                .bases
                .iter()
                .find(|b| b.container_id.to_string() == c.id);
            let cage = world.map_objects.iter().find(|m| {
                m.object_id.as_deref() == Some(VIEWING_CAGE_OBJECT_ID)
                    && m.pal_container_id.is_some_and(|p| p.to_string() == c.id)
            });
            let kind = if let Some(b) = base {
                ContainerKind::Base {
                    base_id: b.id.clone(),
                }
            } else if let Some(m) = cage {
                ContainerKind::ViewingCage {
                    base_id: m.owner_base_id.to_string(),
                }
            } else if let Some(p) = players.iter().find(|p| p.party_container_id == c.id) {
                ContainerKind::PlayerParty {
                    player_id: p.player_id.clone(),
                }
            } else {
                let p = players.iter().find(|p| p.palbox_container_id == c.id)?;
                ContainerKind::Palbox {
                    player_id: p.player_id.clone(),
                }
            };
            Some(PalContainer { id, kind })
        })
        .collect()
}

/// Every container (C# `CollectContainers`): the listed ones, storage, then a guess for
/// each container left over, biggest first: a party if it's no bigger than one, else the
/// Palbox of the player owning most of its Pals who has none yet, else an unknown base.
fn collect_containers(
    party_size: i32,
    world: &RawWorld,
    players: &[&PlayerFile],
    owners: &HashMap<crate::PalInstanceId, Guid>,
    dps: Vec<PalContainer>,
    gps: Option<PalContainer>,
) -> Vec<PalContainer> {
    let mut containers = definite_containers(world, players);
    containers.extend(dps);
    containers.extend(gps);

    let mut leftover: Vec<_> = world
        .containers
        .iter()
        .filter(|c| !containers.iter().any(|d| d.id == c.id))
        .collect();
    // (a stable sort, as LINQ's OrderByDescending)
    leftover.sort_by_key(|c| std::cmp::Reverse(c.max_entries));
    let mut implied_bases = 0;
    for c in leftover {
        // The owners of its Pals, most Pals first (ties in the order first seen).
        let mut counts: Vec<(Guid, usize)> = Vec::new();
        for slot in &c.slots {
            let owner = slot
                .instance_id
                .and_then(|id| owners.get(&id).copied())
                .unwrap_or_default();
            if owner == Guid::default() {
                continue;
            }
            match counts.iter_mut().find(|(o, _)| *o == owner) {
                Some((_, n)) => *n += 1,
                None => counts.push((owner, 1)),
            }
        }
        counts.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let has = |kind: fn(&ContainerKind) -> bool, id: &str| {
            containers
                .iter()
                .any(|d| kind(&d.kind) && d.kind.player_id() == Some(id))
        };
        let is_party = |k: &ContainerKind| matches!(k, ContainerKind::PlayerParty { .. });
        let is_palbox = |k: &ContainerKind| matches!(k, ContainerKind::Palbox { .. });
        let party_owner = counts
            .iter()
            .map(|(o, _)| o.to_string())
            .find(|o| !has(is_party, o));
        let palbox_owner = counts
            .iter()
            .map(|(o, _)| o.to_string())
            .find(|o| !has(is_palbox, o));

        let kind = if c.max_entries <= party_size {
            ContainerKind::PlayerParty {
                // (C#'s FirstOrDefault gives an all-zero ID when there's none)
                player_id: party_owner.unwrap_or_else(|| Guid::default().to_string()),
            }
        } else if let Some(player_id) = palbox_owner {
            ContainerKind::Palbox { player_id }
        } else {
            implied_bases += 1;
            ContainerKind::Base {
                base_id: Some(format!("UNKNOWN_{implied_bases}")),
            }
        };
        containers.push(PalContainer {
            id: c.id.clone(),
            kind,
        });
    }
    containers
}

/// Puts a world together (C# `LevelSaveFile.ReadCharacterData`) from what was read:
/// `Level.sav`, the player files (in order; the first is the save's own player), and the
/// Global Pal Storage's Pals if there is one. `party_size` decides which leftover containers
/// count as parties (C# uses `GameSettings.Defaults`: 5).
pub fn assemble(
    db: &GameData,
    party_size: i32,
    world: RawWorld,
    player_files: Vec<PlayerData>,
    gps_pals: Option<Vec<PalInstance>>,
    warnings: &mut Vec<String>,
) -> Result<WorldContents, Error> {
    let mut dps_by_player: Vec<(String, String)> = Vec::new();
    for p in &player_files {
        if p.dps_pals.is_some() {
            if dps_by_player
                .iter()
                .any(|(id, _)| *id == p.player.player_id)
            {
                return Err(same_key(&p.player.player_id));
            }
            dps_by_player.push((
                p.player.player_id.clone(),
                dps_container_id(&p.player.player_id),
            ));
        }
    }
    let players: Vec<&PlayerFile> = player_files.iter().map(|p| &p.player).collect();

    // Keys shared by more than one record can't be told apart: their Pals are left out.
    let mut seen = HashSet::new();
    let mut ambiguous = HashSet::new();
    for c in &world.characters {
        if !seen.insert(c.instance_id) && ambiguous.insert(c.instance_id) {
            warnings.push(format!(
                "Multiple world character records share the game key {}/{}",
                c.instance_id.player_uid, c.instance_id.instance_id
            ));
        }
    }
    let owners: HashMap<_, _> = world
        .characters
        .iter()
        .filter(|c| !ambiguous.contains(&c.instance_id))
        .filter_map(|c| Some((c.instance_id, c.owner_player_id?)))
        .collect();

    // The save's own player: the first player file's, else the first player record's.
    let default_player = players
        .first()
        .map(|p| p.player_id.clone())
        .or_else(|| {
            world
                .characters
                .iter()
                .find(|c| c.is_player)
                .map(|c| c.instance_id.player_uid.to_string())
        })
        .unwrap_or_else(|| "<NO-ID>".to_owned());

    let gps_container = gps_pals.as_ref().map(|_| PalContainer {
        id: GPS_CONTAINER_ID.to_owned(),
        kind: ContainerKind::GlobalPalStorage {
            player_id: default_player.clone(),
        },
    });
    let dps_containers = dps_by_player
        .iter()
        .map(|(player_id, id)| PalContainer {
            id: id.clone(),
            kind: ContainerKind::DimensionalPalStorage {
                player_id: player_id.clone(),
            },
        })
        .collect();
    let containers = collect_containers(
        party_size,
        &world,
        &players,
        &owners,
        dps_containers,
        gps_container,
    );

    let bases = world
        .bases
        .iter()
        .map(|b: &RawBase| BaseInstance {
            id: b.id.clone(),
            owner_guild_id: b.owner_group_id.to_string(),
            container_id: containers
                .iter()
                .find(|c| {
                    matches!(c.kind, ContainerKind::Base { .. })
                        && c.id == b.container_id.to_string()
                })
                .map(|c| c.id.clone()),
            viewing_cage_ids: containers
                .iter()
                .filter(|c| match &c.kind {
                    ContainerKind::ViewingCage { base_id } => Some(base_id) == b.id.as_ref(),
                    _ => false,
                })
                .map(|c| c.id.clone())
                .collect(),
            position: b.position,
        })
        .collect();

    let mut type_by_id: HashMap<&str, LocationType> = HashMap::new();
    for c in &containers {
        if type_by_id.insert(&c.id, c.kind.location_type()).is_some() {
            return Err(same_key(&c.id));
        }
    }
    let first_of = |kind: fn(&ContainerKind) -> bool, player_id: &str| {
        containers
            .iter()
            .find(|c| kind(&c.kind) && c.kind.player_id() == Some(player_id))
            .map(|c| c.id.clone())
    };
    let is_party = |k: &ContainerKind| matches!(k, ContainerKind::PlayerParty { .. });
    let is_palbox = |k: &ContainerKind| matches!(k, ContainerKind::Palbox { .. });

    let mut out = WorldContents {
        bases,
        guilds: world.guilds.clone(),
        ..WorldContents::default()
    };
    for c in &world.characters {
        if c.is_player {
            let player_id = c.instance_id.player_uid.to_string();
            if out.players.iter().any(|p| p.player_id == player_id) {
                warnings.push(format!(
                    "Found duplicate character instance for Player '{}', skipping",
                    c.nickname.as_deref().unwrap_or_default()
                ));
                continue;
            }
            out.players.push(PlayerInstance {
                instance_id: c.instance_id.instance_id.to_string(),
                name: c.nickname.clone().unwrap_or_default(),
                level: c.level,
                palbox_container_id: first_of(is_palbox, &player_id),
                party_container_id: first_of(is_party, &player_id),
                dimensional_pal_storage_container_id: dps_by_player
                    .iter()
                    .find(|(p, _)| *p == player_id)
                    .map(|(_, id)| id.clone()),
                player_id,
            });
            continue;
        }
        if ambiguous.contains(&c.instance_id) {
            continue;
        }
        // (a Pal always has a container: records without one were left out)
        let container_id = c.container_id.map(|id| id.to_string()).unwrap_or_default();
        let Some(&location_type) = type_by_id.get(container_id.as_str()) else {
            warnings.push(format!(
                "unrecognized pal container id '{container_id}', skipping"
            ));
            continue;
        };
        let mut listed = world.containers.iter().filter(|x| x.id == container_id);
        let (Some(container), None) = (listed.next(), listed.next()) else {
            return Err(Error::Data(
                "Sequence contains no matching element, or more than one".into(),
            ));
        };
        let Some(slot) = container
            .slots
            .iter()
            .find(|s| s.instance_id == Some(c.instance_id))
        else {
            continue;
        };
        if let Some(mut pal) = c
            .to_pal(db, location_type, None, warnings)
            .map_err(Error::Data)?
        {
            pal.location.index = slot.slot_index;
            if pal.owner_player_id.is_none() {
                pal.owner_player_id = Some(default_player.clone());
            }
            out.pals.push(pal);
        }
    }
    for p in player_files {
        out.pals.extend(p.dps_pals.into_iter().flatten());
    }
    out.pals.extend(gps_pals.into_iter().flatten());

    // Every player ID seen, in order: players, guild members, owners of Pals (but those in
    // Global Pal Storage, which may come from other worlds).
    let mut all_ids: Vec<String> = Vec::new();
    let mut add = |id: &str| {
        if !all_ids.iter().any(|x| x == id) {
            all_ids.push(id.to_owned());
        }
    };
    // A storage Pal stored without an owner: C# adds a null ID, which it then fails on while
    // naming it as an unknown player (null sorts first).
    let mut missing_owner = false;
    let known: Vec<String> = out.players.iter().map(|p| p.player_id.clone()).collect();
    known.iter().for_each(|id| add(id));
    for g in &out.guilds {
        g.member_ids.iter().for_each(|id| add(id));
    }
    for p in &out.pals {
        if p.location.location_type != LocationType::GlobalPalStorage {
            match &p.owner_player_id {
                Some(id) => add(id),
                None => missing_owner = true,
            }
        }
    }

    // Players seen only as an ID, sorted (by character code; C# sorts by the language's
    // rules, which only differs for IDs that aren't plain lowercase hex).
    if missing_owner {
        return Err(Error::Data(NULL_REFERENCE.into()));
    }
    let mut unknown: Vec<&String> = all_ids.iter().filter(|id| !known.contains(id)).collect();
    unknown.sort();
    for (i, id) in unknown.into_iter().enumerate() {
        let short = id.get(..8).ok_or_else(|| {
            Error::Data(format!(
                "Index and length must refer to a location within the string ('{id}')"
            ))
        })?;
        out.players.push(PlayerInstance {
            player_id: id.clone(),
            instance_id: format!("__UNKNOWNID_{id}__"),
            name: format!("Unknown ({short}) (#{})", i + 1),
            level: 1,
            palbox_container_id: first_of(is_palbox, id),
            party_container_id: first_of(is_party, id),
            dimensional_pal_storage_container_id: None,
        });
    }

    let members: HashSet<&String> = out.guilds.iter().flat_map(|g| &g.member_ids).collect();
    let without_guild: Vec<String> = all_ids
        .iter()
        .filter(|id| !members.contains(id))
        .cloned()
        .collect();
    if !without_guild.is_empty() {
        out.guilds.push(GuildInstance {
            id: "__UNKNOWN_ID__".into(),
            internal_name: "__NO_GUILD__".into(),
            name: Some("(No Guild) (!)".into()),
            owner_id: "__UNKNOWN_OWNER__".into(),
            member_ids: without_guild,
        });
    }
    out.containers = containers;
    Ok(out)
}

// --- The world folder ---

/// Whether `name` is one of the files making up `base` (`Level.sav`): the same name, or the
/// name followed by `-`, `_`, or a digit, with the same extension (C# `MatchesPath`).
fn is_part_of(name: &str, base: &str) -> bool {
    let (base_name, base_ext) = base.rsplit_once('.').expect("an extension");
    let Some((file_name, ext)) = name.rsplit_once('.') else {
        return false;
    };
    name.starts_with(base_name)
        && ext == base_ext
        && (file_name == base_name
            || file_name[base_name.len()..]
                .starts_with(|c: char| c == '-' || c == '_' || c.is_ascii_digit()))
}

/// The files in `folder` making up `base`, in order of their names (by character code; C#
/// sorts by the language's rules, which can order `-` and `_` the other way). Empty if the
/// folder can't be read. Also used for Export Crash Log, to copy the same files.
pub fn parts(folder: &Path, base: &str) -> Vec<PathBuf> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            is_part_of(&name, base).then(|| {
                let stem = name
                    .rsplit_once('.')
                    .map_or(name.as_str(), |(s, _)| s)
                    .to_owned();
                (stem, e.path())
            })
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

/// Whether a save file starts like save data (C# `ISaveFile.IsValid`): its first part is a
/// packed save whose unpacked data starts with a GVAS header, or plain GVAS data. Like C#,
/// only the start is unpacked, so damage further in (or in later parts) isn't seen here.
fn is_valid_save(files: &[PathBuf]) -> bool {
    let Some(first) = files.first() else {
        return false;
    };
    let Ok(bytes) = std::fs::read(first) else {
        return false;
    };
    if palcalc_save::has_save_compression(&bytes) {
        // (the header is well under this, unless its text is very long)
        palcalc_save::decompress_start(&bytes, 1 << 16).is_ok_and(|d| palcalc_gvas::is_valid(&d))
    } else {
        palcalc_gvas::is_valid(&bytes)
    }
}

/// Whether the world's `Level.sav` starts like a save (C# `StandardSaveGame.IsValid`);
/// [`load_world`] refuses the world otherwise.
pub fn level_is_valid(world_folder: &Path) -> bool {
    is_valid_save(&parts(world_folder, "Level.sav"))
}

/// `LevelMeta.sav` alone, as the save finder reads it for a world's label
/// (only a file with exactly that name): `None` when there isn't one or it doesn't start
/// like a save.
pub fn read_level_meta_alone(world_folder: &Path) -> Option<Result<WorldMeta, Error>> {
    let path = std::fs::read_dir(world_folder)
        .ok()?
        .flatten()
        .find(|e| e.file_name() == "LevelMeta.sav" && e.path().is_file())?
        .path();
    let files = [path];
    if !is_valid_save(&files) {
        return None;
    }
    Some(
        palcalc_save::read_save_parts(&files)
            .map_err(Error::from)
            .and_then(|d| crate::read_level_meta(&d)),
    )
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// A world, loaded with the same folder rules the save reader uses.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedWorld {
    pub world_folder: PathBuf,
    /// The world's name, or the folder's when `LevelMeta.sav` has none.
    pub world_name: String,
    pub host_player_name: Option<String>,
    pub host_player_level: Option<i32>,
    pub in_game_day: Option<i32>,
    pub is_server_save: bool,
    /// The newest change to the folder or its save files.
    pub last_modified: SystemTime,
    pub contents: WorldContents,
    /// Every player file in `Players/` (valid or not), for the Load save card's file list
    /// (C# `SaveGameViewModel.PlayerDetails`).
    pub player_files: Vec<PlayerFileStatus>,
    /// Whether `GlobalPalStorage.sav` is in the folder above the world.
    pub has_global_palbox: bool,
    /// What C# would have logged.
    pub warnings: Vec<String>,
}

/// One `Players/*.sav` file (not a `_dps.sav`) and what's beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerFileStatus {
    /// The file name without `.sav`; Palworld names it after the player's ID, without dashes.
    pub stem: String,
    /// The player ID read from the file; `None` when the file is invalid or unreadable.
    pub player_id: Option<String>,
    /// Whether the player's `_dps.sav` (Dimensional Pal Storage) is beside it.
    pub has_dps: bool,
}

/// The party size C#'s `GameSettings.Defaults` gives, used to guess unlisted containers.
pub const DEFAULT_PARTY_SIZE: i32 = 5;

/// Loads the world in `world_folder` (the folder with `Level.sav`):
/// `Level.sav` must be valid; `LevelMeta.sav` is read if there (a broken one is only a
/// warning); each valid `Players/*.sav` with its `_dps.sav`; `GlobalPalStorage.sav` from the
/// folder above.
pub fn load_world(world_folder: &Path, db: &GameData) -> Result<LoadedWorld, Error> {
    let mut warnings = Vec::new();
    let level = parts(world_folder, "Level.sav");
    if !is_valid_save(&level) {
        return Err(Error::Data(
            "Level.sav is missing, empty, damaged, or not a Palworld save".into(),
        ));
    }

    let meta_files = parts(world_folder, "LevelMeta.sav");
    let meta = if meta_files.is_empty() {
        None
    } else {
        match palcalc_save::read_save_parts(&meta_files)
            .map_err(Error::from)
            .and_then(|d| crate::read_level_meta(&d))
        {
            Ok(m) => Some(m),
            Err(e) => {
                warnings.push(format!("LevelMeta.sav could not be read: {e}"));
                None
            }
        }
    };

    // Player files (`*.sav` in `Players/`, by name), but `_dps.sav` files and invalid ones
    // (some tools keep other files there), each with its `_dps.sav` if there is one. C#
    // checks every file before reading any.
    let players_folder = world_folder.join("Players");
    let mut player_paths: Vec<PathBuf> = std::fs::read_dir(&players_folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.ends_with(".sav")))
        .map(|e| e.path())
        .collect();
    player_paths.sort();
    let mut valid_players = Vec::new();
    let mut file_statuses = Vec::new();
    for path in player_paths {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let stem = name.strip_suffix(".sav").unwrap_or(name).to_owned();
        if stem.ends_with("_dps") {
            continue;
        }
        let dps_path = players_folder.join(format!("{stem}_dps.sav"));
        file_statuses.push(PlayerFileStatus {
            stem: stem.clone(),
            player_id: None,
            has_dps: dps_path.is_file(),
        });
        if !is_valid_save(std::slice::from_ref(&path)) {
            warnings.push(format!(
                "Player save file is invalid, skipping: {}",
                path.display()
            ));
            continue;
        }
        valid_players.push((path, dps_path.is_file().then_some(dps_path)));
    }
    let player_times: Vec<SystemTime> = valid_players
        .iter()
        .filter_map(|(p, _)| modified(p))
        .collect();

    let mut player_files = Vec::new();
    for (path, dps_path) in &valid_players {
        let data = palcalc_save::read_save_file(path)?;
        let Some(player) = crate::read_player(&data, &mut warnings)? else {
            continue;
        };
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if let Some(status) = file_statuses.iter_mut().find(|f| f.stem == stem) {
            status.player_id = Some(player.player_id.clone());
        }
        let dps_pals = match dps_path {
            Some(dps_path) => {
                let data = palcalc_save::read_save_file(dps_path)?;
                Some(crate::read_storage_pals(
                    &data,
                    db,
                    LocationType::DimensionalPalStorage,
                    &dps_container_id(&player.player_id),
                    &mut warnings,
                )?)
            }
            None => None,
        };
        // (C# fails here when two player files are the same player's and both have storage)
        if dps_pals.is_some()
            && player_files.iter().any(|p: &PlayerData| {
                p.dps_pals.is_some() && p.player.player_id == player.player_id
            })
        {
            return Err(same_key(&player.player_id));
        }
        player_files.push(PlayerData { player, dps_pals });
    }

    let data = palcalc_save::read_save_parts(&level)?;
    let world = crate::read_world(&data, &mut warnings)?;

    let gps_path = world_folder
        .parent()
        .map(|p| p.join("GlobalPalStorage.sav"));
    let gps_path = gps_path.filter(|p| p.is_file());
    let has_global_palbox = gps_path.is_some();
    let gps_pals = match gps_path {
        Some(path) => {
            let data = palcalc_save::read_save_file(&path)?;
            Some(crate::read_storage_pals(
                &data,
                db,
                LocationType::GlobalPalStorage,
                GPS_CONTAINER_ID,
                &mut warnings,
            )?)
        }
        None => None,
    };

    let contents = assemble(
        db,
        DEFAULT_PARTY_SIZE,
        world,
        player_files,
        gps_pals,
        &mut warnings,
    )?;

    let folder_name = world_folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let last_modified = std::iter::once(world_folder.to_path_buf())
        .chain(level)
        .chain(meta_files)
        .chain(parts(world_folder, "LocalData.sav"))
        .chain(parts(world_folder, "WorldOption.sav"))
        .filter_map(|p| modified(&p))
        .chain(player_times)
        .max()
        .unwrap_or(SystemTime::UNIX_EPOCH);

    Ok(LoadedWorld {
        world_folder: world_folder.to_path_buf(),
        world_name: match &meta {
            Some(m) if !m.world_name.trim().is_empty() => m.world_name.clone(),
            _ => folder_name,
        },
        host_player_name: meta.as_ref().and_then(|m| m.player_name.clone()),
        host_player_level: meta.as_ref().and_then(|m| m.player_level),
        in_game_day: meta.as_ref().map(|m| m.in_game_day),
        is_server_save: meta.as_ref().is_some_and(|m| m.is_server_save),
        last_modified,
        contents,
        player_files: file_statuses,
        has_global_palbox,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_parts_by_name() {
        assert!(is_part_of("Level.sav", "Level.sav"));
        assert!(is_part_of("Level-1.sav", "Level.sav"));
        assert!(is_part_of("Level_2.sav", "Level.sav"));
        assert!(is_part_of("Level3.sav", "Level.sav"));
        assert!(!is_part_of("LevelMeta.sav", "Level.sav"));
        assert!(!is_part_of("level.sav", "Level.sav"));
        assert!(!is_part_of("Level.sav.bak", "Level.sav"));
        assert!(!is_part_of("Level.x.sav", "Level.sav"));
        assert!(is_part_of("LevelMeta-1.sav", "LevelMeta.sav"));
    }
}
