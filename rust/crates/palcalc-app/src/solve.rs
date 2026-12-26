//! What the Solve tab shows (C# `SolverResultsViewModel`, `SolverSettingsViewModel`,
//! and `SurgerySettingsViewModel`): the save and target sentences, the number boxes'
//! help or error, the surgery list, and the words a search leaves behind.
//!
//! The search itself runs in the window. This module only decides the words and which
//! buttons are on. There is no Solver dropdown: Rusty PalCalc always searches in Rust.

use palcalc_data::{AttackRef, GameData, Gender, PassiveRef};
use palcalc_solver::native::SearchTarget;
use palcalc_solver::solve::{Phase, Status};

use crate::load_save::contains_ignore_case;
use crate::remembered::{
    GameSettingsBoxes, MAX_BREEDING_STEPS, MAX_GOLD_COST, MAX_SOLVER_ITERATIONS, Remembered,
    SurgeryChoices, dotnet_trim, is_blank, surgery_passive_allowed_by_default,
};
use crate::search::{check_settings, processor_count};
use crate::target::{Catalogs, TargetEditor, view as target_view};

/// How many paths the list shows (C# `MaxDisplayedSolutions`). The rest are counted
/// in the "showing the N fastest" sentence and then dropped.
pub const MAX_SHOWN_PATHS: usize = 40;

pub const CANCELED_OUTCOME: &str = "Search canceled. No breeding path was kept.";
pub const EMPTY_OUTCOME: &str = "No breeding path was found. Raise the breeding-step limit, allow a wild pal, or pick an easier target.";
pub const RUNNING_NOTE: &str =
    "This search is still using the save, target, and settings from when you pressed Run.";
pub const SELECT_A_PATH: &str = "Select a path to see each breeding step.";

/// One surgery passive on the checklist. `index` is its place in the whole list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurgeryRow {
    pub index: usize,
    pub name: String,
    pub detail: String,
    pub allowed: bool,
}

/// The sentences and flags the Solve tab shows before and between searches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolveView {
    pub save_summary: String,
    pub target_summary: String,
    pub readiness: String,
    pub settings_help: String,
    pub settings_valid: bool,
    pub time_assumption: String,
    pub surgery_help: String,
    pub surgery_status: String,
    pub surgery_rows: Vec<SurgeryRow>,
    pub can_run: bool,
    pub can_edit: bool,
}

/// What a search needs from the loaded world and the Target form.
#[derive(Debug, Clone)]
pub struct SolveInputs<'a> {
    pub has_save: bool,
    pub world_name: &'a str,
    pub pal_count: usize,
    /// Pals Filters is letting the search start from.
    pub included: usize,
    pub target_summary: &'a str,
    pub target_valid: bool,
    /// A search is running or paused, so the boxes are locked.
    pub running: bool,
    pub cores: i32,
}

/// The words for the boxes and the surgery list. `query` filters the surgery names.
pub fn view(
    db: &GameData,
    remembered: &Remembered,
    inputs: &SolveInputs<'_>,
    query: &str,
) -> SolveView {
    let (settings_valid, settings_help) = match check_settings(remembered, inputs.cores) {
        Ok(_) => (true, settings_help(inputs.cores)),
        Err(error) => (false, error),
    };
    let save_summary = save_summary(
        inputs.has_save,
        inputs.world_name,
        inputs.pal_count,
        inputs.included,
    );
    let target_summary = if is_blank(inputs.target_summary) {
        "No target yet. Choose a Pal on the Target tab.".to_owned()
    } else {
        inputs.target_summary.to_owned()
    };
    let readiness = if !inputs.has_save && !inputs.target_valid {
        "Load a save and choose a target before running the solver.".to_owned()
    } else if !inputs.has_save {
        "Load a save on the Load save tab.".to_owned()
    } else if !inputs.target_valid {
        "Choose a species on the Target tab.".to_owned()
    } else if !settings_valid {
        settings_help.clone()
    } else {
        "Ready to search.".to_owned()
    };
    let (surgery_status, surgery_rows) = surgery_rows(db, &remembered.surgery, query);
    SolveView {
        save_summary,
        target_summary,
        readiness,
        settings_help,
        settings_valid,
        time_assumption: time_assumption(&remembered.game),
        surgery_help: surgery_help(),
        surgery_status,
        surgery_rows,
        can_run: !inputs.running && inputs.has_save && inputs.target_valid && settings_valid,
        can_edit: !inputs.running,
    }
}

