//! One search: checks the request, runs the breeding search (`search.rs`), and turns the
//! paths it finds into result nodes, reporting progress and obeying Pause/Cancel on the way.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::game_data::{self, GameData};
use crate::protocol::{
    Gender, InheritanceJson, LoadoutSlot, OwnedNode, ResultNode, SolveRequest, SolveResponse,
    SurgeryOpJson, attacks_json, iv_json, training_json,
};
use crate::search::{self, Inheritance, Kind, NodeId, Passive, Search};

/// C# `GameConstants.MaxTotalPassives`.
const MAX_TOTAL_PASSIVES: usize = 4;
/// C# `PalSpecifier.MaxRequiredAttacks`.
const MAX_REQUIRED_ATTACKS: usize = 6;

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

/// Runs one search with the game data loaded under `request.game_data`. `Err` is a
/// readable message for a bad request.
pub fn solve(request: &SolveRequest, host: &dyn Host) -> Result<SolveResponse, String> {
    let data = game_data::get(request.game_data)
        .ok_or("The game data for this search isn't loaded (it may have been unloaded).")?;
    solve_with(&data, request, host)
}

/// Runs one search with the given game data; `request.game_data` is ignored.
pub fn solve_with(
    data: &GameData,
    request: &SolveRequest,
    host: &dyn Host,
) -> Result<SolveResponse, String> {
    let ((nodes, results), is_canceled) = solve_then(data, request, host, |search, found| {
        let mut table = NodeTable::default();
        let results = found
            .iter()
            .map(|&id| table.add(search, id, &result_node))
            .collect();
        (table.nodes, results)
    })?;
    Ok(SolveResponse {
        nodes,
        results,
        is_canceled,
    })
}

/// Runs one search and hands the paths found (none if canceled) to `finish`, which turns
/// them into whatever the caller returns, before the search reports that it's finished.
/// Also says whether the search was canceled.
pub(crate) fn solve_then<R>(
    data: &GameData,
    request: &SolveRequest,
    host: &dyn Host,
    finish: impl FnOnce(&Search, &[NodeId]) -> R,
) -> Result<(R, bool), String> {
    validate(request, data)?;

    let mut run = Run::new(request, host);
    run.report(true);

    let mut search = Search::new(request, data);
    let found = if run.wait_while_paused() {
        search.run(&mut run)?
    } else {
        None
    };
    run.status.total_work_processed += run.status.work_processed;

    run.status.phase = Phase::Finalizing;
    run.report(true);
    // Like the C# solver, a canceled search returns no paths.
    let is_canceled = run.canceled || found.is_none();
    let found = match found {
        Some(ids) if !is_canceled => ids,
        _ => Vec::new(),
    };
    let out = finish(&search, &found);
    run.canceled = is_canceled;
    run.status.phase = Phase::Finished;
    run.report(true);
    Ok((out, is_canceled))
}

/// How one Pal of a path becomes an entry of [`NodeTable`]: given the search, the Pal, and
/// a way to get the places of the Pals it was made from.
pub(crate) type MakeEntry<'m, T> =
    &'m dyn Fn(&Search, NodeId, &mut dyn FnMut(NodeId) -> usize) -> T;

/// Each Pal of the paths once, parents before children (`SolveResponse::nodes`).
pub(crate) struct NodeTable<T> {
    index: HashMap<NodeId, usize>,
    pub(crate) nodes: Vec<T>,
    /// The Pal each entry was made from.
    pub(crate) ids: Vec<NodeId>,
}

impl<T> Default for NodeTable<T> {
    fn default() -> Self {
        NodeTable {
            index: HashMap::new(),
            nodes: Vec::new(),
            ids: Vec::new(),
        }
    }
}

impl<T> NodeTable<T> {
    /// The place of a Pal already added.
    pub(crate) fn position(&self, id: NodeId) -> Option<usize> {
        self.index.get(&id).copied()
    }

    /// The Pal's place in the list, adding it (and its parents first) if it's new.
    pub(crate) fn add(&mut self, search: &Search, id: NodeId, make: MakeEntry<'_, T>) -> usize {
        if let Some(&i) = self.index.get(&id) {
            return i;
        }
        let node = make(search, id, &mut |parent| self.add(search, parent, make));
        self.nodes.push(node);
        self.ids.push(id);
        let i = self.nodes.len() - 1;
        self.index.insert(id, i);
        i
    }
}

