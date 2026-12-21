//! Checks what the Load save screen shows ([`palcalc_app::load_save`]) against the C#
//! Avalonia app's `LoadSaveViewModel` (through `rust/parity/PalCalc.AppParityDump
//! load-save`), with US English date settings on both sides:
//! - loading a typed path: the message, or the summary lines, every Pal row, the search
//!   box (the list line and the rows kept for many searches), the Load / Reload button,
//!   the recent-saves entry, and the locations after a Palbox size is typed;
//! - the save dropdown built from recent saves, Steam saves, and the save box.
//!
//! Worlds: the made-up ones from palcalc-savegame's tests, damaged copies, paths that
//! aren't worlds, and with `PALCALC_TEST_SAVES=<folder>` the first few real worlds. When
//! the save reader itself fails, only the start of the message is compared (the reason is
//! worded differently in Rust).
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use common::{Rng, app_dump, skip};
use palcalc_app::files::{DateTime, PortableSettings, RecentSaveEntry};
use palcalc_app::load_save::*;
use palcalc_app::remembered::{GameBox, Remembered, is_blank};
use palcalc_app::saves::{DetectedSave, home_folder, load_save, normalize_save_path};
use palcalc_app::search::grids;
use palcalc_data::GameData;
use serde_json::{Value, json};

const READER_FAILED: &str = "PalCalc couldn't finish reading this save.";

const QUERIES: [&str; 22] = [
    "",
    "   ",
    "male",
    "MALE",
    "fem",
    "Female",
    "unk",
    "lamb",
    "Palbox",
    "base",
    "party",
    "1",
    "10",
    "—",
    "-",
    "Slot",
    "(No Guild)",
    "  swift ",
    "zzz",
    "ö",
    "Unknown",
    "Lv",
];

fn world_folders(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else if e.file_name() == "Level.sav" {
                out.push(dir.clone());
            }
        }
    }
    out.sort();
    out
}

/// What Rust shows after loading `input`, in the C# dump's form.
fn rust_load(c: &Value, db: &GameData, home: &str) -> Value {
    let input = c["load"].as_str().unwrap();
    let mut out = serde_json::Map::new();
    if is_blank(input) {
        out.insert("savePath".into(), json!(input));
        out.insert("hasSave".into(), json!(false));
        out.insert("error".into(), Value::Null);
        let (label, tip) = load_button(false);
        out.insert("loadButton".into(), json!(label));
        out.insert("loadButtonTip".into(), json!(tip));
        return Value::Object(out);
    }
    let path = normalize_save_path(Some(input), home);
    out.insert("savePath".into(), json!(path));
    let world = match load_save(&path, home, db) {
        Ok(w) => w,
        Err(message) => {
            out.insert("hasSave".into(), json!(false));
            out.insert("error".into(), json!(message));
            let (label, tip) = load_button(false);
            out.insert("loadButton".into(), json!(label));
            out.insert("loadButtonTip".into(), json!(tip));
            return Value::Object(out);
        }
    };
    let s = summary(&world);
    let showing = is_showing_selected_save(true, &path, &path, &s.world_folder, home);
    let (label, tip) = load_button(showing);
    let recent = add_recent(&[], recent_entry(&world, DateTime::now_utc()));
    let mut game = Remembered::new(db).game;
    let mut rows = pal_rows(&world.contents, db, &grids(&game));
    let row_json = |r: &PalRow| {
        json!([
            r.pal_index,
            r.species,
            r.nickname,
            r.gender,
            r.passives,
            r.owner,
            r.location,
            r.level,
            r.hp,
            r.attack,
            r.defense
        ])
    };
    for (k, v) in [
        ("hasSave", json!(true)),
        ("error", Value::Null),
        ("loadButton", json!(label)),
        ("loadButtonTip", json!(tip)),
        ("worldName", json!(s.world_name)),
        ("worldFolder", json!(s.world_folder)),
        ("detailLine", json!(s.detail_line)),
        ("countsLine", json!(s.counts_line)),
        ("playersLine", json!(s.players_line)),
        ("guildsLine", json!(s.guilds_line)),
        ("modifiedLine", json!(s.modified_line)),
        ("savePanelLabel", json!(s.save_panel_label)),
        ("recentLabel", json!(recent[0].label)),
        ("recentPath", json!(recent[0].path)),
        ("listStatus", json!(list_status(s.pal_count, rows.len()))),
        ("rows", json!(rows.iter().map(row_json).collect::<Vec<_>>())),
    ] {
        out.insert(k.into(), v);
    }
    let queries: Vec<Value> = c["queries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| {
            let kept = filter_rows(&rows, q.as_str().unwrap());
            let places: Vec<usize> = kept
                .iter()
                .map(|k| rows.iter().position(|r| std::ptr::eq(r, *k)).unwrap())
                .collect();
            json!({ "status": list_status(s.pal_count, kept.len()), "kept": places })
        })
        .collect();
    out.insert("queries".into(), json!(queries));
    if let Some(p) = c["palbox"].as_array() {
        game.set_text(GameBox::PalboxWidth, p[0].as_str().unwrap());
        game.set_text(GameBox::PalboxHeight, p[1].as_str().unwrap());
        relabel(&mut rows, &world.contents, &grids(&game));
        out.insert(
            "locations".into(),
            json!(rows.iter().map(|r| &r.location).collect::<Vec<_>>()),
        );
    }
    Value::Object(out)
}

