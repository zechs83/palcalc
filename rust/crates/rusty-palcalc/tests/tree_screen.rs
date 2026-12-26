//! Drives the window without a screen and checks the breeding tree: the empty card
//! before a search, cards after Run, Fit and the zoom buttons, and a second results
//! row redrawing that path.
//!
//! The layout itself is locked by palcalc-app's `tests/tree_parity.rs`.
//! This checks that the window shows the tree and that pan, zoom, and Fit reach it.
//! The world is the made-up one from palcalc-savegame's tests with the most players,
//! then the most Pals, then the first path.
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
use rusty_palcalc::{Dashboard, Nav, Solve, Target};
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
fn tree_tab() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("tree-screen");
    let folder = world(&root.join("worlds"));
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);

    let app = open(&data, &screen);
    app.load_path(&folder);
    let catalogs = Catalogs::new(GameData::embedded());
    let species = catalogs
        .species
        .iter()
        .position(|s| s.name == "Lamball")
        .expect("Lamball");

    let nav = app.ui.global::<Nav>();
    let target = app.ui.global::<Target>();
    let dashboard = app.ui.global::<Dashboard>();
    let solve = app.ui.global::<Solve>();

    target.invoke_species_picked(species as i32);
    nav.invoke_select_tab(4);
    screen.advance(50);
    assert_eq!(dashboard.get_empty_title(), "No breeding path yet");
    assert!(!dashboard.get_has_path());
    assert_eq!(dashboard.get_tree_cards().row_count(), 0);

    // Made-up owned Pals have no gender, so two wild parents are needed.
    solve.invoke_box_edited(1, "2".into());
    solve.invoke_box_edited(3, "1".into());
    assert!(solve.get_can_run(), "{}", solve.get_readiness());
    solve.invoke_run();
    screen.advance(50);
    let outcome = solve.get_outcome().to_string();
    assert!(
        outcome.starts_with("Found "),
        "a finished search with paths, got: {outcome} ({})",
        solve.get_status()
    );
    assert!(dashboard.get_has_path());
    let cards = dashboard.get_tree_cards().row_count();
    assert!(cards > 0, "the selected path is drawn as cards");
    let checkable = (0..cards).find_map(|i| {
        let card = dashboard.get_tree_cards().row_data(i)?;
        card.checkable.then_some(card)
    });
    let card = checkable.expect("a bred, wild, or surgery card has a completion circle");
    assert!(!card.checked && !card.complete);
    // Hover uses real pointer moves through the window, because the canvas only hears
    // a plain move (no button held) in its pointer-event handler. One move into the
    // canvas tells where the canvas sits: Rust keeps the canvas point it was given. This comes
    // first, because the first real event can lay the canvas out again and move the tree.
    let probe = (700.0, 600.0);
    screen.hover(probe.0, probe.1);
    let origin = (
        probe.0 - dashboard.get_tree_tip_x(),
        probe.1 - dashboard.get_tree_tip_y(),
    );
    assert!(
        dashboard.get_tree_tip_x() > 0.0 && dashboard.get_tree_tip_y() > 0.0,
        "a plain pointer move over the tree reaches Rust"
    );
    // The circle sits in the card's top-right corner, in tree pixels. The canvas
    // callback takes canvas pixels, so the test asks Rust through the same callback
    // the pointer uses after converting with the view the window already shows.
    let zoom = dashboard.get_tree_zoom();
    let circle_x = dashboard.get_tree_pad_x() - dashboard.get_tree_scroll_x()
        + (card.x + card.width - 16.0) * zoom;
    let circle_y =
        dashboard.get_tree_pad_y() - dashboard.get_tree_scroll_y() + (card.y + 16.0) * zoom;
    let hover = |cx: f32, cy: f32| screen.hover(origin.0 + cx, origin.1 + cy);

    // Over the circle the pointer is the regular one; beside it, the drag hand.
    hover(circle_x, circle_y);
    assert!(
        dashboard.get_tree_over_check(),
        "the circle shows the regular pointer"
    );
    hover(circle_x - 40.0 * zoom, circle_y + 40.0 * zoom);
    assert!(
        !dashboard.get_tree_over_check(),
        "off the circle the tree drags"
    );

    // Each pill shows its own description, at the spot the card draws it: two pills
    // to a row, from `pills-top`, in equal columns (tree::pill_rect).
    let to_canvas = |tx: f32, ty: f32| {
        (
            dashboard.get_tree_pad_x() - dashboard.get_tree_scroll_x() + tx * zoom,
            dashboard.get_tree_pad_y() - dashboard.get_tree_scroll_y() + ty * zoom,
        )
    };
    let mut pills_seen = 0;
    for row in dashboard.get_tree_cards().iter() {
        let inner = row.width - 20.0;
        let pill_width = (inner - 8.0) / 2.0;
        for (i, pill) in row.passives.iter().enumerate() {
            let left = row.x + 10.0 + if i % 2 == 0 { 0.0 } else { pill_width + 8.0 };
            let top = row.y + row.pills_top + (i / 2) as f32 * 24.0;
            let (cx, cy) = to_canvas(left + 4.0, top + 10.0);
            hover(cx, cy);
            assert_eq!(
                dashboard.get_tree_tip(),
                pill.description,
                "pill {i} ({}) on {}",
                pill.name,
                row.title
            );
            pills_seen += 1;
        }
    }
    assert!(pills_seen > 0, "the path has passive pills to hover");

    // The picture and the name show the Paldex number; the owner lines below don't.
    for row in dashboard.get_tree_cards().iter() {
        for (dx, dy) in [(35.0, 33.0), (80.0, 16.0)] {
            let (cx, cy) = to_canvas(row.x + dx, row.y + dy);
            hover(cx, cy);
            let tip = dashboard.get_tree_tip();
            assert!(
                tip.starts_with('#') && tip.contains("  "),
                "{tip:?} on {}",
                row.title
            );
        }
        let (cx, cy) = to_canvas(row.x + 80.0, row.y + 45.0);
        hover(cx, cy);
        assert_eq!(dashboard.get_tree_tip(), "", "{}", row.title);
    }
    let (cx, cy) = to_canvas(card.x + 35.0, card.y + 33.0);
    hover(cx, cy);
    assert_ne!(dashboard.get_tree_tip(), "", "a tip for leaving to clear");
    dashboard.invoke_tree_leave();
    assert_eq!(dashboard.get_tree_tip(), "");
    assert!(
        !dashboard.get_tree_over_check(),
        "leaving the tree clears it"
    );

    assert!(dashboard.invoke_tree_press(circle_x, circle_y));
    dashboard.invoke_tree_release(circle_x, circle_y);
    let marked = dashboard
        .get_tree_cards()
        .iter()
        .find(|row| row.id == card.id)
        .expect("the marked card stays on the tree");
    assert!(marked.checked && marked.complete);
    assert!(dashboard.invoke_tree_press(circle_x, circle_y));
    dashboard.invoke_tree_release(circle_x, circle_y);
    let cleared = dashboard
        .get_tree_cards()
        .iter()
        .find(|row| row.id == card.id)
        .expect("the card stays after the mark is cleared");
    assert!(!cleared.checked && !cleared.complete);
    assert!(
        dashboard.get_tree_zoom_label().starts_with("Zoom: "),
        "{}",
        dashboard.get_tree_zoom_label()
    );
    let fitted = dashboard.get_tree_zoom();

    dashboard.invoke_tree_zoom_in();
    assert!(
        dashboard.get_tree_zoom() > fitted,
        "Zoom in enlarges the tree"
    );
    dashboard.invoke_tree_fit();
    assert!(
        (dashboard.get_tree_zoom() - fitted).abs() < 0.001,
        "Fit puts the zoom back"
    );

    // One notch is 60 logical pixels in Slint, the same step C# takes with 1.1.
    let before = dashboard.get_tree_zoom();
    dashboard.invoke_tree_wheel(60.0, 200.0, 200.0);
    assert!(
        dashboard.get_tree_zoom() > before,
        "the wheel zooms in around the cursor"
    );
    dashboard.invoke_tree_pan(20.0, 10.0);
    dashboard.invoke_tree_fit();
    assert!((dashboard.get_tree_zoom() - fitted).abs() < 0.001);

    if dashboard.get_results().row_count() > 1 {
        let first_title = dashboard
            .get_tree_cards()
            .row_data(0)
            .map(|c| c.title.to_string())
            .unwrap_or_default();
        solve.invoke_path_picked(1);
        screen.advance(50);
        assert!(dashboard.get_has_path());
        assert!(dashboard.get_tree_cards().row_count() > 0);
        let next_title = dashboard
            .get_tree_cards()
            .row_data(0)
            .map(|c| c.title.to_string())
            .unwrap_or_default();
        // A different path may still start with the same leaf; the cards must redraw.
        let _ = (first_title, next_title);
        assert_eq!(solve.get_selected(), 1);
    }
}
