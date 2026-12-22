//! `--self-check` (C# `SelfCheck`): checks that a download works, one line per check, for
//! people and for the release workflow. The Oodle decoder must decode a known sample, a
//! tiny search must find the known best time, and a save folder given after the flag
//! must load (`OK   save: <world>, N pals, M players`, or the message the app would
//! show). Exit code 0 when all pass, 1 otherwise.

use std::io::Write;

use palcalc_data::{GameData, Gender, PalIdx, PassiveRef};
use palcalc_solver::native::{Quiet, SearchTarget, SolverData, SourcePal};
use palcalc_solver::protocol::Location;

use crate::remembered::{Remembered, eq_ignore_case};
use crate::search::{Limits, search_settings};

pub const FLAG: &str = "--self-check";

/// A Kraken block made by ooz (`ooz -z --kraken`) from [`sample_plain_bytes`], without
/// the tool's size header; a Palworld PlM1 save holds the same kind of block. The same
/// sample as the C# app's check.
pub const KRAKEN_SAMPLE_HEX: &str = "8c0600004680004450616c43616c632030046c002d00081c08023217b40c4ff803f7ab88e19394a099a1e7287b78666d6f6b6f47b9fb0009fffc0410100009142e0100000000000000000080";

/// The best time for the sample search, in .NET ticks (40 minutes: one breeding of two
/// Lamballs, waiting for the egg that has both passives; `tests/self_check_parity.rs`
/// checks it against the C# solver).
pub const SAMPLE_BEST_TICKS: i64 = 24_000_000_000;

/// What [`KRAKEN_SAMPLE_HEX`] decodes to.
pub fn sample_plain_bytes() -> Vec<u8> {
    let mut out = b"PalCalc linux oodle ".to_vec();
    out.extend(0..=255u8);
    out.extend_from_slice(b" trailing-marker");
    out
}

/// Whether the command line asks for the check (the first argument, any case).
pub fn is_requested(args: &[String]) -> bool {
    args.first().is_some_and(|a| eq_ignore_case(a, FLAG))
}

/// Runs the checks (`args` as after the program name) and writes one line per check.
/// Returns the exit code.
pub fn run(args: &[String], out: &mut dyn Write, name_and_version: &str, db: &GameData) -> i32 {
    let mut lines = vec![name_and_version.to_owned()];
    let mut ok = true;
    let oodle = check_oodle();
    ok &= oodle.starts_with("OK");
    lines.push(oodle);
    let solver = check_solver(db);
    ok &= solver.starts_with("OK");
    lines.push(solver);
    if let Some(folder) = args.get(1) {
        let save = save_line(folder, &crate::saves::home_folder(), db);
        ok &= save.starts_with("OK");
        lines.push(save);
    }
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    if ok { 0 } else { 1 }
}

fn check_oodle() -> String {
    let expected = sample_plain_bytes();
    let Some(src) = hex(KRAKEN_SAMPLE_HEX) else {
        return "FAIL oodle: the sample isn't valid hex".into();
    };
    match palcalc_ooz::decompress(&src, expected.len()) {
        Ok(d) if d == expected => "OK   oodle: decoded the sample".into(),
        Ok(_) => "FAIL oodle: the sample decoded to the wrong bytes".into(),
        Err(e) => format!("FAIL oodle: {e}"),
    }
}

fn hex(text: &str) -> Option<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// The sample search (the same as the C# check's): two owned Lamballs, one with Swift and
/// one with Runner, and a Lamball with both wanted; one breeding step.
pub fn sample_search_best(db: &GameData) -> Result<Option<i64>, String> {
    let lamball = db
        .pals
        .iter()
        .position(|p| p.name == "Lamball")
        .map(|i| PalIdx(i as u32))
        .ok_or("no Lamball in the game data")?;
    let swift = db.standard_passive_by_name("Swift");
    let runner = db.standard_passive_by_name("Runner");
    let owned = |gender, passive: &PassiveRef| SourcePal {
        pal: lamball,
        gender,
        passives: vec![passive.clone()],
        attacks: Vec::new(),
        location: Location::Palbox,
        owner: Some("self-check".into()),
        level: 1,
        iv_hp: 0,
        iv_attack: 0,
        iv_defense: 0,
    };
    let mut remembered = Remembered::new(db);
    // Default game settings, no surgery passives (the C# check passes none).
    for p in &mut remembered.surgery.passives {
        p.1 = false;
    }
    let limits = Limits {
        max_breeding_steps: 2,
        max_wild_pals: 0,
        max_threads: 1,
        max_effort_days: Some(7),
        max_solver_iterations: 2,
        max_input_irrelevant_passives: 2,
        max_bred_irrelevant_passives: 1,
        allow_special_cakes_for_passives: false,
    };
    let settings = search_settings(&remembered, &limits);
    let target = SearchTarget {
        pal: lamball,
        gender: Gender::Wildcard,
        required_passives: vec![swift.clone(), runner.clone()],
        optional_passives: Vec::new(),
        required_attacks: Vec::new(),
        iv_hp: 0,
        iv_attack: 0,
        iv_defense: 0,
    };
    let solver = SolverData::new(db)?;
    let pals = [owned(Gender::Male, &swift), owned(Gender::Female, &runner)];
    let prepared = solver.request(
        db,
        &target,
        &settings,
        &pals,
        std::time::Duration::from_secs(1),
    )?;
    let solution = solver.solve(&prepared, &Quiet)?;
    Ok(solution
        .paths
        .iter()
        .map(|&i| solution.steps[i].effort.0)
        .min())
}

fn check_solver(db: &GameData) -> String {
    match sample_search_best(db) {
        Ok(Some(t)) if t == SAMPLE_BEST_TICKS => "OK   solver: found the expected best path".into(),
        Ok(found) => format!(
            "FAIL solver: best path took {}, expected {SAMPLE_BEST_TICKS} ticks",
            found.map_or("none".into(), |t| format!("{t} ticks"))
        ),
        Err(e) => format!("FAIL solver: {e}"),
    }
}

/// The save line: the world loaded, or the message the app would show.
pub fn save_line(input: &str, home: &str, db: &GameData) -> String {
    match crate::saves::load_save(input, home, db) {
        Ok(w) => format!(
            "OK   save: {}, {} pals, {} players",
            w.world_name,
            w.contents.pals.len(),
            w.contents.players.len()
        ),
        Err(message) => format!("FAIL save: {message}"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn checks_pass() {
        let db = palcalc_data::GameData::embedded();
        let mut out = Vec::new();
        let code = super::run(&["--self-check".into()], &mut out, "Rusty PalCalc test", db);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 0, "{text}");
        assert!(super::is_requested(&["--SELF-CHECK".into()]));
    }
}
