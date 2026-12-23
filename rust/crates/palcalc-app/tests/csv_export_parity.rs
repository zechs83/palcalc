//! Checks "Export Save CSV" ([`palcalc_app::csv_export`]) against a copy of the original
//! exporter (PalCalc.ParityDump `csv-export`, see CsvDump.cs): the whole file, byte for
//! byte, for every made-up world from palcalc-savegame's tests, plus the map coordinate
//! text for positions that test the number formatting (halves round to even, thousands,
//! "-0").
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::process::Command;

use palcalc_app::csv_export::{NEWLINE, export, map_coord_text};
use palcalc_app::location::Grids;
use palcalc_app::saves::load_save;
use palcalc_data::GameData;
use serde_json::{Value, json};

fn dump(world: &str, coords: &Value, out_name: &str) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let coords_path = dir.join("csv-export-coords.json");
    let out_path = dir.join(out_name);
    std::fs::write(&coords_path, serde_json::to_vec(coords).unwrap()).unwrap();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(project)
        .arg("--")
        .arg("csv-export")
        .arg(world)
        .arg(&coords_path)
        .arg(&out_path)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(
        status.success(),
        "PalCalc.ParityDump csv-export {world} failed: {status}"
    );
    serde_json::from_str(&std::fs::read_to_string(&out_path).unwrap()).unwrap()
}

/// Every made-up world folder that loads, written under `root`.
fn worlds(root: &Path) -> Vec<String> {
    let _ = std::fs::remove_dir_all(root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else if e.file_name() == "Level.sav" {
                found.push(dir.to_str().unwrap().to_owned());
            }
        }
    }
    found.sort();
    found
}

#[test]
fn csv_matches_the_original() {
    if std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some() {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
        return;
    }
    let db = GameData::embedded();
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("csv-export-worlds");

    // World positions whose map coordinates land on halves, thousands, and small negatives.
    let mut coords = vec![json!([0.0, 0.0]), json!([-123888.0, 158000.0])];
    for d in [
        0.5, 1.5, 2.5, 3.5, 4.5, -0.5, -0.4, -1.5, 999.5, -999.5, 1234.5, 12345.4, -98765.5,
    ] {
        coords.push(json!([d * 459.0 - 123888.0, d * 459.0 + 158000.0]));
    }

    let mut compared = 0;
    let mut with_pals = 0;
    for (n, folder) in worlds(&root).iter().enumerate() {
        let Ok(world) = load_save(folder, "", db) else {
            continue;
        };
        let want = dump(
            folder,
            &Value::Array(coords.clone()),
            &format!("csv-{n}.json"),
        );
        // The system's line ending, as the app and the original (Environment.NewLine) write.
        let got = export(&world.contents, db, &Grids::default(), NEWLINE);
        let want_csv = want["csv"].as_str().unwrap();
        if got != want_csv {
            for (i, (g, w)) in got.lines().zip(want_csv.lines()).enumerate() {
                assert_eq!(g, w, "line {} of {folder}", i + 1);
            }
            assert_eq!(got, want_csv, "line count of {folder}");
        }
        compared += 1;
        with_pals += usize::from(!world.contents.pals.is_empty());

        if n == 0 {
            for (c, w) in coords.iter().zip(want["coords"].as_array().unwrap()) {
                let (x, y) = (c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
                assert_eq!(map_coord_text(x, y), w.as_str().unwrap(), "coords for {c}");
            }
        }
    }
    assert!(compared >= 3, "compared {compared} worlds");
    assert!(with_pals >= 2, "{with_pals} worlds had Pals");
}