fn owned_json(search: &Search, id: NodeId) -> OwnedNode {
    let node = search.node(id);
    match node.kind {
        Kind::Owned {
            owned,
            attacks,
            training,
        } => OwnedNode {
            owned,
            attacks: attacks_json(attacks),
            training: training_json(training),
            // Only a Gender Reverser changes an owned Pal's gender.
            gender: (node.gender != search.request().owned_pals[owned].gender)
                .then_some(node.gender),
        },
        _ => unreachable!("a pair holds two owned Pals"),
    }
}

fn gender_json(gender: Gender) -> Option<Gender> {
    (gender != Gender::Wildcard).then_some(gender)
}

/// Turns one Pal of a path into the JSON C# rebuilds (`RustResultReader`); `parent` gives
/// a bred Pal's parents' places in the node list.
pub(crate) fn result_node(
    search: &Search,
    id: NodeId,
    parent: &mut dyn FnMut(NodeId) -> usize,
) -> ResultNode {
    let node = search.node(id);
    match node.kind {
        Kind::Owned { .. } => ResultNode::Owned(owned_json(search, id)),
        Kind::Composite { male, female } => ResultNode::CompositeOwned {
            male: owned_json(search, male),
            female: owned_json(search, female),
            gender: gender_json(node.gender),
        },
        Kind::Wild {
            num_random,
            attacks,
            training,
            ..
        } => ResultNode::Wild {
            pal: node.pal,
            random_passives: num_random,
            attacks: attacks_json(attacks),
            training: training_json(training),
            gender: gender_json(node.gender),
        },
        Kind::Bred {
            parent1,
            parent2,
            passives_probability,
            ivs_probability,
            avg_breedings,
            base_breedings,
            method,
            ref inheritance,
            ..
        } => ResultNode::Bred {
            pal: node.pal,
            gender: gender_json(node.gender),
            parent1: parent(parent1),
            parent2: parent(parent2),
            passives: node
                .effective
                .iter()
                .map(|p| match p {
                    Passive::Known(i) => Some(*i),
                    _ => None,
                })
                .collect(),
            ivs: [
                iv_json(node.ivs.hp),
                iv_json(node.ivs.attack),
                iv_json(node.ivs.defense),
            ],
            passives_probability,
            ivs_probability,
            avg_required_breedings: if inheritance.is_some() {
                avg_breedings
            } else {
                base_breedings
            },
            method,
            attacks: attacks_json(node.attacks),
            inheritance: inheritance
                .as_deref()
                .map(|i| inheritance_json(search, node.pal, i)),
            effort_ticks: node.effort.0,
            expected_cakes: node.expected_cakes,
        },
        Kind::Surgery { .. } => {
            let (base, ops) = search.surgery_ops_on_base(id);
            ResultNode::Surgery {
                input: parent(base),
                operations: ops
                    .into_iter()
                    .map(|(replace, add)| SurgeryOpJson { replace, add })
                    .collect(),
                passives: node
                    .effective
                    .iter()
                    .map(|p| match p {
                        Passive::Known(i) => Some(*i),
                        _ => None,
                    })
                    .collect(),
                gold: node.gold,
            }
        }
    }
}

