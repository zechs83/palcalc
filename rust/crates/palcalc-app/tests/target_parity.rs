//! Checks what the Target screen shows ([`palcalc_app::target`]) against the C# Avalonia
//! app's `TargetSelectionViewModel`, presets, and Next button (through
//! `rust/parity/PalCalc.AppParityDump target`). Each case may load a world and restore
//! presets, then types in the pickers, picks rows, sets IVs, resets, applies and edits
//! presets, and clicks a Filters guild; after every step both sides must show the same
//! form, summary, warnings, presets, and Next button.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::collections::BTreeMap;
use std::path::Path;

use common::random_world::{random_world, world_json};
use common::{Rng, app_dump, skip};
use palcalc_app::filters::{GuildNode, fresh_tree, has_usable_sources, source_pals};
use palcalc_app::load_save::summary as load_summary;
use palcalc_app::navigation::{self, NavState, TARGET_TAB};
use palcalc_app::remembered::{FilterChoices, Preset, Remembered, SolverBoxes, SurgeryChoices};
use palcalc_app::saves::{home_folder, load_save, normalize_save_path};
use palcalc_app::search::{processor_count, read_limits};
use palcalc_app::target::*;
use palcalc_data::{GameData, Gender, PassiveIdx};
use palcalc_savegame::WorldContents;
use serde_json::{Value, json};

struct Screen<'a> {
    db: &'a GameData,
    catalogs: Catalogs,
    home: String,
    made: bool,
    made_worlds: &'a BTreeMap<String, WorldContents>,
    editor: TargetEditor,
    presets: Vec<Preset>,
    filters: FilterChoices,
    solver: SolverBoxes,
    surgery: SurgeryChoices,
    world: Option<(String, WorldContents)>,
    tree: Vec<GuildNode>,
    show_other_tabs: bool,
    tab: usize,
}