/// The sentence under the number boxes when every box is a number in range.
pub fn settings_help(cores: i32) -> String {
    format!(
        "Breeding steps is how deep the family tree can get (1 to {MAX_BREEDING_STEPS}). \
         Wild pals are catches, not pals you own (up to 15). \
         Solver steps is how many search passes to run (1 to {MAX_SOLVER_ITERATIONS}); keep it at least as high as breeding steps. \
         Threads 0 uses every core on this computer ({cores}). \
         Irrelevant passives are extras the target didn't ask for (0 to 4). \
         A blank Max days box keeps every path; a number drops any path slower than that. Higher steps or more wild pals make the search much slower."
    )
}

/// The paragraph above the surgery checkboxes.
pub fn surgery_help() -> String {
    format!(
        "Gender Reversers let a pal count as the other gender. \
         Max gold is the most a path may spend at the surgery table (0 to {}). \
         0 blocks paid surgery. Simplify Surgery Search applies those passives only after the search, which is faster and can miss a parent that already has one. \
         Disposable implants start turned off.",
        format_grouped(i64::from(MAX_GOLD_COST))
    )
}

/// How long the app assumes an egg takes, from the Game Settings boxes.
pub fn time_assumption(game: &GameSettingsBoxes) -> String {
    let seconds = game.numbers[0].max(1);
    let minutes = game.numbers[1].max(0);
    let farms = if game.multiple_breeding_farms {
        "Multiple breeding farms can run at the same time, so two bred parents overlap."
    } else {
        "One breeding farm is assumed, so parent trees happen one after another."
    };
    format!(
        "Each egg is estimated at {seconds} seconds of breeding, then doubled because pals rest overnight. \
         A massive egg takes {minutes} {} to incubate. {farms}",
        plural(minutes, "minute")
    )
}

fn save_summary(has_save: bool, world_name: &str, pal_count: usize, included: usize) -> String {
    if !has_save {
        return "No save loaded yet. The Load save tab reads a world and keeps its pals for this search."
            .to_owned();
    }
    let name = if is_blank(world_name) {
        "this world".to_owned()
    } else {
        dotnet_trim(world_name).to_owned()
    };
    if pal_count == 0 {
        return format!(
            "Save loaded: {name}, but it has no pals. Wild pals can still be used if you allow them."
        );
    }
    if included == pal_count {
        format!(
            "Save loaded: {name}, {pal_count} {}.",
            plural_usize(pal_count, "pal")
        )
    } else {
        format!("Save loaded: {name}, {included} of {pal_count} pals included as source pals.")
    }
}

/// The surgery rows the search box leaves, and the line above them.
pub fn surgery_rows(
    db: &GameData,
    surgery: &SurgeryChoices,
    query: &str,
) -> (String, Vec<SurgeryRow>) {
    let all: Vec<SurgeryRow> = surgery
        .passives
        .iter()
        .enumerate()
        .map(|(index, &(skill, allowed))| {
            let passive = db.passive(skill);
            let default_on = surgery_passive_allowed_by_default(&passive.internal_name);
            SurgeryRow {
                index,
                name: passive_name(passive),
                detail: surgery_detail(passive, default_on),
                allowed,
            }
        })
        .collect();
    let allowed = all.iter().filter(|row| row.allowed).count();
    let selection = if all.is_empty() {
        "This game data has no surgery passives.".to_owned()
    } else {
        format!("{allowed} of {} surgery passives allowed.", all.len())
    };
    let shown: Vec<SurgeryRow> = all
        .iter()
        .filter(|row| surgery_matches(&row.name, db, surgery, row.index, query))
        .cloned()
        .collect();
    let status = if all.is_empty() {
        selection
    } else if shown.is_empty() {
        "No surgery passives match that search.".to_owned()
    } else if shown.len() == all.len() {
        selection
    } else {
        format!("Showing {} of {}. {selection}", shown.len(), all.len())
    };
    (status, shown)
}

fn surgery_matches(
    name: &str,
    db: &GameData,
    surgery: &SurgeryChoices,
    index: usize,
    query: &str,
) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    if contains_ignore_case(name, query) {
        return true;
    }
    let internal = db.passive(surgery.passives[index].0).internal_name.as_str();
    contains_ignore_case(internal, query)
}

fn passive_name(skill: &palcalc_data::PassiveSkill) -> String {
    let raw = if skill.name.trim().is_empty() {
        skill.internal_name.clone()
    } else {
        skill.name.clone()
    };
    if raw.trim().is_empty() {
        "Unnamed passive".to_owned()
    } else {
        raw.trim().to_owned()
    }
}

fn surgery_detail(skill: &palcalc_data::PassiveSkill, allowed_by_default: bool) -> String {
    let mut cost = if skill.surgery_cost <= 0 {
        "No gold".to_owned()
    } else {
        format!("{} gold", format_grouped(i64::from(skill.surgery_cost)))
    };
    if let Some(item) = &skill.surgery_required_item
        && !item.trim().is_empty()
    {
        cost.push_str(" · needs ");
        cost.push_str(item.trim());
    }
    if !allowed_by_default {
        cost.push_str(" · off by default (disposable implant)");
    }
    cost
}

