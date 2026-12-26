//! Drives the window without a screen and checks the Breeding Dashboard: cards
//! come back with an empty editor, New keeps the card, Reset asks first and keeps Target
//! Pals, the start-here checkbox opens this tab, and Run fills the results table.
//!
//! The card labels and Reset rules are locked by palcalc-app's
//! `tests/dashboard_parity.rs`. This checks that the window shows them and that the
//! callbacks reach them. The world is the made-up one from palcalc-savegame's tests with
//! the most players, then the most Pals, then the first path.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in
//! order.

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use palcalc_app::saved_paths::OLDER_SAVE_NOTE;
use palcalc_app::saves::load_save;
use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background, Options, SAVE_DELAY};
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{Dashboard, Dialog, LoadSave, Nav, Solve, Target};
use slint::{ComponentHandle, Model};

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

fn wait_save(screen: &Screen) {
    screen.advance(u64::try_from(SAVE_DELAY.as_millis()).unwrap() + 100);
}

#[test]
fn dashboard_tab() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dashboard-screen");
    let folder = world(&root.join("worlds"));
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);

    let app = open(&data, &screen);
    app.load_path(&folder);
    let db = GameData::embedded();
    let catalogs = Catalogs::new(db);
    // The made-up world's Pals have no gender, so the solver leaves them out. Two wild
    // parents can still breed the target and fill the results table.
    let species = catalogs
        .species
        .iter()
        .position(|s| s.name == "Lamball")
        .expect("Lamball");

    let nav = app.ui.global::<Nav>();
    let target = app.ui.global::<Target>();
    let dashboard = app.ui.global::<Dashboard>();
    let dialog = app.ui.global::<Dialog>();
    let ls = app.ui.global::<LoadSave>();

    target.invoke_species_picked(species as i32);
    nav.invoke_select_tab(4);
    assert_eq!(nav.get_current_tab(), 4);
    assert!(nav.get_show_reset());
    assert!(!nav.get_show_next());
    assert_eq!(dashboard.get_cards().row_count(), 1);
    assert!(
        !dashboard.get_save_label().is_empty(),
        "the loaded save is named on the left"
    );
    assert_eq!(dashboard.get_empty_title(), "No breeding path yet");
    assert!(!dashboard.get_has_path());

    // New keeps the card and clears the shared editor.
    dashboard.invoke_new_target();
    assert_eq!(dashboard.get_cards().row_count(), 1);
    assert_eq!(target.get_species_query(), "");
    dashboard.invoke_select_card(0);
    assert!(
        !target.get_species_query().is_empty(),
        "clicking the card puts that Pal back in the editor"
    );

    // Reset asks first. Cancel leaves the edited Game Settings alone.
    ls.invoke_game_text_edited(0, "45".into());
    assert_eq!(ls.get_breeding_seconds(), "45");
    nav.invoke_reset();
    assert!(dialog.get_visible());
    assert_eq!(dialog.get_title(), "Reset all settings?");
    assert_eq!(dialog.get_confirm_label(), "Reset settings");
    dialog.invoke_cancel();
    assert!(!dialog.get_visible());
    assert_eq!(ls.get_breeding_seconds(), "45");
    nav.invoke_reset();
    dialog.invoke_confirm();
    assert!(!dialog.get_visible());
    assert_eq!(ls.get_breeding_seconds(), "300");
    assert_eq!(
        dashboard.get_cards().row_count(),
        1,
        "Reset keeps Target Pals"
    );
    assert!(
        !target.get_species_query().is_empty(),
        "Reset leaves the Target editor as it is"
    );

    // The start-here checkbox is a setting. Checking it, then restarting, opens this tab.
    dashboard.invoke_start_here_toggled();
    assert!(dashboard.get_start_here());
    wait_save(&screen);
    drop((nav, target, dashboard, dialog, ls));
    drop(app);

    let app = open(&data, &screen);
    let nav = app.ui.global::<Nav>();
    let target = app.ui.global::<Target>();
    let dashboard = app.ui.global::<Dashboard>();
    assert_eq!(
        nav.get_current_tab(),
        4,
        "the start-here checkbox opens the dashboard"
    );
    assert_eq!(
        dashboard.get_cards().row_count(),
        1,
        "Target Pals come back from targets.json"
    );
    assert_eq!(
        target.get_species_query(),
        "",
        "no card is selected, so the editor starts empty"
    );
    assert!(dashboard.get_start_here());

    // A dashboard Run uses the live editor. Allow two wild parents so the search can
    // breed Lamball even though the made-up owned Pals have no gender.
    dashboard.invoke_select_card(0);
    let solve = app.ui.global::<Solve>();
    solve.invoke_box_edited(1, "2".into());
    solve.invoke_box_edited(3, "1".into());
    assert_eq!(solve.get_wild(), "2");
    assert!(solve.get_can_run(), "{}", solve.get_readiness());
    // The Target editor locked mid-run (a skills tab clicked during a search used to leave
    // it so) unlocks when the search ends.
    target.set_can_edit(false);
    solve.invoke_run();
    assert!(
        target.get_can_edit(),
        "the Target editor unlocks when the search ends"
    );
    let outcome = solve.get_outcome().to_string();
    assert!(
        outcome.starts_with("Found "),
        "a finished search with paths, got: {outcome} ({})",
        solve.get_status()
    );
    assert!(
        dashboard.get_results().row_count() > 0,
        "the results table fills after Run"
    );
    assert_eq!(
        solve.get_owned_hint(),
        "",
        "the fastest path is bred, so there is no already-owned note"
    );
    screen.advance(600);
    assert!(!solve.get_glow(), "and the results are not highlighted");
    assert!(dashboard.get_has_path());
    assert!(
        dashboard.get_tree_cards().row_count() > 0,
        "the selected path is drawn as tree cards"
    );
    assert!(
        dashboard.get_results_header().contains("Result"),
        "{}",
        dashboard.get_results_header()
    );
    assert!(
        solve.get_can_edit(),
        "option boxes unlock after the search finishes"
    );

    // Each card keeps its own last search while the program runs. Switching cards
    // shows that card's paths and tree; only running a card again replaces them.
    let tree_of = || tree_cards(&dashboard);
    let tree_a = tree_of();
    dashboard.invoke_new_target();
    target.invoke_species_picked(species as i32);
    target.invoke_gender_picked(2);
    assert_eq!(dashboard.get_cards().row_count(), 2);
    assert!(
        !dashboard.get_has_path(),
        "a new card has no paths before its own run"
    );
    dashboard.invoke_select_card(0);
    assert!(
        dashboard.get_has_path(),
        "the first card still has its paths"
    );
    assert_eq!(tree_of(), tree_a, "and still draws its own tree");
    dashboard.invoke_select_card(1);
    assert!(!dashboard.get_has_path());
    solve.invoke_run();
    assert!(
        dashboard.get_has_path(),
        "the second card's own run fills it"
    );
    let tree_b = tree_of();
    assert_ne!(tree_b, tree_a, "a different target draws a different tree");
    dashboard.invoke_select_card(0);
    assert_eq!(
        tree_of(),
        tree_a,
        "switching back shows the first card's tree"
    );
    dashboard.invoke_select_card(1);
    assert_eq!(tree_of(), tree_b, "and the second card's tree is kept too");

    // The paths are saved. After a restart each card's tree is back once its save loads
    // (start-here loads it here), until that card is run again.
    wait_save(&screen);
    drop((target, dashboard, solve, nav));
    drop(app);
    assert!(data.join("paths.json").is_file(), "paths.json is written");
    let app = open(&data, &screen);
    let dashboard = app.ui.global::<Dashboard>();
    let solve = app.ui.global::<Solve>();
    assert!(!dashboard.get_has_path(), "no card is open yet");
    dashboard.invoke_select_card(0);
    assert!(
        dashboard.get_has_path(),
        "the first card's paths are back after a restart"
    );
    assert_eq!(tree_cards(&dashboard), tree_a, "with the same tree");
    assert!(!solve.get_outcome().contains(OLDER_SAVE_NOTE));
    dashboard.invoke_select_card(1);
    assert_eq!(
        tree_cards(&dashboard),
        tree_b,
        "and so are the second card's"
    );

    // Another world doesn't show them, but keeps them for when this one is back.
    let other = world(&root.join("other-worlds"));
    app.load_path(&other);
    screen.advance(100);
    assert!(
        !dashboard.get_has_path(),
        "paths from another world stay hidden"
    );
    app.load_path(&folder);
    screen.advance(100);
    assert_eq!(
        tree_cards(&dashboard),
        tree_b,
        "and come back with their world"
    );
    assert!(!solve.get_outcome().contains(OLDER_SAVE_NOTE));

    // The game writes the save again: the paths stay, and say they're from before.
    let level = PathBuf::from(&folder).join("Level.sav");
    std::fs::File::options()
        .write(true)
        .open(&level)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(120))
        .unwrap();
    app.load_path(&folder);
    screen.advance(100);
    assert!(
        dashboard.get_has_path(),
        "a reload keeps the open card's paths"
    );
    assert_eq!(tree_cards(&dashboard), tree_b);
    assert!(
        solve.get_outcome().contains(OLDER_SAVE_NOTE),
        "{}",
        solve.get_outcome()
    );

    // Deleting a card forgets its paths at once; the other card's stay.
    let saved = || {
        palcalc_app::files::Store::new(&data)
            .load_paths()
            .cards
            .len()
    };
    assert_eq!(saved(), 2);
    dashboard.invoke_delete_card(1);
    assert_eq!(
        saved(),
        1,
        "the deleted card's paths are gone from paths.json"
    );
    dashboard.invoke_select_card(0);
    assert_eq!(tree_cards(&dashboard), tree_a);

    wait_save(&screen);
}

/// What each tree card shows, to tell one card's tree from another's.
fn tree_cards(dashboard: &Dashboard) -> Vec<(String, String, String)> {
    dashboard
        .get_tree_cards()
        .iter()
        .map(|c| {
            (
                c.title.to_string(),
                c.detail.to_string(),
                c.gender_label.to_string(),
            )
        })
        .collect()
}
