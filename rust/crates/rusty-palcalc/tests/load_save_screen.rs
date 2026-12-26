//! Drives the window without a screen (the software renderer, time moved by hand) and
//! checks what the Load save tab and the tab bar show after each step: finding saves,
//! loading from the dropdown, Browse, and Load; the summary and the Pal list; searching;
//! Game Settings; Detected Players, the Global Palbox line, and the missing-files note;
//! settings written half a second after the last change; a save that won't
//! load; Export Save CSV; the start-here checkbox; the Help menu's Debug Logging and Export
//! Crash Log; and the "Something went wrong" box.
//!
//! The words themselves are locked by palcalc-app's
//! `tests/load_save_parity.rs`; this checks that the window shows them at the right time.
//! The worlds are the made-up ones from palcalc-savegame's tests.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in
//! order, each with a new window.

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use palcalc_app::Grids;
use palcalc_app::csv_export;
use palcalc_app::saves::{DetectedSave, load_save};
use palcalc_app::{crash_log, log_file};
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background, Options, SAVE_DELAY};
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{Crash, HelpMenu, LoadSave, Nav};
use slint::{ComponentHandle, Model};

struct Setup {
    root: PathBuf,
    /// Worlds that load, most Pals first.
    good: Vec<String>,
    /// A world that doesn't.
    bad: String,
}

fn setup() -> Setup {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("screen-worlds");
    let _ = std::fs::remove_dir_all(&root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let db = GameData::embedded();
    let mut good = Vec::new();
    let mut bad = None;
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else if e.file_name() == "Level.sav" {
                let folder = dir.to_str().unwrap().to_owned();
                match load_save(&folder, "", db) {
                    Ok(w) => good.push((w.contents.pals.len(), folder)),
                    Err(_) => bad = Some(folder),
                }
            }
        }
    }
    good.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    Setup {
        root,
        good: good.into_iter().map(|(_, f)| f).collect(),
        bad: bad.expect("a made-up world that doesn't load"),
    }
}

fn options(data: &Path, detected: Vec<DetectedSave>, pick: Option<PathBuf>) -> Options {
    let pick = Mutex::new(pick);
    Options {
        data_folder: data.to_path_buf(),
        home: String::new(),
        detect: Arc::new(move || detected.clone()),
        pick: Arc::new(move || pick.lock().unwrap().clone()),
        pick_csv: Arc::new(|| None),
        pick_crash_log: Arc::new(|| None),
        background: Background::Inline,
        save_delay: SAVE_DELAY,
    }
}

fn detected(folder: &str, label: &str) -> DetectedSave {
    DetectedSave {
        world_folder: folder.to_owned(),
        label: label.to_owned(),
        last_modified: None,
    }
}

fn rows(app: &App) -> Vec<(String, String)> {
    app.ui
        .global::<LoadSave>()
        .get_rows()
        .iter()
        .map(|r| (r.species.to_string(), r.location.to_string()))
        .collect()
}

#[test]
fn load_save_tab() {
    let s = setup();
    let screen = headless::install(1600, 900);
    let data = s.root.join("data");

    first_launch_and_load(&s, &screen, &data);
    save_files(&s, &screen, &data);
    settings_wait_for_the_delay(&s, &screen, &data);
    a_bad_save_and_browse(&s, &screen, &data);
    export_save_csv(&s, &screen, &data);
    start_here_next_time(&s, &screen, &data);
    help_menu(&s, &screen, &data);
    something_went_wrong(&s, &screen, &data);

    let _ = std::fs::remove_dir_all(&s.root);
}

