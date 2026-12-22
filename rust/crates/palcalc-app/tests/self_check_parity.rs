//! Checks `--self-check` against the C# engine. The sample search's best time must be the
//! C# solver's, and a folder the check loads must have the same world name and the same
//! Pal and player counts as `PalCalc.ParityDump load-world`. The save messages themselves
//! are Rusty PalCalc's own.
//!
//! Folders: the made-up worlds from palcalc-savegame's tests and damaged copies, paths
//! that aren't worlds, and with `PALCALC_TEST_SAVES=<folder>` the first few real worlds.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use palcalc_app::saves::{home_folder, resolve_world_folder};
use palcalc_app::self_check::{SAMPLE_BEST_TICKS, sample_search_best, save_line};
use palcalc_data::GameData;
use serde_json::{Value, json};

static DOTNET: Mutex<()> = Mutex::new(());

fn skip() -> bool {
    let skip = std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some();
    if skip {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
    }
    skip
}

/// World folders (with a whole `Level.sav`) under `root`, sorted.
fn world_folders(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if e.file_name() == "Level.sav" {
                out.push(dir.clone());
            }
        }
    }
    out.sort();
    out
}

fn dump_project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj")
}

/// The C# solver's best time for the self-check sample.
fn csharp_sample_ticks() -> i64 {
    let _one_at_a_time = DOTNET.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let input = dir.join("self-check-sample.json");
    let out = dir.join("self-check-sample-solve.json");
    let scenario = json!([{
        "target": {
            "pal": "SheepBall",
            "gender": "WILDCARD",
            "requiredPassives": ["MoveSpeed_up_3", "MoveSpeed_up_2"],
            "optionalPassives": [],
            "requiredAttacks": [],
            "ivHp": 0, "ivAttack": 0, "ivDefense": 0,
        },
        "settings": {
            "maxBreedingSteps": 2,
            "maxSolverIterations": 2,
            "maxWildPals": 0,
            "allowedWildPals": [],
            "bannedBredPals": [],
            "maxInputIrrelevantPassives": 2,
            "maxBredIrrelevantPassives": 1,
            "maxEffortTicks": 7 * 24 * 3600 * 10_000_000i64,
            "maxThreads": 1,
            "maxSurgeryCost": 0,
            "surgeryPassives": [],
            "skipSurgeryPassivesDuringSearch": false,
            "useGenderReversers": false,
            "specialCakePolicy": "attackInheritanceOnly",
            "trainPals": true,
            "breedingTimeTicks": 300 * 10_000_000i64,
            "multipleBreedingFarms": false,
            "massiveEggIncubationTimeTicks": 120 * 60 * 10_000_000i64,
            "multipleIncubators": true,
        },
        "pals": [
            {
                "pal": "SheepBall", "gender": "MALE", "passives": ["MoveSpeed_up_3"],
                "attacks": [], "location": "Palbox", "slot": 0, "nickname": null,
                "owner": "self-check", "level": 1, "ivHp": 0, "ivShot": 0, "ivDefense": 0,
            },
            {
                "pal": "SheepBall", "gender": "FEMALE", "passives": ["MoveSpeed_up_2"],
                "attacks": [], "location": "Palbox", "slot": 1, "nickname": null,
                "owner": "self-check", "level": 1, "ivHp": 0, "ivShot": 0, "ivDefense": 0,
            },
        ],
        "statusIntervalMs": 1000,
    }]);
    // Swift is MoveSpeed_up_3 and Runner is MoveSpeed_up_2.
    std::fs::write(&input, serde_json::to_vec(&scenario).unwrap()).unwrap();
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(dump_project())
        .args(["--", "csharp-solve"])
        .arg(&input)
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(status.success(), "PalCalc.ParityDump failed: {status}");
    let all: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let answer = &all[0];
    assert_eq!(
        answer["found"],
        json!(true),
        "C# sample search found no path"
    );
    answer["effort"].as_i64().unwrap()
}

/// What C# loaded from one world folder, or the error.
fn csharp_world(folder: &Path, name: &str) -> Value {
    let _one_at_a_time = DOTNET.lock().unwrap_or_else(|e| e.into_inner());
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("self-check-{name}.json"));
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(dump_project())
        .args(["--", "load-world"])
        .arg(folder)
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet`");
    assert!(status.success(), "PalCalc.ParityDump failed: {status}");
    let all: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|e| e["path"] == ".")
        .cloned()
        .unwrap_or(json!({ "error": "no world" }))
}

fn check(name: &str, inputs: &[String]) -> (usize, usize) {
    let db = GameData::embedded();
    assert_eq!(
        sample_search_best(db).unwrap(),
        Some(SAMPLE_BEST_TICKS),
        "the sample search's best time"
    );
    assert_eq!(csharp_sample_ticks(), SAMPLE_BEST_TICKS);
    let home = home_folder();
    let mut loaded = 0;
    let mut refused = 0;
    for (i, input) in inputs.iter().enumerate() {
        let line = save_line(input, &home, db).replace("\r\n", "\n");
        if let Some(rest) = line.strip_prefix("OK   save: ") {
            let world = resolve_world_folder(Some(input), &home).expect("the loaded world folder");
            let csharp = csharp_world(Path::new(&world), &format!("{name}-{i}"));
            assert!(
                csharp.get("error").is_none(),
                "{input}: Rust loaded the save, C# did not: {csharp}"
            );
            let value = &csharp["value"];
            let pals = value["pals"].as_array().unwrap().len();
            let players = value["players"].as_array().unwrap().len();
            let world_name = value["worldName"].as_str().unwrap();
            assert_eq!(
                rest,
                format!("{world_name}, {pals} pals, {players} players"),
                "{input}"
            );
            loaded += 1;
        } else {
            assert!(line.starts_with("FAIL save: "), "{input}: {line}");
            refused += 1;
        }
    }
    (loaded, refused)
}

#[test]
fn self_check_matches_csharp() {
    if skip() {
        return;
    }
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("self-check-worlds");
    let _ = std::fs::remove_dir_all(&root);
    let files = savegame_common::worlds::files()
        .into_iter()
        .chain(savegame_common::worlds::damaged(40, 0x4C5E1F));
    for (path, bytes) in files {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let s = |p: PathBuf| p.to_str().unwrap().to_owned();
    let mut inputs: Vec<String> = world_folders(&root).into_iter().map(s).collect();
    inputs.extend([
        s(root.join("nowhere")),
        s(root.clone()),
        s(root.join("damaged")),
        s(root.join("full")),
        s(root.join("full").join("world").join("Level.sav")),
        String::new(),
    ]);
    let (ok, refused) = check("made-up", &inputs);
    eprintln!(
        "{} folders: {ok} loaded with the same counts, {refused} refused",
        inputs.len()
    );
    assert!(ok > 5 && refused > 3);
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
    let inputs: Vec<String> = world_folders(Path::new(&folder))
        .into_iter()
        .take(4)
        .map(|p| p.to_str().unwrap().to_owned())
        .collect();
    let (ok, _) = check("real", &inputs);
    eprintln!(
        "{ok} of {} real worlds loaded with the same counts",
        inputs.len()
    );
}
