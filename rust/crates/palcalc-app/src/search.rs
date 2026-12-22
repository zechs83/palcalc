//! The search settings the screens' boxes and lists give (`GameSettingsViewModel.ToModel`,
//! `SurgerySettingsViewModel.ToOptions`, and `SolverSettingsFactory.Create`).
//! Max days may be blank: that keeps every path, however long. A typed number still
//! has to be from 1 to 60.

use palcalc_data::PassiveRef;
use palcalc_savegame::LocationType;
use palcalc_solver::native::SearchSettings;
use palcalc_solver::protocol::{GameSettings, SpecialCakePolicy};
use palcalc_solver::ticks::Ticks;

use crate::location::Grids;
use crate::remembered::{
    GameSettingsBoxes, MAX_BREEDING_STEPS, MAX_GOLD_COST, MAX_SOLVER_ITERATIONS, Remembered,
    SolverBoxes, SurgeryChoices, is_blank, parse_int, read_whole_number,
};

const TICKS_PER_SECOND: i64 = 10_000_000;
const TICKS_PER_MINUTE: i64 = 60 * TICKS_PER_SECOND;
const TICKS_PER_DAY: i64 = 24 * 60 * TICKS_PER_MINUTE;

/// The numbers from the search settings boxes (C# `SolverSearchLimits`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_breeding_steps: i32,
    pub max_wild_pals: i32,
    /// 0 means every core.
    pub max_threads: i32,
    /// `None` when the Max days box is blank: every path is kept.
    pub max_effort_days: Option<i32>,
    pub max_solver_iterations: i32,
    pub max_input_irrelevant_passives: i32,
    pub max_bred_irrelevant_passives: i32,
    pub allow_special_cakes_for_passives: bool,
}

/// The cores a search can use (C# `Environment.ProcessorCount`, at least 1).
pub fn processor_count() -> i32 {
    std::thread::available_parallelism()
        .map_or(1, |n| i32::try_from(n.get()).unwrap_or(i32::MAX))
        .max(1)
}

/// Reads each search box in turn; the first that isn't a whole number in its range gives
/// the message shown under the boxes.
pub fn read_limits(boxes: &SolverBoxes, processor_count: i32) -> Result<Limits, String> {
    let steps = read_int(
        &boxes.max_breeding_steps,
        1,
        MAX_BREEDING_STEPS,
        "Breeding steps",
    )?;
    let wild = read_int(&boxes.max_wild_pals, 0, 15, "Wild pals")?;
    let iterations = read_int(
        &boxes.max_solver_iterations,
        1,
        MAX_SOLVER_ITERATIONS,
        "Solver steps",
    )?;
    let threads = read_int(&boxes.max_threads, 0, processor_count, "Threads")?;
    let input = read_int(
        &boxes.max_input_irrelevant_passives,
        0,
        4,
        "Input irrelevant passives",
    )?;
    let bred = read_int(
        &boxes.max_bred_irrelevant_passives,
        0,
        4,
        "Bred irrelevant passives",
    )?;
    // Blank is the opening value: no day limit. A typed number still has to be in range.
    let days = if is_blank(&boxes.max_effort_days) {
        None
    } else {
        Some(read_int(&boxes.max_effort_days, 1, 60, "Max days")?)
    };
    Ok(Limits {
        max_breeding_steps: steps,
        max_wild_pals: wild,
        max_threads: threads,
        max_effort_days: days,
        max_solver_iterations: iterations,
        max_input_irrelevant_passives: input,
        max_bred_irrelevant_passives: bred,
        allow_special_cakes_for_passives: boxes.allow_special_cakes_for_passives,
    })
}

fn read_int(text: &str, min: i32, max: i32, label: &str) -> Result<i32, String> {
    if !is_blank(text)
        && let Some(v) = parse_int(text)
        && (min..=max).contains(&v)
    {
        return Ok(v);
    }
    Err(format!("{label} needs a whole number from {min} to {max}."))
}

/// What's wrong with the Game Settings boxes, one sentence per box (C#
/// `GameSettingsViewModel.ValidationMessage`); empty when all are numbers.
pub fn game_settings_message(game: &GameSettingsBoxes) -> String {
    const MESSAGES: [(&str, i32, i32); 4] = [
        (
            "Breeding time needs a whole number of seconds, at least 1.",
            1,
            i32::MAX,
        ),
        (
            "Massive egg incubation time needs a whole number of minutes, at least 0.",
            0,
            i32::MAX,
        ),
        ("Palbox width needs a whole number from 1 to 100.", 1, 100),
        ("Palbox height needs a whole number from 1 to 100.", 1, 100),
    ];
    let errors: Vec<&str> = MESSAGES
        .iter()
        .zip(&game.texts)
        .filter(|((_, min, max), text)| read_whole_number(text, *min, *max).is_none())
        .map(|((m, _, _), _)| *m)
        .collect();
    errors.join(" ")
}