fn first_launch_and_load(s: &Setup, screen: &Screen, data: &Path) {
    let _ = std::fs::remove_dir_all(data);
    let app = App::new(options(
        data,
        vec![
            detected(&s.good[0], "First (Day 2)"),
            detected(&s.good[1], "Second"),
        ],
        None,
    ))
    .unwrap();
    app.ui.show().unwrap();
    screen.advance(100);
    let (ls, nav) = (app.ui.global::<LoadSave>(), app.ui.global::<Nav>());

    // The newest Steam save is in the box; nothing is loaded and only Load save shows.
    assert_eq!(ls.get_choices().row_count(), 2);
    assert_eq!(ls.get_selected_choice(), 0);
    assert_eq!(ls.get_choices().row_data(0).unwrap().label, "First (Day 2)");
    assert!(!ls.get_has_save() && ls.get_can_load());
    assert_eq!(ls.get_load_label(), "Load");
    assert!(!nav.get_show_other_tabs());
    assert_eq!(nav.get_next_label(), "No Save Loaded");
    assert!(!nav.get_next_ready());
    nav.invoke_select_tab(2);
    assert_eq!(nav.get_current_tab(), 0, "hidden tabs can't be opened");
    nav.invoke_next();
    assert_eq!(nav.get_current_tab(), 0);

    // Load: the summary, every Pal, Reload, and the other tabs.
    ls.invoke_load();
    assert!(ls.get_has_save(), "{}", ls.get_error());
    let pals = load_save(&s.good[0], "", GameData::embedded())
        .unwrap()
        .contents
        .pals
        .len();
    assert!(pals > 0);
    assert_eq!(rows(&app).len(), pals);
    assert_eq!(ls.get_list_status(), format!("{pals} pals"));
    assert!(ls.get_counts_line().starts_with(&format!("{pals} pals · ")));
    assert_eq!(ls.get_world_folder(), s.good[0]);
    assert_eq!(ls.get_load_label(), "Reload");
    assert!(nav.get_show_other_tabs());
    assert_eq!(nav.get_next_label(), "Next: Filters");
    // The loaded save is now a recent one, listed first.
    assert_eq!(
        ls.get_choices()
            .row_data(0)
            .unwrap()
            .detail
            .split(" · ")
            .next()
            .unwrap(),
        "Recent"
    );

    // Search.
    ls.invoke_search_edited("zzzz".into());
    assert_eq!(rows(&app).len(), 0);
    assert_eq!(ls.get_list_status(), "No pals match that filter.");
    let species = {
        ls.invoke_search_edited("".into());
        rows(&app)[0].0.clone()
    };
    ls.invoke_search_edited(species.to_uppercase().into());
    assert!(
        !rows(&app).is_empty()
            && rows(&app)
                .iter()
                .all(|r| r.0 == species || r.1.contains(&species.to_uppercase()))
    );
    ls.invoke_search_edited("".into());

    // Picking the other save loads it.
    ls.invoke_choose(1);
    assert_eq!(ls.get_world_folder(), s.good[1]);
    assert_eq!(
        ls.get_selected_choice(),
        0,
        "the newest recent save is listed first"
    );

    // Next goes on to Filters. Guild and player boxes start checked, so Next is ready.
    nav.invoke_next();
    assert_eq!(nav.get_current_tab(), 1);
    assert_eq!(nav.get_next_label(), "Next: Target");
    nav.invoke_select_tab(0);
    app.flush();
}

/// Each made-up world's Detected Players list, Global Palbox line, and missing-files note
/// reach the window; at least one world has every file and one is missing its Players
/// folder.
fn save_files(s: &Setup, screen: &Screen, data: &Path) {
    let _ = std::fs::remove_dir_all(data);
    let app = App::new(options(data, Vec::new(), None)).unwrap();
    app.ui.show().unwrap();
    let ls = app.ui.global::<LoadSave>();
    let (mut complete, mut missing) = (false, false);
    for folder in &s.good {
        let want =
            palcalc_app::load_save::summary(&load_save(folder, "", GameData::embedded()).unwrap());
        app.load_path(folder);
        screen.advance(50);
        assert!(ls.get_has_save(), "{}", ls.get_error());
        assert_eq!(ls.get_global_palbox(), want.global_palbox);
        let rows: Vec<(String, String, String)> = ls
            .get_player_files()
            .iter()
            .map(|r| (r.name.into(), r.player_file.into(), r.dps_file.into()))
            .collect();
        let want_rows: Vec<(String, String, String)> = want
            .player_files
            .iter()
            .map(|f| (f.name.clone(), f.player_file.into(), f.dps_file.into()))
            .collect();
        assert_eq!(rows, want_rows, "{folder}");
        assert_eq!(ls.get_missing_files(), want.missing_files, "{folder}");
        complete |= !rows.is_empty() && want.missing_files.is_empty();
        missing |= !want.missing_files.is_empty();
    }
    assert!(complete && missing, "the made-up worlds cover both cases");
    app.flush();
}

