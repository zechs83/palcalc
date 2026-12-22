//! Checks the Filters rules and the owner names. For each world and each set of Filters
//! choices, the test records which Pals get through, the counts beside each container
//! box, which Pals match by guild and player, and the owner name of every Pal.
//!
//! Worlds: random made-up ones (players, guilds, bases with cages, containers, and Pals
//! pointing at them, with IDs in mixed case, blank, or unknown), the made-up world
//! folders from palcalc-savegame's tests, no world at all, and, with
//! `PALCALC_TEST_SAVES=<folder>`, the first few real worlds there.

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};

use common::Rng;
use common::random_world::{TYPES, id, random_world, world_json};
use palcalc_app::sources::{
    SourceFilter, count_expedition, count_in, format_owner, included_pals, matches_guild_or_player,
};
use palcalc_data::GameData;
use palcalc_savegame::{PalInstance, WorldContents};
use serde_json::{Value, json};

/// Random Filters choices, using the world's own player and guild IDs (in mixed case)
/// most of the time.
fn random_filters(rng: &mut Rng, w: Option<&WorldContents>) -> Vec<SourceFilter> {
    let players: Vec<String> = w.map_or(Vec::new(), |w| {
        w.players.iter().map(|p| p.player_id.clone()).collect()
    });
    let guilds: Vec<String> = w.map_or(Vec::new(), |w| {
        w.guilds.iter().map(|g| g.id.clone()).collect()
    });
    let pick_ids = |rng: &mut Rng, pool: &[String], prefix: &str| -> Vec<String> {
        (0..rng.below(4))
            .map(|_| {
                if !pool.is_empty() && rng.chance(75) {
                    let id = rng.pick(pool).clone();
                    if rng.chance(30) {
                        id.to_uppercase()
                    } else {
                        id
                    }
                } else {
                    id(rng, prefix, 5)
                }
            })
            .collect()
    };
    let mut out = vec![SourceFilter::default()];
    for _ in 0..8 {
        let boxes: Vec<bool> = (0..8).map(|_| rng.chance(75)).collect();
        out.push(SourceFilter {
            include_all_players: rng.chance(20),
            selected_player_ids: pick_ids(rng, &players, "p"),
            fully_selected_guild_ids: pick_ids(rng, &guilds, "g"),
            palbox: boxes[0],
            party: boxes[1],
            base: boxes[2],
            cages: boxes[3],
            dimensional_storage: boxes[4],
            global_storage: boxes[5],
            custom: boxes[6],
            expedition: boxes[7],
        });
    }
    out
}

fn rust_side(w: Option<&WorldContents>, filters: &[SourceFilter]) -> Value {
    let pals: &[PalInstance] = w.map_or(&[], |w| &w.pals);
    json!({
        "owners": pals.iter().map(|p| format_owner(p, w)).collect::<Vec<_>>(),
        "filters": filters.iter().map(|f| json!({
            "included": included_pals(w, f),
            "counts": TYPES.iter().map(|&t| count_in(w, f, t)).collect::<Vec<_>>(),
            "expedition": count_expedition(w, f),
            "guildOrPlayer": pals.iter().map(|p| matches_guild_or_player(w, p, f)).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

/// A world the test reads from a folder, or `None` when it doesn't load.
fn load(folder: &Path, db: &GameData) -> Option<WorldContents> {
    palcalc_savegame::load_world(folder, db)
        .ok()
        .map(|w| w.contents)
}

/// World folders (with a `Level.sav`) under `root`, sorted.
fn world_folders(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if e.file_name() == "Level.sav" {
                out.push(dir.clone());
            }
        }
    }
    out.sort();
    out
}

/// Runs the cases and, for made-up worlds, compares them with the saved answers.
/// Returns (worlds, filters) checked.
fn check(
    name: &str,
    worlds: Vec<(Value, Option<WorldContents>)>,
    rng: &mut Rng,
    save: bool,
) -> (usize, usize) {
    let mut answers = Vec::new();
    let mut checked = (0, 0);
    for (i, (_source, world)) in worlds.iter().enumerate() {
        let filters = random_filters(rng, world.as_ref());
        let rust = rust_side(world.as_ref(), &filters);
        let pals = world.as_ref().map_or(0, |w| w.pals.len());
        assert_eq!(
            rust["owners"].as_array().unwrap().len(),
            pals,
            "{name} {i}: one owner name per Pal"
        );
        answers.push(rust);
        checked.0 += 1;
        checked.1 += filters.len();
    }
    if save {
        common::lock_fixture(&format!("{name}-sources.json"), &json!(answers));
    }
    checked
}

#[test]
fn filters_and_owners_hold() {
    let db = GameData::embedded();
    let mut rng = Rng(0x4B50CE);
    let mut worlds: Vec<(Value, Option<WorldContents>)> = vec![(json!({}), None)];
    for _ in 0..300 {
        let w = random_world(&mut rng);
        worlds.push((json!({ "world": world_json(&w) }), Some(w)));
    }
    // The made-up world folders.
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sources-worlds");
    let _ = std::fs::remove_dir_all(&root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    for folder in world_folders(&root) {
        let w = load(&folder, db);
        worlds.push((json!({ "folder": folder }), w));
    }
    let (w, f) = check("made-up", worlds, &mut rng, true);
    eprintln!("{w} worlds × {f} Filters choices: Pals, counts, and owners");
    assert!(w > 300);
}

#[test]
fn real_worlds_hold() {
    let Some(folder) = std::env::var_os("PALCALC_TEST_SAVES") else {
        eprintln!("PALCALC_TEST_SAVES isn't set: no real worlds to check");
        return;
    };
    let db = GameData::embedded();
    let mut rng = Rng(0x4B5EA1);
    // A few worlds keep the run short.
    let worlds: Vec<(Value, Option<WorldContents>)> = world_folders(Path::new(&folder))
        .into_iter()
        .take(4)
        .map(|f| {
            let w = load(&f, db);
            (json!({ "folder": f }), w)
        })
        .collect();
    let (w, f) = check("real", worlds, &mut rng, false);
    eprintln!("{w} real worlds × {f} Filters choices: Pals, counts, and owners");
}