fn rust_choices(c: &Value, db: &GameData) -> Value {
    let recent: Vec<Option<RecentSaveEntry>> = c["recent"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, r)| {
            // 2026-01-01 minus i minutes, as the C# side has them.
            let ticks = 639_028_224_000_000_000 - i as i64 * 600_000_000;
            Some(RecentSaveEntry {
                path: Some(r["path"].as_str().unwrap().to_owned()),
                label: Some(r["label"].as_str().unwrap().to_owned()),
                last_opened_utc: DateTime { ticks, utc: true },
            })
        })
        .collect();
    let detected: Vec<DetectedSave> = c["detected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| DetectedSave {
            world_folder: d["folder"].as_str().unwrap().to_owned(),
            label: d["label"].as_str().unwrap().to_owned(),
            last_modified: d["time"]
                .as_u64()
                .map(|t| SystemTime::UNIX_EPOCH + Duration::from_secs(t)),
        })
        .collect();
    let mut remembered = Remembered::new(db);
    let settings = PortableSettings {
        last_save_path: c["savePath"].as_str().map(str::to_owned),
        recent_saves: Some(recent),
        ..PortableSettings::default()
    };
    remembered.restore(db, &settings, &Default::default(), &Default::default());
    fill_from_detected(&mut remembered.save_path, false, &detected);
    let (choices, selected) =
        save_choices(&remembered.recent_saves, &detected, &remembered.save_path);
    json!({
        "savePath": remembered.save_path,
        "selected": selected.map_or(-1, |i| i as i64),
        "choices": choices.iter().map(|ch| json!({ "path": ch.path, "label": ch.label, "detail": ch.detail() })).collect::<Vec<_>>(),
    })
}

fn compare(name: &str, cases: &[Value]) -> (usize, usize, usize) {
    // The C# side runs with TZ=UTC (see `app_dump`); local times here must be UTC too.
    // Every test in this file sets the same value.
    unsafe { std::env::set_var("TZ", "UTC") };
    let db = GameData::embedded();
    let home = home_folder();
    let csharp = app_dump(
        "load-save",
        name,
        cases,
        Path::new(env!("CARGO_MANIFEST_DIR")),
    );
    let mut counts = (0, 0, 0);
    for (i, (c, cs)) in cases.iter().zip(&csharp).enumerate() {
        let rust = if c.get("load").is_some() {
            rust_load(c, db, &home)
        } else {
            rust_choices(c, db)
        };
        let failed_reading = cs["error"]
            .as_str()
            .is_some_and(|e| e.starts_with(READER_FAILED));
        if failed_reading {
            let r = rust["error"].as_str().unwrap_or_default();
            assert!(
                r.starts_with(READER_FAILED),
                "case {i} ({}): Rust says {r:?}, C# {:?}",
                c,
                cs["error"]
            );
            counts.2 += 1;
            continue;
        }
        let (r, cs) = (rust.as_object().unwrap(), cs.as_object().unwrap());
        let mut keys: Vec<&String> = cs.keys().collect();
        keys.sort();
        let mut rkeys: Vec<&String> = r.keys().collect();
        rkeys.sort();
        assert_eq!(rkeys, keys, "case {i} ({c}): different parts");
        for k in keys {
            if k == "rows" {
                for (n, (a, b)) in r[k]
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(cs[k].as_array().unwrap())
                    .enumerate()
                {
                    assert_eq!(a, b, "case {i} ({}): row {n}", c["load"]);
                }
            }
            assert_eq!(r[k], cs[k], "case {i} ({c}): {k}");
        }
        if c.get("load").is_none() {
            counts.1 += 1;
        } else if cs["hasSave"] == json!(true) {
            counts.0 += 1;
        } else {
            counts.1 += 1;
        }
    }
    counts
}

