//! Checks this crate against the C# `PalCalc.SaveReader` (`CompressedSAV`, which uses the
//! libooz library for Oodle): runs `rust/parity/PalCalc.ParityDump save-hashes` on a folder
//! of saves and compares each unpacked save's length and hash with this crate's.
//!
//! - `made_up_saves_match_csharp` builds a folder of saves from the Oodle samples in
//!   `palcalc-ooz/testdata` and from zlib, so CI checks the Rust Oodle decoder against
//!   libooz itself.
//! - `real_saves_match_csharp` checks every `.sav` under `PALCALC_TEST_SAVES=<folder>`, when
//!   set (real saves stay on your own computer and are never committed).
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips both (CI never does).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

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

/// One save as C# read it: its path, then its unpacked length and hash, or the error.
type Unpacked = (String, Result<(u64, String), String>);

/// What C# makes of each save under `folder`.
fn csharp_hashes(folder: &Path, name: &str) -> Vec<Unpacked> {
    let _one_at_a_time = DOTNET.lock().unwrap_or_else(|e| e.into_inner());
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("csharp-{name}.json"));
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(&project)
        .args(["--", "save-hashes"])
        .arg(folder)
        .arg(&out)
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(status.success(), "PalCalc.ParityDump failed: {status}");
    let json: Value =
        serde_json::from_str(&std::fs::read_to_string(&out).expect("reading the C# output"))
            .expect("the C# output is JSON");
    json.as_array()
        .expect("a list")
        .iter()
        .map(|e| {
            let path = e["path"].as_str().expect("path").to_owned();
            let result = match e["error"].as_str() {
                Some(error) => Err(error.to_owned()),
                None => Ok((
                    e["length"].as_u64().expect("length"),
                    e["fnv1a64"].as_str().expect("hash").to_owned(),
                )),
            };
            (path, result)
        })
        .collect()
}

/// The same hash the C# side writes (64-bit FNV-1a).
fn fnv1a64(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Compares every save C# listed; returns how many matched, after printing differences.
fn compare(folder: &Path, csharp: &[Unpacked]) -> usize {
    let mut differences = Vec::new();
    for (path, cs) in csharp {
        let rust = palcalc_save::read_save_file(&folder.join(path));
        match (cs, &rust) {
            (Ok((len, hash)), Ok(bytes)) if *len == bytes.len() as u64 => {
                if *hash != fnv1a64(bytes) {
                    differences.push(format!("{path}: different bytes"));
                }
            }
            (Err(_), Err(_)) => {}
            _ => differences.push(format!(
                "{path}: C# {cs:?}, Rust {:?}",
                rust.as_ref().map(|b| b.len())
            )),
        }
    }
    assert!(
        differences.is_empty(),
        "{} of {} saves differ:\n{}",
        differences.len(),
        csharp.len(),
        differences.join("\n")
    );
    csharp.len()
}

fn container(unpacked: usize, packed: &[u8], marker: &[u8; 4]) -> Vec<u8> {
    let mut out = (unpacked as i32).to_le_bytes().to_vec();
    out.extend_from_slice(&(packed.len() as i32).to_le_bytes());
    out.extend_from_slice(marker);
    out.extend_from_slice(packed);
    out
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(data).expect("compress");
    e.finish().expect("compress")
}

#[test]
fn made_up_saves_match_csharp() {
    if skip() {
        return;
    }
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("made-up-saves");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("folder");
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../palcalc-ooz/testdata");
    let mut written = 0;
    for entry in std::fs::read_dir(&samples).expect("palcalc-ooz/testdata") {
        let path = entry.expect("entry").path();
        if path.extension().is_none_or(|x| x != "ooz") {
            continue;
        }
        let file = std::fs::read(&path).expect("sample");
        let size = u64::from_le_bytes(file[..8].try_into().expect("size")) as usize;
        let stem = path
            .file_stem()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        let save = container(size, &file[8..], b"PlM1");
        std::fs::write(folder.join(format!("{stem}.sav")), &save).expect("write");
        // A few as zlib saves too, from the unpacked bytes.
        if stem.ends_with("kraken1") {
            let data = palcalc_ooz::decompress(&file[8..], size).expect("sample decodes");
            let one = container(size, &zlib(&data), b"PlZ1");
            let two = container(size, &zlib(&zlib(&data)), b"PlZ2");
            std::fs::write(folder.join(format!("{stem}.plz1.sav")), one).expect("write");
            std::fs::write(folder.join(format!("{stem}.plz2.sav")), two).expect("write");
        }
        written += 1;
    }
    assert!(written >= 20, "only {written} samples");
    // Not a save: both sides refuse it.
    std::fs::write(folder.join("plain.sav"), b"GVAS and not packed at all").expect("write");

    let csharp = csharp_hashes(&folder, "made-up-saves");
    let compared = compare(&folder, &csharp);
    assert!(compared > written, "C# listed only {compared} saves");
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
    let csharp = csharp_hashes(&folder, "real-saves");
    let compared = compare(&folder, &csharp);
    assert!(compared > 0, "no .sav files under {}", folder.display());
    eprintln!("{compared} real saves match C#");
}
