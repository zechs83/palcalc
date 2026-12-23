//! Drives the window without a screen and checks About and Licenses: the About
//! button is there before a save loads, Licenses shows the three texts, and both
//! overlays close.
//!
//! The wording is checked by palcalc-app's about unit tests. This checks that the
//! window shows it and that the buttons reach it.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in
//! order.

use std::path::PathBuf;
use std::sync::Arc;

use rusty_palcalc::About;
use rusty_palcalc::app::{App, Background, Options};
use rusty_palcalc::headless;
use slint::{ComponentHandle, Model};

#[test]
fn about_and_licenses() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("about-screen");
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);

    let app = App::new(Options {
        data_folder: data.clone(),
        home: String::new(),
        detect: Arc::new(Vec::new),
        pick: Arc::new(|| None),
        pick_csv: Arc::new(|| None),
        pick_crash_log: Arc::new(|| None),
        background: Background::Inline,
        save_delay: std::time::Duration::ZERO,
    })
    .unwrap();
    app.ui.show().unwrap();
    screen.advance(100);

    let about = app.ui.global::<About>();
    assert!(!about.get_visible());
    assert_eq!(about.get_title(), "Rusty PalCalc");
    assert_eq!(about.get_version_label(), "Version 0.1.0-beta.3");
    assert_eq!(about.get_edition_author(), "by zechs83");
    assert_eq!(
        about.get_author(),
        "Based on the original PalCalc by Tyler Camp"
    );
    assert_eq!(about.get_made_with_slint(), "Made with Slint");

    about.invoke_open();
    screen.advance(50);
    assert!(about.get_visible());
    assert!(!about.get_licenses_visible());

    about.invoke_open_licenses();
    screen.advance(50);
    assert!(about.get_licenses_visible());
    assert_eq!(about.get_license_titles().row_count(), 3);
    assert!(
        about
            .get_license_text()
            .contains("GNU General Public License"),
        "the first license text is the program's GPL notice"
    );

    about.invoke_pick_license(1);
    screen.advance(50);
    let notices = about.get_license_text();
    for part in [
        "Rust standard library",
        "MinGW-w64 runtime",
        "owned by Pocket Pair, Inc.",
        "Copyright (c) 2024 Jun Siang Cheah",
    ] {
        assert!(notices.contains(part), "the notices include {part:?}");
    }

    about.invoke_pick_license(2);
    screen.advance(50);
    assert_eq!(about.get_license_index(), 2);
    assert!(
        about.get_license_text().contains("Version 3, 29 June 2007"),
        "the third text is the full GPL"
    );

    about.invoke_close_licenses();
    screen.advance(50);
    assert!(!about.get_licenses_visible());
    assert!(about.get_visible());

    about.invoke_close();
    screen.advance(50);
    assert!(!about.get_visible());

    let _ = std::fs::remove_dir_all(&data);
}
