//! Drives the window without a screen and checks the Solve tab: a bad number blocks Run,
//! a click on Run finishes a short search, and clearing the Pal drops the outcome.
//! A restart keeps the number boxes (they're settings) and starts with no paths.
//!
//! The sentences are locked by palcalc-app's `tests/solve_parity.rs`.
//! This checks that the window shows them and that Run reaches the solver. The world is
//! the made-up one from palcalc-savegame's tests. The test sets wild pals to 0, and the
//! made-up owned Pals have no gender, so the search has nothing to breed and finishes
//! immediately.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use palcalc_app::saves::load_save;
use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background, Options, SAVE_DELAY};
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{Nav, Solve, Target};
use slint::ComponentHandle;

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

/// The Run button is the only green on Solve (Next is red until a search has paths).
fn click_green(screen: &Screen, shot: &Path) -> (f32, f32) {
    screen.advance(50);
    screen.screenshot(shot).unwrap();
    let image = image::open(shot).unwrap().into_rgb8();
    let (width, height) = image.dimensions();
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut count = 0u32;
    for (x, y, pixel) in image.enumerate_pixels() {
        let [r, g, b] = pixel.0;
        // #2e7d32, plus the antialiased edge.
        if g > 90 && g > r.saturating_add(40) && g > b.saturating_add(40) {
            count += 1;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    assert!(
        count > 20,
        "Run should be a green button ({count} green pixels)"
    );
    let w = max_x - min_x;
    let h = max_y - min_y;
    assert!(
        w < 400 && h < 80,
        "the green area should be the button, not the page ({w}x{h})"
    );
    let (x, y) = ((min_x + max_x) as f32 / 2.0, (min_y + max_y) as f32 / 2.0);
    screen.click(x, y);
    (x, y)
}

#[test]
fn solve_tab() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("solve-screen");
    let folder = world(&root.join("worlds"));
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);

    let app = open(&data, &screen);
    app.load_path(&folder);
    let catalogs = Catalogs::new(GameData::embedded());
    let lamball = catalogs
        .species
        .iter()
        .position(|s| s.name == "Lamball")
        .expect("Lamball");
    app.ui
        .global::<Target>()
        .invoke_species_picked(lamball as i32);

    let nav = app.ui.global::<Nav>();
    let solve = app.ui.global::<Solve>();
    nav.invoke_select_tab(3);
    assert_eq!(nav.get_current_tab(), 3);
    assert_eq!(solve.get_readiness(), "Ready to search.");
    assert!(solve.get_can_run());
    assert_eq!(nav.get_next_label(), "Run Solver First");

    solve.invoke_box_edited(0, "nope".into());
    assert!(
        solve
            .get_readiness()
            .contains("Breeding steps needs a whole number"),
        "{}",
        solve.get_readiness()
    );
    assert!(!solve.get_can_run());

    // One breeding step, one solver pass, no wild pals, one thread: nothing to breed.
    solve.invoke_box_edited(0, "1".into());
    solve.invoke_box_edited(2, "1".into());
    solve.invoke_box_edited(1, "0".into());
    solve.invoke_box_edited(3, "1".into());
    assert_eq!(solve.get_readiness(), "Ready to search.");
    assert!(solve.get_can_run());

    // Next on Solve scrolls to Run instead of changing tabs.
    nav.invoke_next();
    assert_eq!(nav.get_current_tab(), 3);
    assert_eq!(solve.get_scroll_run(), 1, "Next bumps the scroll counter");
    let shot = root.join("run-button.png");
    click_green(&screen, &shot);

    let outcome = solve.get_outcome().to_string();
    assert!(
        outcome.starts_with("Found ") || outcome.starts_with("No breeding path"),
        "a finished search, got: {outcome} ({})",
        solve.get_status()
    );
    assert!(!solve.get_outcome_is_error(), "{outcome}");
    assert!(
        solve.get_status().starts_with("Finished"),
        "{}",
        solve.get_status()
    );
    // The search has ended, so Run is back and the target is still Lamball.
    assert!(solve.get_show_run());
    assert!(!solve.get_show_pause());
    assert!(solve.get_can_run());

    // Clearing the Pal drops the outcome. The number boxes stay (they're settings).
    app.ui.global::<Target>().invoke_species_cleared();
    assert!(!solve.get_has_outcome(), "{}", solve.get_outcome());
    assert!(!solve.get_has_paths());
    assert_eq!(solve.get_breeding(), "1");

    // Avoid Philanthropist Pals starts off; it's a setting too.
    assert!(!solve.get_avoid_philanthropist());
    solve.invoke_avoid_philanthropist_toggled();
    assert!(solve.get_avoid_philanthropist());

    // The boxes are written once the changes stop. Closing the real window also
    // writes them; this test never closes that way, so wait the delay out.
    screen.advance(u64::try_from(SAVE_DELAY.as_millis()).unwrap() + 100);
    drop(app);
    let app = open(&data, &screen);
    app.load_path(&folder);
    let solve = app.ui.global::<Solve>();
    app.ui.global::<Nav>().invoke_select_tab(3);
    assert!(!solve.get_has_outcome(), "paths are not saved");
    assert!(!solve.get_has_paths());
    assert_eq!(solve.get_breeding(), "1", "the number box is a setting");
    assert!(solve.get_avoid_philanthropist(), "so is the checkbox");
    assert_eq!(solve.get_readiness(), "Choose a species on the Target tab.");

    // A long path must open a tall steps card. The card used to stay a few lines
    // high because its height sat on the layout inside the rectangle.
    let lines = (1..=40)
        .map(|i| format!("Step {i}: breed this pal, then move the egg to a box."))
        .collect::<Vec<_>>()
        .join("\n");
    solve.set_has_outcome(true);
    solve.set_outcome("Found 4 breeding paths, fastest first.".into());
    solve.set_has_paths(true);
    solve.set_selected(0);
    solve.set_path_text(lines.into());
    // Draw once so the new section has a place on the page. The scroll waits a
    // frame: ensure-visible before that draw still sees the page without the steps.
    let shot = root.join("steps-box.png");
    screen.advance(50);
    screen.screenshot(&shot).unwrap();
    app.scroll_solve_after_layout();
    screen.advance(50);
    let (tall, wide, inset) = steps_card_size(&screen, &shot);
    assert!(
        tall >= 500 && wide >= 800,
        "the breeding steps card should fill the column and grow toward 560px, measured {wide}x{tall}"
    );
    assert!(
        inset <= 80,
        "the steps should start at the left of the card, inset {inset}px"
    );
}

