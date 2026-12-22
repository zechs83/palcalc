//! Checks the Breeding Dashboard workspace ([`palcalc_app::dashboard`]) against the C#
//! Avalonia app's Target Pals list, Reset All Settings, and Start here next time
//! (through `rust/parity/PalCalc.AppParityDump dashboard`). Cards, labels, New, select,
//! delete, restore with nothing selected, Reset keep/drop, and Start here are compared
//! after every step. The search itself is not run here.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::Path;

use common::{Rng, app_dump, skip};
use palcalc_app::dashboard::{
    EMPTY_MESSAGE, EMPTY_TITLE, RESET_MESSAGE, RESET_TITLE, TargetPals, card_view,
    reset_all_settings,
};
use palcalc_app::filters::{fresh_tree, source_pals, summary as filters_summary};
use palcalc_app::load_save::summary as load_summary;
use palcalc_app::navigation::{self, DASHBOARD_TAB, NavState};
use palcalc_app::remembered::{Remembered, SavedTarget, TargetGender};
use palcalc_app::results::format_results_header;
use palcalc_app::saves::load_save;
use palcalc_app::target::{Catalogs, TargetEditor};
use palcalc_data::{GameData, Gender};
use palcalc_savegame::LoadedWorld;
use serde_json::{Value, json};

struct Screen<'a> {
    db: &'a GameData,
    catalogs: Catalogs,
    remembered: Remembered,
    editor: TargetEditor,
    list: TargetPals,
    world: Option<LoadedWorld>,
    tree: Vec<palcalc_app::filters::GuildNode>,
    tab: usize,
}

