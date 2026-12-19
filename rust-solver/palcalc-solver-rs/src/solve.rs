//! One search. So far it finds Pals the save already has that satisfy the target
//! (0-step results), going through the same progress, pause, and cancel steps the
//! full breeding search will use. The matching rules mirror the C# solver:
//! `InitialPalBuilder.Build` (which owned Pals may enter a search) and
//! `PalSpecifier.IsSatisfiedBy` (whether one meets the target).
//! Results carry the attack details the C# solver would give them (`candidates::owned_candidate`).
//! The full starting list, with training, pairs, and wild Pals, is in `candidates.rs`;
//! the breeding search that uses it comes in Phase 3.3.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use crate::candidates;
use crate::game_data::{self, GameData};
use crate::protocol::{self, Gender, OwnedPal, ResultNode, SolveRequest, SolveResponse, Target};

/// C# `GameConstants.MaxTotalPassives`.
const MAX_TOTAL_PASSIVES: usize = 4;
/// C# `PalSpecifier.MaxRequiredAttacks`.
const MAX_REQUIRED_ATTACKS: usize = 6;
/// Owned Pals checked between progress/control checks. Small enough that Cancel
/// feels instant, big enough that checking isn't the slow part.
const BATCH_SIZE: usize = 256;

/// C# `SolverPhase`; the numbers are part of the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Phase {
    Initializing = 0,
    Breeding = 1,
    Finalizing = 2,
    Finished = 3,
}

/// C# `SolverStatus`. `#[repr(C)]` so C# can read it straight from memory;
/// the C# twin is `NativeStatus` in RustBreedingSolver.cs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct Status {
    pub phase: Phase,
    pub step_index: i32,
    pub target_steps: i32,
    pub is_paused: i32,
    pub is_canceled: i32,
    /// Keeps the 64-bit fields 8-byte aligned on every platform.
    pub reserved: i32,
    pub work_size: i64,
    pub work_processed: i64,
    pub total_work_processed: i64,
}

/// What the caller wants right now: the answer to a control check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Run,
    Pause,
    Cancel,
}

/// The caller's side of a search: where progress goes and where Pause/Cancel come from.
/// C# implements this through two callbacks (see `pcs_solve` in lib.rs).
pub trait Host {
    fn status(&self, status: &Status);
    fn control(&self) -> Control;
}

/// Runs one search. `Err` is a readable message for a bad request.
pub fn solve(request: &SolveRequest, host: &dyn Host) -> Result<SolveResponse, String> {
    let data = game_data::get(request.game_data)
        .ok_or("The game data for this search isn't loaded (it may have been unloaded).")?;
    validate(request, &data)?;

    let mut run = Run::new(request, host);
    run.report(true);

    let mut matches = Vec::new();
    if run.wait_while_paused() {
        run.status.phase = Phase::Breeding;
        run.status.work_size = request.owned_pals.len() as i64;
        run.report(true);

        let target = &request.target;
        let desired: HashSet<u32> = target
            .required_passives
            .iter()
            .chain(&target.optional_passives)
            .copied()
            .collect();

        for (batch_index, batch) in request.owned_pals.chunks(BATCH_SIZE).enumerate() {
            if !run.wait_while_paused() {
                break;
            }
            let offset = batch_index * BATCH_SIZE;
            matches.extend(
                batch
                    .iter()
                    .enumerate()
                    .filter(|(_, pal)| satisfies(pal, request, &desired, &data))
                    .map(|(i, _)| {
                        ResultNode::Owned(protocol::owned_node(&candidates::owned_candidate(
                            request,
                            &data,
                            offset + i,
                        )))
                    }),
            );
            run.status.work_processed += batch.len() as i64;
            run.report(false);
        }
        run.status.total_work_processed = run.status.work_processed;
    }

    let is_canceled = run.canceled;
    run.status.phase = Phase::Finalizing;
    run.report(true);
    run.status.phase = Phase::Finished;
    run.report(true);

    Ok(SolveResponse {
        // Like the C# solver, a canceled search returns no paths.
        results: if is_canceled { Vec::new() } else { matches },
        is_canceled,
    })
}