/// What's wrong with the Max gold box, or empty.
pub fn surgery_message(surgery: &SurgeryChoices) -> String {
    if read_whole_number(&surgery.max_gold_cost_text, 0, MAX_GOLD_COST).is_some() {
        String::new()
    } else {
        "Max gold cost needs a whole number from 0 to 1,000,000.".into()
    }
}

/// Everything a search needs from the boxes (C# `SolverResultsViewModel.TryReadLimits`):
/// the search boxes first, then Game Settings, then Max gold.
pub fn check_settings(r: &Remembered, processor_count: i32) -> Result<Limits, String> {
    let limits = read_limits(&r.solver, processor_count)?;
    let game = game_settings_message(&r.game);
    if !game.is_empty() {
        return Err(game);
    }
    let surgery = surgery_message(&r.surgery);
    if !surgery.is_empty() {
        return Err(surgery);
    }
    Ok(limits)
}

/// The game's timers from the last numbers read (C# `GameSettingsViewModel.ToModel`).
pub fn game_settings(game: &GameSettingsBoxes) -> GameSettings {
    GameSettings {
        breeding_time_ticks: i64::from(game.numbers[0]) * TICKS_PER_SECOND,
        multiple_breeding_farms: game.multiple_breeding_farms,
        massive_egg_incubation_time_ticks: i64::from(game.numbers[1]) * TICKS_PER_MINUTE,
        // Not on the screen: the game's default.
        multiple_incubators: true,
    }
}

/// The container sizes for "where is this Pal" text: the game's, with the Palbox tab's
/// size from the boxes.
pub fn grids(game: &GameSettingsBoxes) -> Grids {
    let mut grids = Grids::default();
    for size in &mut grids.sizes {
        if size.0 == LocationType::Palbox {
            *size = (LocationType::Palbox, game.numbers[2], Some(game.numbers[3]));
        }
    }
    grids
}

/// The search settings (C# `SolverSettingsFactory.Create`): wild Pals allowed and bred
/// Pals banned from the Filters lists, surgery passives that are checked, gold kept in
/// range, cakes for passives when the box is on (otherwise for attacks only).
pub fn search_settings(r: &Remembered, limits: &Limits) -> SearchSettings {
    SearchSettings {
        game_settings: game_settings(&r.game),
        max_breeding_steps: limits.max_breeding_steps,
        max_solver_iterations: limits.max_solver_iterations,
        max_wild_pals: limits.max_wild_pals,
        allowed_wild_pals: r
            .filters
            .wild_pals
            .iter()
            .filter(|(_, allowed)| *allowed)
            .map(|(p, _)| *p)
            .collect(),
        banned_bred_pals: r
            .filters
            .bred_pals
            .iter()
            .filter(|(_, allowed)| !*allowed)
            .map(|(p, _)| *p)
            .collect(),
        max_input_irrelevant_passives: limits.max_input_irrelevant_passives,
        max_bred_irrelevant_passives: limits.max_bred_irrelevant_passives,
        max_effort: match limits.max_effort_days {
            Some(days) => Ticks(i64::from(days) * TICKS_PER_DAY),
            // Same ticks as .NET TimeSpan.MaxValue: the search keeps every path.
            None => Ticks(i64::MAX),
        },
        max_threads: limits.max_threads,
        max_surgery_cost: r.surgery.max_gold_cost.clamp(0, MAX_GOLD_COST),
        surgery_passives: r
            .surgery
            .passives
            .iter()
            .filter(|(_, allowed)| *allowed)
            .map(|(p, _)| PassiveRef::Known(*p))
            .collect(),
        skip_surgery_passives_during_search: r.surgery.skip_surgery_search,
        use_gender_reversers: r.surgery.use_gender_reversers,
        special_cake_policy: if limits.allow_special_cakes_for_passives {
            SpecialCakePolicy::AttacksAndPassives
        } else {
            SpecialCakePolicy::AttackInheritanceOnly
        },
        train_pals: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remembered::Remembered;
    use palcalc_data::GameData;

    #[test]
    fn a_blank_max_days_box_keeps_every_path() {
        let db = GameData::embedded();
        let remembered = Remembered::new(db);
        assert!(remembered.solver.max_effort_days.is_empty());
        let limits = read_limits(&remembered.solver, processor_count()).unwrap();
        assert_eq!(limits.max_effort_days, None);
        assert_eq!(search_settings(&remembered, &limits).max_effort.0, i64::MAX);

        let mut typed = remembered.solver.clone();
        typed.max_effort_days = "7".into();
        let limits = read_limits(&typed, processor_count()).unwrap();
        assert_eq!(limits.max_effort_days, Some(7));
        assert_eq!(
            search_settings(&remembered, &limits).max_effort.0,
            7 * TICKS_PER_DAY
        );

        typed.max_effort_days = "0".into();
        assert_eq!(
            read_limits(&typed, processor_count()).unwrap_err(),
            "Max days needs a whole number from 1 to 60."
        );
    }
}
