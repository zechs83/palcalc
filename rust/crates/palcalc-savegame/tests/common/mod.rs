//! Shared by the tests: the JSON the C# side writes (`SaveParts.cs` in
//! rust/parity/PalCalc.ParityDump), built here from this crate, and the made-up saves.

#![allow(dead_code)]

/// The made-up save writer from palcalc-gvas's tests.
#[path = "../../../palcalc-gvas/tests/common/writer.rs"]
pub mod writer;

pub mod samples;
pub mod worlds;

use std::path::Path;

use palcalc_data::{AttackRef, GameData, PassiveRef};
use palcalc_savegame::{LocationType, PalInstance, RawCharacter};
use serde_json::{Value, json};

/// The container IDs given to storage files, the same as in `SaveParts.cs`.
pub const DPS_CONTAINER: &str = "DPS-CONTAINER";
pub const GPS_CONTAINER: &str = "GPS-CONTAINER";

/// Packs GVAS data as a save file (`PlZ1`: zlib once), which both readers unpack.
pub fn pack(gvas: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(gvas).expect("compress");
    let packed = e.finish().expect("compress");
    let mut out = (gvas.len() as i32).to_le_bytes().to_vec();
    out.extend_from_slice(&(packed.len() as i32).to_le_bytes());
    out.extend_from_slice(b"PlZ1");
    out.extend_from_slice(&packed);
    out
}

/// What `SaveParts.cs` does with a file, by its path (`None`: left out).
pub fn kind(rel: &str) -> Option<&'static str> {
    let mut parts = rel.rsplit('/');
    let name = parts.next()?;
    let in_players = parts.next() == Some("Players");
    Some(match name {
        "LevelMeta.sav" => "level-meta",
        "GlobalPalStorage.sav" => "global-storage",
        _ if in_players && name.ends_with("_dps.sav") => "dps",
        _ if in_players => "player",
        "Level.sav" => "world",
        _ => return None,
    })
}

fn raw_json(c: &RawCharacter) -> Value {
    let ids = |ids: &[palcalc_gvas::Guid]| ids.iter().map(|g| g.to_string()).collect::<Vec<_>>();
    json!({
        "id": format!("{}/{}", c.instance_id.player_uid, c.instance_id.instance_id),
        "nickname": c.nickname,
        "level": c.level,
        "isPlayer": c.is_player,
        "owner": c.owner_player_id.map(|g| g.to_string()),
        "oldOwners": ids(&c.old_owner_player_ids),
        "characterId": c.character_id,
        "container": c.container_id.map(|g| g.to_string()),
        "slot": c.slot_index,
        "gender": c.gender,
        "talentHp": c.talent_hp,
        "talentShot": c.talent_shot,
        "talentMelee": c.talent_melee,
        "talentDefense": c.talent_defense,
        "expedition": c.on_expedition_object,
        "rank": c.rank,
        "passives": c.passives,
        "attacks": c.attacks,
        "equipped": c.equipped_attacks,
    })
}

fn passive_name(db: &GameData, p: &PassiveRef) -> String {
    match p {
        PassiveRef::Known(i) => db.passive(*i).internal_name.clone(),
        PassiveRef::Unrecognized(name) => format!("?{name}"),
        PassiveRef::Random => palcalc_data::RANDOM_INTERNAL_NAME.into(),
    }
}

fn attack_name(db: &GameData, a: &AttackRef) -> String {
    match a {
        AttackRef::Known(i) => db.attack(*i).internal_name.clone(),
        AttackRef::Unrecognized(name) => format!("?{name}"),
        AttackRef::Random => palcalc_data::RANDOM_INTERNAL_NAME.into(),
    }
}

pub fn pal_json(db: &GameData, p: &PalInstance) -> Value {
    let attacks = |list: &[AttackRef]| list.iter().map(|a| attack_name(db, a)).collect::<Vec<_>>();
    json!({
        "id": p.instance_id.map(|id| format!("{}/{}", id.player_uid, id.instance_id)),
        "external": p.external_container_id,
        "nickname": p.nickname,
        "level": p.level,
        "owner": p.owner_player_id,
        "pal": db.pal(p.pal).internal_name,
        "location": [p.location.container_id, p.location.location_type.code(), p.location.index],
        "gender": p.gender.code(),
        "passives": p.passives.iter().map(|x| passive_name(db, x)).collect::<Vec<_>>(),
        "rank": p.rank,
        "attacks": attacks(&p.attacks),
        "equipped": attacks(&p.equipped_attacks),
        "expedition": p.is_on_expedition,
        "ivs": [p.iv_hp, p.iv_shot, p.iv_defense, p.iv_melee],
    })
}

/// What this crate reads from one file, as `SaveParts.cs` writes it for C#.
fn read_file(kind: &str, path: &Path, db: &GameData) -> Result<Value, String> {
    let data = palcalc_save::read_save_file(path).map_err(|e| e.to_string())?;
    let warnings = &mut Vec::new();
    let e = |e: palcalc_savegame::Error| e.to_string();
    Ok(match kind {
        "level-meta" => {
            let m = palcalc_savegame::read_level_meta(&data).map_err(e)?;
            json!({
                "worldName": m.world_name,
                "inGameDay": m.in_game_day,
                "isServerSave": m.is_server_save,
                "playerName": m.player_name,
                "playerLevel": m.player_level,
            })
        }
        "player" => match palcalc_savegame::read_player(&data, warnings).map_err(e)? {
            None => Value::Null,
            Some(p) => json!({
                "playerId": p.player_id,
                "instanceId": p.instance_id,
                "partyContainerId": p.party_container_id,
                "palboxContainerId": p.palbox_container_id,
            }),
        },
        "dps" | "global-storage" => {
            let (location, container) = if kind == "dps" {
                (LocationType::DimensionalPalStorage, DPS_CONTAINER)
            } else {
                (LocationType::GlobalPalStorage, GPS_CONTAINER)
            };
            let raw = palcalc_savegame::read_storage_characters(&data, warnings).map_err(e)?;
            let pals =
                palcalc_savegame::read_storage_pals(&data, db, location, container, warnings)
                    .map_err(e)?;
            json!({
                "characters": raw.iter().map(raw_json).collect::<Vec<_>>(),
                "pals": pals.iter().map(|p| pal_json(db, p)).collect::<Vec<_>>(),
            })
        }
        "world" => {
            let raw = palcalc_savegame::read_world_characters(&data, warnings).map_err(e)?;
            let mut pals = Vec::new();
            for c in raw.iter().filter(|c| !c.is_player) {
                let pal = c.to_pal(db, LocationType::Palbox, None, warnings)?;
                pals.push(pal.map_or(Value::Null, |p| pal_json(db, &p)));
            }
            json!({
                "characters": raw.iter().map(raw_json).collect::<Vec<_>>(),
                "pals": pals,
            })
        }
        _ => unreachable!("unknown kind {kind}"),
    })
}

/// One file's entry, as `SaveParts.cs` writes it: path, kind, then the value or error.
pub fn file_json(root: &Path, rel: &str, db: &GameData) -> Value {
    let kind = kind(rel).expect("a file save-parts reads");
    match read_file(kind, &root.join(rel), db) {
        Ok(value) => json!({ "path": rel, "kind": kind, "value": value }),
        Err(error) => json!({ "path": rel, "kind": kind, "error": error }),
    }
}
