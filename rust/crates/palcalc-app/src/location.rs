//! Where a Pal is, as the app writes it: "Palbox (Tab 2 at (3,4))" (C#
//! `PalLocationFormatter` and `PalDisplayCoord`).

use palcalc_savegame::{LocationType, PalLocation};

/// Columns and rows of each container (C# `GameSettings.LocationTypeGridWidths` and
/// `LocationTypeGridHeights`). `None` rows: one long list without tabs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Grids {
    pub sizes: Vec<(LocationType, i32, Option<i32>)>,
}

impl Default for Grids {
    /// The game's sizes, as C# `GameSettings` starts with them.
    fn default() -> Self {
        use LocationType::*;
        Grids {
            sizes: vec![
                (PlayerParty, 5, None),
                (Palbox, 6, Some(5)),
                (Base, 5, None),
                (ViewingCage, 6, None),
                (DimensionalPalStorage, 6, Some(5)),
                (GlobalPalStorage, 6, Some(5)),
                // Not real, just so it's defined.
                (Custom, 8, None),
            ],
        }
    }
}

impl Grids {
    /// The size, if it can place a slot (C# `UsableGrid`).
    pub(crate) fn usable(&self, location_type: LocationType) -> Option<(i32, Option<i32>)> {
        let &(_, columns, rows) = self.sizes.iter().find(|(t, ..)| *t == location_type)?;
        if columns <= 0 || rows.is_some_and(|r| r <= 0) {
            return None;
        }
        Some((columns, rows))
    }
}

/// C# `PalLocationFormatter.Format`.
pub fn format_location(location: &PalLocation, grids: &Grids) -> String {
    let name = location.location_type.code();
    if location.location_type == LocationType::PlayerParty {
        return format!("{name} (Slot #{})", location.index + 1);
    }
    let Some((columns, rows)) = grids
        .usable(location.location_type)
        .or_else(|| Grids::default().usable(location.location_type))
    else {
        return format!("{name} (Slot #{})", location.index + 1);
    };
    format!("{name} ({})", display_coord(columns, rows, location.index))
}

/// Location lines in the same words as the breeding tree (C# `BreedingTreeLocation`):
/// "Palbox, tab 2 at (1,1)", "A base, slot (1,1)", "Party, slot 1".
pub fn format_tree_location(location: &PalLocation, grids: &Grids) -> String {
    let grid = grids
        .usable(location.location_type)
        .or_else(|| Grids::default().usable(location.location_type));
    match location.location_type {
        LocationType::PlayerParty => format!("Party, slot {}", location.index + 1),
        LocationType::Palbox => tabbed("Palbox", grid, location),
        LocationType::DimensionalPalStorage => tabbed("Dim. storage", grid, location),
        LocationType::GlobalPalStorage => tabbed("Global palbox", grid, location),
        LocationType::Base => slot_text("A base, slot", grid, location),
        LocationType::ViewingCage => slot_text("Viewing cage at", grid, location),
        LocationType::Custom => {
            if location.container_id.trim().is_empty() {
                "Custom container".into()
            } else {
                format!("Custom container {}", location.container_id)
            }
        }
    }
}

fn tabbed(label: &str, grid: Option<(i32, Option<i32>)>, location: &PalLocation) -> String {
    let Some((columns, rows)) = grid else {
        return label.to_owned();
    };
    let (tab, column, row) = tree_coord(columns, rows, location.index);
    match tab {
        Some(tab) => format!("{label}, tab {tab} at ({column},{row})"),
        None => format!("{label}, slot ({column},{row})"),
    }
}

fn slot_text(label: &str, grid: Option<(i32, Option<i32>)>, location: &PalLocation) -> String {
    let Some((columns, rows)) = grid else {
        return label.to_owned();
    };
    let (_, column, row) = tree_coord(columns, rows, location.index);
    format!("{label} ({column},{row})")
}

/// Tab, column, and row, counting from 1 (C# `PalDisplayCoord.FromLocation`).
fn tree_coord(columns: i32, rows: Option<i32>, slot: i32) -> (Option<i32>, i32, i32) {
    let mut slot = slot;
    let mut tab = None;
    if let Some(rows) = rows {
        let per_tab = columns * rows;
        let t = (slot - slot % per_tab) / per_tab;
        slot -= t * per_tab;
        tab = Some(t + 1);
    }
    let row = (slot - slot % columns) / columns;
    let column = slot - row * columns;
    (tab, column + 1, row + 1)
}

/// C# `PalDisplayCoord.FromLocation(...).ToString()`: "Tab 1 at (3,2)" or "Slot (3,2)",
/// counting from 1, column first.
fn display_coord(columns: i32, rows: Option<i32>, slot: i32) -> String {
    let mut slot = slot;
    let mut tab = None;
    if let Some(rows) = rows {
        let per_tab = columns * rows;
        let t = (slot - slot % per_tab) / per_tab;
        slot -= t * per_tab;
        tab = Some(t);
    }
    let row = (slot - slot % columns) / columns;
    let column = slot - row * columns;
    match tab {
        Some(t) => format!("Tab {} at ({},{})", t + 1, column + 1, row + 1),
        None => format!("Slot ({},{})", column + 1, row + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(location_type: LocationType, index: i32) -> String {
        format_location(
            &PalLocation {
                container_id: String::new(),
                location_type,
                index,
            },
            &Grids::default(),
        )
    }

    #[test]
    fn places() {
        assert_eq!(at(LocationType::PlayerParty, 2), "PlayerParty (Slot #3)");
        assert_eq!(at(LocationType::Palbox, 0), "Palbox (Tab 1 at (1,1))");
        assert_eq!(at(LocationType::Palbox, 37), "Palbox (Tab 2 at (2,2))");
        assert_eq!(at(LocationType::Base, 7), "Base (Slot (3,2))");
    }
}
