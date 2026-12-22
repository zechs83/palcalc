//! One row of the results list per path (C# `BreedingSolutionRow`, filled in by
//! `SolverResultsViewModel.MakeRow`, and `BreedingResultFormatter` for the table columns).

use palcalc_savegame::LocationType;
use palcalc_solver::native::{Solution, StepKind};
use palcalc_solver::ticks::Ticks;

use crate::Context;
use crate::path_text::{
    format_ivs, format_passives, format_path, format_steps, format_total_effort, format_wild_pals,
};
use crate::remembered::ordinal_ignore_case;

/// What the results list and table show for one path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultRow {
    /// "1. Anubis".
    pub title_line: String,
    pub effort_label: String,
    pub steps_label: String,
    pub wild_label: String,
    pub passives_label: String,
    pub ivs_label: String,
    /// The step-by-step text ([`format_path`]).
    pub path_text: String,
    /// Total time, for sorting.
    pub effort: Ticks,
    /// Total time as "hh:mm:ss".
    pub effort_clock: String,
    /// Breeding steps as a plain number.
    pub steps_count: String,
    /// Eggs for the whole path ("# Cakes").
    pub cakes_count: String,
    /// Where the source Pals are: "1 in Palbox, 2 in Dim. Storage, 1 Wild".
    pub input_locations: String,
    /// Place in [`Solution::steps`] of the path's last Pal, so the tree can draw it.
    pub root: usize,
}

impl ResultRow {
    /// "4 breeding steps · No wild pals".
    pub fn meta_line(&self) -> String {
        format!("{} · {}", self.steps_label, self.wild_label)
    }

    pub fn passives_line(&self) -> String {
        format!("Passives: {}", self.passives_label)
    }

    pub fn ivs_line(&self) -> String {
        format!("IVs: {}", self.ivs_label)
    }
}

/// A row for each path, fastest first, ranked from 1 (C# `SolverResultsViewModel.Publish`:
/// time, then breeding steps, wild pals, gold, and the Pal's name ignoring case).
pub fn rows(solution: &Solution, ctx: &Context) -> Vec<ResultRow> {
    let mut order = solution.paths.clone();
    // Stable, like C# OrderBy: paths that tie keep the order the solver returned.
    order.sort_by(|&a, &b| path_order(solution, a, b, ctx));
    order
        .into_iter()
        .enumerate()
        .map(|(i, root)| row(solution, root, i + 1, ctx))
        .collect()
}

/// The results list's order. The name is the Pal's own name, as C# sorts it, not the
/// "Unknown pal" fallback the row title uses when that name is blank.
fn path_order(solution: &Solution, a: usize, b: usize, ctx: &Context) -> std::cmp::Ordering {
    let (a, b) = (&solution.steps[a], &solution.steps[b]);
    a.effort
        .cmp(&b.effort)
        .then(a.total_steps.cmp(&b.total_steps))
        .then(a.total_wild.cmp(&b.total_wild))
        .then(a.gold.cmp(&b.gold))
        .then_with(|| ordinal_ignore_case(&ctx.db.pal(a.pal).name, &ctx.db.pal(b.pal).name))
}

/// The row for the path ending at `solution.steps[root]`, ranked `rank`.
pub fn row(solution: &Solution, root: usize, rank: usize, ctx: &Context) -> ResultRow {
    let step = &solution.steps[root];
    let pal = ctx.db.pal(step.pal);
    // MakeRow trims nothing: the name if it isn't blank, else the internal name.
    let name = if !pal.name.trim().is_empty() {
        pal.name.clone()
    } else if !pal.internal_name.trim().is_empty() {
        pal.internal_name.clone()
    } else {
        "Unknown pal".to_owned()
    };
    ResultRow {
        title_line: format!("{rank}. {name}"),
        effort_label: format_total_effort(step.effort, step.total_steps),
        steps_label: format_steps(step.total_steps),
        wild_label: format_wild_pals(step.total_wild),
        passives_label: format_passives(ctx, &step.passives),
        ivs_label: format_ivs(&step.ivs),
        path_text: format_path(solution, root, ctx),
        effort: step.effort,
        effort_clock: format_effort_clock(step.effort),
        steps_count: step.total_steps.max(0).to_string(),
        cakes_count: step.total_eggs.max(0).to_string(),
        input_locations: format_input_locations(solution, root, ctx),
        root,
    }
}

/// "1 Result" or "12 Results".
pub fn format_results_header(count: usize) -> String {
    if count == 1 {
        "1 Result".to_owned()
    } else {
        format!("{count} Results")
    }
}