/// Checks a request against its game data: sizes and every index.
pub(crate) fn validate(request: &SolveRequest, data: &GameData) -> Result<(), String> {
    let target = &request.target;
    // Counted without duplicates, like C#'s normalized PalSpecifier.
    let required_passives = dedup_len(&target.required_passives);
    if required_passives > MAX_TOTAL_PASSIVES {
        return Err(format!(
            "A Pal can have at most {MAX_TOTAL_PASSIVES} passives, but the target requires {required_passives}."
        ));
    }
    if dedup_len(&target.required_attacks) > MAX_REQUIRED_ATTACKS {
        return Err(format!(
            "At most {MAX_REQUIRED_ATTACKS} required attacks are supported."
        ));
    }

    let check = |what: &str, index: u32, len: usize| {
        if (index as usize) < len {
            Ok(())
        } else {
            Err(format!(
                "The search refers to {what} #{index}, but the game data has only {len}."
            ))
        }
    };
    check("Pal", target.pal, data.pals.len())?;
    for &p in target
        .required_passives
        .iter()
        .chain(&target.optional_passives)
    {
        check("passive", p, data.passives.len())?;
    }
    for &a in &target.required_attacks {
        check("attack", a, data.attacks.len())?;
    }
    for owned in &request.owned_pals {
        check("Pal", owned.pal, data.pals.len())?;
        for &p in owned.passives.iter().flatten() {
            check("passive", p, data.passives.len())?;
        }
        for &a in &owned.active_skills {
            check("attack", a, data.attacks.len())?;
        }
    }
    Ok(())
}

fn dedup_len(items: &[u32]) -> usize {
    items.iter().collect::<HashSet<_>>().len()
}

/// Whether `pal` can enter the search (C# `InitialPalBuilder`) and already meets the
/// target (C# `PalSpecifier.IsSatisfiedBy`).
fn satisfies(
    pal: &OwnedPal,
    request: &SolveRequest,
    desired: &HashSet<u32>,
    data: &GameData,
) -> bool {
    let target = &request.target;
    pal.pal == target.pal
        && irrelevant_passive_count(pal, desired) <= request.settings.max_input_irrelevant_passives
        && gender_matches(target.gender, pal.gender)
        && iv_matches(target.iv_hp, pal.iv_hp)
        && iv_matches(target.iv_attack, pal.iv_attack)
        && iv_matches(target.iv_defense, pal.iv_defense)
        && target
            .required_passives
            .iter()
            .all(|p| pal.passives.contains(&Some(*p)))
        && has_required_attacks(pal, target, data)
}

/// C# `p.PassiveSkills.Except(target.DesiredPassives).Count()`. `Except` drops
/// duplicates, so a repeated known passive counts once; unknown passives each count.
fn irrelevant_passive_count(pal: &OwnedPal, desired: &HashSet<u32>) -> i32 {
    let mut seen = HashSet::new();
    let count = pal
        .passives
        .iter()
        .filter(|p| match p {
            Some(index) => !desired.contains(index) && seen.insert(*index),
            None => true,
        })
        .count();
    i32::try_from(count).unwrap_or(i32::MAX)
}

fn gender_matches(required: Gender, actual: Gender) -> bool {
    required == Gender::Wildcard || actual == Gender::Wildcard || actual == required
}

/// An owned Pal's IV is exact, so it satisfies a minimum when it's at least that value.
/// A minimum of 0 means "any".
fn iv_matches(minimum: i32, value: i32) -> bool {
    minimum == 0 || value >= minimum
}

/// C# `PalInstance.AvailableActiveSkills`: learned skills plus everything its species
/// learns by its current level.
fn has_required_attacks(pal: &OwnedPal, target: &Target, data: &GameData) -> bool {
    if target.required_attacks.is_empty() {
        return true;
    }
    let leveling = &data.pals[pal.pal as usize].attack_leveling;
    target.required_attacks.iter().all(|attack| {
        pal.active_skills.contains(attack)
            || leveling
                .iter()
                .any(|&(learned, level)| learned == *attack && level <= pal.level)
    })
}

/// Progress and control bookkeeping for one search.
struct Run<'a> {
    host: &'a dyn Host,
    status: Status,
    interval: Duration,
    last_report: Option<Instant>,
    canceled: bool,
}

impl<'a> Run<'a> {
    fn new(request: &SolveRequest, host: &'a dyn Host) -> Self {
        Run {
            host,
            status: Status {
                phase: Phase::Initializing,
                step_index: 0,
                target_steps: request.settings.max_solver_iterations,
                is_paused: 0,
                is_canceled: 0,
                reserved: 0,
                work_size: 0,
                work_processed: 0,
                total_work_processed: 0,
            },
            interval: Duration::from_millis(request.status_interval_ms),
            last_report: None,
            canceled: false,
        }
    }

    /// Sends progress. `force` for phase changes; otherwise at most once per interval.
    fn report(&mut self, force: bool) {
        let now = Instant::now();
        if force
            || self
                .last_report
                .is_none_or(|last| now.duration_since(last) >= self.interval)
        {
            self.status.is_canceled = i32::from(self.canceled);
            self.host.status(&self.status);
            self.last_report = Some(now);
        }
    }