fn settings_wait_for_the_delay(s: &Setup, screen: &Screen, data: &Path) {
    let _ = std::fs::remove_dir_all(data);
    let app = App::new(options(data, Vec::new(), None)).unwrap();
    app.ui.show().unwrap();
    let ls = app.ui.global::<LoadSave>();
    app.load_path(&s.good[0]);
    assert!(ls.get_has_save());
    let settings = data.join("settings.json");
    // A load is remembered, after the delay.
    assert!(!settings.exists());
    screen.advance(SAVE_DELAY.as_millis() as u64 + 50);
    assert!(settings.exists());
    let text = std::fs::read_to_string(&settings).unwrap();
    assert!(text.contains(&s.good[0].replace('\\', "\\\\")), "{text}");

    // A new Palbox size renumbers the list; typing again restarts the wait.
    let before = rows(&app);
    ls.invoke_game_text_edited(2, "2".into());
    ls.invoke_game_text_edited(3, "1".into());
    let after = rows(&app);
    assert_eq!(before.len(), after.len());
    assert!(
        before.iter().zip(&after).any(|(a, b)| a.1 != b.1),
        "some Palbox slot moved"
    );
    screen.advance(300);
    ls.invoke_game_text_edited(0, "120".into());
    screen.advance(300);
    assert!(
        !std::fs::read_to_string(&settings)
            .unwrap()
            .contains("\"breedingTimeSeconds\": \"120\"")
    );
    screen.advance(300);
    let text = std::fs::read_to_string(&settings).unwrap();
    assert!(text.contains("\"breedingTimeSeconds\": \"120\""), "{text}");
    assert!(text.contains("\"palboxTabWidth\": \"2\""), "{text}");

    // Out of range is put back in range, in the box too; unreadable text says why.
    ls.invoke_game_text_edited(2, "500".into());
    assert_eq!(ls.get_palbox_width(), "100");
    ls.invoke_game_text_edited(0, "abc".into());
    assert_eq!(
        ls.get_game_message(),
        "Breeding time needs a whole number of seconds, at least 1."
    );

    // Closing writes at once.
    ls.invoke_farms_toggled(true);
    app.flush();
    let text = std::fs::read_to_string(&settings).unwrap();
    assert!(text.contains("\"multipleBreedingFarms\": true"), "{text}");
}

fn a_bad_save_and_browse(s: &Setup, screen: &Screen, data: &Path) {
    let _ = std::fs::remove_dir_all(data);
    let level = Path::new(&s.good[0]).join("Level.sav");
    let app = App::new(options(data, Vec::new(), Some(level))).unwrap();
    app.ui.show().unwrap();
    screen.advance(100);
    let (ls, nav) = (app.ui.global::<LoadSave>(), app.ui.global::<Nav>());

    app.load_path(&s.bad);
    assert!(!ls.get_has_save());
    assert!(!ls.get_error().is_empty());
    assert!(!nav.get_show_other_tabs());

    // Browse picks Level.sav; its folder loads.
    ls.invoke_browse();
    assert!(ls.get_has_save(), "{}", ls.get_error());
    assert_eq!(ls.get_error(), "");
    assert_eq!(ls.get_world_folder(), s.good[0]);

    // A failed reload hides the other tabs again and goes back to Load save.
    nav.invoke_next();
    assert_eq!(nav.get_current_tab(), 1);
    app.load_path(&s.bad);
    assert!(!nav.get_show_other_tabs());
    assert_eq!(nav.get_current_tab(), 0);
    app.flush();
}

fn export_save_csv(s: &Setup, screen: &Screen, data: &Path) {
    let _ = std::fs::remove_dir_all(data);
    let out = s.root.join("export");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let picked: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    let pick = Arc::clone(&picked);
    let app = App::new(Options {
        pick_csv: Arc::new(move || pick.lock().unwrap().clone()),
        ..options(data, Vec::new(), None)
    })
    .unwrap();
    app.ui.show().unwrap();
    screen.advance(100);
    let ls = app.ui.global::<LoadSave>();
    assert!(
        !ls.get_can_export(),
        "nothing to export before a save loads"
    );

    app.load_path(&s.good[0]);
    assert!(ls.get_can_export());
    let world = load_save(&s.good[0], "", GameData::embedded()).unwrap();

    // Cancelling the dialog does nothing.
    ls.invoke_export_csv();
    assert_eq!(ls.get_export_note(), "");

    // A name without an extension gets ".csv"; the file is the whole save.
    *picked.lock().unwrap() = Some(out.join("Pals"));
    ls.invoke_export_csv();
    let file = out.join("Pals.csv");
    let want = csv_export::export(
        &world.contents,
        GameData::embedded(),
        &Grids::default(),
        csv_export::NEWLINE,
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), want);
    assert_eq!(
        ls.get_export_note(),
        csv_export::done_note(world.contents.pals.len(), &file)
    );
    assert!(!ls.get_export_failed());

    // A folder that isn't there: the note says so, in red.
    *picked.lock().unwrap() = Some(out.join("missing").join("Pals.csv"));
    ls.invoke_export_csv();
    assert!(ls.get_export_note().starts_with("Couldn't write "));
    assert!(ls.get_export_failed());

    // Loading again clears the note.
    app.load_path(&s.good[0]);
    assert_eq!(ls.get_export_note(), "");
    assert!(!ls.get_export_failed());
    app.flush();
}

