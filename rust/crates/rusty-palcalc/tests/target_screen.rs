//! Drives the window without a screen and checks what the Target tab shows: an empty form
//! at first (and after a restart), picking a Pal, a bad IV, Reset, and a preset saved to
//! `data/presets.json` and still there after a restart.
//!
//! The words and rules are checked against the C# app by palcalc-app's
//! `tests/target_parity.rs`; this checks that the window shows them and that the
//! callbacks reach them. The world is the made-up one from palcalc-savegame's tests with
//! the most players, then the most Pals, then the first path.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in
//! order.

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use palcalc_app::saves::load_save;
use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background, Options, SAVE_DELAY};
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{Dialog, LoadSave, Nav, Target};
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
        background: Background::Inline,
        save_delay: SAVE_DELAY,
    })
    .unwrap();
    app.ui.show().unwrap();
    screen.advance(100);
    app
}

#[test]
fn target_tab() {
    let root: PathBuf = Path::new(env!("CARGO_TARGET_TMPDIR")).join("target-screen");
    let folder = world(&root.join("worlds"));
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);

    let app = open(&data, &screen);
    let (ls, nav, t, d) = (
        app.ui.global::<LoadSave>(),
        app.ui.global::<Nav>(),
        app.ui.global::<Target>(),
        app.ui.global::<Dialog>(),
    );
    app.load_path(&folder);
    assert!(ls.get_has_save(), "{}", ls.get_error());
    nav.invoke_select_tab(2);
    assert_eq!(nav.get_current_tab(), 2);

    assert_eq!(t.get_species_query(), "");
    assert_eq!(
        t.get_summary(),
        "No target yet. Choose a Pal species to start."
    );
    assert_eq!(nav.get_next_label(), "Choose a Target Pal");
    assert!(!nav.get_next_ready());

    let catalogs = Catalogs::new(GameData::embedded());
    let lamball = catalogs
        .species
        .iter()
        .position(|s| s.name == "Lamball")
        .unwrap() as i32;
    t.invoke_species_picked(lamball);
    assert!(t.get_species_query().contains("Lamball"));
    assert!(t.get_summary().contains("Lamball"));
    assert_eq!(t.get_readiness(), "Ready for the solver.");
    assert_eq!(nav.get_next_label(), "Next: Solve");
    assert!(nav.get_next_ready());

    t.invoke_iv_edited(0, "101".into());
    assert!(!t.get_hp_ok());
    assert_eq!(nav.get_next_label(), "Fix Target Settings");
    assert!(!nav.get_next_ready());

    t.invoke_reset();
    assert_eq!(t.get_species_query(), "");
    assert_eq!(nav.get_next_label(), "Choose a Target Pal");

    t.invoke_species_picked(lamball);
    t.invoke_slot_picked(1, 0);
    t.invoke_preset_save_new();
    assert!(d.get_visible() && d.get_asking_name());
    assert!(!d.get_can_save());
    d.invoke_name_edited("Workers".into());
    assert!(d.get_can_save());
    d.invoke_save();
    assert!(!d.get_visible());
    assert_eq!(t.get_presets().row_count(), 1);
    assert_eq!(t.get_presets().row_data(0).unwrap().name, "Workers");
    assert!(data.join("presets.json").is_file());

    t.invoke_reset();
    t.invoke_preset_apply(0);
    assert_eq!(
        t.get_required_queries().row_data(0).unwrap(),
        catalogs.passives[0].name
    );

    drop(app);
    let app = open(&data, &screen);
    let (ls, nav, t) = (
        app.ui.global::<LoadSave>(),
        app.ui.global::<Nav>(),
        app.ui.global::<Target>(),
    );
    app.load_path(&folder);
    assert!(ls.get_has_save(), "{}", ls.get_error());
    nav.invoke_select_tab(2);
    // The Target tab starts empty; the preset comes back.
    assert_eq!(t.get_species_query(), "");
    assert_eq!(t.get_required_queries().row_data(0).unwrap(), "");
    assert_eq!(t.get_presets().row_count(), 1);
    assert_eq!(t.get_presets().row_data(0).unwrap().name, "Workers");
}
