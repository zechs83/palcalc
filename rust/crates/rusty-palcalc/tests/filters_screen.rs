//! Drives the window without a screen and checks what the Filters tab and the tab bar show
//! after each step: the guild and player boxes after a load (all checked at first), a
//! real mouse click on a guild's box, a player's box leaving its guild partly checked,
//! containers, the wild and bred checklists (search, a Pal's box, Clear, Reset to
//! defaults), the Next button, and every choice coming back after Reload and after a
//! restart (from `data/settings.json`, written half a second after the last change).
//!
//! The words and rules are locked by palcalc-app's
//! `tests/filters_parity.rs`; this checks that the window shows them and that clicks reach
//! them. The world is the made-up one from palcalc-savegame's tests with the most
//! players, then the most Pals, then the first path, so Linux and Windows load the same
//! folder.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in
//! order.

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use palcalc_app::saves::load_save;
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background, Options, SAVE_DELAY};
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{Filters, LoadSave, Nav, TreeRowItem};
use slint::{ComponentHandle, Model};

/// The made-up world with the most players, then the most Pals, then the first path
/// (its folder). `full` and `split` both have five players; picking by walk order
/// loaded `full` on Linux and `split` on Windows.
fn world(root: &Path) -> String {
    let _ = std::fs::remove_dir_all(root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let db = GameData::embedded();
    let mut loaded = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else if e.file_name() == "Level.sav" {
                let folder = dir.to_str().unwrap().to_owned();
                if let Ok(w) = load_save(&folder, "", db) {
                    loaded.push((w.contents.players.len(), w.contents.pals.len(), folder));
                }
            }
        }
    }
    loaded.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    loaded
        .into_iter()
        .next()
        .expect("a made-up world that loads")
        .2
}

/// The included count at the start of a Filters summary line.
fn included_count(summary: &str) -> usize {
    summary
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("summary should start with a count: {summary}"))
}

fn open(data: &Path, screen: &Screen) -> App {
    let app = App::new(Options {
        data_folder: data.to_path_buf(),
        home: String::new(),
        detect: Arc::new(Vec::new),
        pick: Arc::new(|| None),
        pick_csv: Arc::new(|| None),
        pick_crash_log: Arc::new(|| None),
        background: Background::Inline,
        save_delay: SAVE_DELAY,
    })
    .unwrap();
    app.ui.show().unwrap();
    screen.advance(100);
    app
}

fn tree(app: &App) -> Vec<TreeRowItem> {
    app.ui.global::<Filters>().get_tree().iter().collect()
}

fn checked(app: &App) -> Vec<String> {
    tree(app)
        .iter()
        .filter(|r| r.player >= 0 && r.state == 1)
        .map(|r| r.label.to_string())
        .collect()
}

fn wild_names(app: &App) -> Vec<(String, bool)> {
    app.ui
        .global::<Filters>()
        .get_wild_pals()
        .iter()
        .map(|p| (p.display.to_string(), p.allowed))
        .collect()
}

