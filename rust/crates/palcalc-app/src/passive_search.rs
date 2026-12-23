//! The Search Passive Skills panel (C# `PassivesSearchWindow`): every standard passive
//! with its tier, name, and description, filtered as you type and sorted by a column.
//!
//! A passive is listed when its name or description contains the search text (case
//! ignored), or is a close fuzzy match: FuzzySharp's weighted ratio above 70 ([`fuzzy`]).
//! An empty search lists them all. The list starts in name order; clicking a column sorts
//! by it, and clicking it again reverses it. `tests/passive_search_parity.rs` compares the
//! results with the original's rule.
//!
//! Known differences: the original drops its column sort whenever the search text
//! changes; here the sort stays. A passive with no description is searched as if its
//! description were empty (the original would fail on one, but the game data has none).
//!
//! [`fuzzy`]: crate::fuzzy

use palcalc_data::{GameData, PassiveIdx};

use crate::fuzzy::weighted_ratio;
use crate::remembered::culture_compare;

/// One passive in the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassiveRow {
    pub skill: PassiveIdx,
    pub name: String,
    pub description: String,
    /// The game's rank: below 0 is a bad passive, 4 and up the rarest.
    pub rank: i32,
}

/// The English name as the original shows it: the data's English name, else its name,
/// else (no names at all) the internal name.
fn english_name(p: &palcalc_data::PassiveSkill) -> String {
    let name = || (!p.name.is_empty()).then(|| p.name.clone());
    match &p.localized_names {
        Some(names) => names
            .get("en")
            .map(str::to_owned)
            .or_else(name)
            .unwrap_or_else(|| p.internal_name.clone()),
        None => p.internal_name.clone(),
    }
}

/// The English description as the original shows it, or empty.
fn english_description(p: &palcalc_data::PassiveSkill) -> String {
    match &p.localized_descriptions {
        Some(texts) => texts
            .get("en")
            .map(str::to_owned)
            .or_else(|| p.description.clone())
            .unwrap_or_default(),
        None => String::new(),
    }
}

/// Every standard passive, in name order (culture order, like .NET's `OrderBy`).
pub fn rows(db: &GameData) -> Vec<PassiveRow> {
    let mut rows: Vec<PassiveRow> = db
        .standard_passives()
        .map(|skill| {
            let p = db.passive(skill);
            PassiveRow {
                skill,
                name: english_name(p),
                description: english_description(p),
                rank: p.rank,
            }
        })
        .collect();
    rows.sort_by(|a, b| culture_compare(&a.name, &b.name));
    rows
}

/// .NET `OrdinalIgnoreCase`: each character in upper case where that's one character.
fn fold(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

/// The original's rule for one text: it contains the search (case ignored), or the
/// lowercased search and text have a weighted ratio above 70.
pub fn matches(query: &str, text: &str) -> bool {
    fold(text).contains(&fold(query))
        || weighted_ratio(&query.to_lowercase(), &text.to_lowercase()) > 70
}

/// The rows to list for a search, as places in `rows`, in `rows` order.
pub fn search(rows: &[PassiveRow], query: &str) -> Vec<usize> {
    (0..rows.len())
        .filter(|&i| {
            query.is_empty()
                || matches(query, &rows[i].name)
                || matches(query, &rows[i].description)
        })
        .collect()
}

/// A column of the panel's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Tier,
    Name,
    Description,
}

/// How the table is sorted. No column means name order (the list's own order).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sort {
    pub column: Option<Column>,
    pub descending: bool,
}

impl Sort {
    /// A click on a column header (C# `GridViewSort.ApplySort`): the same column again
    /// flips the direction, another column starts ascending.
    pub fn clicked(self, column: Column) -> Sort {
        let descending = self.column == Some(column) && !self.descending;
        Sort {
            column: Some(column),
            descending,
        }
    }
}

/// Puts `shown` (places in `rows`) in the table's order. Ties keep name order.
pub fn sort(rows: &[PassiveRow], shown: &mut [usize], sort: Sort) {
    let Some(column) = sort.column else {
        shown.sort_unstable();
        return;
    };
    shown.sort_unstable();
    shown.sort_by(|&a, &b| {
        let (a, b) = (&rows[a], &rows[b]);
        let order = match column {
            Column::Tier => a.rank.cmp(&b.rank),
            Column::Name => culture_compare(&a.name, &b.name),
            Column::Description => culture_compare(&a.description, &b.description),
        };
        if sort.descending {
            order.reverse()
        } else {
            order
        }
    });
}

/// The rows the panel shows for a search and a sort, as places in `rows`.
pub fn shown(rows: &[PassiveRow], query: &str, order: Sort) -> Vec<usize> {
    let mut list = search(rows, query);
    sort(rows, &mut list, order);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, rank: i32) -> PassiveRow {
        PassiveRow {
            skill: PassiveIdx(0),
            name: name.into(),
            description: String::new(),
            rank,
        }
    }

    #[test]
    fn clicking_a_column_twice_reverses_it() {
        let s = Sort::default().clicked(Column::Tier);
        assert_eq!((s.column, s.descending), (Some(Column::Tier), false));
        let s = s.clicked(Column::Tier);
        assert!(s.descending);
        let s = s.clicked(Column::Name);
        assert_eq!((s.column, s.descending), (Some(Column::Name), false));
    }

    #[test]
    fn ties_keep_name_order() {
        let rows = vec![row("A", 1), row("B", 3), row("C", 1)];
        let mut shown = vec![2, 1, 0];
        sort(&rows, &mut shown, Sort::default().clicked(Column::Tier));
        assert_eq!(shown, [0, 2, 1]);
        let mut shown = vec![0, 1, 2];
        sort(
            &rows,
            &mut shown,
            Sort::default().clicked(Column::Tier).clicked(Column::Tier),
        );
        assert_eq!(shown, [1, 0, 2]);
    }

    #[test]
    fn matching_ignores_case_and_allows_typos() {
        assert!(matches("SWIFT", "Swift"));
        assert!(matches("swfit", "Swift"));
        assert!(!matches("zzzz", "Swift"));
    }
}
