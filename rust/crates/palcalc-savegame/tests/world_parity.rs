//! Checks [`palcalc_savegame::load_world`] against C#: runs
//! `rust/parity/PalCalc.ParityDump load-world` on a folder of worlds (it loads each the way the
//! Avalonia app's `SaveLoadService` does) and compares what C# put together with what this
//! crate does, order included: players, guilds, Pals, bases, containers, and the containers,
//! bases, and map objects as stored. A world must fail in both or in neither. What C# logs
//! isn't compared.
//!
//! - `made_up_worlds_match_csharp`: tests/common/worlds.rs, and 100 damaged copies.
//! - `real_worlds_match_csharp`: every world under `PALCALC_TEST_SAVES=<folder>`, when set,
//!   with how long each side took.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips them (CI never does).

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Instant, UNIX_EPOCH};

use common::{pal_json, worlds};
use palcalc_data::GameData;
use palcalc_gvas::Vector;
use palcalc_savegame::{ContainerKind, LoadedWorld, RawWorld};
use serde_json::{Value, json};

static DOTNET: Mutex<()> = Mutex::new(());

fn skip() -> bool {
    let skip = std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some();
    if skip {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
    }
    skip
}

/// What C# loaded from each world under `folder`, by path.
fn csharp(folder: &Path, name: &str) -> BTreeMap<String, Value> {
    let _one_at_a_time = DOTNET.lock().unwrap_or_else(|e| e.into_inner());
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("csharp-worlds-{name}.json"));
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(&project)
        .args(["--", "load-world"])
        .arg(folder)
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(status.success(), "PalCalc.ParityDump failed: {status}");
    let all: Value = serde_json::from_str(&std::fs::read_to_string(&out).expect("the C# output"))
        .expect("the C# output is JSON");
    all.as_array()
        .expect("a list")
        .iter()
        .map(|e| (e["path"].as_str().expect("path").to_owned(), e.clone()))
        .collect()
}

fn vector(v: Vector) -> Value {
    json!([
        v.x.to_bits() as i64,
        v.y.to_bits() as i64,
        v.z.to_bits() as i64
    ])
}

