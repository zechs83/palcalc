//! Turns the data in Palworld saves into Pals, players, and worlds, like PalCalc.SaveReader's
//! `SaveFile/` classes. It works on save data already unpacked by
//! [`palcalc_save`](../palcalc_save/index.html), read with
//! [`palcalc_gvas`](../palcalc_gvas/index.html).
//!
//! - [`load_world`]: a whole world folder, as the app loads it (C# `StandardSaveGame` and
//!   `LevelSaveFile.ReadCharacterData`): Pals, players, guilds, bases, and containers;
//! - [`read_level_meta`]: `LevelMeta.sav`, the world's name and host;
//! - [`read_player`]: one `Players/*.sav`, a player's ID and Pal containers;
//! - [`read_storage_pals`]: `Players/*_dps.sav` (Dimensional Pal Storage) and
//!   `GlobalPalStorage.sav`;
//! - [`read_world`]: what `Level.sav` holds, as stored; [`assemble`] puts it together with
//!   the other files;
//! - [`read_world_characters`]: only the characters in `Level.sav`.
//!
//! What C# logs as warnings (skipped records, unknown passives, ...) is added to a
//! `warnings` list instead. Where C# would throw (a value of the wrong type, a missing
//! required value), these fail too, so a save reads here exactly when it reads in C#.

#![forbid(unsafe_code)]

use std::fmt;

use palcalc_data::{AttackRef, GameData, Gender, PalIdx, PassiveRef};
use palcalc_gvas::{Event, Guid, Handler};

mod characters;
mod collect;
mod level;
mod value;
mod world;

pub use characters::RawCharacter;
pub use level::{
    ContainerContents, ContainerSlot, GuildInstance, MapObject, RawBase, RawWorld,
    VIEWING_CAGE_OBJECT_ID,
};
pub use world::{
    BaseInstance, ContainerKind, DEFAULT_PARTY_SIZE, GPS_CONTAINER_ID, LoadedWorld, PalContainer,
    PlayerData, PlayerFileStatus, PlayerInstance, WorldContents, assemble, dps_container_id,
    level_is_valid, load_world, parts as save_file_parts, read_level_meta_alone,
};

use characters::{CharacterReader, Source};
use collect::Collector;
use value::Value;

/// Palworld's two-part character key (C# `PalInstanceId`).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct PalInstanceId {
    /// The first part. Usually the player the character was first made for, else empty.
    #[serde(with = "guid_hex")]
    pub player_uid: Guid,
    /// The second part. Different players' characters can share it.
    #[serde(with = "guid_hex")]
    pub instance_id: Guid,
}

/// A save ID written as its 16 stored bytes in hex, for saved results.
mod guid_hex {
    use palcalc_gvas::Guid;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(guid: &Guid, out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(
            &guid
                .0
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
        )
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<Guid, D::Error> {
        let text = String::deserialize(input)?;
        let mut bytes = [0u8; 16];
        if text.len() != 32 || !text.is_ascii() {
            return Err(D::Error::custom("an ID is 32 hex digits"));
        }
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(D::Error::custom)?;
        }
        Ok(Guid(bytes))
    }
}

/// Where a Pal is kept (C# `LocationType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LocationType {
    PlayerParty,
    Palbox,
    Base,
    ViewingCage,
    /// Pals people add by hand (not from a save).
    Custom,
    DimensionalPalStorage,
    GlobalPalStorage,
}

impl LocationType {
    /// The name C# uses (`PlayerParty`, ...).
    pub fn code(self) -> &'static str {
        match self {
            LocationType::PlayerParty => "PlayerParty",
            LocationType::Palbox => "Palbox",
            LocationType::Base => "Base",
            LocationType::ViewingCage => "ViewingCage",
            LocationType::Custom => "Custom",
            LocationType::DimensionalPalStorage => "DimensionalPalStorage",
            LocationType::GlobalPalStorage => "GlobalPalStorage",
        }
    }
}

/// A Pal's container and slot (C# `PalLocation`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PalLocation {
    pub container_id: String,
    pub location_type: LocationType,
    /// The slot, from 0.
    pub index: i32,
}