/// Time as `hh:mm:ss`, to the nearest second; hours can pass 24.
pub fn format_effort_clock(effort: Ticks) -> String {
    // .NET Math.Round rounds halves to even.
    let seconds = (effort.0 as f64 / 10_000_000.0).round_ties_even() as i32;
    let seconds = seconds.max(0);
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// Owned source Pals grouped by container (each time the path uses one), then wild
/// catches: "1 in Palbox, 2 in Dim. Storage, 1 Wild", or "none".
pub fn format_input_locations(solution: &Solution, root: usize, ctx: &Context) -> String {
    let mut owned: Vec<LocationType> = Vec::new();
    let mut wild = 0;
    let mut stack = vec![root];
    while let Some(i) = stack.pop() {
        match &solution.steps[i].kind {
            StepKind::Owned(o) => owned.push(ctx.pals[o.source].location.location_type),
            StepKind::CompositeOwned { male, female } => {
                owned.push(ctx.pals[male.source].location.location_type);
                owned.push(ctx.pals[female.source].location.location_type);
            }
            StepKind::Wild { .. } => wild += 1,
            StepKind::Bred(b) => stack.extend([b.parent1, b.parent2]),
            StepKind::Surgery { input, .. } => stack.push(*input),
        }
    }
    let mut parts: Vec<String> = ORDER
        .iter()
        .filter_map(|&(location_type, label)| {
            let count = owned.iter().filter(|&&t| t == location_type).count();
            (count > 0).then(|| format!("{count} in {label}"))
        })
        .collect();
    if wild > 0 {
        parts.push(format!("{wild} Wild"));
    }
    if parts.is_empty() {
        "none".to_owned()
    } else {
        parts.join(", ")
    }
}

/// Containers in the order the table lists them, with its short labels.
const ORDER: [(LocationType, &str); 7] = [
    (LocationType::Palbox, "Palbox"),
    (LocationType::DimensionalPalStorage, "Dim. Storage"),
    (LocationType::Base, "Base"),
    (LocationType::ViewingCage, "Viewing Cage"),
    (LocationType::PlayerParty, "Party"),
    (LocationType::GlobalPalStorage, "Global Palbox"),
    (LocationType::Custom, "(Custom)"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn wild(
        pal: palcalc_data::PalIdx,
        effort: i64,
        steps: i32,
        wild: i32,
        gold: i32,
    ) -> palcalc_solver::native::Step {
        palcalc_solver::native::Step {
            pal,
            gender: palcalc_data::Gender::Wildcard,
            kind: StepKind::Wild {
                random_passives: 0,
                captures: 1,
                attacks: None,
                training: None,
            },
            passives: Vec::new(),
            actual_passives: Vec::new(),
            ivs: [palcalc_solver::native::IvRange {
                relevant: false,
                min: 0,
                max: 0,
            }; 3],
            effort: Ticks(effort),
            self_effort: Ticks(effort),
            total_steps: steps,
            total_wild: wild,
            total_eggs: 0,
            gold,
            expected_cakes: 0,
        }
    }

    #[test]
    fn rows_put_the_shortest_path_first() {
        let db = palcalc_data::GameData::embedded();
        let lamball = db.pal_by_internal_name("SheepBall").expect("Lamball");
        let anubis = db.pal_by_internal_name("Anubis").expect("Anubis");
        // Solver order is not fastest first. The list has to sort it.
        let solution = Solution {
            steps: vec![
                wild(lamball, 9 * 3600 * 10_000_000, 4, 0, 0),
                wild(anubis, 6 * 3600 * 10_000_000, 3, 0, 0),
                wild(lamball, 6 * 3600 * 10_000_000, 2, 0, 0),
                wild(anubis, 6 * 3600 * 10_000_000, 2, 1, 0),
                wild(lamball, 6 * 3600 * 10_000_000, 2, 1, 5),
                wild(anubis, 6 * 3600 * 10_000_000, 2, 1, 5),
            ],
            paths: vec![0, 1, 4, 3, 5, 2],
            is_canceled: false,
        };
        let pals = [];
        let grids = crate::Grids::default();
        let ctx = Context {
            db,
            pals: &pals,
            grids: &grids,
        };
        let shown = rows(&solution, &ctx);
        let titles: Vec<&str> = shown.iter().map(|r| r.title_line.as_str()).collect();
        // 6 hours before 9. Among the 6-hour paths: fewer steps, then fewer wild
        // pals, then less gold, then the name. Anubis sorts before Lamball.
        assert_eq!(
            titles,
            [
                "1. Lamball",
                "2. Anubis",
                "3. Anubis",
                "4. Lamball",
                "5. Anubis",
                "6. Lamball",
            ]
        );
        assert_eq!(shown[0].effort.0, 6 * 3600 * 10_000_000);
        assert_eq!(shown[0].steps_count, "2");
        assert_eq!(shown[0].wild_label, "No wild pals");
        assert_eq!(shown[4].steps_count, "3");
        assert_eq!(shown[5].effort.0, 9 * 3600 * 10_000_000);
    }

    #[test]
    fn clock() {
        assert_eq!(format_effort_clock(Ticks(0)), "00:00:00");
        assert_eq!(format_effort_clock(Ticks(15_000_000)), "00:00:02");
        assert_eq!(format_effort_clock(Ticks(25_000_000)), "00:00:02");
        assert_eq!(
            format_effort_clock(Ticks(27 * 3600 * 10_000_000 + 61 * 10_000_000)),
            "27:01:01"
        );
        assert_eq!(format_results_header(1), "1 Result");
        assert_eq!(format_results_header(3), "3 Results");
    }
}