fn raw_json(raw: &RawWorld) -> Value {
    json!({
        "characters": raw.characters.len(),
        "containers": raw.containers.iter().map(|c| json!({
            "id": c.id,
            "max": c.max_entries,
            "slots": c.slots.iter().map(|s| json!([
                s.instance_id.map(|id| format!("{}/{}", id.player_uid, id.instance_id)),
                s.slot_index,
            ])).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "bases": raw.bases.iter().map(|b| json!({
            "id": b.id,
            "position": vector(b.position),
            "state": b.state,
            "group": b.owner_group_id.to_string(),
            "mapObject": b.owner_map_object_instance_id.to_string(),
            "order": b.current_order_type,
            "container": b.container_id.to_string(),
        })).collect::<Vec<_>>(),
        "mapObjects": raw.map_objects.iter().map(|m| json!({
            "objectId": m.object_id,
            "location": vector(m.world_location),
            "instance": m.instance_id.to_string(),
            "concrete": m.concrete_model_instance_id.to_string(),
            "base": m.owner_base_id.to_string(),
            "group": m.owner_group_id.to_string(),
            "builder": m.builder_player_id.to_string(),
            "hp": m.current_hp,
            "maxHp": m.max_hp,
            "container": m.pal_container_id.map(|g| g.to_string()),
        })).collect::<Vec<_>>(),
    })
}

/// A loaded world, as `WorldLoad.cs` writes it (without the time).
fn world_json(w: &LoadedWorld, raw: &RawWorld, db: &GameData) -> Value {
    let c = &w.contents;
    let ticks = w
        .last_modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| (d.as_nanos() / 100) as i64);
    json!({
        "worldName": w.world_name,
        "hostPlayerName": w.host_player_name,
        "hostPlayerLevel": w.host_player_level,
        "inGameDay": w.in_game_day,
        "isServerSave": w.is_server_save,
        "lastModified": ticks,
        "players": c.players.iter().map(|p| json!({
            "playerId": p.player_id,
            "instanceId": p.instance_id,
            "name": p.name,
            "level": p.level,
            "party": p.party_container_id,
            "palbox": p.palbox_container_id,
            "dps": p.dimensional_pal_storage_container_id,
        })).collect::<Vec<_>>(),
        "guilds": c.guilds.iter().map(|g| json!({
            "id": g.id,
            "internalName": g.internal_name,
            "name": g.name,
            "owner": g.owner_id,
            "members": g.member_ids,
        })).collect::<Vec<_>>(),
        "pals": c.pals.iter().map(|p| pal_json(db, p)).collect::<Vec<_>>(),
        "bases": c.bases.iter().map(|b| json!({
            "id": b.id,
            "guild": b.owner_guild_id,
            "container": b.container_id,
            "cages": b.viewing_cage_ids,
            "position": vector(b.position),
        })).collect::<Vec<_>>(),
        "containers": c.containers.iter().map(|x| json!({
            "id": x.id,
            "type": x.kind.location_type().code(),
            "owner": match &x.kind {
                ContainerKind::Base { base_id } => json!(base_id),
                ContainerKind::ViewingCage { base_id } => json!(base_id),
                ContainerKind::PlayerParty { player_id }
                | ContainerKind::Palbox { player_id }
                | ContainerKind::DimensionalPalStorage { player_id }
                | ContainerKind::GlobalPalStorage { player_id } => json!(player_id),
            },
        })).collect::<Vec<_>>(),
        "raw": raw_json(raw),
    })
}

/// What this crate loads from one world folder, and how long it took.
fn rust_world(folder: &Path, db: &GameData) -> (Result<Value, String>, f64) {
    let start = Instant::now();
    let loaded = palcalc_savegame::load_world(folder, db);
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    let value = loaded.map_err(|e| e.to_string()).map(|w| {
        // The world as stored, read again (as WorldLoad.cs does).
        world_json(&w, &read_raw(folder), db)
    });
    (value, ms)
}

/// `Level.sav` as stored: every part, in the order load_world reads them.
fn read_raw(folder: &Path) -> RawWorld {
    let mut parts: Vec<PathBuf> = std::fs::read_dir(folder)
        .expect("the world folder")
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            name == "Level.sav"
                || (name.starts_with("Level")
                    && name.ends_with(".sav")
                    && name[5..].starts_with(|c: char| c == '-' || c == '_' || c.is_ascii_digit()))
        })
        .collect();
    parts.sort_by_key(|p| p.file_stem().map(|s| s.to_owned()));
    let data = palcalc_save::read_save_parts(&parts).expect("Level.sav read once already");
    palcalc_savegame::read_world(&data, &mut Vec::new()).expect("Level.sav read once already")
}

/// Every difference between C#'s worlds and this crate's, one line each, and the time each
/// side took for the worlds both loaded (C#, Rust, in ms).
fn differences(
    root: &Path,
    csharp: &BTreeMap<String, Value>,
) -> (Vec<String>, Vec<(String, f64, f64)>) {
    let db = GameData::embedded();
    let mut out = Vec::new();
    let mut times = Vec::new();
    for (path, cs) in csharp {
        let (rust, ms) = rust_world(&root.join(path), db);
        match (cs.get("error"), rust) {
            (Some(_), Err(_)) => {}
            (None, Ok(rust)) => {
                let mut cs_value = cs["value"].clone();
                let cs_ms = cs_value
                    .as_object_mut()
                    .and_then(|o| o.remove("ms"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                times.push((path.clone(), cs_ms, ms));
                if let Some(d) = first_difference(&cs_value, &rust, "") {
                    out.push(format!("{path}: {d}"));
                }
            }
            (c, r) => out.push(format!("{path}: C# error {c:?}, Rust {:?}", r.err())),
        }
    }
    (out, times)
}

/// Where two JSON values first differ, as a path like `pals[3].ivs[1]`.
fn first_difference(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => {
                        if let Some(d) = first_difference(v, w, &format!("{at}.{k}")) {
                            return Some(d);
                        }
                    }
                    None => return Some(format!("{at}.{k}: only in C#")),
                }
            }
            y.keys()
                .find(|k| !x.contains_key(*k))
                .map(|k| format!("{at}.{k}: only in Rust"))
        }
        (Value::Array(x), Value::Array(y)) => {
            for (i, (v, w)) in x.iter().zip(y).enumerate() {
                if let Some(d) = first_difference(v, w, &format!("{at}[{i}]")) {
                    return Some(d);
                }
            }
            (x.len() != y.len())
                .then(|| format!("{at}: {} entries in C#, {} in Rust", x.len(), y.len()))
        }
        // (numbers compared by value: C# may write 5 where Rust writes 5.0)
        (Value::Number(x), Value::Number(y)) if x.as_f64() == y.as_f64() => None,
        _ => (a != b).then(|| format!("{at}: C# {a}, Rust {b}")),
    }
}

