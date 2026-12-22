//! Checks what the Solve screen shows before a search ([`palcalc_app::solve`]) against
//! the C# Avalonia app's solver and surgery view models (through
//! `rust/parity/PalCalc.AppParityDump solve`). Boxes, the surgery list, and the
//! readiness sentences are compared after every edit. The search itself runs in the
//! window test.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::Path;

use common::{app_dump, skip};
use palcalc_app::filters::{fresh_tree, source_pals};
use palcalc_app::remembered::Remembered;
use palcalc_app::saves::load_save;
use palcalc_app::solve::{self, SolveInputs};
use palcalc_app::target::{Catalogs, TargetEditor, view as target_view};
use palcalc_data::GameData;
use palcalc_savegame::LoadedWorld;
use serde_json::{Value, json};

#[test]
fn solve_screen_matches_csharp() {
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("solve-parity");
    let _ = std::fs::remove_dir_all(&root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let world = first_world(&root);

    let steps = vec![
        json!({"op": "box", "which": 2, "text": "2"}),
        json!({"op": "box", "which": 0, "text": "8"}),
        json!({"op": "box", "which": 0, "text": "nope"}),
        json!({"op": "box", "which": 0, "text": "6"}),
        json!({"op": "box", "which": 1, "text": "3"}),
        json!({"op": "cakes", "on": true}),
        json!({"op": "gold", "text": "nope"}),
        json!({"op": "gold", "text": "1000001"}),
        json!({"op": "reversers", "on": true}),
        json!({"op": "skip", "on": true}),
        json!({"op": "query", "text": "runner"}),
        json!({"op": "query", "text": ""}),
        json!({"op": "click", "i": 0}),
        json!({"op": "bulk", "what": 1}),
        json!({"op": "bulk", "what": 2}),
        json!({"op": "pickSpecies", "i": 0}),
        json!({"op": "iv", "which": 0, "text": "101"}),
        json!({"op": "reset"}),
    ];
    let cases = vec![
        json!({"steps": steps}),
        json!({"world": world, "steps": [
            {"op": "pickSpecies", "i": 1},
            {"op": "box", "which": 4, "text": "0"},
        ]}),
    ];
    let dumped = app_dump("solve", "solve", &cases, &root);
    for (case, dump) in cases.iter().zip(dumped) {
        let mut remembered = Remembered::new(db);
        let mut editor = TargetEditor::default();
        let mut query = String::new();
        let catalogs = Catalogs::new(db);
        let loaded = case["world"]
            .as_str()
            .and_then(|folder| load_save(folder, "", db).ok());
        let cores = dump["cores"].as_i64().unwrap() as i32;
        let states = dump["states"].as_array().unwrap();
        // The pieces that don't change between steps, so compare stays under clippy's argument cap.
        let fixed = Fixed {
            db,
            catalogs: &catalogs,
            loaded: loaded.as_ref(),
            cores,
        };
        compare(&fixed, &remembered, &editor, &query, &states[0]);
        for (step, state) in case["steps"]
            .as_array()
            .unwrap()
            .iter()
            .zip(states.iter().skip(1))
        {
            apply(
                db,
                &catalogs,
                &mut remembered,
                &mut editor,
                &mut query,
                step,
            );
            compare(&fixed, &remembered, &editor, &query, state);
        }
    }
}

fn apply(
    db: &GameData,
    catalogs: &Catalogs,
    remembered: &mut Remembered,
    editor: &mut TargetEditor,
    query: &mut String,
    step: &Value,
) {
    let text = step["text"].as_str().unwrap_or("");
    match step["op"].as_str().unwrap() {
        "box" => match step["which"].as_i64().unwrap() {
            0 => remembered.solver.set_max_breeding_steps(text),
            1 => remembered.solver.max_wild_pals = text.to_owned(),
            2 => remembered.solver.max_solver_iterations = text.to_owned(),
            3 => remembered.solver.max_threads = text.to_owned(),
            4 => remembered.solver.max_effort_days = text.to_owned(),
            5 => remembered.solver.max_input_irrelevant_passives = text.to_owned(),
            6 => remembered.solver.max_bred_irrelevant_passives = text.to_owned(),
            _ => {}
        },
        "cakes" => {
            remembered.solver.allow_special_cakes_for_passives = step["on"].as_bool().unwrap()
        }
        "gold" => remembered.surgery.set_max_gold_cost(text),
        "reversers" => remembered.surgery.use_gender_reversers = step["on"].as_bool().unwrap(),
        "skip" => remembered.surgery.skip_surgery_search = step["on"].as_bool().unwrap(),
        "query" => *query = text.to_owned(),
        "click" => {
            let n = remembered.surgery.passives.len();
            if n > 0 {
                let i = step["i"].as_u64().unwrap() as usize % n;
                remembered.surgery.passives[i].1 = !remembered.surgery.passives[i].1;
            }
        }
        "bulk" => solve::surgery_bulk(
            db,
            &mut remembered.surgery,
            step["what"].as_i64().unwrap() as i32,
        ),
        "pickSpecies" => {
            let n = catalogs.species.len();
            if n > 0 {
                editor.pick_species(catalogs, step["i"].as_u64().unwrap() as usize % n);
            }
        }
        "iv" => editor.set_iv(step["which"].as_u64().unwrap() as usize, text),
        "reset" => editor.reset(),
        other => panic!("unknown step {other}"),
    }
}

#[derive(Copy, Clone)]
struct Fixed<'a> {
    db: &'a GameData,
    catalogs: &'a Catalogs,
    loaded: Option<&'a LoadedWorld>,
    cores: i32,
}

