//! Checks what the Filters screen shows ([`palcalc_app::filters`]) against the C# Avalonia
//! app's `FiltersViewModel` and Next button (through `rust/parity/PalCalc.AppParityDump
//! filters`). Each case loads a world, then clicks guilds, players, containers, and Pals,
//! types in the searches and the "Max wild pals" box, presses Select all / Clear / Reset
//! to defaults, loads other worlds, and puts back remembered checks; after every step
//! both sides must show the same guild tree, counts, summary lines, checklist lines,
//! allowed Pals, source Pals, Next button, and remembered checks.
//!
//! Worlds: random made-up ones (two per case, so loading the other one and coming back
//! tests the checks remembered per world), the made-up world folders from
//! palcalc-savegame's tests, and with `PALCALC_TEST_SAVES=<folder>` the first few real
//! worlds.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::random_world::{random_world, world_json};
use common::{Rng, app_dump, skip};
use palcalc_app::files::WorldPlayerSelection;
use palcalc_app::filters::*;
use palcalc_app::load_save::summary as load_summary;
use palcalc_app::navigation::{self, FILTERS_TAB, NavState};
use palcalc_app::remembered::{CONTAINER_KEYS, FilterChoices, Remembered, SolverBoxes};
use palcalc_app::saves::{home_folder, load_save, normalize_save_path};
use palcalc_app::search::{processor_count, read_limits};
use palcalc_data::GameData;
use palcalc_savegame::WorldContents;
use serde_json::{Value, json};

/// The Filters screen as the Rust app keeps it.
struct Screen<'a> {
    db: &'a GameData,
    home: String,
    /// Loads come from `made_worlds` instead of folders.
    made: bool,
    made_worlds: &'a BTreeMap<String, WorldContents>,
    choices: FilterChoices,
    solver: SolverBoxes,
    world: Option<(String, WorldContents)>,
    tree: Vec<GuildNode>,
    queries: [String; 2],
    show_other_tabs: bool,
    tab: usize,
}

