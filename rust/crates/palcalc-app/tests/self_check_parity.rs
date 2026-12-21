//! Checks `--self-check` against the C# Avalonia app's (`rust/parity/PalCalc.AppParityDump
//! self-check`): the sample search's best time must be the C# solver's, and for each folder
//! given after the flag both must print the same `save:` line: the same world name and
//! Pal and player counts, or the same message. When the reader itself fails ("couldn't
//! finish reading this save."), the reason after that is worded differently in Rust, so
//! only the start is compared.
//!
//! Folders: the made-up worlds from palcalc-savegame's tests and damaged copies, paths
//! that aren't worlds, and with `PALCALC_TEST_SAVES=<folder>` the first few real worlds.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};

use common::{app_dump, skip};
use palcalc_app::saves::home_folder;
use palcalc_app::self_check::{SAMPLE_BEST_TICKS, save_line};
use palcalc_data::GameData;
use serde_json::{Value, json};

const READER_FAILED: &str = "FAIL save: PalCalc couldn't finish reading this save.";

/// World folders (with a `Level.sav`) under `root`, sorted.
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

fn check(name: &str, inputs: &[String]) -> (usize, usize, usize) {
    let db = GameData::embedded();
    let cases: Vec<Value> = inputs.iter().map(|i| json!(i)).collect();
    let cs = app_dump(
        "self-check",
        name,
        &cases,
        Path::new(env!("CARGO_MANIFEST_DIR")),
    );
    let cs = &cs[0];
    assert_eq!(
        cs["solverTicks"],
        json!(SAMPLE_BEST_TICKS),
        "the sample search's best time"
    );
    let home = home_folder();
    let mut counts = (0, 0, 0);
    for (input, c) in inputs.iter().zip(cs["saves"].as_array().unwrap()) {
        let c = c.as_str().unwrap();
        // (C#'s side has \n line breaks on every system.)
        let r = save_line(input, &home, db).replace("\r\n", "\n");
        if c.starts_with(READER_FAILED) {
            assert!(
                r.starts_with(READER_FAILED),
                "{input}:\n  Rust: {r}\n  C#:   {c}"
            );
            counts.2 += 1;
        } else {
            assert_eq!(r, c, "{input}");
            if c.starts_with("OK") {
                counts.0 += 1;
            } else {
                counts.1 += 1;
            }
        }
    }
    counts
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
    let (ok, refused, failed) = check("made-up", &inputs);
    eprintln!(
        "{} folders: {ok} loaded, {refused} refused with the same message, {failed} failed while reading in both",
        inputs.len()
    );
    assert!(ok > 5 && refused > 3 && failed > 5);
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
    // A few worlds keep the run short.
    let inputs: Vec<String> = world_folders(Path::new(&folder))
        .into_iter()
        .take(4)
        .map(|p| p.to_str().unwrap().to_owned())
        .collect();
    let (ok, _, _) = check("real", &inputs);
    eprintln!("{ok} of {} real worlds loaded the same", inputs.len());
}
