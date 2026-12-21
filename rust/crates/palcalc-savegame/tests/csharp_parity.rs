//! Checks this crate against the C# save reader's `SaveFile` classes: runs
//! `rust/parity/PalCalc.ParityDump save-parts` on a folder of saves and compares what C# read
//! from each file with what this crate reads (tests/common/mod.rs builds the same JSON as
//! SaveParts.cs). A file must fail in both or in neither; when both read it, everything
//! must match, order included.
//!
//! - `made_up_saves_match_csharp`: the made-up files in tests/common/samples.rs, each kind of
//!   record and each way to fail, and 100 damaged copies.
//! - `real_saves_match_csharp`: every file save-parts picks up under
//!   `PALCALC_TEST_SAVES=<folder>`, when set.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips them (CI never does).

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use common::{file_json, kind, samples};
use palcalc_data::GameData;
use serde_json::Value;

/// One `dotnet run` at a time: two at once would build the same project together.
static DOTNET: Mutex<()> = Mutex::new(());

fn skip() -> bool {
    let skip = std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some();
    if skip {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
    }
    skip
}

/// What C# read from each file under `folder`, by path.
fn csharp(folder: &Path, name: &str) -> BTreeMap<String, Value> {
    let _one_at_a_time = DOTNET.lock().unwrap_or_else(|e| e.into_inner());
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("csharp-save-parts-{name}.json"));
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(&project)
        .args(["--", "save-parts"])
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
        _ => (a != b).then(|| format!("{at}: C# {a}, Rust {b}")),
    }
}

/// Every difference between C#'s files and this crate's, one line each.
fn differences(root: &Path, csharp: &BTreeMap<String, Value>) -> Vec<String> {
    let db = GameData::embedded();
    let mut out = Vec::new();
    for (path, cs) in csharp {
        let rust = file_json(root, path, db);
        match (cs.get("error"), rust.get("error")) {
            (Some(_), Some(_)) => {}
            (None, None) => {
                if let Some(d) = first_difference(&cs["value"], &rust["value"], "") {
                    out.push(format!("{path}: {d}"));
                }
            }
            (c, r) => out.push(format!("{path}: C# error {c:?}, Rust error {r:?}")),
        }
    }
    out
}

#[test]
fn made_up_saves_match_csharp() {
    if skip() {
        return;
    }
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("savegame-made-up");
    let _ = std::fs::remove_dir_all(&folder);
    let files: Vec<(String, Vec<u8>)> = samples::files()
        .into_iter()
        .chain(samples::damaged(100, 0x5eed_2c01))
        .collect();
    for (path, data) in &files {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        std::fs::write(path, common::pack(data)).expect("write");
    }

    let cs = csharp(&folder, "made-up");
    assert_eq!(cs.len(), files.len(), "C# missed files");
    let differences = differences(&folder, &cs);
    assert!(
        differences.is_empty(),
        "{} of {} files differ:\n{}",
        differences.len(),
        cs.len(),
        differences.join("\n")
    );

    // The samples do what they're meant to: the edge files fail (but one), the others read.
    for (path, entry) in &cs {
        if path.starts_with("damaged/") {
            continue;
        }
        let should_fail = path.starts_with("edge/") && !path.contains("empty-name-list");
        assert_eq!(entry.get("error").is_some(), should_fail, "{path}: {entry}");
    }
    let world = &cs["Level.sav"]["value"];
    assert_eq!(world["characters"].as_array().map(Vec::len), Some(9));
    let pals: Vec<&Value> = world["pals"].as_array().expect("pals").iter().collect();
    assert_eq!(pals.iter().filter(|p| !p.is_null()).count(), 4, "{pals:?}");
    assert_eq!(
        cs["Players/00000000000000000000000000000002.sav"]["value"],
        Value::Null
    );
    let failed = cs.values().filter(|e| e.get("error").is_some()).count();
    eprintln!(
        "{} made-up files match C# ({failed} fail in both); kinds: {:?}",
        cs.len(),
        cs.keys()
            .filter_map(|p| kind(p))
            .fold(BTreeMap::new(), |mut m, k| {
                *m.entry(k).or_insert(0) += 1;
                m
            })
    );
}

#[test]
fn real_saves_match_csharp() {
    let Some(folder) = std::env::var_os("PALCALC_TEST_SAVES") else {
        eprintln!("PALCALC_TEST_SAVES isn't set: no real saves to compare");
        return;
    };
    if skip() {
        return;
    }
    let folder = PathBuf::from(folder);
    let cs = csharp(&folder, "real");
    assert!(!cs.is_empty(), "no saves under {}", folder.display());
    let differences = differences(&folder, &cs);
    assert!(
        differences.is_empty(),
        "{} of {} files differ:\n{}",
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
        "{} real save files match C# ({pals} Pals; {failed} fail in both)",
        cs.len()
    );
}