/// Check, uncheck, or put back the default for every surgery passive.
pub fn surgery_bulk(db: &GameData, surgery: &mut SurgeryChoices, what: i32) {
    for (skill, allowed) in &mut surgery.passives {
        *allowed = match what {
            0 => true,
            1 => false,
            _ => surgery_passive_allowed_by_default(&db.passive(*skill).internal_name),
        };
    }
}

/// The target a search breeds, when the form is ready.
pub fn search_target(editor: &TargetEditor, catalogs: &Catalogs) -> Option<SearchTarget> {
    let shown = target_view(editor, catalogs);
    if !shown.is_valid {
        return None;
    }
    let pal = editor.species?;
    let gender = match editor.gender {
        Gender::Male | Gender::Female | Gender::Wildcard => editor.gender,
        _ => return None,
    };
    Some(SearchTarget {
        pal,
        gender,
        required_passives: editor
            .required_passives(catalogs)
            .into_iter()
            .map(PassiveRef::Known)
            .collect(),
        optional_passives: editor
            .optional_passives(catalogs)
            .into_iter()
            .map(PassiveRef::Known)
            .collect(),
        required_attacks: editor
            .selected_attacks(catalogs)
            .into_iter()
            .map(AttackRef::Known)
            .collect(),
        iv_hp: iv_number(&editor.min_hp),
        iv_attack: iv_number(&editor.min_attack),
        iv_defense: iv_number(&editor.min_defense),
    })
}

fn iv_number(text: &str) -> i32 {
    let text = text.trim();
    if text.is_empty() {
        0
    } else {
        text.parse().unwrap_or(0)
    }
}

/// "Found N breeding paths, fastest first." `total` is every path; `shown` is the list.
pub fn found_outcome(total: usize, shown: usize) -> String {
    if total == shown {
        format!(
            "Found {shown} breeding {}, fastest first.",
            plural_usize(shown, "path")
        )
    } else {
        format!("Found {total} breeding paths. Showing the {shown} fastest.")
    }
}

/// When the best path is a Pal you already own and there are others, a note that points
/// at them; otherwise empty (Rusty PalCalc only: the original leaves this to its docs).
pub fn owned_hint(shown: usize, first_is_owned: bool) -> &'static str {
    if first_is_owned && shown > 1 {
        ALREADY_OWNED_HINT
    } else {
        ""
    }
}

pub const ALREADY_OWNED_HINT: &str =
    "The first is a Pal you already own; pick another result to see how to breed more.";

/// "The solver hit an error and stopped. …"
pub fn error_outcome(detail: &str) -> String {
    let detail = if detail.trim().is_empty() {
        "It didn't say why."
    } else {
        detail.trim()
    };
    format!("The solver hit an error and stopped. {detail}")
}

/// The progress lines for one status tick. A cancel tick only changes the status line.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressText {
    pub status: String,
    pub step_detail: String,
    pub show_step: bool,
    pub overall: f32,
    pub step: f32,
    /// `None` when this tick shouldn't change Pause/Resume (a cancel, or the search finished).
    pub paused: Option<bool>,
}

pub fn progress_text(status: &Status, already_paused: bool) -> Option<ProgressText> {
    if status.is_canceled != 0 {
        return Some(ProgressText {
            status: "Canceling the search...".into(),
            step_detail: String::new(),
            show_step: false,
            overall: 0.0,
            step: 0.0,
            paused: None,
        });
    }
    let paused = status.is_paused != 0 || already_paused;
    let span = status.target_steps.max(1);
    match status.phase {
        Phase::Initializing => Some(ProgressText {
            status: "Getting the search ready...".into(),
            step_detail: String::new(),
            show_step: false,
            overall: 0.0,
            step: 0.0,
            paused: Some(paused),
        }),
        Phase::Breeding => {
            let step_number = status.step_index + 1;
            let (step_detail, show_step, step) = if status.work_size > 0 {
                (
                    format!(
                        "Checked {} of {} pairings.",
                        format_grouped(status.work_processed),
                        format_grouped(status.work_size)
                    ),
                    true,
                    (100.0 * status.work_processed as f64 / status.work_size as f64) as f32,
                )
            } else {
                ("Looking for parent pairs...".into(), false, 0.0)
            };
            Some(ProgressText {
                status: format!("Searching breeding step {step_number} of {span}."),
                step_detail,
                show_step,
                overall: (100.0 * f64::from(step_number) / f64::from(span + 1)) as f32,
                step,
                paused: Some(paused),
            })
        }
        Phase::Finalizing => Some(ProgressText {
            status: "Tidying up the best paths...".into(),
            step_detail: String::new(),
            show_step: false,
            overall: 100.0,
            step: 100.0,
            paused: Some(paused),
        }),
        // Publish writes the outcome. A finished tick must not wipe it.
        Phase::Finished => None,
    }
}

