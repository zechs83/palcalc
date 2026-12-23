//! Rusty PalCalc's app logic, without screens: what the app shows and keeps, built so the
//! screens (Phase 5) only lay it out.
//!
//! So far:
//! - the breeding-path text and the results table's labels ([`path_text`], [`results`]),
//!   with the path wording Rusty PalCalc shows (`tests/path_text_parity.rs` checks the
//!   path numbers against the C# solver);
//! - the files in `data/` beside the app ([`files`], with the JSON rules in [`json`]) and
//!   the settings they hold ([`remembered`]), locked by `tests/settings_parity.rs`;
//! - finding saves and turning a typed or picked path into a world folder ([`saves`], with
//!   .NET's path rules in [`dotnet_path`]), the Filters rules and owner names
//!   ([`sources`]), and the search settings the boxes give ([`search`])
//!   (`tests/saves_parity.rs`, `tests/sources_parity.rs`);
//! - the log file ([`log_file`], `tests/log_parity.rs`), Export Crash Log ([`crash_log`]),
//!   and `--self-check` ([`self_check`],
//!   `tests/self_check_parity.rs`);
//! - what the Load save screen shows ([`load_save`], `tests/load_save_parity.rs`) and the
//!   tab bar's Next button ([`navigation`]);
//! - what the Filters screen shows and how its boxes behave ([`filters`],
//!   `tests/filters_parity.rs`);
//! - the Passive Skill Presets a new copy starts with ([`builtin_presets`]);
//! - what the Target screen shows and how its pickers and presets behave ([`target`],
//!   `tests/target_parity.rs`), and the Search Passive Skills panel ([`passive_search`],
//!   with FuzzySharp's scores in [`fuzzy`]; `tests/passive_search_parity.rs`);
//! - what the Solve screen shows ([`solve`], `tests/solve_parity.rs`): the sentences,
//!   the surgery list, and the progress and outcome lines. The search itself runs in
//!   the window;
//! - the Breeding Dashboard & Tree workspace ([`dashboard`], `tests/dashboard_parity.rs`):
//!   Target Pals cards, their labels, Reset All Settings, and Start here next time;
//! - the breeding tree ([`tree`], `tests/tree_parity.rs`): cards, connectors, and zoom;
//! - the About overlay's credits and the license titles ([`about`]);
//! - Export Save CSV ([`csv_export`], `tests/csv_export_parity.rs`).

pub mod about;
pub mod builtin_presets;
pub mod crash_log;
pub mod csv_export;
pub mod dashboard;
pub mod dotnet_path;
pub mod english;
pub mod files;
pub mod filters;
pub mod fuzzy;
pub mod json;
pub mod load_save;
pub mod location;
pub mod log_file;
pub mod navigation;
pub mod passive_search;
pub mod path_text;
pub mod remembered;
pub mod results;
pub mod saved_paths;
pub mod saves;
pub mod search;
pub mod self_check;
pub mod solve;
pub mod sources;
pub mod target;
pub mod tree;

use palcalc_data::GameData;
use palcalc_savegame::{LocationType, PalInstance};
use palcalc_solver::native::SourcePal;
use palcalc_solver::protocol::Location;

pub use location::Grids;

/// What the text needs besides the search's answer.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub db: &'a GameData,
    /// The Pals given to the search, in the same order ([`source_pals`]).
    pub pals: &'a [PalInstance],
    /// Container sizes, for "Palbox (Tab 2 at (3,4))".
    pub grids: &'a Grids,
}

/// A save's Pals as the solver takes them, in the same order.
pub fn source_pals(pals: &[PalInstance]) -> Vec<SourcePal> {
    pals.iter().map(source_pal).collect()
}

/// One save Pal as the solver takes it.
pub fn source_pal(p: &PalInstance) -> SourcePal {
    SourcePal {
        pal: p.pal,
        gender: p.gender,
        passives: p.passives.clone(),
        attacks: p.attacks.clone(),
        location: match p.location.location_type {
            LocationType::PlayerParty => Location::PlayerParty,
            LocationType::Palbox => Location::Palbox,
            LocationType::Base => Location::Base,
            LocationType::ViewingCage => Location::ViewingCage,
            LocationType::Custom => Location::Custom,
            LocationType::DimensionalPalStorage => Location::DimensionalPalStorage,
            LocationType::GlobalPalStorage => Location::GlobalPalStorage,
        },
        owner: p.owner_player_id.clone(),
        level: p.level,
        iv_hp: p.iv_hp,
        iv_attack: p.iv_shot,
        iv_defense: p.iv_defense,
    }
}

/// C# `String.Join(" ", text.Split([' ', '\r', '\n', '\t'], RemoveEmptyEntries))`: runs of
/// spaces, tabs, and line breaks become one space, and the ends are trimmed.
pub(crate) fn clean(text: &str) -> String {
    text.split([' ', '\r', '\n', '\t'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// C# `"N0"` with the invariant culture: 1234567 → "1,234,567".
pub(crate) fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_like_csharp() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(-12_345), "-12,345");
    }

    #[test]
    fn clean_like_csharp() {
        assert_eq!(clean("  Big \t\r\n Lamb  "), "Big Lamb");
        assert_eq!(clean(" \n "), "");
    }
}
