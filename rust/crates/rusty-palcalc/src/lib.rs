//! Rusty PalCalc, the program: the Slint screens in `ui/` and the code that fills them
//! ([`app`]) from the app logic in `palcalc-app`. So far the window, the tab bar, the
//! **Load save** tab, the log file, `--self-check`, and the "Something went wrong" box;
//! the other tabs come next.

slint::include_modules!();

pub mod app;
pub mod headless;

/// The first line of `--self-check` and of the log.
pub fn name_and_version() -> String {
    format!("Rusty PalCalc {}", env!("CARGO_PKG_VERSION"))
}