impl Screen<'_> {
    fn apply(&mut self, step: &Value) {
        match step["op"].as_str().unwrap() {
            "pickSpecies" => {
                let n = self.catalogs.species.len();
                if n > 0 {
                    let i = step["i"].as_u64().unwrap() as usize % n;
                    self.editor.pick_species(&self.catalogs, i);
                    self.list
                        .editor_changed(self.db, &self.editor, &self.catalogs);
                }
            }
            "iv" => {
                let which = step["which"].as_u64().unwrap() as usize;
                self.editor
                    .set_iv(which, step["text"].as_str().unwrap_or(""));
                self.list
                    .editor_changed(self.db, &self.editor, &self.catalogs);
            }
            "gender" => {
                let gender = match step["g"].as_str().unwrap_or("Any") {
                    "Male" => Gender::Male,
                    "Female" => Gender::Female,
                    _ => Gender::Wildcard,
                };
                self.editor.set_gender(gender);
                self.list
                    .editor_changed(self.db, &self.editor, &self.catalogs);
            }
            "clearSpecies" => {
                self.editor.clear_species();
                self.list
                    .editor_changed(self.db, &self.editor, &self.catalogs);
            }
            "resetTarget" => {
                self.editor.reset();
                self.list
                    .editor_changed(self.db, &self.editor, &self.catalogs);
            }
            "new" => {
                self.list
                    .new_target(self.db, &mut self.editor, &self.catalogs);
            }
            "select" => {
                let i = step["i"].as_u64().unwrap() as usize;
                self.list
                    .select(self.db, i, &mut self.editor, &self.catalogs);
            }
            "delete" => {
                let i = step["i"].as_u64().unwrap() as usize;
                self.list.delete(i, &mut self.editor, &self.catalogs);
            }
            "reset" => {
                reset_all_settings(self.db, &mut self.remembered);
                if let Some(world) = &self.world {
                    self.tree = fresh_tree(
                        Some(&world.contents),
                        Some(world.world_folder.to_string_lossy().as_ref()),
                        &self.remembered.filters,
                    );
                }
            }
            "startHere" => {
                self.remembered.start_on_dashboard = step["on"].as_bool().unwrap_or(false);
            }
            "game" => {
                self.remembered.game.set_text(
                    palcalc_app::remembered::GameBox::BreedingSeconds,
                    step["text"].as_str().unwrap_or(""),
                );
            }
            "wild" => {
                self.remembered.solver.max_wild_pals =
                    step["text"].as_str().unwrap_or("").to_owned();
            }
            "gold" => {
                self.remembered
                    .surgery
                    .set_max_gold_cost(step["text"].as_str().unwrap_or(""));
            }
            "tab" => {
                self.tab = step["i"].as_u64().unwrap() as usize;
            }
            other => panic!("unknown op {other}"),
        }
        self.remembered.targets = self.list.saved_targets();
    }

    fn state(&self) -> Value {
        let world = self.world.as_ref().map(|w| &w.contents);
        let included = source_pals(world, &self.tree, &self.remembered.filters).len();
        let save_label = self
            .world
            .as_ref()
            .map(|w| load_summary(w).save_panel_label)
            .unwrap_or_default();
        let cards: Vec<Value> = self
            .list
            .cards
            .iter()
            .enumerate()
            .map(|(i, card)| {
                let view = card_view(self.db, card, self.list.selected == Some(i));
                json!({
                    "species": view.species_name,
                    "passives": view.passives_summary,
                    "initials": view.initials,
                    "selected": view.selected,
                })
            })
            .collect();
        let nav = navigation::buttons(&NavState {
            show_other_tabs: self.world.is_some(),
            selected_tab: self.tab,
            ..NavState::default()
        });
        json!({
            "hasSave": self.world.is_some(),
            "saveLabel": save_label,
            "startHere": self.remembered.start_on_dashboard,
            "showReset": nav.show_reset,
            "canReset": true,
            "gameBreeding": self.remembered.game.texts[0],
            "gameFarms": self.remembered.game.multiple_breeding_farms,
            "maxWild": self.remembered.solver.max_wild_pals,
            "maxBreeding": self.remembered.solver.max_breeding_steps,
            "gold": self.remembered.surgery.max_gold_cost_text,
            "reversers": self.remembered.surgery.use_gender_reversers,
            "hasSpecies": self.editor.species.is_some(),
            "species": self.editor.species.and_then(|p| {
                self.catalogs.species_index(p).map(|i| self.catalogs.species[i].name.clone())
            }).unwrap_or_default(),
            "selected": self.list.selected.map(|i| i as i64).unwrap_or(-1),
            "resultsHeader": format_results_header(0),
            "filtersSummary": filters_summary(world, included).included,
            "presetCount": self.remembered.presets.len(),
            "cards": cards,
        })
    }
}

fn first_world(root: &Path) -> String {
    let db = GameData::embedded();
    let mut loaded = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else if e.file_name() == "Level.sav" {
                let folder = dir.to_str().unwrap().to_owned();
                if load_save(&folder, "", db).is_ok() {
                    loaded.push(folder);
                }
            }
        }
    }
    loaded.sort();
    loaded
        .into_iter()
        .next()
        .expect("a made-up world that loads")
}

fn lamball(catalogs: &Catalogs) -> usize {
    catalogs
        .species
        .iter()
        .position(|s| s.name == "Lamball")
        .expect("Lamball")
}

fn cattiva(catalogs: &Catalogs) -> usize {
    catalogs
        .species
        .iter()
        .position(|s| s.name == "Cattiva")
        .expect("Cattiva")
}