fn load_case(input: &str, rng: &mut Rng) -> Value {
    let mut queries: Vec<&str> = QUERIES.to_vec();
    queries.retain(|_| rng.chance(2));
    let palbox = match rng.below(4) {
        0 => Value::Null,
        1 => json!(["3", "2"]),
        2 => json!(["0", "x"]),
        _ => json!(["100", " 7 "]),
    };
    json!({ "load": input, "queries": queries, "palbox": palbox })
}

#[test]
fn load_save_matches_csharp() {
    if skip() {
        return;
    }
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("load-save-worlds");
    let _ = std::fs::remove_dir_all(&root);
    let files = savegame_common::worlds::files()
        .into_iter()
        .chain(savegame_common::worlds::damaged(40, 0x5A1E));
    for (path, bytes) in files {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let s = |p: PathBuf| p.to_str().unwrap().to_owned();
    let mut rng = Rng(0x5A11);
    let mut cases: Vec<Value> = Vec::new();
    for folder in world_folders(&root) {
        cases.push(load_case(&s(folder.clone()), &mut rng));
        // Level.sav itself, and with quotes and spaces around.
        cases.push(load_case(&s(folder.join("Level.sav")), &mut rng));
        cases.push(load_case(&format!("  \"{}\"  ", s(folder)), &mut rng));
    }
    for odd in [
        "",
        "   ",
        "/nowhere",
        &s(root.clone()),
        &s(root.join("full")),
    ] {
        cases.push(load_case(odd, &mut rng));
    }

    // The dropdown.
    let folders = [
        "/s/A",
        "/s/B",
        "/s/b",
        "/s/C/",
        "/s/Level.sav",
        "/t/D",
        "/s/A/",
    ];
    let labels = ["World A (Day 3)", "", "  B  ", "C", "\t"];
    for _ in 0..80 {
        let recent: Vec<Value> = (0..rng.below(5))
            .map(|_| json!({ "path": rng.pick(&folders), "label": rng.pick(&labels) }))
            .collect();
        let detected: Vec<Value> = (0..rng.below(5))
            .map(|_| {
                let time = if rng.chance(4) {
                    Value::Null
                } else {
                    json!(1_700_000_000 + rng.below(90_000_000))
                };
                json!({ "folder": rng.pick(&folders), "label": rng.pick(&labels), "time": time })
            })
            .collect();
        let save_path = match rng.below(4) {
            0 => json!(null),
            1 => json!(""),
            2 => json!(format!(" {} ", rng.pick(&folders))),
            _ => json!(rng.pick(&folders)),
        };
        cases.push(json!({ "recent": recent, "detected": detected, "savePath": save_path }));
    }

    let (loaded, other, failed) = compare("made-up", &cases);
    eprintln!(
        "{} cases: {loaded} loads shown the same, {other} messages or dropdowns the same, {failed} failed while reading in both",
        cases.len()
    );
    assert!(loaded > 20 && failed > 5);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn real_worlds_match_csharp() {
    let Some(folder) = std::env::var_os("PALCALC_TEST_SAVES") else {
        eprintln!("PALCALC_TEST_SAVES isn't set: no real worlds to check");
        return;
    };
    if skip() {
        return;
    }
    let mut rng = Rng(0x5A12);
    let cases: Vec<Value> = world_folders(Path::new(&folder))
        .into_iter()
        .take(4)
        .map(|p| {
            let mut c = load_case(p.to_str().unwrap(), &mut rng);
            c["queries"] = json!(QUERIES);
            c["palbox"] = json!(["3", "2"]);
            c
        })
        .collect();
    let (loaded, _, _) = compare("real", &cases);
    eprintln!("{loaded} of {} real worlds shown the same", cases.len());
}