impl Screen<'_> {
    fn world(&self) -> Option<&WorldContents> {
        self.world.as_ref().map(|(_, w)| w)
    }

    fn load(&mut self, input: &str) {
        self.world = None;
        self.tree.clear();
        let path = normalize_save_path(Some(input), &self.home);
        self.world = if self.made {
            let name = Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.made_worlds
                .get(&name)
                .map(|w| (path.clone(), w.clone()))
        } else {
            load_save(&path, &self.home, self.db)
                .ok()
                .map(|w| (load_summary(&w).world_folder, w.contents))
        };
        self.tree = fresh_tree(
            self.world(),
            self.world.as_ref().map(|(f, _)| f.as_str()),
            &self.filters,
        );
        self.show_other_tabs = self.world.is_some();
        self.tab = navigation::allowed_tab(self.tab, self.show_other_tabs);
    }

    fn apply(&mut self, step: &Value) {
        let n = |k: &str| step[k].as_u64().unwrap() as usize;
        match step["op"].as_str().unwrap() {
            "species" => self
                .editor
                .species_typed(&self.catalogs, step["text"].as_str().unwrap()),
            "pickSpecies" => {
                if !self.catalogs.species.is_empty() {
                    let i = n("i") % self.catalogs.species.len();
                    self.editor.pick_species(&self.catalogs, i);
                }
            }
            "clearSpecies" => self.editor.clear_species(),
            "gender" => {
                let g = match step["g"].as_str().unwrap() {
                    "Male" => Gender::Male,
                    "Female" => Gender::Female,
                    _ => Gender::Wildcard,
                };
                self.editor.set_gender(g);
            }
            "passive" => self.editor.passive_typed(
                &self.catalogs,
                step["req"].as_bool().unwrap(),
                n("slot") % 4,
                step["text"].as_str().unwrap(),
            ),
            "pickPassive" => {
                if !self.catalogs.passives.is_empty() {
                    self.editor.pick_passive(
                        &self.catalogs,
                        step["req"].as_bool().unwrap(),
                        n("slot") % 4,
                        n("i") % self.catalogs.passives.len(),
                    );
                }
            }
            "attack" => self.editor.attack_typed(
                &self.catalogs,
                n("slot") % 6,
                step["text"].as_str().unwrap(),
            ),
            "pickAttack" => {
                if !self.catalogs.attacks.is_empty() {
                    self.editor.pick_attack(
                        &self.catalogs,
                        n("slot") % 6,
                        n("i") % self.catalogs.attacks.len(),
                    );
                }
            }
            "iv" => self
                .editor
                .set_iv(n("which") % 3, step["text"].as_str().unwrap()),
            "reset" => self.editor.reset(),
            "applyPreset" => {
                if !self.presets.is_empty() {
                    let i = n("i") % self.presets.len();
                    let preset = self.presets[i].clone();
                    self.editor.apply_preset(&self.catalogs, &preset);
                }
            }
            "savePreset" => {
                let name = step["name"].as_str().unwrap();
                if validate_preset_name(&self.presets, name, None).is_empty() {
                    add_preset(
                        &mut self.presets,
                        name,
                        self.editor.required_passives(&self.catalogs),
                        self.editor.optional_passives(&self.catalogs),
                    );
                }
            }
            "renamePreset" => {
                if self.presets.is_empty() {
                    return;
                }
                let i = n("i") % self.presets.len();
                let name = step["name"].as_str().unwrap();
                if validate_preset_name(&self.presets, name, Some(i)).is_empty() {
                    let mut preset = self.presets.remove(i);
                    preset.name = name.trim().to_owned();
                    let at = self
                        .presets
                        .iter()
                        .take_while(|p| {
                            palcalc_app::remembered::culture_compare(&p.name, &preset.name)
                                != std::cmp::Ordering::Greater
                        })
                        .count();
                    self.presets.insert(at, preset);
                }
            }
            "overwritePreset" => {
                if self.presets.is_empty() {
                    return;
                }
                let i = n("i") % self.presets.len();
                self.presets[i].required = self.editor.required_passives(&self.catalogs);
                self.presets[i].optional = self.editor.optional_passives(&self.catalogs);
            }
            "deletePreset" => {
                if self.presets.is_empty() {
                    return;
                }
                let i = n("i") % self.presets.len();
                self.presets.remove(i);
            }
            "guild" => {
                if self.tree.is_empty() {
                    return;
                }
                let len = self.tree.len();
                self.tree[n("g") % len].click();
            }
            "maxWild" => self.solver.max_wild_pals = step["text"].as_str().unwrap().to_owned(),
            "load" => self.load(step["world"].as_str().unwrap()),
            other => panic!("unknown step {other}"),
        }
    }

    fn state(&self) -> Value {
        let v = view(&self.editor, &self.catalogs);
        let av = Availability {
            db: self.db,
            world: self.world(),
            tree: &self.tree,
            filters: &self.filters,
            surgery: &self.surgery,
            solver: &self.solver,
        };
        let passives = available_passives(&av);
        let attacks = available_attacks(&av);
        let slot = |s: &palcalc_app::target::Slot, name: Option<String>| {
            json!([s.query, name.unwrap_or_default()])
        };
        let sources = source_pals(self.world(), &self.tree, &self.filters);
        let max_wild = read_limits(&self.solver, processor_count())
            .ok()
            .map(|l| l.max_wild_pals);
        let wild_allowed = self.filters.wild_pals.iter().filter(|(_, on)| *on).count();
        let nav = NavState {
            show_other_tabs: self.show_other_tabs,
            selected_tab: self.tab,
            has_sources: has_usable_sources(&self.tree, sources.len(), max_wild, wild_allowed),
            target_is_valid: v.is_valid,
            target_has_problem: v.has_problem,
            target_has_pal: v.has_species,
            ..NavState::default()
        };
        let b = navigation::buttons(&nav);
        json!({
            "hasSave": self.world.is_some(),
            "species": v.species_display,
            "speciesQuery": self.editor.species_query,
            "gender": match self.editor.gender {
                Gender::Male => "Male",
                Gender::Female => "Female",
                _ => "Any",
            },
            "required": self.editor.required.iter().map(|s| {
                slot(s, s.selected.map(|i| self.catalogs.passives[i].name.clone()))
            }).collect::<Vec<_>>(),
            "optional": self.editor.optional.iter().map(|s| {
                slot(s, s.selected.map(|i| self.catalogs.passives[i].name.clone()))
            }).collect::<Vec<_>>(),
            "attacks": self.editor.attacks.iter().map(|s| {
                slot(s, s.selected.map(|i| self.catalogs.attacks[i].name.clone()))
            }).collect::<Vec<_>>(),
            "minHp": self.editor.min_hp,
            "minAttack": self.editor.min_attack,
            "minDefense": self.editor.min_defense,
            "passiveMessage": self.editor.passive_message,
            "attackMessage": self.editor.attack_message,
            "readiness": v.readiness,
            "summary": v.summary,
            "validation": v.validation,
            "details": v.details,
            "isValid": v.is_valid,
            "hasSpecies": v.has_species,
            "hpOk": v.hp_ok,
            "attackOk": v.attack_ok,
            "defenseOk": v.defense_ok,
            "hpHint": v.hp_hint,
            "attackHint": v.attack_hint,
            "defenseHint": v.defense_hint,
            "passiveWarnings": self.catalogs.passives.iter().map(|p| {
                passive_warning(self.db, &passives, p.skill).is_some()
            }).collect::<Vec<_>>(),
            "attackWarnings": self.catalogs.attacks.iter().map(|a| {
                attack_warning(self.db, attacks.as_ref(), a.skill).is_some()
            }).collect::<Vec<_>>(),
            "presets": self.presets.iter().map(|p| {
                json!([p.name, preset_summary(self.db, p)])
            }).collect::<Vec<_>>(),
            "next": [b.show_next, b.next_ready, b.next_label],
        })
    }
}

