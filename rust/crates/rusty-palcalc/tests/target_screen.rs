//! Drives the window without a screen and checks what the Target tab shows: an empty form
//! at first (and after a restart), picking a Pal and a passive with the mouse (type to
//! search, then a click or Enter), a bad IV, Reset, the built-in presets of a new copy,
//! and a preset saved to `data/presets.json` and still there after a restart.
//!
//! The words and rules are locked by palcalc-app's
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
use palcalc_app::target::{Catalogs, picker_matches};
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background, Options, SAVE_DELAY};
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{Dialog, LoadSave, Nav, PassiveSearch, Target};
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
    // A real click, not invoke_*: the old list closed itself before the click could land,
    // and the headless test never noticed because it only called the callback.
    let pal_y = open_picker(&screen, &t, 0, 160, 280, 180.0);
    let full = t.get_picker_items().row_count();
    assert!(
        full > 200,
        "opening the Pal list shows the catalog ({full})"
    );
    screen.type_text("Lamball");
    assert!(
        narrowed(&t, "Lamball"),
        "typing Lamball filters the list ({})",
        t.get_picker_items().row_count()
    );
    screen.press_enter();
    assert!(
        t.get_species_query().contains("Lamball"),
        "Enter fills the box with '{}'",
        t.get_species_query()
    );
    assert_eq!(t.get_open_picker(), -1, "Enter closes the list");
    // Focus stays on this box, so Backspace clears it. If focus had jumped to Gender,
    // the Pal would still be Lamball.
    screen.press_backspace();
    assert_eq!(t.get_species_query(), "", "Backspace clears the Pal");
    assert_eq!(nav.get_next_label(), "Choose a Target Pal");

    // Opening again starts from the full list. The chosen name stays in the box.
    screen.click(180.0, pal_y);
    assert_eq!(t.get_open_picker(), 0, "clicking the box opens it again");
    assert_eq!(
        t.get_picker_items().row_count(),
        full,
        "the search field starts empty"
    );
    // A near miss still finds the Pal, as in the original's pickers.
    screen.type_text("lmaball");
    let found: Vec<String> = (0..t.get_picker_items().row_count())
        .map(|i| t.get_picker_items().row_data(i).unwrap().label.to_string())
        .collect();
    assert!(
        found.iter().any(|l| l.ends_with(" Lamball")) && found.len() < full,
        "typing lmaball finds Lamball: {found:?}"
    );
    for _ in 0.."lmaball".len() {
        screen.press_backspace();
    }
    assert_eq!(
        t.get_picker_items().row_count(),
        full,
        "clearing the search lists every Pal"
    );
    let click_name = sole_name(
        &catalogs
            .species
            .iter()
            .map(|s| s.name.clone())
            .collect::<Vec<_>>(),
        &catalogs
            .species
            .iter()
            .map(|s| s.search_text())
            .collect::<Vec<_>>(),
        &catalogs.species[0].display,
    );
    screen.type_text(&click_name);
    assert!(
        narrowed(&t, &click_name),
        "typing {click_name} filters the list ({})",
        t.get_picker_items().row_count()
    );
    let row_y = click_first_row(&screen, &t, pal_y, 180.0, |target| {
        target.get_species_query().contains(&click_name)
    });
    assert!(
        t.get_species_query().contains(&click_name),
        "clicking the row at {row_y} fills the box with '{}'",
        t.get_species_query()
    );
    assert_eq!(t.get_open_picker(), -1, "the click closes the list");

    // Far enough left to land in the first Required slot. x=180 sits on the other tabs.
    t.invoke_skills_tab_picked(0);
    let skill_y = open_picker(
        &screen,
        &t,
        1,
        (pal_y as i32) + 40,
        (pal_y as i32) + 420,
        70.0,
    );
    // Rows with a warning can't be picked, so the click test uses one without.
    let rows: Vec<_> = (0..t.get_picker_items().row_count())
        .map(|i| t.get_picker_items().row_data(i).unwrap())
        .collect();
    let greyed = rows
        .iter()
        .find(|r| r.warning)
        .expect("a passive no source can bring")
        .clone();
    let passive = sole_name(
        &rows
            .iter()
            .filter(|r| !r.warning)
            .map(|r| r.label.to_string())
            .collect::<Vec<_>>(),
        &catalogs
            .passives
            .iter()
            .map(|p| p.name.clone())
            .collect::<Vec<_>>(),
        &catalogs.passives[0].name,
    );
    // A greyed row says why, one paragraph for each way it can't come.
    let reasons: Vec<&str> = greyed.warning_text.split("\n\n").collect();
    assert!(
        reasons.len() >= 2 && reasons.iter().all(|r| !r.is_empty()),
        "{:?} explains each way: {reasons:?}",
        greyed.label
    );
    screen.type_text(&passive);
    assert!(
        narrowed(&t, &passive),
        "typing {passive} filters the skills ({})",
        t.get_picker_items().row_count()
    );
    click_first_row(&screen, &t, skill_y, 70.0, |target| {
        target
            .get_required_queries()
            .row_data(0)
            .is_some_and(|name| name == passive)
    });
    assert_eq!(
        t.get_required_queries().row_data(0).unwrap().as_str(),
        passive,
        "clicking a skill fills the slot"
    );
    assert_eq!(t.get_open_picker(), -1);
    let species_before_clear = t.get_species_query();
    screen.press_backspace();
    assert_eq!(
        t.get_required_queries().row_data(0).unwrap().as_str(),
        "",
        "Backspace clears the skill, not the Pal"
    );
    assert_eq!(t.get_species_query(), species_before_clear);

    // Enter on a greyed row closes the list and leaves the slot empty.
    open_picker(&screen, &t, 1, skill_y as i32, skill_y as i32, 70.0);
    screen.type_text(&greyed.label);
    let first = t.get_picker_items().row_data(0).unwrap();
    assert!(first.warning, "{} is still greyed out", first.label);
    screen.press_enter();
    assert_eq!(t.get_open_picker(), -1, "Enter closes the list");
    assert_eq!(
        t.get_required_queries().row_data(0).unwrap().as_str(),
        "",
        "a greyed passive can't be picked"
    );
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

    // Search Passive Skills: opens with every passive in name order and the search box
    // focused, narrows as you type, sorts by a clicked column, and Escape closes it.
    let ps = app.ui.global::<PassiveSearch>();
    ps.invoke_open();
    assert!(ps.get_visible());
    let all = ps.get_rows().row_count();
    assert!(all > 50, "every passive is listed ({all})");
    let in_order: Vec<String> = palcalc_app::passive_search::rows(GameData::embedded())
        .into_iter()
        .map(|r| r.name)
        .collect();
    let names: Vec<String> = (0..all)
        .map(|i| ps.get_rows().row_data(i).unwrap().name.to_string())
        .collect();
    assert_eq!(names, in_order, "name order");
    screen.type_text(&passive);
    let found = ps.get_rows().row_count();
    assert!(
        (1..all).contains(&found),
        "typing {passive} narrows the list ({found} of {all})"
    );
    assert!(
        (0..found).any(|i| ps.get_rows().row_data(i).unwrap().name == passive.as_str()),
        "{passive} is listed"
    );
    ps.invoke_header_clicked(0);
    ps.invoke_header_clicked(0);
    assert_eq!((ps.get_sort_column(), ps.get_descending()), (0, true));
    screen.press_escape();
    assert!(!ps.get_visible(), "Escape closes the panel");
    ps.invoke_open();
    assert_eq!(ps.get_rows().row_count(), all, "it opens fresh");
    assert_eq!(ps.get_sort_column(), -1);
    ps.invoke_close();
    assert!(!ps.get_visible());

    t.invoke_iv_edited(0, "101".into());
    assert!(!t.get_hp_ok());
    assert_eq!(nav.get_next_label(), "Fix Target Settings");
    assert!(!nav.get_next_ready());

    // The Minimum IVs and skills boxes' Reset buttons clear only their own boxes.
    let filled = |t: &Target| {
        t.invoke_slot_picked(1, 0);
        t.invoke_slot_picked(5, 1);
        t.invoke_slot_picked(9, 0);
        for i in 0..3 {
            t.invoke_iv_edited(i, "50".into());
        }
    };
    let skills = |t: &Target| -> Vec<String> {
        [
            t.get_required_queries(),
            t.get_optional_queries(),
            t.get_attack_queries(),
        ]
        .iter()
        .flat_map(|m| (0..m.row_count()).map(move |i| m.row_data(i).unwrap().to_string()))
        .collect()
    };
    let species = t.get_species_query();
    filled(&t);
    assert!(skills(&t).iter().filter(|q| !q.is_empty()).count() == 3);
    t.invoke_ivs_reset();
    assert_eq!(
        (t.get_min_hp(), t.get_min_attack(), t.get_min_defense()),
        ("".into(), "".into(), "".into())
    );
    assert!(t.get_hp_ok(), "the 101 warning goes with the value");
    assert_eq!(skills(&t).iter().filter(|q| !q.is_empty()).count(), 3);
    assert_eq!(t.get_species_query(), species);
    for i in 0..3 {
        t.invoke_iv_edited(i, "50".into());
    }
    t.invoke_skills_reset();
    assert!(skills(&t).iter().all(String::is_empty), "{:?}", skills(&t));
    assert_eq!(t.get_min_hp(), "50");
    assert_eq!(t.get_species_query(), species);

    // Reset All clears everything.
    filled(&t);
    t.invoke_reset();
    assert_eq!(t.get_species_query(), "");
    assert!(skills(&t).iter().all(String::is_empty));
    assert_eq!(t.get_min_hp(), "");
    assert_eq!(nav.get_next_label(), "Choose a Target Pal");

    // A greyed passive can still arrive another way (a preset, here the callback). Its
    // closed box then says why it can't be used.
    t.invoke_species_picked(lamball);
    let greyed_index = catalogs
        .passives
        .iter()
        .position(|p| p.name == greyed.label.as_str())
        .unwrap() as i32;
    t.invoke_slot_picked(1, greyed_index);
    assert_eq!(
        t.get_required_queries().row_data(0).unwrap().as_str(),
        greyed.label.as_str()
    );
    // The target is Lamball now, so the reasons can differ from the row's, but there is
    // still one paragraph for each way.
    let closed = t.get_required_warnings().row_data(0).unwrap();
    assert!(
        closed.split("\n\n").filter(|r| !r.is_empty()).count() >= 2,
        "the closed box explains {}: {closed:?}",
        greyed.label
    );
    assert_eq!(t.get_required_warnings().row_data(1).unwrap(), "");

    // A new copy lists the built-in presets, in name order, without writing a file.
    let names = |t: &Target| -> Vec<String> {
        (0..t.get_presets().row_count())
            .map(|i| t.get_presets().row_data(i).unwrap().name.to_string())
            .collect()
    };
    let builtin = palcalc_app::builtin_presets::BUILTIN_PRESETS;
    assert_eq!(names(&t).len(), builtin.len());
    assert_eq!(names(&t)[0], "Combat Pal");
    assert!(!data.join("presets.json").exists());
    // Applying one fills the four required boxes.
    t.invoke_reset();
    t.invoke_species_picked(lamball);
    t.invoke_preset_apply(0);
    let db = palcalc_data::GameData::embedded();
    for (slot, internal) in builtin[0].1.iter().enumerate() {
        let skill = db.passive_by_internal_name(internal).unwrap();
        assert_eq!(
            t.get_required_queries().row_data(slot).unwrap(),
            db.passive(skill).name,
            "Combat Pal slot {slot}"
        );
    }

    t.invoke_reset();
    t.invoke_species_picked(lamball);
    t.invoke_slot_picked(1, 0);
    t.invoke_preset_save_new();
    assert!(d.get_visible() && d.get_asking_name());
    assert!(!d.get_can_save());
    d.invoke_name_edited("Workers".into());
    assert!(d.get_can_save());
    d.invoke_save();
    assert!(!d.get_visible());
    assert_eq!(names(&t).len(), builtin.len() + 1);
    let workers = names(&t).iter().position(|n| n == "Workers").unwrap() as i32;
    // Saving writes the built-in presets too, so they stay ordinary presets.
    let saved = std::fs::read_to_string(data.join("presets.json")).unwrap();
    assert!(saved.contains("Combat Pal") && saved.contains("Workers"));

    t.invoke_reset();
    t.invoke_preset_apply(workers);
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
    assert_eq!(names(&t).len(), builtin.len() + 1);
    assert!(names(&t).iter().any(|n| n == "Workers"));
}