fn help_menu(s: &Setup, screen: &Screen, data: &Path) {
    let _ = std::fs::remove_dir_all(data);
    let out = s.root.join("crash-log");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let picked: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    let pick = Arc::clone(&picked);
    let app = App::new(Options {
        pick_crash_log: Arc::new(move || pick.lock().unwrap().clone()),
        ..options(data, Vec::new(), None)
    })
    .unwrap();
    app.ui.show().unwrap();
    screen.advance(100);
    let help = app.ui.global::<HelpMenu>();

    // Debug Logging starts off and toggles.
    assert!(!help.get_debug_logging());
    help.invoke_debug_logging_toggled();
    assert!(help.get_debug_logging() && log_file::debug_logging());
    help.invoke_debug_logging_toggled();
    assert!(!help.get_debug_logging() && !log_file::debug_logging());

    // Cancelling the dialog does nothing.
    help.invoke_export_crash_log();
    assert_eq!(help.get_notice(), "");
    assert!(!help.get_exporting());

    // The last two saves loaded go in, oldest first; ".zip" is added to a bare name.
    app.load_path(&s.good[1]);
    app.load_path(&s.good[0]);
    app.load_path(&s.good[1]);
    screen.advance(SAVE_DELAY.as_millis() as u64 + 100);
    *picked.lock().unwrap() = Some(out.join("crash"));
    help.invoke_export_crash_log();
    let file = out.join("crash.zip");
    assert_eq!(
        help.get_notice(),
        format!("Crash log saved to {}.", file.display())
    );
    assert!(!help.get_notice_failed());
    let saves = [PathBuf::from(&s.good[0]), PathBuf::from(&s.good[1])];
    let want: Vec<String> = crash_log::entries(data, &saves, &file)
        .into_iter()
        .map(|e| e.name)
        .collect();
    let zip = zip::ZipArchive::new(std::fs::File::open(&file).unwrap()).unwrap();
    let names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(names.len(), want.len(), "{names:?}");
    for name in &want {
        assert!(
            names.contains(&name.as_str()),
            "{name} missing from {names:?}"
        );
    }
    for name in ["settings.json", "save-0/Level.sav", "save-1/Level.sav"] {
        assert!(names.contains(&name), "{name} missing from {names:?}");
    }
    help.invoke_notice_closed();
    assert_eq!(help.get_notice(), "");

    // A folder that isn't there: the original's message, in red.
    *picked.lock().unwrap() = Some(out.join("missing").join("crash.zip"));
    help.invoke_export_crash_log();
    assert!(help.get_notice().starts_with(crash_log::FAILED));
    assert!(help.get_notice_failed());
    help.invoke_notice_closed();
    app.flush();
}

fn start_here_next_time(s: &Setup, screen: &Screen, data: &Path) {
    let _ = std::fs::remove_dir_all(data);
    std::fs::create_dir_all(data).unwrap();
    let folder = s.good[0].replace('\\', "\\\\");
    std::fs::write(
        data.join("settings.json"),
        format!("{{ \"version\": 1, \"lastSavePath\": \"{folder}\", \"startOnDashboard\": true }}"),
    )
    .unwrap();
    let app = App::new(options(data, Vec::new(), None)).unwrap();
    app.ui.show().unwrap();
    screen.advance(100);
    assert!(app.ui.global::<LoadSave>().get_has_save());
    assert_eq!(app.ui.global::<Nav>().get_current_tab(), 4);
    app.flush();
}

fn something_went_wrong(s: &Setup, screen: &Screen, data: &Path) {
    let _ = std::fs::remove_dir_all(data);
    let app = App::new(options(data, Vec::new(), None)).unwrap();
    app.ui.show().unwrap();
    let crash = app.ui.global::<Crash>();
    assert!(!crash.get_visible());
    // Panics still print to the terminal; that's expected here.
    app.run_guarded(|| panic!("boom"));
    assert!(crash.get_visible());
    assert_eq!(crash.get_error_text(), "boom");
    assert!(crash.get_log_path().ends_with("log.txt"));
    // A second error is only logged.
    app.run_guarded(|| panic!("again"));
    assert_eq!(crash.get_error_text(), "boom");
    crash.invoke_close();
    assert!(!crash.get_visible());
    // The app still works.
    app.load_path(&s.good[0]);
    screen.advance(Duration::from_millis(100).as_millis() as u64);
    assert!(app.ui.global::<LoadSave>().get_has_save());
}