/// One Pal from a save (C# `PalInstance`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PalInstance {
    /// The species.
    pub pal: PalIdx,
    /// The game's key for this Pal (always set for Pals read from saves).
    pub instance_id: Option<PalInstanceId>,
    /// PalCalc's container ID for Pals from a storage file (Dimensional or Global Pal
    /// Storage); `None` for the world's Pals.
    pub external_container_id: Option<String>,
    pub nickname: Option<String>,
    pub level: i32,
    /// The owner: the stored one, else the first earlier owner, else `None`.
    pub owner_player_id: Option<String>,
    pub location: PalLocation,
    /// [`Gender::Male`], [`Gender::Female`], or [`Gender::None`] when the save has none.
    pub gender: Gender,
    pub passives: Vec<PassiveRef>,
    /// 1 to 5 (condensing).
    pub rank: i32,
    /// Learned attacks, then any equipped ones not listed as learned.
    pub attacks: Vec<AttackRef>,
    pub equipped_attacks: Vec<AttackRef>,
    pub is_on_expedition: bool,
    pub iv_hp: i32,
    /// Attack IVs (C# also calls these `IV_Attack`).
    pub iv_shot: i32,
    pub iv_defense: i32,
    /// Said to be unused by the game.
    pub iv_melee: i32,
}

/// What a `Players/*.sav` file says about its player (C# `PlayerMeta`). The IDs are written
/// as C# writes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerFile {
    pub player_id: String,
    pub instance_id: String,
    pub party_container_id: String,
    pub palbox_container_id: String,
}

/// What `LevelMeta.sav` says about the world (C# `GameMeta`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldMeta {
    pub world_name: String,
    /// 1 when the save leaves it out.
    pub in_game_day: i32,
    /// A dedicated server's world (it has no host player).
    pub is_server_save: bool,
    /// The host's name and level, for worlds that aren't a server's.
    pub player_name: Option<String>,
    pub player_level: Option<i32>,
}

