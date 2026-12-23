//! `rusty-palcalc` opens the window.
//!
//! - `rusty-palcalc --self-check [save folder]` checks the download without a window (see
//!   `palcalc_app::self_check`); it never creates `data/`.
//! - `rusty-palcalc --screenshot <folder> [save folder]` draws the Load save tab off
//!   screen into PNG files (empty, and with that save loaded), then the Filters tab
//!   (as loaded, with the first guild checked, and with a search), then the Target tab
//!   (empty, with a Pal picked, and with Attack Skills), then Solve with that Pal
//!   ready to search, then Breeding Dashboard (the workspace, Source Pals
//!   open, the Reset confirmation, the tree after a search, and Allowed Bred Pals
//!   covering the tree), then About and Licenses. Settings go in `<folder>/data`.
//!   Only the tree shots run a search.
//!
//! On Windows it's a windowed program, so double-clicking it opens no console window.
//! The two command-line modes print to the terminal they were started from.

// Not in debug builds, so `cargo run` and test runs still show panics in the terminal.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use palcalc_app::target::Catalogs;
use palcalc_app::{log_file, self_check};
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background, Options};
use rusty_palcalc::{
    About, Dashboard, Dialog, Filters, LoadSave, Nav, Solve, Target, headless, name_and_version,
};
use slint::ComponentHandle;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if self_check::is_requested(&args) || args.first().map(String::as_str) == Some("--screenshot") {
        attach_terminal();
    }
    if self_check::is_requested(&args) {
        let mut out = std::io::stdout();
        let code = self_check::run(&args, &mut out, &name_and_version(), GameData::embedded());
        let _ = out.flush();
        return ExitCode::from(code as u8);
    }
    if args.first().map(String::as_str) == Some("--screenshot") {
        return match screenshots(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }

    let options = Options::for_this_computer();
    // The log goes in data/ beside the program; make the folder so the first lines land.
    let _ = std::fs::create_dir_all(&options.data_folder);
    log_file::start_logging(&options.data_folder);
    log::info!("{} starting", name_and_version());
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("Error: {info}");
        default_hook(info);
    }));

    match App::new(options).and_then(|app| app.run()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("The app stopped because of an error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// A windowed Windows program starts with no terminal output. Started from a terminal,
/// it borrows that terminal for the command-line modes. Output already sent to a file
/// or pipe (`> out.txt`, CI) is left alone.
#[cfg(windows)]
fn attach_terminal() {
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const ATTACH_PARENT_PROCESS: u32 = -1i32 as u32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
        fn AttachConsole(process: u32) -> i32;
    }
    // SAFETY: both are plain Win32 calls with no pointers passed in. GetStdHandle may
    // return null (no output yet) or an invalid handle; either way only the result's
    // null-ness is read, and AttachConsole fails harmlessly with no parent terminal.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(not(windows))]
fn attach_terminal() {}

fn screenshots(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(args.first().map_or("screenshots", String::as_str));
    std::fs::create_dir_all(&folder)?;
    // A leftover data folder would restore Target Pals from the last screenshot run.
    let _ = std::fs::remove_dir_all(folder.join("data"));
    // The default window, so the dashboard shot shows every results column.
    let screen = headless::install(1840, 900);
    let app = App::new(Options {
        data_folder: folder.join("data"),
        home: palcalc_app::saves::home_folder(),
        detect: Arc::new(Vec::new),
        pick: Arc::new(|| None),
        pick_csv: Arc::new(|| None),
        pick_crash_log: Arc::new(|| None),
        background: Background::Inline,
        save_delay: std::time::Duration::ZERO,
    })?;
    app.ui.show()?;
    let shot = |name: &str| -> Result<(), String> {
        screen.advance(500);
        let path = folder.join(format!("{name}.png"));
        screen.screenshot(&path)?;
        println!("wrote {}", path.display());
        Ok(())
    };
    shot("1-load-save-empty")?;
    if let Some(save) = args.get(1) {
        app.load_path(save);
        shot("2-load-save-loaded")?;
        let ls = app.ui.global::<LoadSave>();
        ls.set_game_expanded(true);
        shot("3-game-settings")?;
        ls.set_search("lamb".into());
        ls.invoke_search_edited("lamb".into());
        shot("4-search")?;
        app.ui.global::<Nav>().invoke_select_tab(1);
        shot("5-filters")?;
        let f = app.ui.global::<Filters>();
        f.invoke_tree_clicked(0, -1);
        shot("6-filters-guild-checked")?;
        f.set_wild_query("gu".into());
        f.invoke_query_edited(true, "gu".into());
        shot("7-filters-search")?;
        app.ui.global::<Nav>().invoke_select_tab(2);
        shot("8-target-empty")?;
        let catalogs = Catalogs::new(GameData::embedded());
        if let Some(i) = catalogs.species.iter().position(|s| s.name == "Lamball") {
            app.ui.global::<Target>().invoke_species_picked(i as i32);
        }
        shot("9-target-lamball")?;
        app.ui.global::<Target>().invoke_skills_tab_picked(2);
        shot("10-target-attacks")?;
        app.ui.global::<Nav>().invoke_select_tab(3);
        // A ready Solve page, not a search: a real save can take a long time.
        shot("11-solve")?;
        app.ui.global::<Nav>().invoke_select_tab(4);
        // Shot 3 left Game Settings open, and shot 10 left Attack Skills selected.
        app.ui.global::<LoadSave>().set_game_expanded(false);
        app.ui.global::<Target>().invoke_skills_tab_picked(0);
        shot("12-dashboard")?;
        app.ui.global::<Dashboard>().set_source_open(true);
        shot("13-dashboard-sources")?;
        app.ui.global::<Nav>().invoke_reset();
        shot("14-dashboard-reset")?;
        app.ui.global::<Dialog>().invoke_cancel();
        app.ui.global::<Dashboard>().set_source_open(false);
        if let Some(i) = catalogs.species.iter().position(|s| s.name == "Lamball") {
            app.ui.global::<Target>().invoke_species_picked(i as i32);
        }
        app.ui.global::<Solve>().invoke_run();
        shot("15-dashboard-tree")?;
        app.ui.global::<Dashboard>().set_bred_list_open(true);
        shot("16-dashboard-bred-list")?;
        app.ui.global::<Dashboard>().set_bred_list_open(false);
    }
    app.ui.global::<About>().invoke_open();
    shot("17-about")?;
    app.ui.global::<About>().invoke_open_licenses();
    shot("18-licenses")?;
    app.ui.global::<About>().invoke_close();
    Ok(())
}