/// Clock time as `hh:mm:ss` (C# `hh:mm:ss` on the run clock).
pub fn format_elapsed(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

/// 1000 as "1,000", the way .NET writes a number with "N0" and invariant culture.
pub fn format_grouped(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if value < 0 { format!("-{out}") } else { out }
}

fn plural(count: i32, word: &str) -> String {
    plural_usize(count.max(0) as usize, word)
}

fn plural_usize(count: usize, word: &str) -> String {
    if count == 1 {
        word.to_owned()
    } else {
        format!("{word}s")
    }
}

/// The cores the help sentence names. The window uses this; a test can pass another
/// count when it is comparing with the C# process.
pub fn cores() -> i32 {
    processor_count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use palcalc_solver::solve::Phase;

    #[test]
    fn an_empty_window_says_what_to_do_first() {
        let db = GameData::embedded();
        let remembered = Remembered::new(db);
        let inputs = SolveInputs {
            has_save: false,
            world_name: "",
            pal_count: 0,
            included: 0,
            target_summary: "",
            target_valid: false,
            running: false,
            cores: 4,
        };
        let shown = view(db, &remembered, &inputs, "");
        assert_eq!(
            shown.readiness,
            "Load a save and choose a target before running the solver."
        );
        assert!(!shown.can_run);
        assert!(shown.can_edit);
        assert!(shown.settings_valid);
        assert!(
            shown
                .settings_help
                .contains("Threads 0 uses every core on this computer (4).")
        );
        assert!(shown.time_assumption.contains("300 seconds"));
        assert!(shown.time_assumption.contains("120 minutes"));
        assert!(shown.surgery_help.contains("0 to 1,000,000"));
        assert!(!shown.surgery_rows.is_empty());
        assert!(shown.surgery_status.contains("surgery passives allowed"));
    }

    #[test]
    fn a_bad_breeding_step_blocks_the_search() {
        let db = GameData::embedded();
        let mut remembered = Remembered::new(db);
        remembered.solver.max_breeding_steps = "nope".into();
        let inputs = SolveInputs {
            has_save: true,
            world_name: "Island",
            pal_count: 3,
            included: 3,
            target_summary: "Looking for a Lamball.",
            target_valid: true,
            running: false,
            cores: 8,
        };
        let shown = view(db, &remembered, &inputs, "");
        assert_eq!(
            shown.settings_help,
            "Breeding steps needs a whole number from 1 to 20."
        );
        assert_eq!(shown.readiness, shown.settings_help);
        assert!(!shown.can_run);
        assert_eq!(shown.save_summary, "Save loaded: Island, 3 pals.");
    }

    #[test]
    fn surgery_search_hides_the_other_names() {
        let db = GameData::embedded();
        let remembered = Remembered::new(db);
        let (status, rows) = surgery_rows(db, &remembered.surgery, "zzz-no-such-passive");
        assert!(rows.is_empty());
        assert_eq!(status, "No surgery passives match that search.");
        let (all_status, all) = surgery_rows(db, &remembered.surgery, "");
        assert_eq!(all.len(), remembered.surgery.passives.len());
        assert!(all_status.ends_with("surgery passives allowed."));
    }

    #[test]
    fn progress_lines_follow_the_phase() {
        let status = Status {
            phase: Phase::Breeding,
            step_index: 1,
            target_steps: 6,
            is_paused: 0,
            is_canceled: 0,
            reserved: 0,
            work_size: 1000,
            work_processed: 250,
            total_work_processed: 0,
        };
        let text = progress_text(&status, false).unwrap();
        assert_eq!(text.status, "Searching breeding step 2 of 6.");
        assert_eq!(text.step_detail, "Checked 250 of 1,000 pairings.");
        assert!(text.show_step);
        assert!(
            progress_text(
                &Status {
                    phase: Phase::Finished,
                    ..status
                },
                false
            )
            .is_none()
        );
        assert_eq!(format_elapsed(3661), "01:01:01");
        assert_eq!(found_outcome(1, 1), "Found 1 breeding path, fastest first.");
        assert_eq!(
            found_outcome(50, 40),
            "Found 50 breeding paths. Showing the 40 fastest."
        );
        // An owned Pal alone gets no hint; with other paths it points at them.
        assert_eq!(owned_hint(1, true), "");
        assert_eq!(owned_hint(7, true), ALREADY_OWNED_HINT);
        assert_eq!(owned_hint(7, false), "");
    }
}