    /// Asks the caller whether to go on. Holds here while paused, polling every 10 ms
    /// like C# `SolverStateController.PauseIfRequested`. Returns false once canceled.
    fn wait_while_paused(&mut self) -> bool {
        loop {
            match self.host.control() {
                Control::Run => {
                    if self.status.is_paused != 0 {
                        self.status.is_paused = 0;
                        self.report(true);
                    }
                    return true;
                }
                Control::Cancel => {
                    self.canceled = true;
                    self.status.is_paused = 0;
                    return false;
                }
                Control::Pause => {
                    if self.status.is_paused == 0 {
                        self.status.is_paused = 1;
                        self.report(true);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::game_data::tests::sample_json;

    /// Records statuses and answers control checks from a script.
    struct ScriptedHost {
        statuses: RefCell<Vec<Status>>,
        /// Answers in order; the last one repeats.
        answers: Vec<Control>,
        calls: Cell<usize>,
    }

    impl ScriptedHost {
        fn new(answers: Vec<Control>) -> Self {
            ScriptedHost {
                statuses: RefCell::new(Vec::new()),
                answers,
                calls: Cell::new(0),
            }
        }
    }

    impl Host for ScriptedHost {
        fn status(&self, status: &Status) {
            self.statuses.borrow_mut().push(*status);
        }
        fn control(&self) -> Control {
            let i = self.calls.get();
            self.calls.set(i + 1);
            self.answers[i.min(self.answers.len() - 1)]
        }
    }

    pub(crate) fn request(handle: u64, target: &str, owned: &str) -> SolveRequest {
        let json = format!(
            r#"{{
              "gameData": {handle},
              "target": {target},
              "settings": {{
                "gameSettings": {{"breedingTimeTicks":3000000000,"multipleBreedingFarms":false,"massiveEggIncubationTimeTicks":72000000000,"multipleIncubators":true}},
                "maxBreedingSteps": 6, "maxSolverIterations": 20, "maxWildPals": 0,
                "allowedWildPals": [], "bannedBredPals": [],
                "maxInputIrrelevantPassives": 2, "maxBredIrrelevantPassives": 1,
                "maxEffortTicks": 6048000000000, "maxThreads": 0, "maxSurgeryCost": 0,
                "surgeryPassives": [], "skipSurgeryPassivesDuringSearch": false,
                "useGenderReversers": false, "specialCakePolicy": "attackInheritanceOnly",
                "trainPals": true
              }},
              "ownedPals": {owned},
              "statusIntervalMs": 0
            }}"#
        );
        serde_json::from_str(&json).unwrap()
    }

    /// Any Anubis: no passives, attacks, or IVs required.
    pub(crate) const ANY_ANUBIS: &str = r#"{"pal":0,"gender":"wildcard","requiredPassives":[],"optionalPassives":[],"requiredAttacks":[],"ivHp":0,"ivAttack":0,"ivDefense":0}"#;

    pub(crate) fn owned(
        pal: u32,
        gender: &str,
        passives: &str,
        level: u32,
        ivs: (i32, i32, i32),
    ) -> String {
        format!(
            r#"{{"pal":{pal},"gender":"{gender}","passives":{passives},"activeSkills":[],"hasUnlistedAttack":false,"location":"palbox","level":{level},"ivHp":{},"ivAttack":{},"ivDefense":{}}}"#,
            ivs.0, ivs.1, ivs.2
        )
    }

    fn owned_indexes(response: &SolveResponse) -> Vec<usize> {
        response
            .results
            .iter()
            .map(|node| match node {
                ResultNode::Owned(node) => node.owned,
                other => panic!("unexpected {other:?}"),
            })
            .collect()
    }

    fn run(target_json: &str, owned_json: &[String]) -> Vec<usize> {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let req = request(handle, target_json, &format!("[{}]", owned_json.join(",")));
        let host = ScriptedHost::new(vec![Control::Run]);
        let response = solve(&req, &host).unwrap();
        game_data::remove(handle);
        owned_indexes(&response)
    }

    #[test]
    fn finds_only_the_target_species() {
        let found = run(
            ANY_ANUBIS,
            &[
                owned(0, "male", "[]", 1, (0, 0, 0)),
                owned(1, "male", "[]", 1, (0, 0, 0)),
            ],
        );
        assert_eq!(found, vec![0]);
    }

    #[test]
    fn required_passives_and_gender() {
        let t = r#"{"pal":0,"gender":"female","requiredPassives":[0],"optionalPassives":[],"requiredAttacks":[],"ivHp":0,"ivAttack":0,"ivDefense":0}"#;
        let found = run(
            t,
            &[
                owned(0, "female", "[0]", 1, (0, 0, 0)),
                owned(0, "male", "[0]", 1, (0, 0, 0)),
                owned(0, "female", "[1]", 1, (0, 0, 0)),
            ],
        );
        assert_eq!(found, vec![0]);
    }

    #[test]
    fn too_many_extra_passives_are_skipped() {
        // Limit is 2 extra passives; unknown (null) passives count too.
        let found = run(
            ANY_ANUBIS,
            &[
                owned(0, "male", "[1,2]", 1, (0, 0, 0)),
                owned(0, "male", "[1,2,null]", 1, (0, 0, 0)),
            ],
        );
        assert_eq!(found, vec![0]);
    }

    #[test]
    fn minimum_ivs() {
        let t = r#"{"pal":0,"gender":"wildcard","requiredPassives":[],"optionalPassives":[],"requiredAttacks":[],"ivHp":50,"ivAttack":0,"ivDefense":0}"#;
        let found = run(
            t,
            &[
                owned(0, "male", "[]", 1, (49, 100, 100)),
                owned(0, "male", "[]", 1, (50, 0, 0)),
            ],
        );
        assert_eq!(found, vec![1]);
    }

    #[test]
    fn attacks_from_leveling_count_by_level() {
        // Anubis learns attack 1 at level 30.
        let t = r#"{"pal":0,"gender":"wildcard","requiredPassives":[],"optionalPassives":[],"requiredAttacks":[1],"ivHp":0,"ivAttack":0,"ivDefense":0}"#;
        let found = run(
            t,
            &[
                owned(0, "male", "[]", 29, (0, 0, 0)),
                owned(0, "male", "[]", 30, (0, 0, 0)),
            ],
        );
        assert_eq!(found, vec![1]);
    }

    #[test]
    fn cancel_returns_no_results() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let req = request(
            handle,
            ANY_ANUBIS,
            &format!("[{}]", owned(0, "male", "[]", 1, (0, 0, 0))),
        );
        let host = ScriptedHost::new(vec![Control::Cancel]);
        let response = solve(&req, &host).unwrap();
        game_data::remove(handle);

        assert!(response.is_canceled);
        assert!(response.results.is_empty());
        let statuses = host.statuses.borrow();
        assert_eq!(statuses.last().unwrap().phase, Phase::Finished);
        assert_eq!(statuses.last().unwrap().is_canceled, 1);
    }

    #[test]
    fn pause_is_reported_then_resumes() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let req = request(
            handle,
            ANY_ANUBIS,
            &format!("[{}]", owned(0, "male", "[]", 1, (0, 0, 0))),
        );
        let host = ScriptedHost::new(vec![Control::Pause, Control::Pause, Control::Run]);
        let response = solve(&req, &host).unwrap();
        game_data::remove(handle);

        assert_eq!(owned_indexes(&response), vec![0]);
        let statuses = host.statuses.borrow();
        assert!(statuses.iter().any(|s| s.is_paused == 1));
        assert_eq!(statuses.last().unwrap().is_paused, 0);
        let phases: Vec<Phase> = statuses.iter().map(|s| s.phase).collect();
        assert_eq!(phases.first(), Some(&Phase::Initializing));
        assert!(phases.contains(&Phase::Breeding));
        assert_eq!(phases.last(), Some(&Phase::Finished));
    }

    #[test]
    fn duplicate_required_passives_count_once() {
        let t = r#"{"pal":0,"gender":"wildcard","requiredPassives":[0,1,2,0,1],"optionalPassives":[],"requiredAttacks":[],"ivHp":0,"ivAttack":0,"ivDefense":0}"#;
        let found = run(t, &[owned(0, "male", "[0,1,2]", 1, (0, 0, 0))]);
        assert_eq!(found, vec![0]);
    }

    #[test]
    fn unloaded_game_data_is_an_error() {
        let req = request(u64::MAX, ANY_ANUBIS, "[]");
        let err = solve(&req, &ScriptedHost::new(vec![Control::Run])).unwrap_err();
        assert!(err.contains("isn't loaded"), "{err}");
    }

    #[test]
    fn bad_index_in_request_is_an_error() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let req = request(
            handle,
            ANY_ANUBIS,
            &format!("[{}]", owned(7, "male", "[]", 1, (0, 0, 0))),
        );
        let err = solve(&req, &ScriptedHost::new(vec![Control::Run])).unwrap_err();
        game_data::remove(handle);
        assert!(err.contains("Pal #7"), "{err}");
    }

    #[test]
    fn five_required_passives_is_an_error() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        // Checked before the indexes, so passives 3 and 4 needn't exist.
        let t = r#"{"pal":0,"gender":"wildcard","requiredPassives":[0,1,2,3,4],"optionalPassives":[],"requiredAttacks":[],"ivHp":0,"ivAttack":0,"ivDefense":0}"#;
        let err = solve(
            &request(handle, t, "[]"),
            &ScriptedHost::new(vec![Control::Run]),
        )
        .unwrap_err();
        game_data::remove(handle);
        assert!(err.contains("at most 4"), "{err}");
    }
}