impl Screen<'_> {
    fn world(&self) -> Option<&WorldContents> {
        self.world.as_ref().map(|(_, w)| w)
    }

    fn folder(&self) -> Option<&str> {
        self.world.as_ref().map(|(f, _)| f.as_str())
    }

    fn load(&mut self, input: &str) {
        // Loading clears what was there before the new read lands.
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
        self.tree = fresh_tree(self.world(), self.folder(), &self.choices);
        self.show_other_tabs = self.world.is_some();
        self.tab = navigation::allowed_tab(self.tab, self.show_other_tabs);
    }

    fn list(&mut self, which: &str) -> (&mut Vec<(palcalc_data::PalIdx, bool)>, bool) {
        if which == "wild" {
            (&mut self.choices.wild_pals, true)
        } else {
            (&mut self.choices.bred_pals, false)
        }
    }

    fn tree_edited(&mut self) {
        let folder = self.folder().map(str::to_owned);
        remember_checked(&mut self.choices, folder.as_deref(), &self.tree);
    }

    fn apply(&mut self, step: &Value) {
        let n = |k: &str| step[k].as_u64().unwrap() as usize;
        match step["op"].as_str().unwrap() {
            "player" => {
                if self.tree.is_empty() {
                    return;
                }
                let len = self.tree.len();
                let guild = &mut self.tree[n("g") % len];
                let count = guild.players.len();
                let player = &mut guild.players[n("p") % count];
                player.checked = !player.checked;
                self.tree_edited();
            }
            "guild" => {
                if self.tree.is_empty() {
                    return;
                }
                let len = self.tree.len();
                self.tree[n("g") % len].click();
                self.tree_edited();
            }
            "container" => {
                let key = step["key"].as_str().unwrap();
                let on = self
                    .choices
                    .containers
                    .iter()
                    .find(|(k, _)| *k == key)
                    .unwrap()
                    .1;
                set_container(&mut self.choices, key, !on);
            }
            "query" => {
                let i = usize::from(step["list"] != "wild");
                self.queries[i] = step["text"].as_str().unwrap().to_owned();
            }
            "pal" => {
                let (list, _) = self.list(step["list"].as_str().unwrap());
                let len = list.len();
                let entry = &mut list[n("i") % len];
                entry.1 = !entry.1;
            }
            "bulk" => {
                let what = match step["what"].as_str().unwrap() {
                    "all" => Bulk::SelectAll,
                    "clear" => Bulk::Clear,
                    _ => Bulk::ResetToDefaults,
                };
                let db = self.db;
                let (list, wild) = self.list(step["list"].as_str().unwrap());
                bulk(db, list, wild, what);
            }
            "maxWild" => self.solver.max_wild_pals = step["text"].as_str().unwrap().to_owned(),
            "load" => self.load(step["world"].as_str().unwrap()),
            "reset" => {
                reset_to_defaults(self.db, &mut self.choices);
                self.tree = fresh_tree(self.world(), self.folder(), &self.choices);
            }
            "restore" => {
                self.restore(&step["list"]);
            }
            other => panic!("unknown step {other}"),
        }
    }

    fn restore(&mut self, list: &Value) {
        let list: Vec<Option<WorldPlayerSelection>> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                Some(WorldPlayerSelection {
                    world_folder: item["worldFolder"].as_str().map(str::to_owned),
                    player_ids: Some(
                        item["playerIds"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|id| id.as_str().map(str::to_owned))
                            .collect(),
                    ),
                })
            })
            .collect();
        self.choices.restore_players_by_world(Some(&list));
        // A loaded world with nothing checked picks up the boxes just put back.
        if self.world.is_some() && checked_ids(&self.tree).is_empty() {
            self.tree = fresh_tree(self.world(), self.folder(), &self.choices);
        }
    }

    fn state(&self) -> Value {
        let world = self.world();
        let sources = source_pals(world, &self.tree, &self.choices);
        let s = summary(world, sources.len());
        let filter = selection(&self.tree, &self.choices);
        let mut out = json!({
            "hasSave": world.is_some(),
            "summary": s.included,
            "playerHelp": s.player_help,
            "guilds": self.tree.iter().map(|g| json!({
                "label": g.label,
                "id": g.id,
                "state": g.state(),
                "players": g.players.iter().map(|p| json!([p.label, p.id, p.checked])).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "containers": container_rows(world, &filter, &self.choices).iter().map(|c| json!([c.key, c.label, c.hint, c.count_label, c.included])).collect::<Vec<_>>(),
            "sources": sources,
        });
        for (i, (name, list, wild)) in [
            ("wild", &self.choices.wild_pals, true),
            ("bred", &self.choices.bred_pals, false),
        ]
        .into_iter()
        .enumerate()
        {
            let options = allow_options(self.db, list, wild);
            let shown: Vec<usize> = (0..options.len())
                .filter(|&k| options[k].matches(&self.queries[i]))
                .collect();
            let allowed = list.iter().filter(|(_, on)| *on).count();
            out[name] = json!({
                "status": allow_status(wild, allowed, list.len(), shown.len()),
                "shown": if shown.len() == list.len() { Value::Null } else { json!(shown) },
                "off": (0..list.len()).filter(|&k| !list[k].1).collect::<Vec<_>>(),
            });
        }
        let max_wild = read_limits(&self.solver, processor_count())
            .ok()
            .map(|l| l.max_wild_pals);
        let wild_allowed = self.choices.wild_pals.iter().filter(|(_, on)| *on).count();
        let nav = NavState {
            show_other_tabs: self.show_other_tabs,
            selected_tab: self.tab,
            has_sources: has_usable_sources(&self.tree, sources.len(), max_wild, wild_allowed),
            ..NavState::default()
        };
        let b = navigation::buttons(&nav);
        out["next"] = json!([b.show_next, b.next_ready, b.next_label]);
        out["playersByWorld"] = json!(
            self.choices
                .players_by_world
                .iter()
                .map(|w| json!({ "worldFolder": w.world_folder, "playerIds": w.player_ids }))
                .collect::<Vec<_>>()
        );
        out
    }
}

/// `made`: the case's made-up worlds by name (the same ones it sends C# as JSON).
fn run_rust(c: &Value, made: &BTreeMap<String, WorldContents>, db: &GameData, home: &str) -> Value {
    let r = Remembered::new(db);
    let mut screen = Screen {
        db,
        home: home.to_owned(),
        made: c.get("made").is_some(),
        made_worlds: made,
        choices: r.filters,
        solver: r.solver,
        world: None,
        tree: Vec::new(),
        queries: [String::new(), String::new()],
        show_other_tabs: false,
        tab: 0,
    };
    if c["restore"].is_array() {
        screen.restore(&c["restore"]);
    }
    screen.load(c["world"].as_str().unwrap());
    screen.tab = navigation::allowed_tab(FILTERS_TAB, screen.show_other_tabs);
    let mut states = vec![screen.state()];
    for step in c["steps"].as_array().unwrap() {
        screen.apply(step);
        states.push(screen.state());
    }
    json!({ "states": states })
}

const QUERIES: [&str; 12] = [
    "", "  ", "lamb", "#1", "1", "12.1", "#", "gold", "Flower", "chicken", "ZZZ", " Anubis ",
];
const MAX_WILD: [&str; 6] = ["0", "1", "", "x", "15", "16"];

fn random_step(rng: &mut Rng, worlds: &[String]) -> Value {
    let list = *rng.pick(&["wild", "bred"]);
    match rng.below(20) {
        0..=5 => json!({ "op": "player", "g": rng.below(8), "p": rng.below(8) }),
        6..=8 => json!({ "op": "guild", "g": rng.below(8) }),
        9 | 10 => json!({ "op": "container", "key": rng.pick(&CONTAINER_KEYS) }),
        11 => json!({ "op": "query", "list": list, "text": rng.pick(&QUERIES) }),
        12 => json!({ "op": "pal", "list": list, "i": rng.below(400) }),
        13 => json!({ "op": "bulk", "list": list, "what": rng.pick(&["all", "clear", "reset"]) }),
        14 | 15 => json!({ "op": "maxWild", "text": rng.pick(&MAX_WILD) }),
        16 | 17 => json!({ "op": "load", "world": rng.pick(worlds) }),
        18 => json!({ "op": "reset" }),
        _ => {
            let folder = rng.pick(worlds).clone();
            json!({ "op": "restore", "list": [
                { "worldFolder": folder, "playerIds": ["p-0", "P-1", "", "p-3"] },
                { "worldFolder": "", "playerIds": ["p-2"] },
            ] })
        }
    }
}

/// `made[i]`: case `i`'s made-up worlds (empty for a case that loads folders).
fn compare(name: &str, cases: &[Value], made: &[BTreeMap<String, WorldContents>]) -> usize {
    let db = GameData::embedded();
    let home = home_folder();
    let csharp = app_dump(
        "filters",
        name,
        cases,
        Path::new(env!("CARGO_MANIFEST_DIR")),
    );
    let mut states = 0;
    for (i, (c, cs)) in cases.iter().zip(&csharp).enumerate() {
        if c.get("options").is_some() {
            for (name, wild) in [("wild", true), ("bred", false)] {
                let list = if wild {
                    &Remembered::new(db).filters.wild_pals
                } else {
                    &Remembered::new(db).filters.bred_pals
                };
                let rust: Vec<Value> = allow_options(db, list, wild)
                    .iter()
                    .map(|o| json!([o.display, o.detail]))
                    .collect();
                assert_eq!(json!(rust), cs[name], "{name} checklist entries");
            }
            continue;
        }
        let rust = run_rust(c, &made[i], db, &home);
        let (r, cs) = (
            rust["states"].as_array().unwrap(),
            cs["states"].as_array().unwrap(),
        );
        assert_eq!(r.len(), cs.len());
        for (k, (a, b)) in r.iter().zip(cs).enumerate() {
            let what = if k == 0 {
                "after loading".to_owned()
            } else {
                format!("after step {} ({})", k - 1, c["steps"][k - 1])
            };
            for key in b.as_object().unwrap().keys() {
                assert_eq!(a[key], b[key], "case {i} ({}): {key} {what}", c["world"]);
            }
            assert_eq!(a, b, "case {i}: {what}");
            states += 1;
        }
    }
    states
}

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

#[test]
fn filters_match_csharp() {
    if skip() {
        return;
    }
    let mut rng = Rng(0x5B_F117);
    let mut cases = vec![json!({ "options": true })];
    let mut made_worlds = vec![BTreeMap::new()];

    // Random worlds, two per case.
    for n in 0..150 {
        let names = [format!("w{n}a"), format!("w{n}b")];
        let worlds: BTreeMap<String, WorldContents> = names
            .iter()
            .map(|k| (k.clone(), random_world(&mut rng)))
            .collect();
        let made: serde_json::Map<String, Value> = worlds
            .iter()
            .map(|(k, w)| (k.clone(), world_json(w)))
            .collect();
        made_worlds.push(worlds);
        let mut folders: Vec<String> = names.iter().map(|k| format!("/made/{k}")).collect();
        folders.push("/made/missing".into());
        let restore = if rng.chance(30) {
            json!([{ "worldFolder": folders[0], "playerIds": ["p-0", "p-1"] }])
        } else {
            Value::Null
        };
        let steps: Vec<Value> = (0..rng.below(25))
            .map(|_| random_step(&mut rng, &folders))
            .collect();
        cases
            .push(json!({ "world": folders[0], "made": made, "restore": restore, "steps": steps }));
    }

    // The made-up world folders, loaded by both apps.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("filters-worlds");
    let _ = std::fs::remove_dir_all(&root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let folders: Vec<String> = world_folders(&root)
        .into_iter()
        .map(|p| p.to_str().unwrap().to_owned())
        .collect();
    for folder in &folders {
        let steps: Vec<Value> = (0..12).map(|_| random_step(&mut rng, &folders)).collect();
        cases.push(json!({ "world": folder, "restore": null, "steps": steps }));
        made_worlds.push(BTreeMap::new());
    }

    let states = compare("made-up", &cases, &made_worlds);
    eprintln!(
        "{} cases, {states} screen states shown the same",
        cases.len()
    );
    assert!(states > 1000);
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
    let mut rng = Rng(0x5B_F118);
    let folders: Vec<String> = world_folders(Path::new(&folder))
        .into_iter()
        .take(3)
        .map(|p| p.to_str().unwrap().to_owned())
        .collect();
    let cases: Vec<Value> = folders
        .iter()
        .map(|f| {
            let steps: Vec<Value> = (0..15).map(|_| random_step(&mut rng, &folders)).collect();
            json!({ "world": f, "restore": null, "steps": steps })
        })
        .collect();
    let made = vec![BTreeMap::new(); cases.len()];
    let states = compare("real", &cases, &made);
    eprintln!(
        "{} real worlds, {states} screen states shown the same",
        cases.len()
    );
}