fn catalogs_json(db: &GameData) -> Value {
    let c = Catalogs::new(db);
    json!({
        "species": c.species.iter().map(|s| json!([s.display, s.name, s.dex])).collect::<Vec<_>>(),
        "passives": c.passives.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        "attacks": c.attacks.iter().map(|a| json!([a.name, a.element])).collect::<Vec<_>>(),
    })
}

fn run_rust(c: &Value, made: &BTreeMap<String, WorldContents>, db: &GameData, home: &str) -> Value {
    let r = Remembered::new(db);
    let mut screen = Screen {
        db,
        catalogs: Catalogs::new(db),
        home: home.to_owned(),
        made: c.get("made").is_some(),
        made_worlds: made,
        editor: TargetEditor::default(),
        presets: Vec::new(),
        filters: r.filters,
        solver: r.solver,
        surgery: r.surgery,
        world: None,
        tree: Vec::new(),
        show_other_tabs: false,
        tab: 0,
    };
    if let Some(list) = c.get("presets").and_then(|p| p.as_array()) {
        for item in list {
            let name = item["name"].as_str().unwrap_or("").trim();
            if name.is_empty()
                || screen
                    .presets
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case(name))
            {
                continue;
            }
            let skills = |key: &str| -> Vec<PassiveIdx> {
                item[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|n| {
                        let name = n.as_str()?;
                        db.standard_passives()
                            .find(|&i| db.passive(i).internal_name.eq_ignore_ascii_case(name))
                    })
                    .collect()
            };
            add_preset(
                &mut screen.presets,
                name,
                skills("required"),
                skills("optional"),
            );
        }
    }
    if let Some(world) = c.get("world").and_then(|w| w.as_str()) {
        screen.load(world);
    }
    screen.tab = navigation::allowed_tab(TARGET_TAB, screen.show_other_tabs);
    let mut states = vec![screen.state()];
    if let Some(steps) = c.get("steps").and_then(|s| s.as_array()) {
        for step in steps {
            screen.apply(step);
            states.push(screen.state());
        }
    }
    json!({ "states": states })
}

fn random_step(rng: &mut Rng, catalogs: &Catalogs, worlds: &[String]) -> Value {
    match rng.below(16) {
        0 => json!({ "op": "pickSpecies", "i": rng.below(catalogs.species.len().max(1)) }),
        1 => json!({ "op": "species", "text": rng.pick(&["", "lamb", "Anubis", "#1", "zzzz"]) }),
        2 => json!({ "op": "clearSpecies" }),
        3 => json!({ "op": "gender", "g": rng.pick(&["Any", "Male", "Female"]) }),
        4 => json!({
            "op": "pickPassive",
            "req": rng.chance(50),
            "slot": rng.below(4),
            "i": rng.below(catalogs.passives.len().max(1)),
        }),
        5 => json!({
            "op": "passive",
            "req": rng.chance(50),
            "slot": rng.below(4),
            "text": rng.pick(&["", "swift", "legend", "nope"]),
        }),
        6 => json!({
            "op": "pickAttack",
            "slot": rng.below(6),
            "i": rng.below(catalogs.attacks.len().max(1)),
        }),
        7 => json!({
            "op": "attack",
            "slot": rng.below(6),
            "text": rng.pick(&["", "air", "fire", "zzz"]),
        }),
        8 => json!({
            "op": "iv",
            "which": rng.below(3),
            "text": rng.pick(&["", "0", "50", "100", "101", "x", "-1"]),
        }),
        9 => json!({ "op": "reset" }),
        10 => {
            json!({ "op": "savePreset", "name": rng.pick(&["Workers", "workers", "  ", "Speed"]) })
        }
        11 => json!({ "op": "applyPreset", "i": rng.below(4) }),
        12 => {
            json!({ "op": "renamePreset", "i": rng.below(4), "name": rng.pick(&["A", "Workers", ""]) })
        }
        13 => json!({ "op": "overwritePreset", "i": rng.below(4) }),
        14 => json!({ "op": "guild", "g": rng.below(4) }),
        _ => {
            if worlds.is_empty() {
                json!({ "op": "maxWild", "text": rng.pick(&["0", "1", "3"]) })
            } else {
                json!({ "op": "load", "world": rng.pick(worlds) })
            }
        }
    }
}