/// Clicks down the column until picker `which` is the one that's open. Fonts move the
/// rows a little, so this tries a strip instead of one point.
fn open_picker(screen: &Screen, target: &Target, which: i32, y0: i32, y1: i32, x: f32) -> f32 {
    for y in (y0..=y1).step_by(4) {
        screen.click(x, y as f32);
        if target.get_open_picker() == which && target.get_picker_items().row_count() > 0 {
            return y as f32;
        }
        // A click on the wrong box opens that list and swallows the next click, so close
        // it from the corner before trying the next point.
        if target.get_open_picker() >= 0 {
            screen.click(8.0, 8.0);
        }
        // The tab strip sits just above the slots. Put Required back if a click landed there.
        if which == 1 && target.get_skills_tab() != 0 {
            target.invoke_skills_tab_picked(0);
        }
    }
    panic!("no click opened picker {which} between y {y0} and {y1} at x {x}");
}

/// A name that lists only one row under the pickers' rule (`picker_matches`, fuzzy
/// included), and is not already the first row of the full list. Typing it then clicking
/// the first row fails if the search box doesn't filter.
fn sole_name(names: &[String], haystacks: &[String], skip_if_in: &str) -> String {
    names
        .iter()
        .find(|name| {
            let needle = name.to_lowercase();
            !needle.is_empty()
                && !skip_if_in.to_lowercase().contains(&needle)
                && haystacks
                    .iter()
                    .filter(|hay| picker_matches(hay, name))
                    .count()
                    == 1
        })
        .cloned()
        .expect("a name that matches only one row")
}