#[test]
fn dashboard_matches_csharp() {
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let catalogs = Catalogs::new(db);
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("dashboard-parity");
    let _ = std::fs::remove_dir_all(&root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let world = first_world(&root);
    let lamb = lamball(&catalogs);
    let cat = cattiva(&catalogs);

    let mut cases = vec![
        json!({
            "restore": [
                {"id": "keep-lamb", "species": lamb},
                {"id": "keep-cat", "species": cat},
            ],
            "steps": [
                {"op": "select", "i": 0},
                {"op": "iv", "which": 0, "text": "70"},
                {"op": "new"},
                {"op": "pickSpecies", "i": cat},
                {"op": "select", "i": 0},
                {"op": "delete", "i": 1},
                {"op": "startHere", "on": true},
                {"op": "game", "text": "45"},
                {"op": "wild", "text": "4"},
                {"op": "gold", "text": "100"},
                {"op": "reset"},
                {"op": "tab", "i": 3},
                {"op": "tab", "i": 4},
            ]
        }),
        json!({
            "world": world,
            "steps": [
                {"op": "pickSpecies", "i": lamb},
                {"op": "gender", "g": "Male"},
                {"op": "new"},
                {"op": "pickSpecies", "i": cat},
                {"op": "clearSpecies"},
                {"op": "resetTarget"},
                {"op": "select", "i": 0},
                {"op": "delete", "i": 0},
            ]
        }),
    ];

    let mut rng = Rng(0x5E1D_A5B0);
    for _ in 0..20 {
        let mut steps = Vec::new();
        for _ in 0..12 {
            steps.push(match rng.below(10) {
                0 => json!({"op": "pickSpecies", "i": rng.below(catalogs.species.len())}),
                1 => json!({"op": "new"}),
                2 => json!({"op": "select", "i": rng.below(4)}),
                3 => json!({"op": "delete", "i": rng.below(4)}),
                4 => json!({"op": "iv", "which": rng.below(3), "text": if rng.chance(20) { "nope" } else { "40" }}),
                5 => {
                    let g = ["Any", "Male", "Female"][rng.below(3)];
                    json!({"op": "gender", "g": g})
                }
                6 => json!({"op": "clearSpecies"}),
                7 => json!({"op": "resetTarget"}),
                8 => json!({"op": "startHere", "on": rng.chance(50)}),
                _ => json!({"op": "reset"}),
            });
        }
        cases.push(json!({ "steps": steps }));
    }

    let dumped = app_dump("dashboard", "dashboard", &cases, &root);
    assert_eq!(dumped.len(), cases.len());
    for (case, dump) in cases.iter().zip(dumped) {
        assert_eq!(dump["emptyTitle"], EMPTY_TITLE);
        assert_eq!(dump["emptyMessage"], EMPTY_MESSAGE);
        assert_eq!(dump["resetTitle"], RESET_TITLE);
        assert_eq!(dump["resetMessage"], RESET_MESSAGE);

        let mut screen = Screen {
            db,
            catalogs: Catalogs::new(db),
            remembered: Remembered::new(db),
            editor: TargetEditor::default(),
            list: TargetPals::default(),
            world: None,
            tree: Vec::new(),
            tab: DASHBOARD_TAB,
        };
        if let Some(folder) = case["world"].as_str() {
            let loaded = load_save(folder, "", db).unwrap();
            screen.tree = fresh_tree(
                Some(&loaded.contents),
                Some(loaded.world_folder.to_string_lossy().as_ref()),
                &screen.remembered.filters,
            );
            screen.world = Some(loaded);
        }
        if let Some(restore) = case["restore"].as_array() {
            let saved: Vec<SavedTarget> = restore
                .iter()
                .map(|item| {
                    let i = item["species"].as_u64().unwrap() as usize % catalogs.species.len();
                    SavedTarget {
                        id: item["id"].as_str().unwrap().to_owned(),
                        pal: catalogs.species[i].pal,
                        gender: TargetGender::Any,
                        required: vec![],
                        optional: vec![],
                        attacks: vec![],
                        iv_hp: 0,
                        iv_attack: 0,
                        iv_defense: 0,
                    }
                })
                .collect();
            screen.list = TargetPals::restore(db, &saved);
            screen.remembered.targets = screen.list.saved_targets();
        }

        let states = dump["states"].as_array().unwrap();
        let mut ours = vec![screen.state()];
        if let Some(steps) = case["steps"].as_array() {
            for step in steps {
                screen.apply(step);
                ours.push(screen.state());
            }
        }
        assert_eq!(ours.len(), states.len(), "state count");
        for (i, (got, want)) in ours.iter().zip(states).enumerate() {
            assert_eq!(got, want, "case {case} state {i}");
        }
    }
}