fn compare(
    fixed: &Fixed<'_>,
    remembered: &Remembered,
    editor: &TargetEditor,
    query: &str,
    state: &Value,
) {
    let Fixed {
        db,
        catalogs,
        loaded,
        cores,
    } = *fixed;
    let target = target_view(editor, catalogs);
    let (has_save, world_name, pal_count, included) = match loaded {
        Some(world) => {
            let folder = world.world_folder.to_string_lossy();
            let tree = fresh_tree(
                Some(&world.contents),
                Some(folder.as_ref()),
                &remembered.filters,
            );
            (
                true,
                world.world_name.as_str(),
                world.contents.pals.len(),
                source_pals(Some(&world.contents), &tree, &remembered.filters).len(),
            )
        }
        None => (false, "", 0, 0),
    };
    let shown = solve::view(
        db,
        remembered,
        &SolveInputs {
            has_save,
            world_name,
            pal_count,
            included,
            target_summary: &target.summary,
            target_valid: target.is_valid,
            running: false,
            cores,
        },
        query,
    );
    assert_eq!(shown.save_summary, state["save"].as_str().unwrap());
    assert_eq!(shown.target_summary, state["target"].as_str().unwrap());
    assert_eq!(shown.readiness, state["readiness"].as_str().unwrap());
    assert_eq!(shown.settings_help, state["help"].as_str().unwrap());
    assert_eq!(shown.settings_valid, state["valid"].as_bool().unwrap());
    assert_eq!(shown.time_assumption, state["time"].as_str().unwrap());
    assert_eq!(shown.surgery_help, state["surgeryHelp"].as_str().unwrap());
    assert_eq!(
        shown.surgery_status,
        state["surgeryStatus"].as_str().unwrap()
    );
    assert_eq!(shown.can_run, state["canRun"].as_bool().unwrap());
    assert_eq!(shown.can_edit, state["canEdit"].as_bool().unwrap());
    assert_eq!(
        remembered.solver.max_breeding_steps,
        state["breeding"].as_str().unwrap()
    );
    assert_eq!(
        remembered.solver.max_solver_iterations,
        state["iterations"].as_str().unwrap()
    );
    assert_eq!(
        remembered.surgery.max_gold_cost_text,
        state["gold"].as_str().unwrap()
    );
    let rows = state["rows"].as_array().unwrap();
    assert_eq!(
        shown.surgery_rows.len(),
        rows.len(),
        "{}",
        shown.surgery_status
    );
    for (row, dumped) in shown.surgery_rows.iter().zip(rows) {
        assert_eq!(row.name, dumped[0].as_str().unwrap());
        assert_eq!(row.detail, dumped[1].as_str().unwrap(), "{}", row.name);
        assert_eq!(row.allowed, dumped[2].as_bool().unwrap(), "{}", row.name);
    }
}

fn first_world(root: &Path) -> String {
    let mut stack = vec![root.to_path_buf()];
    let mut found = Vec::new();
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
    found.into_iter().next().expect("a made-up world")
}