fn is_card(pixel: image::Rgb<u8>) -> bool {
    let [r, g, b] = pixel.0;
    r.abs_diff(0x2b) <= 2 && g.abs_diff(0x2b) <= 2 && b.abs_diff(0x2b) <= 2
}

/// Size of the steps card (#2b2b2b), and how far the first line sits from its
/// left edge. Text covers the left of the card, so the width is the columns
/// whose card color runs the full height.
fn steps_card_size(screen: &Screen, shot: &Path) -> (u32, u32, u32) {
    screen.screenshot(shot).unwrap();
    let image = image::open(shot).unwrap().into_rgb8();
    let (width, height) = image.dimensions();
    let mut best_h = 0u32;
    let mut wide = 0u32;
    for x in 0..width {
        let mut run = 0u32;
        let mut longest = 0u32;
        for y in 0..height {
            if is_card(*image.get_pixel(x, y)) {
                run += 1;
                longest = longest.max(run);
            } else {
                run = 0;
            }
        }
        best_h = best_h.max(longest);
        if longest > 400 {
            wide += 1;
        }
    }
    // The card's left edge is the widest band of card color (its padding).
    let mut card_left = 0u32;
    let mut band = 0u32;
    for y in 0..height {
        let mut count = 0u32;
        let mut left = width;
        for x in 0..width {
            if is_card(*image.get_pixel(x, y)) {
                count += 1;
                left = left.min(x);
            }
        }
        if count > band {
            band = count;
            card_left = left;
        }
    }
    let mut inset = width;
    for y in 0..height {
        let mut text_x = None;
        let mut on_card = false;
        for x in 0..width {
            let pixel = *image.get_pixel(x, y);
            if is_card(pixel) {
                on_card = true;
            }
            let [r, g, b] = pixel.0;
            if r > 180 && g > 180 && b > 180 {
                text_x = Some(x);
                break;
            }
        }
        if on_card && let Some(x) = text_x {
            inset = inset.min(x.saturating_sub(card_left));
        }
    }
    (best_h, wide, inset)
}