#[test]
fn filters_tab() {
    let root: PathBuf = Path::new(env!("CARGO_TARGET_TMPDIR")).join("filters-screen");
    let folder = world(&root.join("worlds"));
    let data = root.join("data");
    // A run that failed leaves its settings behind; start without them.
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);

    let app = open(&data, &screen);
    let (ls, nav, f) = (
        app.ui.global::<LoadSave>(),
        app.ui.global::<Nav>(),
        app.ui.global::<Filters>(),
    );
    assert_eq!(
        f.get_summary(),
        "Load a save to choose which pals the solver may use."
    );
    app.load_path(&folder);
    assert!(ls.get_has_save(), "{}", ls.get_error());
    nav.invoke_next();
    assert_eq!(nav.get_current_tab(), 1);

    // Every guild and player box starts checked, so a newly loaded save includes
    // every player. Global Palbox Pals also count when that container is on.
    let rows = tree(&app);
    assert!(rows.len() >= 3, "a guild with players: {rows:?}");
    assert!(rows.iter().all(|r| r.state == 1));
    let included_before = included_count(&f.get_summary());
    assert_eq!(nav.get_next_label(), "Next: Target");
    assert!(nav.get_next_ready());

    // A real click on the first guild's box (the top of the guild list) unchecks its
    // players. The box sits a bit higher or lower depending on the system's fonts, so
    // we try a short strip at the guild checkbox column (players are indented further right).
    screen.advance(100);
    let mut clicked = false;
    for y in (240..=310).step_by(2) {
        screen.click(47.0, y as f32);
        screen.advance(50);
        if tree(&app)[0].state == 0 {
            clicked = true;
            break;
        }
    }
    let rows = tree(&app);
    assert!(clicked, "the click reached the guild's box: {rows:?}");
    assert_eq!(
        rows[0].state, 0,
        "the click reached the guild's box: {rows:?}"
    );
    let first_guild: Vec<&TreeRowItem> = rows.iter().filter(|r| r.guild == 0).collect();
    assert!(first_guild.iter().all(|r| r.state == 0));
    // Wild pals start at 1, so Next stays ready even if this click dropped owned Pals.
    assert_eq!(nav.get_next_label(), "Next: Target");
    assert!(nav.get_next_ready());
    let summary = f.get_summary();
    assert!(
        included_count(&summary) < included_before,
        "unchecking the guild should include fewer Pals: {summary}"
    );

    // Check the guild again, then a player's box leaves it partly checked.
    f.invoke_tree_clicked(0, -1);
    assert_eq!(tree(&app)[0].state, 1);
    let rows = tree(&app);
    let player = rows.iter().find(|r| r.guild == 0 && r.player >= 0).unwrap();
    f.invoke_tree_clicked(0, player.player);
    if first_guild.len() > 2 {
        assert_eq!(tree(&app)[0].state, 2);
    } else {
        assert_eq!(tree(&app)[0].state, 0);
    }
    f.invoke_tree_clicked(0, -1);
    assert_eq!(tree(&app)[0].state, 1);
    let kept = checked(&app);

    // Turning Palbox off drops its Pals but keeps showing how many it holds.
    let palbox = f.get_containers().row_data(0).unwrap();
    assert!(palbox.included);
    f.invoke_container_clicked(0);
    assert!(!f.get_containers().row_data(0).unwrap().included);
    assert_eq!(f.get_containers().row_data(0).unwrap().count, palbox.count);

    // The wild checklist: search, a Pal's box, Clear, Reset to defaults.
    let all = wild_names(&app).len();
    assert_eq!(
        f.get_wild_status(),
        format!("{} of {all} wild pals allowed.", all - 2)
    );
    f.invoke_query_edited(true, "ChickenPal_Gold".into());
    let gold = wild_names(&app);
    assert_eq!(gold.len(), 1, "{gold:?}");
    assert!(!gold[0].1, "Gold Chikipi starts off");
    let index = f.get_wild_pals().row_data(0).unwrap().index;
    f.invoke_pal_clicked(true, index);
    assert!(wild_names(&app)[0].1);
    assert_eq!(
        f.get_wild_status(),
        format!(
            "Showing 1 of {all}. {} of {all} wild pals allowed.",
            all - 1
        )
    );
    f.invoke_query_edited(true, "".into());
    f.invoke_bulk(true, 1);
    assert_eq!(
        f.get_wild_status(),
        format!("0 of {all} wild pals allowed.")
    );
    f.invoke_bulk(true, 2);
    assert_eq!(
        f.get_wild_status(),
        format!("{} of {all} wild pals allowed.", all - 2)
    );
    // One bred Pal off, to see it come back after a restart. The changes above are
    // written first, so this click must start its own write.
    screen.advance(u64::try_from(SAVE_DELAY.as_millis()).unwrap() + 100);
    let bred_off = f.get_bred_pals().row_data(5).unwrap();
    f.invoke_pal_clicked(false, bred_off.index);

    // That click is saved on its own once the changes stop.
    screen.advance(u64::try_from(SAVE_DELAY.as_millis()).unwrap() + 100);
    let internal = bred_off.detail.split(" · ").next().unwrap().to_owned();
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data.join("settings.json")).unwrap())
            .unwrap();
    let blocked = find(&file, "bredPals").expect("bredPals in settings.json")["blocked"].clone();
    assert!(
        blocked
            .as_array()
            .is_some_and(|b| b.iter().any(|n| n == internal.as_str())),
        "{internal} in {blocked}"
    );

    // Reload brings the same boxes back.
    ls.invoke_load();
    assert_eq!(checked(&app), kept);
    assert_eq!(nav.get_current_tab(), 1);

    // The settings are written half a second after the last change...
    screen.advance(u64::try_from(SAVE_DELAY.as_millis()).unwrap() + 100);
    let file = std::fs::read_to_string(data.join("settings.json")).unwrap();
    assert!(file.contains("playersByWorld"), "{file}");
    drop(app);

    // ...and a restart shows every choice again once the world loads.
    let app = open(&data, &screen);
    let f = app.ui.global::<Filters>();
    app.load_path(&folder);
    assert_eq!(checked(&app), kept);
    assert!(!f.get_containers().row_data(0).unwrap().included);
    assert!(!f.get_bred_pals().row_data(5).unwrap().allowed);
    assert_eq!(
        f.get_bred_pals().row_data(5).unwrap().display,
        bred_off.display
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// The first value named `key`, anywhere in `v`.
fn find<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    match v {
        serde_json::Value::Object(o) => {
            o.get(key).or_else(|| o.values().find_map(|x| find(x, key)))
        }
        serde_json::Value::Array(a) => a.iter().find_map(|x| find(x, key)),
        _ => None,
    }
}
