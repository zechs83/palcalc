//! `data/paths.json`: each Target Pal card's last breeding paths, so a card's tree is
//! back after a restart until that card is run again. There's no C# counterpart, so the
//! file is plain serde JSON rather than the System.Text.Json rules in [`crate::json`].
//!
//! A card keeps only the paths the window shows and the Pals those paths use. Pals,
//! passives, and attacks are stored by their place in the game data, so the file records
//! a fingerprint of that data and is ignored when the data changes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

use palcalc_data::GameData;
use palcalc_savegame::PalInstance;
use palcalc_solver::native::{Solution, Step, StepKind};
use serde::{Deserialize, Serialize};

use crate::location::Grids;

/// The file's name in the data folder.
pub const PATHS_FILE: &str = "paths.json";

/// Bumped when the layout changes; an older file is ignored.
pub const FORMAT: u32 = 1;

/// Added to the outcome when the save has changed since the search.
pub const OLDER_SAVE_NOTE: &str = "These paths are from an earlier search; your save has changed since. Run again for current Pals.";

/// One card's last finished search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPaths {
    /// The world folder the search used. The paths only show while that world is loaded.
    pub world_folder: String,
    /// When that save last changed, in milliseconds since 1970 (UTC).
    pub save_modified_ms: u64,
    pub selected: i32,
    pub outcome: String,
    pub status: String,
    pub elapsed: String,
    pub grids: Grids,
    pub solution: Solution,
    /// The owned Pals the paths use; `solution`'s owned steps point into this list.
    pub pals: Vec<PalInstance>,
}

/// The whole file: card id → that card's paths.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathsFile {
    pub format: u32,
    /// [`GameData::embedded_fingerprint`] in hex, when the file was written.
    pub game_data: String,
    pub cards: BTreeMap<String, SavedPaths>,
}

impl Default for PathsFile {
    fn default() -> Self {
        PathsFile {
            format: FORMAT,
            game_data: game_data_mark(),
            cards: BTreeMap::new(),
        }
    }
}

impl PathsFile {
    /// Reads the file's text. Text that isn't this format is an error (the caller keeps a
    /// `.bad.json` copy); a file from older game data or an older layout is read as
    /// empty, since its places in the data no longer mean the same Pals.
    pub fn from_json(bytes: &[u8]) -> Result<PathsFile, String> {
        let file: PathsFile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if file.format != FORMAT || file.game_data != game_data_mark() {
            log::info!("Saved breeding paths are from other game data; they were set aside.");
            return Ok(PathsFile::default());
        }
        Ok(file)
    }

    pub fn to_json(&self) -> String {
        // Writing plain structs and maps can't fail.
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Drops cards that are no longer in the Target Pals list.
    pub fn keep_cards(&mut self, ids: &[&str]) {
        self.cards.retain(|id, _| ids.contains(&id.as_str()));
    }
}

/// The game-data fingerprint as written in the file.
pub fn game_data_mark() -> String {
    format!("{:016x}", GameData::embedded_fingerprint())
}

/// A save time as stored in [`SavedPaths::save_modified_ms`].
pub fn modified_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Keeps only the paths ending at `roots` (in the solution's own order) and the steps and
/// owned Pals they use, renumbered. Parents stay before children, so the solution reads
/// the same way; the paths' numbers and their tree come out unchanged.
pub fn compact(
    solution: &Solution,
    pals: &[PalInstance],
    roots: &[usize],
) -> (Solution, Vec<PalInstance>) {
    let wanted: BTreeSet<usize> = roots.iter().copied().collect();
    let paths: Vec<usize> = solution
        .paths
        .iter()
        .copied()
        .filter(|p| wanted.contains(p))
        .collect();
    // Every step a kept path reaches.
    let mut used = BTreeSet::new();
    let mut stack = paths.clone();
    while let Some(i) = stack.pop() {
        let Some(step) = solution.steps.get(i) else {
            continue;
        };
        if !used.insert(i) {
            continue;
        }
        match &step.kind {
            StepKind::Bred(bred) => stack.extend([bred.parent1, bred.parent2]),
            StepKind::Surgery { input, .. } => stack.push(*input),
            _ => {}
        }
    }
    let step_map: HashMap<usize, usize> = used.iter().enumerate().map(|(n, &o)| (o, n)).collect();
    // Every owned Pal a kept step uses.
    let mut sources = BTreeSet::new();
    for &i in &used {
        match &solution.steps[i].kind {
            StepKind::Owned(owned) => {
                sources.insert(owned.source);
            }
            StepKind::CompositeOwned { male, female } => {
                sources.insert(male.source);
                sources.insert(female.source);
            }
            _ => {}
        }
    }
    let source_map: HashMap<usize, usize> =
        sources.iter().enumerate().map(|(n, &o)| (o, n)).collect();
    let steps: Vec<Step> = used
        .iter()
        .map(|&i| {
            let mut step = solution.steps[i].clone();
            match &mut step.kind {
                StepKind::Owned(owned) => owned.source = source_map[&owned.source],
                StepKind::CompositeOwned { male, female } => {
                    male.source = source_map[&male.source];
                    female.source = source_map[&female.source];
                }
                StepKind::Bred(bred) => {
                    bred.parent1 = step_map[&bred.parent1];
                    bred.parent2 = step_map[&bred.parent2];
                }
                StepKind::Surgery { input, .. } => *input = step_map[input],
                StepKind::Wild { .. } => {}
            }
            step
        })
        .collect();
    let kept_pals = sources
        .iter()
        .filter_map(|&i| pals.get(i).cloned())
        .collect();
    (
        Solution {
            steps,
            paths: paths.iter().map(|p| step_map[p]).collect(),
            is_canceled: false,
        },
        kept_pals,
    )
}