fn write_files(folder: &Path, files: &[(String, Vec<u8>)]) {
    let _ = std::fs::remove_dir_all(folder);
    for (path, data) in files {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        std::fs::write(path, data).expect("write");
    }
}

#[test]
fn made_up_worlds_match_csharp() {
    if skip() {
        return;
    }
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("savegame-worlds");
    let files: Vec<(String, Vec<u8>)> = worlds::files()
        .into_iter()
        .chain(worlds::damaged(100, 0x5eed_2c02))
        .collect();
    write_files(&folder, &files);

    let cs = csharp(&folder, "made-up");
    let (differences, _) = differences(&folder, &cs);
    assert!(
        differences.is_empty(),
        "{} of {} worlds differ:\n{}",
        differences.len(),
        cs.len(),
        differences.join("\n")
    );

    // The samples do what they're meant to.
    let made_up: Vec<&String> = cs.keys().filter(|p| !p.starts_with("damaged/")).collect();
    assert_eq!(made_up.len(), 11, "{made_up:?}");
    for path in made_up {
        let fails = path.starts_with("edge-");
        assert_eq!(
            cs[path].get("error").is_some(),
            fails,
            "{path}: {}",
            cs[path]
        );
    }
    let full = &cs["full/world"]["value"];
    let names: Vec<&str> = full["players"]
        .as_array()
        .expect("players")
        .iter()
        .map(|p| p["name"].as_str().expect("a name"))
        .collect();
    assert_eq!(
        names,
        [
            "Host",
            "Guest",
            "Unknown (00000005) (#1)",
            "Unknown (00000006) (#2)",
            "Unknown (00000009) (#3)"
        ]
    );
    let types: Vec<&str> = full["containers"]
        .as_array()
        .expect("containers")
        .iter()
        .map(|c| c["type"].as_str().expect("a type"))
        .collect();
    assert_eq!(
        types,
        [
            "PlayerParty",
            "Palbox",
            "Palbox",
            "Base",
            "ViewingCage",
            "DimensionalPalStorage",
            "GlobalPalStorage",
            "Base",
            "Base",
            "Palbox",
            "Palbox",
            "PlayerParty",
            "PlayerParty"
        ]
    );
    assert_eq!(full["guilds"].as_array().map(Vec::len), Some(2));
    assert_eq!(full["raw"]["mapObjects"].as_array().map(Vec::len), Some(4));
    assert_eq!(cs["split/world"]["value"]["worldName"], "Split World");
    assert_eq!(cs["broken-meta/world"]["value"]["worldName"], "world");
    let failed = cs.values().filter(|e| e.get("error").is_some()).count();
    eprintln!(
        "{} made-up worlds match C# ({failed} fail in both)",
        cs.len()
    );
}

#[test]
fn real_worlds_match_csharp() {
    let Some(folder) = std::env::var_os("PALCALC_TEST_SAVES") else {
        eprintln!("PALCALC_TEST_SAVES isn't set: no real worlds to compare");
        return;
    };
    if skip() {
        return;
    }
    let folder = PathBuf::from(folder);
    let cs = csharp(&folder, "real");
    assert!(!cs.is_empty(), "no worlds under {}", folder.display());
    let (differences, times) = differences(&folder, &cs);
    assert!(
        differences.is_empty(),
        "{} of {} worlds differ:\n{}",
        differences.len(),
        cs.len(),
        differences.join("\n")
    );
    let pals: usize = cs
        .values()
        .filter_map(|e| e.get("value")?.get("pals")?.as_array().map(Vec::len))
        .sum();
    let failed = cs.values().filter(|e| e.get("error").is_some()).count();
    eprintln!(
        "{} real worlds match C# ({pals} Pals; {failed} fail in both)",
        cs.len()
    );
    // (C#'s first world includes its warm-up)
    let total = |f: fn(&(String, f64, f64)) -> f64| times.iter().map(f).sum::<f64>();
    eprintln!(
        "load time, all worlds: C# {:.0} ms, Rust {:.0} ms",
        total(|t| t.1),
        total(|t| t.2)
    );
    if let Some((path, c, r)) = times
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
    {
        eprintln!("slowest in C#: {path}: C# {c:.0} ms, Rust {r:.0} ms");
    }
}
