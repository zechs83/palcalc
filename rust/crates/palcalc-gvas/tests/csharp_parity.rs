//! Checks this crate against the C# save reader (`FArchiveReader` and the block readers in
//! PalCalc.SaveReader): runs `rust/parity/PalCalc.ParityDump gvas-events` on a folder of
//! saves and compares every event C# reports with this crate's, as text lines
//! (tests/common/mod.rs here, GvasEvents.cs there).
//!
//! - `made_up_saves_match_csharp`: the made-up saves in tests/common/sample.rs (every kind
//!   of value, all six blocks, each guild layout, saves that break a rule) and damaged
//!   copies of them, compared line by line, including the error and the lines before it.
//! - `real_saves_match_csharp`: every `.sav` under `PALCALC_TEST_SAVES=<folder>`, when set,
//!   compared by groups (a line count and hash per part of the save); a save that differs is
//!   read again line by line to show the first difference.
//! - `type_hints_match_csharp`: the table of map and set structure types.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips them (CI never does).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use common::{Dump, Group, dump_file, pack, sample};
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

fn parity_dump(args: &[&std::ffi::OsStr], name: &str) -> Value {
    let _one_at_a_time = DOTNET.lock().unwrap_or_else(|e| e.into_inner());
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("csharp-gvas-{name}.json"));
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(&project)
        .arg("--")
        .args(args.iter().take(2))
        .arg(&out)
        .args(args.iter().skip(2))
        // C# prints a line for each map type it has no hint for: not needed here.
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(status.success(), "PalCalc.ParityDump failed: {status}");
    serde_json::from_str(&std::fs::read_to_string(&out).expect("reading the C# output"))
        .expect("the C# output is JSON")
}

/// What C# reported for each save under `folder` (or for one file).
fn csharp_events(folder_or_file: &Path, lines: bool, name: &str) -> Vec<(String, Dump)> {
    let mut args = vec!["gvas-events".as_ref(), folder_or_file.as_os_str()];
    if lines {
        args.push("--lines".as_ref());
    }
    parity_dump(&args, name)
        .as_array()
        .expect("a list")
        .iter()
        .map(|e| {
            let path = e["path"].as_str().expect("path").to_owned();
            let dump = Dump {
                groups: e["groups"]
                    .as_array()
                    .expect("groups")
                    .iter()
                    .map(|g| Group {
                        key: g["key"].as_str().expect("key").to_owned(),
                        count: g["count"].as_u64().expect("count"),
                        hash: u64::from_str_radix(g["fnv1a64"].as_str().expect("hash"), 16)
                            .expect("hex"),
                    })
                    .collect(),
                lines: e["lines"].as_array().map(|lines| {
                    lines
                        .iter()
                        .map(|l| l.as_str().expect("line").to_owned())
                        .collect()
                }),
                error: e["error"].as_str().map(str::to_owned),
                ..Dump::default()
            };
            (path, dump)
        })
        .collect()
}

/// The first line where two lists differ, with a little before it.
fn first_difference(csharp: &[String], rust: &[String]) -> String {
    let at = csharp
        .iter()
        .zip(rust)
        .position(|(c, r)| c != r)
        .unwrap_or(csharp.len().min(rust.len()));
    let from = at.saturating_sub(3);
    format!(
        "first difference at line {at} of {} (C#) / {} (Rust)\n  before: {:?}\n  C#:     {:?}\n  Rust:   {:?}",
        csharp.len(),
        rust.len(),
        &csharp[from..at],
        csharp.get(at),
        rust.get(at)
    )
}

/// Whether a save gave the same events, and both failed or both didn't.
fn same(csharp: &Dump, rust: &Dump) -> Result<(), String> {
    if csharp.error.is_some() != rust.error.is_some() {
        return Err(format!(
            "C# error {:?}, Rust error {:?}",
            csharp.error, rust.error
        ));
    }
    if let (Some(c), Some(r)) = (&csharp.lines, &rust.lines)
        && c != r
    {
        return Err(first_difference(c, r));
    }
    if csharp.groups != rust.groups {
        let at = csharp
            .groups
            .iter()
            .zip(&rust.groups)
            .position(|(c, r)| c != r);
        return Err(format!(
            "groups differ: C# {:?}, Rust {:?}",
            at.and_then(|i| csharp.groups.get(i)),
            at.and_then(|i| rust.groups.get(i))
        ));
    }
    Ok(())
}

#[test]
fn made_up_saves_match_csharp() {
    if skip() {
        return;
    }
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("gvas-made-up");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("damaged")).expect("folder");
    let mut saves = vec![("world", sample::world()), ("meta", sample::meta())];
    saves.extend(sample::edge_cases());
    for (name, data) in &saves {
        std::fs::write(folder.join(format!("{name}.sav")), pack(data)).expect("write");
    }
    let damaged = sample::damaged(100, 0x5eed_2b2b);
    for (i, data) in damaged.iter().enumerate() {
        std::fs::write(folder.join(format!("damaged/{i:03}.sav")), pack(data)).expect("write");
    }

    let csharp = csharp_events(&folder, true, "made-up");
    assert_eq!(csharp.len(), saves.len() + damaged.len(), "C# missed saves");
    let mut differences = Vec::new();
    let mut failed = 0;
    for (path, cs) in &csharp {
        let rust = dump_file(&folder.join(path), true);
        failed += rust.error.is_some() as usize;
        if let Err(e) = same(cs, &rust) {
            differences.push(format!("{path}: {e}"));
        }
    }
    assert!(
        differences.is_empty(),
        "{} of {} saves differ:\n{}",
        differences.len(),
        csharp.len(),
        differences.join("\n")
    );
    // The world and meta saves read; the rule-breaking ones mostly fail.
    let (_, world) = &csharp[csharp.iter().position(|(p, _)| p == "world.sav").unwrap()];
    assert!(
        world.error.is_none(),
        "C# failed on the world: {:?}",
        world.error
    );
    eprintln!(
        "{} made-up saves match C# ({failed} fail in both)",
        csharp.len()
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
    let csharp = csharp_events(&folder, false, "real");
    assert!(
        !csharp.is_empty(),
        "no .sav files under {}",
        folder.display()
    );
    let mut differences = Vec::new();
    for (path, cs) in &csharp {
        let rust = dump_file(&folder.join(path), false);
        if let Err(e) = same(cs, &rust) {
            // Read it again line by line to show where.
            let file = folder.join(path);
            let cs_lines = csharp_events(&file, true, "real-one").remove(0).1;
            let rust_lines = dump_file(&file, true);
            let detail = same(&cs_lines, &rust_lines).err().unwrap_or_default();
            differences.push(format!("{path}: {e}\n  {detail}"));
        }
    }
    assert!(
        differences.is_empty(),
        "{} of {} saves differ:\n{}",
        differences.len(),
        csharp.len(),
        differences.join("\n")
    );
    eprintln!("{} real saves match C#", csharp.len());
}

#[test]
fn type_hints_match_csharp() {
    if skip() {
        return;
    }
    let hints = parity_dump(&["type-hints".as_ref()], "type-hints");
    let csharp: Vec<(&str, &str)> = hints
        .as_array()
        .expect("a list")
        .iter()
        .map(|h| (h[0].as_str().expect("path"), h[1].as_str().expect("type")))
        .collect();
    assert!(csharp.len() >= 40, "only {} hints", csharp.len());
    assert_eq!(palcalc_gvas::TYPE_HINTS, csharp.as_slice());
}
