//! Shared by the tests that compare with the C# app: running
//! `rust/parity/PalCalc.AppParityDump`, and a repeatable random source.

#![allow(dead_code)]

pub mod random_world;

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use serde_json::Value;

/// One `dotnet` at a time: two builds of the same projects at once trip over each other.
static DOTNET: Mutex<()> = Mutex::new(());

/// Whether `PALCALC_SKIP_CSHARP_PARITY` says not to run C#.
pub fn skip() -> bool {
    let skip = std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some();
    if skip {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
    }
    skip
}

/// Runs `PalCalc.AppParityDump <command>` on `cases` and returns its list of answers.
/// `name` keeps the files of different runs apart; the program runs in `cwd`.
pub fn app_dump(command: &str, name: &str, cases: &[Value], cwd: &Path) -> Vec<Value> {
    let _one_at_a_time = DOTNET.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let input = dir.join(format!("{name}-{command}-cases.json"));
    let out = dir.join(format!("{name}-{command}.json"));
    std::fs::write(&input, serde_json::to_vec(cases).unwrap()).unwrap();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.AppParityDump/PalCalc.AppParityDump.csproj");
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(&project)
        .arg("--")
        .arg(command)
        .arg(&input)
        .arg(&out)
        .current_dir(cwd)
        // cargo test holds cargo's lock: the solver bridge must not run cargo.
        .env("SkipCargoBuild", "true")
        // Local time is then UTC, as Rust writes it.
        .env("TZ", "UTC")
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(status.success(), "PalCalc.AppParityDump failed: {status}");
    let all: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    all.as_array().expect("a list").clone()
}

/// A small, repeatable random source (xorshift64*).
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}