/// The list shrank to a few rows and one holds the query. Not every row has to: fuzzy
/// matching also lists near names, as the original does ("Lamball" also finds Flambelle).
fn narrowed(target: &Target, query: &str) -> bool {
    let items = target.get_picker_items();
    let n = items.row_count();
    let needle = query.to_lowercase();
    (1..8).contains(&n)
        && (0..n).any(|i| {
            items
                .row_data(i)
                .unwrap()
                .label
                .to_lowercase()
                .contains(&needle)
        })
}

/// Clicks the first row of the list that was opened at `box_y` (the click was on the
/// middle of the box). Tries a few points because the search field's height follows the font.
fn click_first_row(
    screen: &Screen,
    target: &Target,
    box_y: f32,
    x: f32,
    chosen: impl Fn(&Target) -> bool,
) -> f32 {
    let top = box_y - 18.0;
    let guess = top + 36.0 + 2.0 + 6.0 + 36.0 + 4.0 + 16.0;
    for y in ((guess as i32) - 30..=(guess as i32) + 50).step_by(4) {
        screen.click(x, y as f32);
        if chosen(target) {
            return y as f32;
        }
        if target.get_open_picker() == -1 {
            panic!("click at {y} closed the list without choosing (box was at {box_y})");
        }
    }
    panic!("no click hit the first row under y {box_y} (guess {guess})");
}