/// Why a save couldn't be read.
#[derive(Debug)]
pub enum Error {
    /// The file couldn't be opened or unpacked.
    Save(palcalc_save::Error),
    /// The save data is damaged or not understood.
    Gvas(palcalc_gvas::Error),
    /// The data is readable, but a value C# needs is missing or of the wrong type.
    Data(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Save(e) => e.fmt(f),
            Error::Gvas(e) => e.fmt(f),
            Error::Data(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for Error {}

impl From<palcalc_save::Error> for Error {
    fn from(e: palcalc_save::Error) -> Self {
        Error::Save(e)
    }
}

impl From<palcalc_gvas::Error> for Error {
    fn from(e: palcalc_gvas::Error) -> Self {
        Error::Gvas(e)
    }
}

/// A collector for the values under `.SaveData`, the way C# reads the small files.
struct SaveDataValues {
    values: Collector,
    warnings: Vec<String>,
}

impl Handler for SaveDataValues {
    fn event(&mut self, path: &str, event: &Event<'_>) {
        self.values.visit(path, event, &mut self.warnings);
    }
}

fn save_data_values(
    data: &[u8],
    keys: &'static [&'static str],
    case_sensitive: bool,
) -> Result<SaveDataValues, Error> {
    let mut handler = SaveDataValues {
        values: Collector::new(".SaveData", keys, case_sensitive),
        warnings: Vec::new(),
    };
    palcalc_gvas::read(data, &mut handler)?;
    Ok(handler)
}

/// Reads unpacked `LevelMeta.sav` data (C# `LevelMetaSaveFile.ReadGameOptions`). Fails if
/// the world name is missing, or the host's name is there without a level.
pub fn read_level_meta(data: &[u8]) -> Result<WorldMeta, Error> {
    const KEYS: &[&str] = &[
        ".WorldName",
        ".HostPlayerName",
        ".HostPlayerLevel",
        ".InGameDay",
    ];
    let r = save_data_values(data, KEYS, true)?;
    let v = &r.values;
    let read = || -> Result<WorldMeta, String> {
        let world_name = v.require(0)?.as_str()?.to_owned();
        let in_game_day = v.get(3).map_or(Ok(1), Value::as_int)?;
        let is_server_save = v.get(1).is_none();
        let (player_name, player_level) = if is_server_save {
            (None, None)
        } else {
            (
                Some(v.require(1)?.as_str()?.to_owned()),
                Some(v.require(2)?.as_int()?),
            )
        };
        Ok(WorldMeta {
            world_name,
            in_game_day,
            is_server_save,
            player_name,
            player_level,
        })
    };
    read().map_err(Error::Data)
}

/// Reads unpacked `Players/*.sav` data (C# `PlayersSaveFile.ReadPlayerContent`). `None`, with
/// a warning, if one of the four IDs is missing.
pub fn read_player(data: &[u8], warnings: &mut Vec<String>) -> Result<Option<PlayerFile>, Error> {
    const KEYS: &[&str] = &[
        ".IndividualId.PlayerUId",
        ".IndividualId.InstanceId",
        ".OtomoCharacterContainerId.ID",
        ".PalStorageContainerId.ID",
    ];
    let r = save_data_values(data, KEYS, false)?;
    warnings.extend(r.warnings);
    let v = &r.values;
    let missing: Vec<&str> = (0..KEYS.len())
        .filter(|&k| v.get(k).is_none())
        .map(|k| KEYS[k])
        .collect();
    if !missing.is_empty() {
        warnings.push(format!(
            "Player save file is missing required properties: {}",
            missing.join(", ")
        ));
        return Ok(None);
    }
    let text = |k| v.require(k).and_then(Value::to_text).map_err(Error::Data);
    Ok(Some(PlayerFile {
        player_id: text(0)?,
        instance_id: text(1)?,
        party_container_id: text(2)?,
        palbox_container_id: text(3)?,
    }))
}

fn read_characters(
    data: &[u8],
    source: Source,
    warnings: &mut Vec<String>,
) -> Result<Vec<RawCharacter>, Error> {
    let mut reader = CharacterReader::new(source);
    let result = palcalc_gvas::read(data, &mut reader);
    warnings.append(&mut reader.warnings);
    // What failed first: C# throws as soon as a visitor does.
    if let Some(e) = reader.error {
        return Err(Error::Data(e));
    }
    result?;
    Ok(reader.characters)
}

/// What unpacked `Level.sav` data holds, as stored (C# `LevelSaveFile.ReadRawCharacterData`):
/// characters, Pal containers, guilds, bases, and Palboxes, viewing cages, and storage
/// terminals.
pub fn read_world(data: &[u8], warnings: &mut Vec<String>) -> Result<RawWorld, Error> {
    let mut reader = level::WorldReader::new();
    let result = palcalc_gvas::read(data, &mut reader);
    // What failed first: C# throws as soon as a visitor does.
    let world = reader.finish(warnings).map_err(Error::Data)?;
    result?;
    Ok(world)
}

/// The characters in unpacked `Level.sav` data, Pals and players, in stored order (C#
/// `WorldSaveData_CharacterInstanceVisitor`). Records missing a Pal's species, container,
/// or slot are skipped with a warning.
pub fn read_world_characters(
    data: &[u8],
    warnings: &mut Vec<String>,
) -> Result<Vec<RawCharacter>, Error> {
    read_characters(data, Source::World, warnings)
}

/// The characters in unpacked storage file data (`*_dps.sav` or `GlobalPalStorage.sav`), as
/// stored.
pub fn read_storage_characters(
    data: &[u8],
    warnings: &mut Vec<String>,
) -> Result<Vec<RawCharacter>, Error> {
    read_characters(data, Source::Storage, warnings)
}

/// The Pals in unpacked storage file data (C# `PlayersDpsSaveFile.ReadPals` with
/// [`LocationType::DimensionalPalStorage`], `GlobalPalStorageSaveFile.ReadPals` with
/// [`LocationType::GlobalPalStorage`]). Each Pal's slot is its place in the file's list
/// (records that aren't Pals still take a place); `container_id` is PalCalc's ID for the
/// storage.
pub fn read_storage_pals(
    data: &[u8],
    db: &GameData,
    location_type: LocationType,
    container_id: &str,
    warnings: &mut Vec<String>,
) -> Result<Vec<PalInstance>, Error> {
    let mut pals = Vec::new();
    for (i, c) in read_storage_characters(data, warnings)?.iter().enumerate() {
        let pal = c
            .to_pal(db, location_type, Some(container_id), warnings)
            .map_err(Error::Data)?;
        if let Some(mut pal) = pal {
            pal.location.index = i as i32;
            pals.push(pal);
        }
    }
    Ok(pals)
}