/// C# `AttackResultMaterializer.MaterializeChoice`'s loadouts and learned attacks.
pub(crate) fn inheritance_json(search: &Search, child: u32, i: &Inheritance) -> InheritanceJson {
    let targets = &search.attacks;
    // C# `LoadoutFor`: the wanted attacks passed on, or a single filler.
    let loadout = |mask: u8, noop: bool| -> Vec<LoadoutSlot> {
        if mask != 0 {
            targets
                .attacks_of(mask)
                .into_iter()
                .map(LoadoutSlot::Attack)
                .collect()
        } else if noop {
            vec![LoadoutSlot::Marker("noop")]
        } else {
            vec![LoadoutSlot::Marker("any")]
        }
    };
    let inherited = targets.attacks_of(i.inherited);
    let mut child_learned = inherited.clone();
    for &a in &targets.level1[child as usize] {
        if !child_learned.contains(&a) {
            child_learned.push(a);
        }
    }
    InheritanceJson {
        mode: i.mode,
        parent1_loadout: loadout(i.parent1_targets, i.parent1_noop),
        parent2_loadout: loadout(i.parent2_targets, i.parent2_noop),
        inherited,
        child_learned,
        attack_probability: i.attack_probability,
    }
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

impl search::Progress for Run<'_> {
    fn step_started(&mut self, step: i32, work: i64) {
        self.status.total_work_processed += self.status.work_processed;
        self.status.phase = Phase::Breeding;
        self.status.step_index = step;
        self.status.work_size = work;
        self.status.work_processed = 0;
        self.report(true);
    }

    fn worked(&mut self, done: i64) -> bool {
        self.status.work_processed = done;
        self.report(false);
        self.wait_while_paused()
    }

    fn step_finished(&mut self, done: i64) -> bool {
        self.status.work_processed = done;
        self.report(true);
        self.wait_while_paused()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::game_data::tests::sample_json;
    use crate::protocol::SpecialCakePolicy;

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
            .result_nodes()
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

    /// Every feature the C# solver has runs (nothing is refused any more).
    #[test]
    fn every_feature_is_accepted() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let host = ScriptedHost::new(vec![Control::Run]);
        let attacks = ANY_ANUBIS.replace(r#""requiredAttacks":[]"#, r#""requiredAttacks":[1]"#);
        let mut req = request(handle, &attacks, "[]");
        req.settings.special_cake_policy = SpecialCakePolicy::AttacksAndPassives;
        req.settings.use_gender_reversers = true;
        req.settings.surgery_passives = vec![0];
        req.settings.max_surgery_cost = 50_000;
        assert!(solve(&req, &host).is_ok());
        game_data::remove(handle);
    }

    /// Anubis that must have Swift (passive 0, 10,000 gold at the surgery table).
    const SWIFT_ANUBIS: &str = r#"{"pal":0,"gender":"wildcard","requiredPassives":[0],"optionalPassives":[],"requiredAttacks":[],"ivHp":0,"ivAttack":0,"ivDefense":0}"#;

    fn surgery_results(owned_json: &str, max_cost: i32) -> SolveResponse {
        surgery_results_with(owned_json, max_cost, |_| {})
    }

    fn surgery_results_with(
        owned_json: &str,
        max_cost: i32,
        change: impl FnOnce(&mut SolveRequest),
    ) -> SolveResponse {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let mut req = request(handle, SWIFT_ANUBIS, owned_json);
        change(&mut req);
        req.settings.surgery_passives = vec![0];
        req.settings.max_surgery_cost = max_cost;
        // Owned Pals may have four unwanted passives (for a swap).
        req.settings.max_input_irrelevant_passives = 4;
        let response = solve(&req, &ScriptedHost::new(vec![Control::Run])).unwrap();
        game_data::remove(handle);
        response
    }

    #[test]
    fn surgery_adds_a_missing_required_passive() {
        let owned_json = format!("[{}]", owned(0, "male", "[1]", 1, (0, 0, 0)));
        let response = surgery_results(&owned_json, 10_000);
        let [
            ResultNode::Surgery {
                input,
                operations,
                passives,
                gold,
            },
        ] = response.result_nodes().collect::<Vec<_>>()[..]
        else {
            panic!("expected one surgery result, got {response:?}");
        };
        assert!(matches!(&response.nodes[*input], ResultNode::Owned(o) if o.owned == 0));
        assert_eq!(
            operations,
            &vec![SurgeryOpJson {
                replace: None,
                add: 0
            }]
        );
        assert!(passives.contains(&Some(0)));
        assert_eq!(*gold, 10_000);

        // Not enough gold: no way to get Swift.
        assert!(surgery_results(&owned_json, 9_999).results.is_empty());
    }

    #[test]
    fn surgery_swaps_a_passive_when_all_slots_are_full() {
        // Legend, Lucky, and two passives the game data doesn't know; none is wanted, so
        // the first (Legend, slot 0) is swapped for Swift.
        let owned_json = format!("[{}]", owned(0, "female", "[1,2,null,null]", 1, (0, 0, 0)));
        let response = surgery_results(&owned_json, 10_000);
        let [ResultNode::Surgery { operations, .. }] =
            response.result_nodes().collect::<Vec<_>>()[..]
        else {
            panic!("expected one surgery result, got {response:?}");
        };
        assert_eq!(
            operations,
            &vec![SurgeryOpJson {
                replace: Some(0),
                add: 0
            }]
        );
    }

    #[test]
    fn surgery_finishes_a_bred_pal() {
        // Nobody has Swift, so breeding alone can't make the target; a bred Anubis kept
        // for surgery gets it at the end.
        let owned_json = format!(
            "[{},{}]",
            owned(1, "male", "[]", 1, (0, 0, 0)),
            owned(2, "female", "[]", 1, (0, 0, 0))
        );
        assert!(surgery_results(&owned_json, 0).results.is_empty());
        let response = surgery_results(&owned_json, 10_000);
        assert!(!response.results.is_empty());
        for result in response.result_nodes() {
            let ResultNode::Surgery { input, gold, .. } = result else {
                panic!("expected surgery, got {result:?}");
            };
            assert!(matches!(response.nodes[*input], ResultNode::Bred { .. }));
            assert_eq!(*gold, 10_000);
        }
    }

    #[test]
    fn surgery_also_finishes_pals_the_search_dropped() {
        // An owned male and female Anubis act as one either-gender Anubis that takes no
        // time, so a bred Anubis (with no extra passives allowed, exactly like the pair) is
        // no better and never joins the frontier. It's still kept for surgery (C#
        // `SurgeryFinalistAccumulator`), so a path through it is offered too.
        let owned_json = format!(
            "[{},{},{},{}]",
            owned(0, "male", "[]", 1, (0, 0, 0)),
            owned(0, "female", "[]", 1, (0, 0, 0)),
            owned(1, "male", "[]", 1, (0, 0, 0)),
            owned(2, "female", "[]", 1, (0, 0, 0))
        );
        let response = surgery_results_with(&owned_json, 10_000, |req| {
            req.settings.max_bred_irrelevant_passives = 0;
        });
        let inputs: Vec<&ResultNode> = response
            .result_nodes()
            .map(|n| match n {
                ResultNode::Surgery { input, .. } => &response.nodes[*input],
                other => panic!("expected surgery, got {other:?}"),
            })
            .collect();
        assert!(
            inputs.iter().any(|n| matches!(n, ResultNode::Owned(_))),
            "{inputs:?}"
        );
        assert!(
            inputs.iter().any(|n| matches!(n, ResultNode::Bred { .. })),
            "{inputs:?}"
        );
    }

    #[test]
    fn required_attacks_pick_loadouts_at_the_end() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let parents = format!(
            "[{},{}]",
            owned(1, "male", "[]", 1, (0, 0, 0)),
            owned(2, "female", "[]", 1, (0, 0, 0))
        );
        // Anubis learns Fire Ball at level 1, so every bred Anubis has it.
        let fire_ball = ANY_ANUBIS.replace(r#""requiredAttacks":[]"#, r#""requiredAttacks":[0]"#);
        let response = solve(
            &request(handle, &fire_ball, &parents),
            &ScriptedHost::new(vec![Control::Run]),
        )
        .unwrap();
        assert!(!response.results.is_empty());
        for result in response.result_nodes() {
            let ResultNode::Bred {
                attacks: Some(attacks),
                inheritance: Some(inheritance),
                method,
                expected_cakes,
                ..
            } = result
            else {
                panic!("expected a bred Anubis with loadouts, got {result:?}");
            };
            assert_eq!(attacks.masks, vec![1]);
            assert_eq!(inheritance.mode, crate::attacks::Mode::Baseline);
            assert_eq!(inheritance.child_learned, vec![0]);
            assert_eq!(*method, crate::attacks::Method::Ordinary);
            assert_eq!(*expected_cakes, 0);
        }

        // Signature can't be passed on, and no parent could teach it anyway: nothing.
        let signature = ANY_ANUBIS.replace(r#""requiredAttacks":[]"#, r#""requiredAttacks":[1]"#);
        let response = solve(
            &request(handle, &signature, &parents),
            &ScriptedHost::new(vec![Control::Run]),
        )
        .unwrap();
        game_data::remove(handle);
        assert!(response.results.is_empty());
    }

    #[test]
    fn special_cakes_for_passives_add_faster_cake_paths() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        // Both parents have Swift; a Special Cake passes on every passive, so Swift is certain.
        let parents = format!(
            "[{},{}]",
            owned(1, "male", "[0]", 1, (0, 0, 0)),
            owned(2, "female", "[0]", 1, (0, 0, 0))
        );
        let swift = ANY_ANUBIS.replace(r#""requiredPassives":[]"#, r#""requiredPassives":[0]"#);
        let mut req = request(handle, &swift, &parents);
        let host = ScriptedHost::new(vec![Control::Run]);
        let without = solve(&req, &host).unwrap();
        req.settings.special_cake_policy = SpecialCakePolicy::AttacksAndPassives;
        let with = solve(&req, &host).unwrap();
        game_data::remove(handle);

        let cakes = |r: &SolveResponse| -> Vec<(i32, i64)> {
            r.result_nodes()
                .filter_map(|n| match n {
                    ResultNode::Bred {
                        method: crate::attacks::Method::SpecialCake,
                        expected_cakes,
                        effort_ticks,
                        ..
                    } => Some((*expected_cakes, *effort_ticks)),
                    _ => None,
                })
                .collect()
        };
        assert!(cakes(&without).is_empty());
        let fastest_without = without
            .result_nodes()
            .filter_map(|n| match n {
                ResultNode::Bred { effort_ticks, .. } => Some(*effort_ticks),
                _ => None,
            })
            .min()
            .unwrap();
        let with_cakes = cakes(&with);
        assert!(!with_cakes.is_empty(), "{with:?}");
        for (count, effort) in with_cakes {
            assert!(count > 0);
            assert!(effort < fastest_without);
        }
    }

    #[test]
    fn gender_reversers_let_two_males_breed() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let males = format!(
            "[{},{}]",
            owned(1, "male", "[]", 1, (0, 0, 0)),
            owned(2, "male", "[]", 1, (0, 0, 0))
        );
        let mut req = request(handle, ANY_ANUBIS, &males);
        let host = ScriptedHost::new(vec![Control::Run]);
        assert!(solve(&req, &host).unwrap().results.is_empty());

        req.settings.use_gender_reversers = true;
        let response = solve(&req, &host).unwrap();
        game_data::remove(handle);
        assert!(!response.results.is_empty());
        for result in response.result_nodes() {
            let ResultNode::Bred {
                parent1, parent2, ..
            } = result
            else {
                panic!("expected a bred Anubis, got {result:?}");
            };
            // Both are owned males, so a reverser gives them opposite genders. As in C#,
            // with no time difference either way, one is "either gender" and the other
            // "the opposite one".
            let genders: Vec<Option<Gender>> = [parent1, parent2]
                .iter()
                .map(|&&p| match &response.nodes[p] {
                    ResultNode::Owned(o) => o.gender,
                    other => panic!("expected owned parents, got {other:?}"),
                })
                .collect();
            assert!(
                genders.contains(&Some(Gender::Wildcard))
                    && genders.contains(&Some(Gender::OppositeWildcard)),
                "{genders:?}"
            );
        }
    }

    #[test]
    fn breeds_the_target_from_two_parents() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        // Lamball + Chikipi make Anubis in the sample world.
        let req = request(
            handle,
            ANY_ANUBIS,
            &format!(
                "[{},{}]",
                owned(1, "male", "[]", 1, (0, 0, 0)),
                owned(2, "female", "[]", 1, (0, 0, 0))
            ),
        );
        let response = solve(&req, &ScriptedHost::new(vec![Control::Run])).unwrap();
        game_data::remove(handle);

        // One path per accepted passive count (0, or 1 random), each from the same parents.
        assert!(!response.results.is_empty());
        for result in response.result_nodes() {
            let ResultNode::Bred {
                pal,
                parent1,
                parent2,
                avg_required_breedings,
                effort_ticks,
                ..
            } = result
            else {
                panic!("expected a bred Anubis, got {result:?}");
            };
            assert_eq!(*pal, 0);
            assert!(*avg_required_breedings >= 1);
            assert!(*effort_ticks > 0);
            let mut parents: Vec<usize> = [parent1, parent2]
                .iter()
                .map(|&&p| match &response.nodes[p] {
                    ResultNode::Owned(o) => o.owned,
                    other => panic!("expected owned parents, got {other:?}"),
                })
                .collect();
            parents.sort_unstable();
            assert_eq!(parents, vec![0, 1]);
        }
    }

    #[test]
    fn same_search_same_results_on_any_thread_count() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let owned_pals = format!(
            "[{},{},{},{}]",
            owned(1, "male", "[0]", 1, (10, 0, 0)),
            owned(1, "female", "[]", 1, (0, 0, 0)),
            owned(2, "female", "[1]", 1, (0, 50, 0)),
            owned(2, "male", "[0,1]", 1, (0, 0, 0))
        );
        let target = ANY_ANUBIS.replace(r#""optionalPassives":[]"#, r#""optionalPassives":[0,1]"#);
        let mut req = request(handle, &target, &owned_pals);
        req.settings.max_wild_pals = 1;
        req.settings.allowed_wild_pals = vec![1, 2];
        let first = solve(&req, &ScriptedHost::new(vec![Control::Run])).unwrap();
        let second = solve(&req, &ScriptedHost::new(vec![Control::Run])).unwrap();
        assert!(!first.results.is_empty());
        assert_eq!(first, second);
        // Any number of threads gives the same list. (The bridge tests check this on
        // real game data.)
        for threads in [1, 2, 3, 0] {
            req.settings.max_threads = threads;
            let other = solve(&req, &ScriptedHost::new(vec![Control::Run])).unwrap();
            assert_eq!(first, other, "{threads} threads");
        }
        game_data::remove(handle);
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
