//! Drives the trial window off screen, the way a user would: clicks, typing, the mouse
//! wheel, and dragging. Slint allows one platform per process, so everything runs in one
//! test, in order.

use slint::Model;
use slint_trial::headless;

#[test]
fn the_trial_window_works_like_a_user_expects() {
    let screen = headless::install(1100, 720);
    let ui = slint_trial::build().expect("the window builds");
    slint::ComponentHandle::show(&ui).expect("the window shows");
    screen.advance(500);

    // --- Searchable dropdown ---------------------------------------------------------
    let (x, y) = (ui.get_dropdown_x() + 40.0, ui.get_dropdown_y() + 18.0);
    let all = ui.get_pal_options().row_count();
    assert!(all > 200, "the list starts with every Pal ({all})");

    // Typing filters the list; Enter picks the first match and closes the list.
    screen.click(x, y);
    screen.type_text("lamba");
    assert_eq!(
        ui.get_pal_options().row_count(),
        1,
        "only Lamball matches 'lamba'"
    );
    screen.press_enter();
    assert_eq!(ui.get_picked_name(), "Lamball");

    // Opening it again shows every Pal, and one click on a row picks it.
    screen.click(x, y);
    assert_eq!(
        ui.get_pal_options().row_count(),
        all,
        "reopening clears the search"
    );
    screen.type_text("cat");
    let first = ui.get_pal_options().row_data(0).unwrap().name;
    // Rows start below the 36 px box, 6 px padding, and the search box (about 36 px).
    let first_row_y = ui.get_dropdown_y() + 36.0 + 2.0 + 6.0 + 36.0 + 6.0 + 17.0;
    screen.click(x, first_row_y);
    assert_eq!(ui.get_picked_name(), first, "a single click picks the row");

    // The list closed on that click: clicking where the second row was changes nothing.
    screen.click(x, first_row_y + 34.0);
    assert_eq!(
        ui.get_picked_name(),
        first,
        "the list closed after the first click"
    );

    // --- Breeding tree ---------------------------------------------------------------
    ui.set_current_tab(1);
    screen.advance(500);
    let fit_zoom = ui.get_tree_zoom();
    assert!(
        fit_zoom > 0.2 && fit_zoom <= 1.0,
        "the tree starts fitted ({fit_zoom})"
    );

    // Where the target card's top-left corner is on screen.
    let target = (0..ui.get_tree_cards().row_count())
        .map(|row| ui.get_tree_cards().row_data(row).unwrap())
        .find(|card| card.target)
        .unwrap();
    let on_screen = |card_x: f32, card_y: f32| {
        let zoom = ui.get_tree_zoom();
        (
            ui.get_canvas_x() + ui.get_tree_viewport_x() + ui.get_tree_content_x() + card_x * zoom,
            ui.get_canvas_y() + ui.get_tree_viewport_y() + ui.get_tree_content_y() + card_y * zoom,
        )
    };
    let corner = on_screen(target.x, target.y);
    assert!(corner.0 > ui.get_canvas_x() && corner.0 < ui.get_canvas_x() + ui.get_canvas_width());

    // The wheel zooms in. Once the tree is bigger than the canvas, each notch keeps the
    // tree point under the cursor where it was (to within a pixel); while it still fits,
    // the tree stays centered instead.
    let (cx, cy) = (corner.0 + 20.0, corner.1 + 20.0);
    for _ in 0..5 {
        screen.scroll(cx, cy, 120.0);
    }
    let zoomed = ui.get_tree_zoom();
    assert!(
        zoomed > fit_zoom * 1.9,
        "the wheel zoomed in ({fit_zoom} -> {zoomed})"
    );
    let origin = on_screen(0.0, 0.0);
    let under_cursor = ((cx - origin.0) / zoomed, (cy - origin.1) / zoomed);
    screen.scroll(cx, cy, 120.0);
    assert!(ui.get_tree_zoom() > zoomed);
    let after = on_screen(under_cursor.0, under_cursor.1);
    assert!(
        (after.0 - cx).abs() <= 1.0 && (after.1 - cy).abs() <= 1.0,
        "the point under the cursor stays put: {:?} -> {after:?}",
        (cx, cy)
    );

    // Dragging an empty spot pans the tree by the same distance.
    let before = ui.get_tree_viewport_x();
    let empty = (
        ui.get_canvas_x() + 30.0,
        ui.get_canvas_y() + ui.get_canvas_height() - 30.0,
    );
    screen.drag(empty, (empty.0 + 150.0, empty.1));
    let moved = ui.get_tree_viewport_x() - before;
    assert!(
        (moved - 150.0).abs() <= 2.0,
        "dragging 150 px panned {moved} px"
    );

    // The wheel the other way zooms out, never below the limit.
    for _ in 0..40 {
        screen.scroll(cx, cy, -120.0);
    }
    assert!((ui.get_tree_zoom() - 0.2).abs() < 1e-4, "zoom stops at 20%");

    // Fit shows the whole tree again.
    let fit_button = (
        ui.get_canvas_x() + ui.get_canvas_width() - 12.0 - 150.0,
        ui.get_canvas_y() + 12.0 + 17.0,
    );
    screen.click(fit_button.0, fit_button.1);
    assert!(
        (ui.get_tree_zoom() - fit_zoom).abs() < 1e-4,
        "Fit restores {fit_zoom}, got {}",
        ui.get_tree_zoom()
    );
    assert_eq!(ui.get_tree_viewport_x(), 0.0);
}