fn compare(name: &str, cases: &[Value], made: &[BTreeMap<String, WorldContents>]) -> usize {
    let db = GameData::embedded();
    let home = home_folder();
    let cwd = Path::new(env!("CARGO_MANIFEST_DIR"));
    let csharp = app_dump("target", name, cases, cwd);
    assert_eq!(csharp.len(), cases.len());
    let mut states = 0;
    for (i, case) in cases.iter().enumerate() {
        if case.get("options").is_some() {
            let rust = catalogs_json(db);
            assert_eq!(
                rust["species"], csharp[i]["species"],
                "{name} catalog species"
            );
            assert_eq!(
                rust["passives"], csharp[i]["passives"],
                "{name} catalog passives"
            );
            // C# PalElement's constructor takes `englishName`, which the JSON `Name` never
            // fills, so every attack's ElementName is empty there. Rust reads the name.
            let rust_attacks = rust["attacks"].as_array().unwrap();
            let csharp_attacks = csharp[i]["attacks"].as_array().unwrap();
            assert_eq!(
                rust_attacks.len(),
                csharp_attacks.len(),
                "{name} catalog attacks"
            );
            for (left, right) in rust_attacks.iter().zip(csharp_attacks) {
                assert_eq!(left[0], right[0], "{name} attack name");
                assert_eq!(right[1], "", "{name} C# now reads element names");
                assert!(
                    left[1].as_str().is_some_and(|s| !s.is_empty()),
                    "{name} Rust attack element"
                );
            }
            continue;
        }
        let rust = run_rust(case, &made[i], db, &home);
        let a = rust["states"].as_array().unwrap();
        let b = csharp[i]["states"].as_array().unwrap();
        assert_eq!(a.len(), b.len(), "{name} case {i} state count");
        for (s, (left, right)) in a.iter().zip(b).enumerate() {
            if left != right {
                panic!("{name} case {i} state {s}\nRust: {left}\nC#:   {right}");
            }
            states += 1;
        }
    }
    states
}

#[test]
fn catalogs_match_csharp() {
    if skip() {
        return;
    }
    let cases = vec![json!({ "options": true })];
    compare("options", &cases, &[BTreeMap::new()]);
}

#[test]
fn random_edits_match_csharp() {
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let catalogs = Catalogs::new(db);
    let mut rng = Rng(0x5C_7A46);
    let mut cases = Vec::new();
    let mut made_worlds = Vec::new();

    // Empty window, no save.
    for _ in 0..20 {
        let steps: Vec<Value> = (0..12)
            .map(|_| random_step(&mut rng, &catalogs, &[]))
            .collect();
        cases.push(json!({ "steps": steps }));
        made_worlds.push(BTreeMap::new());
    }

    // Made-up worlds.
    for _ in 0..20 {
        let a = random_world(&mut rng);
        let b = random_world(&mut rng);
        let made = json!({ "one": world_json(&a), "two": world_json(&b) });
        let worlds = vec!["one".into(), "two".into()];
        let steps: Vec<Value> = (0..16)
            .map(|_| random_step(&mut rng, &catalogs, &worlds))
            .collect();
        cases.push(json!({
            "world": "one",
            "made": made,
            "presets": [{ "name": "Seed", "required": [], "optional": [] }],
            "steps": steps,
        }));
        let mut map = BTreeMap::new();
        map.insert("one".into(), a);
        map.insert("two".into(), b);
        made_worlds.push(map);
    }

    let states = compare("random", &cases, &made_worlds);
    eprintln!(
        "{} cases, {states} screen states shown the same",
        cases.len()
    );
    assert!(states > 200);
}
