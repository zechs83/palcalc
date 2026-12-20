//! The breeding table's lookups (C# `PalBreedingDB`), built once when the data is read.

use std::collections::HashMap;

use crate::GameData;
use crate::model::{BreedingRow, GenderedPal, PalIdx, RowIdx};

/// breeding.json's value for "can't get from this Pal to that one by breeding" (C#
/// `PalBreedingDB.NotReachableBreedingSteps`).
pub const NOT_REACHABLE_BREEDING_STEPS: i32 = 10000;

/// One parent and every Pal it can pair with to breed a given child.
pub type ParentPairs = (GenderedPal, Vec<GenderedPal>);

#[derive(Debug, Default)]
pub(crate) struct Tables {
    /// Rows for each pair of parents, in both orders (C# `BreedingByParent`).
    by_parents: HashMap<(PalIdx, PalIdx), Vec<RowIdx>>,
    /// Rows for each child, by Pal position (C# `BreedingRowsByChild`).
    by_child: Vec<Vec<RowIdx>>,
    /// Parent pairings for each child, by Pal position (C# `BreedingByChild`).
    parents_by_child: Vec<Vec<ParentPairs>>,
    /// `min_steps[from * pal count + to]` (C# `MinBreedingSteps`).
    min_steps: Vec<Option<i32>>,
}

impl GameData {
    pub(crate) fn set_breeding(
        &mut self,
        rows: Vec<BreedingRow>,
        steps: Vec<(PalIdx, PalIdx, i32)>,
    ) {
        let count = self.pals.len();
        let mut t = Tables {
            by_child: vec![Vec::new(); count],
            parents_by_child: vec![Vec::new(); count],
            min_steps: vec![None; count * count],
            ..Tables::default()
        };

        for (i, row) in rows.iter().enumerate() {
            let i = RowIdx::at(i);
            let (a, b) = (row.parent1.pal, row.parent2.pal);
            t.by_parents.entry((a, b)).or_default().push(i);
            // A Pal bred with itself is listed once.
            if a != b {
                t.by_parents.entry((b, a)).or_default().push(i);
            }
            t.by_child[row.child.index()].push(i);
        }

        for (child, rows_for_child) in t.by_child.iter().enumerate() {
            let pairs = &mut t.parents_by_child[child];
            for &r in rows_for_child {
                let row = &rows[r.index()];
                for parent in [row.parent1, row.parent2] {
                    let other = row
                        .other_gendered_parent(parent)
                        .expect("a row's parent is in the row");
                    let at = match pairs.iter().position(|(p, _)| *p == parent) {
                        Some(at) => at,
                        None => {
                            pairs.push((parent, Vec::new()));
                            pairs.len() - 1
                        }
                    };
                    if !pairs[at].1.contains(&other) {
                        pairs[at].1.push(other);
                    }
                }
            }
        }

        for (from, to, n) in steps {
            t.min_steps[from.index() * count + to.index()] = Some(n);
        }

        self.breeding = rows;
        self.breeding_tables = t;
    }

    /// The breeding row at a position.
    pub fn row(&self, row: RowIdx) -> &BreedingRow {
        &self.breeding[row.index()]
    }

    /// Rows these two Pals can breed, in either order, in file order. Usually one; Pals with
    /// gender rules (Wixen, Kativa) have one per pairing of genders.
    pub fn breeding_rows(&self, a: PalIdx, b: PalIdx) -> &[RowIdx] {
        self.breeding_tables
            .by_parents
            .get(&(a, b))
            .map_or(&[], Vec::as_slice)
    }

    /// Rows that breed this child, in file order.
    pub fn rows_for_child(&self, child: PalIdx) -> &[RowIdx] {
        &self.breeding_tables.by_child[child.index()]
    }

    /// Every parent that can breed this child, each with the Pals it can pair with, in the
    /// order C# lists them.
    pub fn parent_pairs_for_child(&self, child: PalIdx) -> &[ParentPairs] {
        &self.breeding_tables.parents_by_child[child.index()]
    }

    /// Fewest breedings from one Pal to reach another; [`NOT_REACHABLE_BREEDING_STEPS`] when
    /// there's no way, `None` when breeding.json leaves the pair out.
    pub fn min_breeding_steps(&self, from: PalIdx, to: PalIdx) -> Option<i32> {
        self.breeding_tables.min_steps[from.index() * self.pals.len() + to.index()]
    }
}
