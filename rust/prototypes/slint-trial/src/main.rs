//! `slint-trial` opens the trial window. `slint-trial --screenshot <folder>` instead draws
//! each tab off screen into PNG files, without opening a window.

use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--screenshot") {
        let folder = PathBuf::from(args.get(1).map_or("screenshots", String::as_str));
        std::fs::create_dir_all(&folder)?;
        let screen = slint_trial::headless::install(1100, 720);
        let ui = slint_trial::build()?;
        slint::ComponentHandle::show(&ui)?;
        for (tab, name) in [(0, "1-dropdown"), (1, "2-tree"), (2, "3-about")] {
            ui.set_current_tab(tab);
            screen.advance(500);
            let path = folder.join(format!("{name}.png"));
            screen.screenshot(&path)?;
            println!("wrote {}", path.display());
        }
        // The dropdown open, filtered to "lam".
        ui.set_current_tab(0);
        screen.advance(500);
        screen.click(ui.get_dropdown_x() + 40.0, ui.get_dropdown_y() + 18.0);
        screen.type_text("lam");
        let path = folder.join("4-dropdown-open.png");
        screen.screenshot(&path)?;
        println!("wrote {}", path.display());
        return Ok(());
    }

    let ui = slint_trial::build()?;
    slint::ComponentHandle::run(&ui)?;
    Ok(())
}
