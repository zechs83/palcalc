//! The breeding search: C# `SolverRun`, `SearchFrontier`, `CandidateExpander`,
//! `CandidatePreFilter`, `DefaultCandidateSelectionPolicy`, `ResultAccumulator`, and
//! `ResultPostProcessor`, with required attacks and Special Cakes (the end of such a
//! search is in `search/finalize.rs`), Gender Reversers, and surgery (`search/surgery.rs`).
//!
//! The search keeps a *frontier*: for each kind of Pal (species, gender, wanted passives,
//! wanted IVs) the best few ways found so far to get one. Each step breeds every new pair
//! of frontier Pals, keeps the children worth keeping, and stops when a step adds nothing.
//!
//! One deliberate difference: where C# breaks a tie by hash code (which changes every
//! time the program starts), Rust uses the order Pals were created in. So the same
//! search always gives the same list.
//!
//! Every Pal reference lives in one [`Arena`]. Two references that C# considers equal
//! (`Equals`/`GetHashCode`) get the same [`NodeId`], so "same Pal" is an id comparison.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::attacks::{self, Method, Mode};
use crate::candidates::{self, AttackProfile, Candidate, IvSet, IvValue, OwnedCandidate, Training};
use crate::effort::{self, ParentEffort};
use crate::game_data::GameData;
use crate::mechanics::{MAX_PASSIVES, Mechanics};
use crate::probabilities::{self, RelevantIvs};
use crate::protocol::{Gender, SolveRequest, SpecialCakePolicy};
use crate::prune;
use crate::ticks::Ticks;

mod finalize;
mod surgery;

pub use surgery::SurgeryOp;

pub type NodeId = u32;

/// One passive slot. C# compares known passives by name, and every random passive
/// is different from every other (`RandomPassiveSkill` uses reference equality).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Passive {
    Known(u32),
    /// A passive the game data doesn't list; the number stands for its name.
    Unknown(u32),
    Random,
}

impl Passive {
    /// C# `PassiveSkill.Equals` (random passives are never equal).
    fn same(self, other: Passive) -> bool {
        self != Passive::Random && self == other
    }

    /// For grouping by name, where random passives all count as the same name.
    fn name_key(self) -> i64 {
        match self {
            Passive::Known(i) => i64::from(i),
            Passive::Random => -1,
            Passive::Unknown(n) => -2 - i64::from(n),
        }
    }
}

/// The names of a passive list, sorted: equal for lists C# considers the same
/// (`PassiveSetKey`, `EffectivePassivesHash`).
fn names_of(passives: &[Passive]) -> Vec<i64> {
    let mut names: Vec<i64> = passives.iter().map(|p| p.name_key()).collect();
    names.sort_unstable();
    names
}

#[derive(Debug, Clone)]
pub enum Kind {
    Owned {
        owned: usize,
        attacks: AttackProfile,
        training: Option<Training>,
    },
    /// A male and a female owned copy usable as either gender.
    Composite { male: NodeId, female: NodeId },
    Wild {
        num_random: usize,
        captures: i32,
        attacks: AttackProfile,
        training: Option<Training>,
    },
    Bred {
        parent1: NodeId,
        parent2: NodeId,
        passives_probability: f32,
        ivs_probability: f32,
        /// Eggs needed for this gender.
        avg_breedings: i32,
        /// Eggs needed for either gender (what C# rebuilds before picking a gender).
        base_breedings: i32,
        parent_effort: Ticks,
        method: Method,
        /// The attack loadouts picked at the end of a search with required attacks
        /// (C# `MaterializedAttackInheritance`); `None` while searching.
        inheritance: Option<Box<Inheritance>>,
    },
    /// A Pal given passives at the surgery table once the search is done (C#
    /// `SurgeryTablePalReference`). Surgery on a surgery Pal is one surgery on the
    /// first Pal with every operation, as in C#.
    Surgery {
        /// The Pal operated on (C# `Input`).
        input: NodeId,
        /// The Pal this surgery was built on: `input`, or a surgery Pal on it. It sets the
        /// gold (see `Search::surgery_node`) and is what C# rebuilds this one from.
        base: NodeId,
        /// Every operation, `base`'s first.
        ops: Vec<SurgeryOp>,
    },
}

/// The attacks each parent equips for a bred Pal, picked once the search is done.
#[derive(Debug, Clone, PartialEq)]
pub struct Inheritance {
    pub mode: Mode,
    /// Wanted attacks each parent equips and passes on (masks).
    pub parent1_targets: u8,
    pub parent2_targets: u8,
    /// The parent equips an attack that can't be passed on, so the other's is certain.
    pub parent1_noop: bool,
    pub parent2_noop: bool,
    /// The wanted attacks the child inherits (mask).
    pub inherited: u8,
    pub attack_probability: f32,
}

/// One Pal reference (C# `IPalReference`).
#[derive(Debug, Clone)]
pub struct Node {
    pub pal: u32,
    pub gender: Gender,
    pub kind: Kind,
    /// Wanted passives, others as `Random` (C# `EffectivePassives`).
    pub effective: Vec<Passive>,
    /// What breeding passes on (C# `ActualPassives`).
    pub actual: Vec<Passive>,
    pub ivs: IvSet,
    pub time_factor: f32,
    pub self_effort: Ticks,
    pub effort: Ticks,
    pub steps: i32,
    pub wild: i32,
    /// Which sets of required attacks it can have (C# `AttackProfile`).
    pub attacks: AttackProfile,
    /// Special Cakes for the path (C# `BaseSpecialCakes`: eggs for either gender).
    pub base_cakes: i32,
    /// Special Cakes for the path with this gender (C# `ExpectedSpecialCakes`).
    pub expected_cakes: i32,
    /// Levels of training on the path (C# `TotalRequiredLevels`).
    pub levels: i32,
    /// Gold for surgery on the path (C# `TotalCost`). Only surgery Pals, made after the
    /// search, have any, so it's 0 for every Pal the search breeds from.
    pub gold: i32,
    /// This Pal as male, female, and "opposite of the other parent", made when it
    /// joins the frontier. Only for either-gender Pals.
    pub variants: [Option<NodeId>; 4],
}

impl Node {
    fn is_bred(&self) -> bool {
        matches!(self.kind, Kind::Bred { .. })
    }

    pub fn training(&self) -> Option<Training> {
        match self.kind {
            Kind::Owned { training, .. } | Kind::Wild { training, .. } => training,
            _ => None,
        }
    }
}

/// C# `TotalRequiredLevels` of one owned or wild Pal.
fn levels_of(training: Option<Training>) -> i32 {
    training.map_or(0, |t| t.to as i32 - t.from as i32)
}

fn variant_slot(gender: Gender) -> usize {
    match gender {
        Gender::Male => 0,
        Gender::Female => 1,
        Gender::OppositeWildcard => 2,
        // Only owned Pals with Gender Reversers have an either-gender copy.
        Gender::Wildcard => 3,
    }
}

/// What makes two references equal in C# (`Equals`/`GetHashCode`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum NodeKey {
    Owned {
        owned: usize,
        gender: Gender,
        attacks: AttackProfile,
        training: Option<Training>,
    },
    Composite {
        male: NodeId,
        female: NodeId,
        passives: Vec<i64>,
        gender: Gender,
        ivs: IvSet,
    },
    Wild {
        pal: u32,
        gender: Gender,
        passives: Vec<i64>,
        attacks: AttackProfile,
        training: Option<Training>,
    },
    Bred {
        pal: u32,
        parents: (NodeId, NodeId),
        passives: Vec<i64>,
        effort: Ticks,
        self_effort: Ticks,
        passives_probability: u32,
        gender: Gender,
        ivs: IvSet,
        method: Method,
        base_cakes: i32,
        self_cakes: i32,
        attacks: AttackProfile,
        /// C# doesn't tell these apart, but a search never mixes the two.
        picked: bool,
    },
    Surgery {
        input: NodeId,
        /// Sorted: C# compares the operations as a set.
        ops: Vec<SurgeryOp>,
        /// C# doesn't compare gold, but two surgeries alike in all else only differ in
        /// gold when built in different ways; kept apart so each keeps its own.
        gold: i32,
    },
}

fn key_of(node: &Node) -> NodeKey {
    match node.kind {
        Kind::Owned {
            owned,
            attacks,
            training,
        } => NodeKey::Owned {
            owned,
            gender: node.gender,
            attacks,
            training,
        },
        Kind::Composite { male, female } => NodeKey::Composite {
            male,
            female,
            passives: names_of(&node.effective),
            gender: node.gender,
            ivs: node.ivs,
        },
        Kind::Wild {
            attacks, training, ..
        } => NodeKey::Wild {
            pal: node.pal,
            gender: node.gender,
            passives: names_of(&node.effective),
            attacks,
            training,
        },
        Kind::Bred {
            parent1,
            parent2,
            passives_probability,
            avg_breedings,
            method,
            ref inheritance,
            ..
        } => NodeKey::Bred {
            pal: node.pal,
            parents: (parent1.min(parent2), parent1.max(parent2)),
            passives: names_of(&node.effective),
            effort: node.effort,
            self_effort: node.self_effort,
            passives_probability: passives_probability.to_bits(),
            gender: node.gender,
            ivs: node.ivs,
            method,
            base_cakes: node.base_cakes,
            self_cakes: method.cakes_for(avg_breedings),
            attacks: node.attacks,
            picked: inheritance.is_some(),
        },
        Kind::Surgery { input, ref ops, .. } => {
            let mut ops = ops.clone();
            ops.sort_unstable();
            NodeKey::Surgery {
                input,
                ops,
                gold: node.gold,
            }
        }
    }
}

/// Every reference made during one search. Equal references share an id.
#[derive(Debug, Default)]
pub struct Arena {
    nodes: Vec<Node>,
    ids: HashMap<NodeKey, NodeId>,
}

impl Arena {
    pub fn get(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }

    fn add(&mut self, node: Node) -> NodeId {
        let key = key_of(&node);
        if let Some(&id) = self.ids.get(&key) {
            return id;
        }
        let id = NodeId::try_from(self.nodes.len()).expect("fewer than 4 billion Pals");
        self.nodes.push(node);
        self.ids.insert(key, id);
        id
    }
}

/// C# `EffectivePropertiesKey`: candidates with the same key compete with each other.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GroupKey {
    pal: u32,
    gender: Gender,
    passives: SortedNames,
    ivs: u8,
}

/// Passive names, sorted. Kept inline (no memory allocation, cheap to copy) for the
/// usual at most 4 passives; a save with more (only possible with mods) still works.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum SortedNames {
    Inline(u8, [i64; MAX_PASSIVES]),
    Many(Vec<i64>),
}

fn group_key(pal: u32, gender: Gender, effective: &[Passive], ivs: &IvSet) -> GroupKey {
    let passives = if effective.len() <= MAX_PASSIVES {
        let mut names = [0i64; MAX_PASSIVES];
        for (slot, p) in names.iter_mut().zip(effective) {
            *slot = p.name_key();
        }
        names[..effective.len()].sort_unstable();
        SortedNames::Inline(effective.len() as u8, names)
    } else {
        SortedNames::Many(names_of(effective))
    };
    GroupKey {
        pal,
        gender,
        passives,
        ivs: ivs.relevance(),
    }
}

/// Random IVs score 0 (C# `TotalMaxIV`/`TotalMinIV`).
fn iv_total(ivs: &IvSet, max: bool) -> i32 {
    [ivs.hp, ivs.attack, ivs.defense]
        .iter()
        .map(|v| {
            if *v == IvValue::RANDOM {
                0
            } else if max {
                v.max
            } else {
                v.min
            }
        })
        .sum()
}

pub fn total_max_iv(ivs: &IvSet) -> i32 {
    iv_total(ivs, true)
}

/// C# `MergeIVs` in `CandidateExpander`: a child's possible IVs from two parents.
fn merge_ivs(a: IvValue, b: IvValue) -> IvValue {
    if a == IvValue::RANDOM {
        return b;
    }
    if b == IvValue::RANDOM {
        return a;
    }
    if a.relevant == b.relevant {
        if a == b {
            a
        } else {
            IvValue {
                relevant: a.relevant,
                min: a.min.min(b.min),
                max: a.max.max(b.max),
            }
        }
    } else if a.relevant {
        a
    } else {
        b
    }
}

fn relevant(ivs: &IvSet) -> RelevantIvs {
    RelevantIvs {
        hp: ivs.hp.relevant,
        attack: ivs.attack.relevant,
        defense: ivs.defense.relevant,
    }
}

/// C# `PalGender.OppositeGender`.
fn opposite(gender: Gender) -> Gender {
    match gender {
        Gender::Male => Gender::Female,
        Gender::Female => Gender::Male,
        Gender::Wildcard => Gender::OppositeWildcard,
        Gender::OppositeWildcard => Gender::Wildcard,
    }
}

/// C# `IPalReference.IsCompatibleGender`.
fn compatible(a: Gender, b: Gender) -> bool {
    a == Gender::Wildcard || a != b
}

/// A bred child worked out but not yet kept (C# builds a `BredPalReference` here).
#[derive(Debug, Clone)]
pub struct Draft {
    pal: u32,
    parent1: NodeId,
    parent2: NodeId,
    effective: ChildPassives,
    ivs: IvSet,
    passives_probability: f32,
    ivs_probability: f32,
    breedings: i32,
    parent_effort: Ticks,
    self_effort: Ticks,
    effort: Ticks,
    steps: i32,
    wild: i32,
    time_factor: f32,
    method: Method,
    attacks: AttackProfile,
    base_cakes: i32,
    expected_cakes: i32,
    levels: i32,
}

impl Draft {
    fn cost(&self) -> Cost {
        Cost {
            effort: self.effort,
            cakes: self.base_cakes,
            // Bred while searching, so no surgery on the path.
            gold: 0,
            levels: self.levels,
            tie: 0,
        }
    }
}

/// A bred child's passives (at most [`MAX_PASSIVES`]), kept inline. Children are made by
/// the million on worker threads and most are dropped on another thread; with no memory
/// allocation per child, that stays fast.
#[derive(Debug, Clone, Copy)]
struct ChildPassives {
    len: u8,
    items: [Passive; MAX_PASSIVES],
}

impl ChildPassives {
    /// `wanted`, then random passives up to `count` in all (`count` <= [`MAX_PASSIVES`]).
    fn new(wanted: &[Passive], count: usize) -> Self {
        let mut items = [Passive::Random; MAX_PASSIVES];
        items[..wanted.len()].copy_from_slice(wanted);
        ChildPassives {
            len: count as u8,
            items,
        }
    }
}

impl std::ops::Deref for ChildPassives {
    type Target = [Passive];
    fn deref(&self) -> &[Passive] {
        &self.items[..self.len as usize]
    }
}

/// Called between pieces of work: progress and Pause/Cancel. Returns false to stop.
pub trait Progress {
    /// A breeding step starts with `work` parent pairs.
    fn step_started(&mut self, step: i32, work: i64);
    /// `done` pairs of this step are finished. Returns false once canceled.
    fn worked(&mut self, done: i64) -> bool;
    /// The step's pairs are all done; always reported, like C#. Returns false once canceled.
    fn step_finished(&mut self, done: i64) -> bool;
}

/// One running search.
pub struct Search<'a> {
    request: &'a SolveRequest,
    data: &'a GameData,
    mechanics: &'a Mechanics,
    pub arena: Arena,
    /// The target's required passives (no repeats).
    required: Vec<u32>,
    /// The required passives bred for. With "skip surgery passives during search", those
    /// surgery adds at the end are left out (C# `SolverRunContext.BreedingTarget`).
    breeding_required: Vec<u32>,
    optional: Vec<u32>,
    /// What surgery may add, when the target wants a passive allowed for surgery.
    surgery: Option<surgery::Plan>,
    /// Pals that would meet the target after surgery, in the order found (C#
    /// `SurgeryFinalistAccumulator`, whose order varies; Rust keeps the order found).
    finalists: Vec<NodeId>,
    finalist_seen: HashSet<NodeId>,
    /// Unknown passive names, numbered (`Passive::Unknown`).
    unknown_names: HashMap<String, u32>,
    frontier: Frontier,
    /// Pals that meet the target, in the order found (C# `ResultAccumulator`).
    results: Vec<NodeId>,
    banned: HashSet<u32>,
    /// Worker threads (the request's `maxThreads`; 0 or less = every core).
    pool: rayon::ThreadPool,
    /// The target's required attacks (C# `AttackTargetContext`).
    pub attacks: attacks::Targets,
    /// The Special Cake setting in effect: "attacks and passives" acts as "attacks only"
    /// when no passives are bred for (C# `WithAttackOnlyCakes`).
    pub cake_policy: SpecialCakePolicy,
    /// Whether the fewest-cakes options are kept next to the fastest ones: with required
    /// attacks or with Special Cakes for passives (C# `PreservesAttackAndCakeOptions`).
    pub preserve: bool,
    /// Gender Reversers allowed: any Pal can be made the gender a pairing needs.
    pub reversers: bool,
    /// Children made this step that meet the target, gendered as the target asks
    /// (C# `CandidatePreFilter.TerminalCandidates`). Only when `preserve` is on.
    terminals: Vec<NodeId>,
}

/// C# `FrontierIndex`: kept candidates grouped by [`GroupKey`], in first-seen order.
#[derive(Debug, Default)]
struct Frontier {
    keys: Vec<GroupKey>,
    groups: HashMap<GroupKey, Vec<NodeId>>,
}

impl Frontier {
    fn all(&self) -> Vec<NodeId> {
        self.keys
            .iter()
            .flat_map(|k| self.groups[k].iter().copied())
            .collect()
    }

    fn group(&self, key: &GroupKey) -> Option<&Vec<NodeId>> {
        self.groups.get(key)
    }
}

/// Parent pairs still to try (C# `ParentPairSchedule`): each part is a list paired
/// with itself (`same`) or two lists paired with each other.
enum Pairs {
    Same(Vec<NodeId>),
    Cross(Vec<NodeId>, Vec<NodeId>),
}

impl Pairs {
    fn count(&self) -> i64 {
        match self {
            Pairs::Same(a) => {
                let n = a.len() as i64;
                n * (n + 1) / 2
            }
            Pairs::Cross(a, b) => a.len() as i64 * b.len() as i64,
        }
    }

    /// C# `AntiDiagonalLazyCartesianProduct.Chunks`: square-ish tiles along anti-diagonals,
    /// so pairs of early (fast) Pals come first.
    fn for_each_chunk(
        &self,
        chunk_size: i64,
        mut f: impl FnMut(Vec<(NodeId, NodeId)>) -> bool,
    ) -> bool {
        let (a, b, same) = match self {
            Pairs::Same(a) => (a, a, true),
            Pairs::Cross(a, b) => (a, b, false),
        };
        if a.is_empty() || b.is_empty() {
            return true;
        }
        let chunk = chunk_size.max(1) as usize;
        let mut tile_a = a.len().min(((chunk as f64).sqrt() as usize).max(1));
        let tile_b = b.len().min((chunk / tile_a).max(1));
        tile_a = a.len().min((chunk / tile_b).max(1));
        let a_tiles = 1 + (a.len() - 1) / tile_a;
        let b_tiles = 1 + (b.len() - 1) / tile_b;
        for diagonal in 0..a_tiles + b_tiles - 1 {
            let first = diagonal.saturating_sub(b_tiles - 1);
            let last = (a_tiles - 1).min(diagonal);
            for at in first..=last {
                let bt = diagonal - at;
                let (a_start, b_start) = (at * tile_a, bt * tile_b);
                let a_end = (a_start + tile_a).min(a.len());
                let b_end = (b_start + tile_b).min(b.len());
                if same && b_end <= a_start {
                    continue;
                }
                let mut pairs = Vec::new();
                for (ia, &first) in a.iter().enumerate().take(a_end).skip(a_start) {
                    // Paired with itself, only (x, y) with y at or after x.
                    let from = if same { b_start.max(ia) } else { b_start };
                    for &other in b.get(from..b_end).unwrap_or(&[]) {
                        pairs.push((first, other));
                    }
                }
                if !f(pairs) {
                    return false;
                }
            }
        }
        true
    }
}

/// C# `EnumerableExtensions.PreferredParallelBatchSize`, as if on a 16-core machine
/// (C# uses the real core count; a fixed number keeps Rust's results the same everywhere).
fn batch_size(count: i64) -> i64 {
    const NOMINAL_CORES: i64 = 16;
    (count / NOMINAL_CORES + 1).min(100_000)
}

/// Pairs one worker handles at a time. Any split gives the same answer (see
/// [`Search::expand_pairs`]); this one just keeps the cores evenly busy.
const PIECE: usize = 256;

/// Pairs per piece of work between progress reports and Pause/Cancel checks, per thread.
const WINDOW_PER_THREAD: usize = 4096;

/// A pool of `max_threads` worker threads (0 or less: one per core).
fn thread_pool(max_threads: i32) -> rayon::ThreadPool {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = match usize::try_from(max_threads) {
        Ok(n) if n > 0 => n.min(cores),
        _ => cores,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|i| format!("palcalc-solver-{i}"))
        .build()
        // Only fails if the OS refuses new threads; then one thread (this one) still works.
        .unwrap_or_else(|_| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .use_current_thread()
                .build()
                .expect("a one-thread pool on the current thread")
        })
}

/// One group's new candidates and, if the frontier already had that group, its
/// members before and the members the trim keeps.
type GroupTrim = (GroupKey, Vec<NodeId>, Option<(Vec<NodeId>, Vec<NodeId>)>);

/// A child that passed the order-free checks, with its group key worked out.
struct Kept {
    key: GroupKey,
    draft: Draft,
    /// Passed the order-free checks, so it may join this step's candidates.
    candidate: bool,
    /// Meets the target (only tracked with required attacks; kept even if not a candidate).
    terminal: bool,
    /// Would meet the target after surgery (kept even if not a candidate).
    finalist: bool,
}

/// What one step changed (C# `FrontierDelta`).
struct Delta {
    changed: bool,
    added: Vec<NodeId>,
    removed: HashSet<NodeId>,
}

impl<'a> Search<'a> {
    pub fn new(request: &'a SolveRequest, data: &'a GameData) -> Self {
        let mut required = Vec::new();
        for &p in &request.target.required_passives {
            if !required.contains(&p) {
                required.push(p);
            }
        }
        let mut optional = Vec::new();
        for &p in &request.target.optional_passives {
            if !required.contains(&p) && !optional.contains(&p) {
                optional.push(p);
            }
        }
        let breeding_required = surgery::breeding_required(request, data, &required);
        // C# `WithAttackOnlyCakes`: with no passives left to breed for, cakes only help attacks.
        let breeds_for_passives = !breeding_required.is_empty() || !optional.is_empty();
        let mut search = Search {
            request,
            data,
            mechanics: data.mechanics(),
            arena: Arena::default(),
            surgery: surgery::Plan::new(request, data, &required, &optional),
            required,
            breeding_required,
            optional,
            finalists: Vec::new(),
            finalist_seen: HashSet::new(),
            unknown_names: HashMap::new(),
            frontier: Frontier::default(),
            results: Vec::new(),
            banned: request.settings.banned_bred_pals.iter().copied().collect(),
            pool: thread_pool(request.settings.max_threads),
            attacks: attacks::Targets::new(request, data),
            cake_policy: match request.settings.special_cake_policy {
                SpecialCakePolicy::AttacksAndPassives if !breeds_for_passives => {
                    SpecialCakePolicy::AttackInheritanceOnly
                }
                policy => policy,
            },
            preserve: false,
            reversers: request.settings.use_gender_reversers,
            terminals: Vec::new(),
        };
        search.preserve =
            search.attacks.active() || search.cake_policy == SpecialCakePolicy::AttacksAndPassives;
        search
    }

    pub fn node(&self, id: NodeId) -> &Node {
        self.arena.get(id)
    }

    // ---- Building references -------------------------------------------------

    fn time_factor(&self, passives: &[Passive]) -> f32 {
        let breed_speed = passives.iter().any(|p| match p {
            Passive::Known(i) => self.data.passives[*i as usize].has_breed_speed(),
            _ => false,
        });
        effort::time_factor(breed_speed)
    }

    fn owned_node(&mut self, c: &OwnedCandidate) -> NodeId {
        let pal = &self.request.owned_pals[c.owned];
        let mut unknown = pal.unknown_passives.iter();
        let mut actual = Vec::with_capacity(pal.passives.len());
        for p in &pal.passives {
            actual.push(match p {
                Some(i) => Passive::Known(*i),
                None => {
                    // Without a name, an unknown passive is unlike any other.
                    let name = unknown
                        .next()
                        .cloned()
                        .unwrap_or_else(|| format!("\u{0}unnamed{}", self.unknown_names.len()));
                    let next = u32::try_from(self.unknown_names.len()).unwrap_or(u32::MAX);
                    Passive::Unknown(*self.unknown_names.entry(name).or_insert(next))
                }
            });
        }
        let effective = c
            .effective_passives
            .iter()
            .map(|p| p.map_or(Passive::Random, Passive::Known))
            .collect();
        let node = Node {
            pal: c.pal,
            gender: c.gender,
            kind: Kind::Owned {
                owned: c.owned,
                attacks: c.attacks,
                training: c.training,
            },
            effective,
            time_factor: self.time_factor(&actual),
            actual,
            ivs: c.ivs,
            self_effort: Ticks::ZERO,
            effort: Ticks::ZERO,
            steps: 0,
            wild: 0,
            attacks: c.attacks,
            base_cakes: 0,
            expected_cakes: 0,
            levels: levels_of(c.training),
            gold: 0,
            variants: [None; 4],
        };
        self.arena.add(node)
    }

    fn composite_node(&mut self, male: &OwnedCandidate, female: &OwnedCandidate) -> NodeId {
        let male_id = self.owned_node(male);
        let female_id = self.owned_node(female);
        let effective: Vec<Passive> = candidates::composite_passives(male, female)
            .iter()
            .map(|p| p.map_or(Passive::Random, Passive::Known))
            .collect();
        // C# `Male.ActualPassives.Intersect(Female.ActualPassives)`: distinct, in the male's order.
        let (m, f) = (
            &self.arena.get(male_id).actual,
            &self.arena.get(female_id).actual,
        );
        let mut actual: Vec<Passive> = Vec::new();
        for &p in m {
            if f.iter().any(|q| q.same(p)) && !actual.iter().any(|q| q.same(p)) {
                actual.push(p);
            }
        }
        while actual.len() < effective.len() {
            actual.push(Passive::Random);
        }
        let node = Node {
            pal: male.pal,
            gender: Gender::Wildcard,
            kind: Kind::Composite {
                male: male_id,
                female: female_id,
            },
            effective,
            time_factor: self.time_factor(&actual),
            actual,
            ivs: candidates::composite_ivs(male, female),
            self_effort: Ticks::ZERO,
            effort: Ticks::ZERO,
            steps: 0,
            wild: 0,
            // C# uses the male's (both copies are alike).
            attacks: male.attacks,
            base_cakes: 0,
            expected_cakes: 0,
            levels: 0,
            gold: 0,
            variants: [None; 4],
        };
        self.arena.add(node)
    }

    fn wild_node(&mut self, w: &candidates::WildCandidate) -> NodeId {
        let effective: Vec<Passive> = w
            .effective_passives()
            .iter()
            .map(|p| p.map_or(Passive::Random, Passive::Known))
            .collect();
        let node = Node {
            pal: w.pal,
            gender: Gender::Wildcard,
            kind: Kind::Wild {
                num_random: w.num_random,
                captures: 1,
                attacks: w.attacks,
                training: w.training,
            },
            actual: effective.clone(),
            effective,
            ivs: IvSet::RANDOM,
            time_factor: 1.0,
            self_effort: w.effort,
            // C# `SelfBreedingEffort * CapturesRequiredForGender`.
            effort: w.effort.mul_f64(1.0),
            steps: 0,
            wild: 1,
            attacks: w.attacks,
            base_cakes: 0,
            expected_cakes: 0,
            levels: levels_of(w.training),
            gold: 0,
            variants: [None; 4],
        };
        self.arena.add(node)
    }

    fn bred_node(&mut self, d: &Draft) -> NodeId {
        let node = Node {
            pal: d.pal,
            gender: Gender::Wildcard,
            kind: Kind::Bred {
                parent1: d.parent1,
                parent2: d.parent2,
                passives_probability: d.passives_probability,
                ivs_probability: d.ivs_probability,
                avg_breedings: d.breedings,
                base_breedings: d.breedings,
                parent_effort: d.parent_effort,
                method: d.method,
                inheritance: None,
            },
            effective: d.effective.to_vec(),
            actual: d.effective.to_vec(),
            ivs: d.ivs,
            time_factor: d.time_factor,
            self_effort: d.self_effort,
            effort: d.effort,
            steps: d.steps,
            wild: d.wild,
            attacks: d.attacks,
            base_cakes: d.base_cakes,
            expected_cakes: d.expected_cakes,
            levels: d.levels,
            // The search never breeds from a surgery Pal, so parents cost no gold.
            gold: 0,
            variants: [None; 4],
        };
        self.arena.add(node)
    }

    /// Makes the male, female, and opposite-gender versions of an either-gender Pal
    /// (C# `WithGuaranteedGender`). With Gender Reversers an owned Pal also gets copies of
    /// every other gender, each linked to all the others.
    fn ensure_variants(&mut self, id: NodeId) {
        let node = self.arena.get(id).clone();
        if node.variants.iter().any(Option::is_some) {
            return;
        }
        if let Kind::Owned { .. } = node.kind {
            if !self.reversers {
                return;
            }
            let mut variants = [None; 4];
            for gender in [
                Gender::Male,
                Gender::Female,
                Gender::OppositeWildcard,
                Gender::Wildcard,
            ] {
                variants[variant_slot(gender)] = Some(if gender == node.gender {
                    id
                } else {
                    let mut v = node.clone();
                    v.gender = gender;
                    v.variants = [None; 4];
                    self.arena.add(v)
                });
            }
            for copy in variants.into_iter().flatten() {
                self.arena.nodes[copy as usize].variants = variants;
            }
            return;
        }
        if node.gender != Gender::Wildcard {
            return;
        }
        let mut variants = [None; 4];
        for gender in [Gender::Male, Gender::Female, Gender::OppositeWildcard] {
            let variant = match node.kind {
                // Surgery Pals get their gender in `gendered`.
                Kind::Owned { .. } | Kind::Surgery { .. } => None,
                Kind::Composite { male, female } => Some(match gender {
                    Gender::Male => male,
                    Gender::Female => female,
                    _ => {
                        let mut v = node.clone();
                        v.gender = gender;
                        v.variants = [None; 4];
                        self.arena.add(v)
                    }
                }),
                Kind::Wild {
                    num_random,
                    attacks,
                    training,
                    ..
                } => {
                    let odds = self.data.pals[node.pal as usize].gender_odds();
                    let probability = match gender {
                        Gender::Male => odds.male,
                        Gender::Female => odds.female,
                        _ => odds.male.min(odds.female),
                    };
                    // C# `(int)Math.Round(1 / probability)`: float division, double rounding.
                    // With a Gender Reverser one catch is enough.
                    let captures = if self.reversers {
                        1
                    } else {
                        f64::from(1.0f32 / probability).round_ties_even() as i32
                    };
                    let mut v = node.clone();
                    v.gender = gender;
                    v.kind = Kind::Wild {
                        num_random,
                        captures,
                        attacks,
                        training,
                    };
                    v.effort = node.self_effort.mul_f64(f64::from(captures));
                    Some(self.arena.add(v))
                }
                Kind::Bred {
                    parent1,
                    parent2,
                    passives_probability,
                    ivs_probability,
                    base_breedings,
                    parent_effort,
                    method,
                    ref inheritance,
                    ..
                } => {
                    let data = &self.data.pals[node.pal as usize];
                    let breedings = effort::with_guaranteed_gender(
                        data.gender_odds(),
                        base_breedings,
                        gender,
                        self.reversers,
                    );
                    let self_effort = effort::self_breeding_effort(
                        &self.request.settings.game_settings,
                        data.egg_size,
                        self.arena.get(parent1).time_factor,
                        self.arena.get(parent2).time_factor,
                        breedings,
                    );
                    let mut v = node.clone();
                    v.gender = gender;
                    v.kind = Kind::Bred {
                        parent1,
                        parent2,
                        passives_probability,
                        ivs_probability,
                        avg_breedings: breedings,
                        base_breedings,
                        parent_effort,
                        method,
                        inheritance: inheritance.clone(),
                    };
                    v.self_effort = self_effort;
                    v.effort = self_effort + parent_effort;
                    // C# keeps the either-gender cake count and recounts this gender's.
                    v.expected_cakes = self.arena.get(parent1).expected_cakes
                        + self.arena.get(parent2).expected_cakes
                        + method.cakes_for(breedings);
                    Some(self.arena.add(v))
                }
            };
            variants[variant_slot(gender)] = variant;
        }
        self.arena.nodes[id as usize].variants = variants;
    }

    /// C# `IPalReference.WithGuaranteedGender(db, gender, useReverser)`.
    /// Variants must already exist (see [`Search::ensure_variants`]).
    fn with_gender(&self, id: NodeId, gender: Gender) -> Result<NodeId, String> {
        let node = self.arena.get(id);
        if let Kind::Owned { .. } = node.kind {
            // An owned Pal keeps its gender unless a Gender Reverser changes it.
            if node.gender == gender || (gender == Gender::Wildcard && !self.reversers) {
                return Ok(id);
            }
            if !self.reversers {
                // C# throws here; it isn't reachable without Gender Reversers.
                return Err("A Pal's gender can't be changed without a Gender Reverser.".to_owned());
            }
            return node.variants[variant_slot(gender)]
                .ok_or_else(|| "A Pal's gendered copies weren't prepared.".to_owned());
        }
        if gender == Gender::Wildcard {
            return Ok(id);
        }
        if let Kind::Composite { male, female } = node.kind {
            // Any composite (either or opposite gender) resolves to its owned copies.
            return match gender {
                Gender::Male => Ok(male),
                Gender::Female => Ok(female),
                _ if node.gender == Gender::OppositeWildcard => Ok(id),
                _ => node.variants[2]
                    .ok_or_else(|| "A Pal's gendered copies weren't prepared.".to_owned()),
            };
        }
        if node.gender == Gender::Wildcard {
            return node.variants[variant_slot(gender)]
                .ok_or_else(|| "A Pal's gendered copies weren't prepared.".to_owned());
        }
        // C# throws here: only either-gender wild and bred Pals get a gender.
        Err("A wild or bred Pal's gender was set twice.".to_owned())
    }

    fn parent_effort(&self, id: NodeId) -> ParentEffort {
        let node = self.arena.get(id);
        ParentEffort {
            bred_egg: node
                .is_bred()
                .then(|| self.data.pals[node.pal as usize].egg_size),
            effort: node.effort,
        }
    }

    fn combine(&self, a: NodeId, b: NodeId) -> Ticks {
        effort::combine_parent_effort(
            &self.request.settings.game_settings,
            self.parent_effort(a),
            self.parent_effort(b),
        )
    }

    // ---- Target checks ---------------------------------------------------------

    /// C# `PalSpecifier.IsSatisfiedBy`.
    fn satisfies(
        &self,
        pal: u32,
        gender: Gender,
        ivs: &IvSet,
        effective: &[Passive],
        attacks: AttackProfile,
    ) -> bool {
        let t = &self.request.target;
        pal == t.pal
            && (t.gender == Gender::Wildcard || gender == Gender::Wildcard || gender == t.gender)
            && self.meets_ivs(ivs)
            && self
                .required
                .iter()
                .all(|r| effective.contains(&Passive::Known(*r)))
            // C# `SatisfiesAttackRequirement`.
            && (!self.attacks.active() || attacks::contains(attacks, self.attacks.full_mask))
    }

    fn node_satisfies(&self, id: NodeId) -> bool {
        let n = self.arena.get(id);
        self.satisfies(n.pal, n.gender, &n.ivs, &n.effective, n.attacks)
    }

    /// C# `SearchFrontier.IsCompletedTerminal`: a bred result with nothing left to add.
    fn is_completed(&self, id: NodeId) -> bool {
        let n = self.arena.get(id);
        n.is_bred()
            && self.node_satisfies(id)
            && (n
                .effective
                .iter()
                .filter(|p| **p != Passive::Random)
                .count()
                == MAX_PASSIVES
                || self
                    .optional
                    .iter()
                    .all(|o| n.effective.contains(&Passive::Known(*o))))
    }

    pub fn key_of(&self, id: NodeId) -> GroupKey {
        let n = self.arena.get(id);
        group_key(n.pal, n.gender, &n.effective, &n.ivs)
    }

    // ---- The search ------------------------------------------------------------

    /// Runs the search. `None` when canceled.
    pub fn run(&mut self, progress: &mut dyn Progress) -> Result<Option<Vec<NodeId>>, String> {
        let start = candidates::build(self.request, self.data)?;
        let mut initial = Vec::with_capacity(start.len());
        for c in &start {
            let id = match c {
                Candidate::Owned(o) => self.owned_node(o),
                Candidate::Composite { male, female } => self.composite_node(male, female),
                Candidate::Wild(w) => self.wild_node(w),
            };
            initial.push(id);
        }
        for &id in &initial {
            self.add_to_frontier(id);
        }
        let all = self.frontier.all();
        self.observe(&all);
        for &id in &all {
            self.retain_finalist(id);
        }

        let mut schedule = vec![Pairs::Same(initial)];
        let settings = &self.request.settings;
        for step in 0..settings.max_solver_iterations {
            let Some(delta) = self.expand_pairs(step, &mut schedule, progress)? else {
                return Ok(None);
            };
            if !delta.changed {
                break;
            }
        }
        self.apply_surgery();
        Ok(Some(self.finalize()?))
    }

    fn observe(&mut self, ids: &[NodeId]) {
        for &id in ids {
            if self.node_satisfies(id) {
                self.results.push(id);
            }
        }
    }

    /// C# `FrontierIndex.Add`: keeps the likeliest "better" candidate first in its group.
    fn add_to_frontier(&mut self, id: NodeId) {
        self.ensure_variants(id);
        let key = self.key_of(id);
        if !self.frontier.groups.contains_key(&key) {
            self.frontier.keys.push(key.clone());
        }
        let (contains, first) = {
            let group = self.frontier.groups.entry(key.clone()).or_default();
            (group.contains(&id), group.first().copied())
        };
        if contains {
            return;
        }
        let goes_first =
            first.is_some_and(|first| self.incumbent_priority(id, first) == Ordering::Less);
        let group = self
            .frontier
            .groups
            .get_mut(&key)
            .expect("group was just made");
        if goes_first {
            let first = group[0];
            group.push(first);
            group[0] = id;
        } else {
            group.push(id);
        }
    }

    /// C# `FrontierIndex.CompareIncumbentPriority`: more attack options first, then
    /// fewer cakes, faster, and higher IVs.
    fn incumbent_priority(&self, a: NodeId, b: NodeId) -> Ordering {
        let (a, b) = (self.arena.get(a), self.arena.get(b));
        b.attacks
            .masks
            .count_ones()
            .cmp(&a.attacks.masks.count_ones())
            .then(a.base_cakes.cmp(&b.base_cakes))
            .then(a.effort.cmp(&b.effort))
            .then(total_max_iv(&b.ivs).cmp(&total_max_iv(&a.ivs)))
            .then(iv_total(&b.ivs, false).cmp(&iv_total(&a.ivs, false)))
    }

    /// C# `SearchFrontier.ExpandPairs` plus the work `SolverRun` does around it.
    fn expand_pairs(
        &mut self,
        step: i32,
        schedule: &mut Vec<Pairs>,
        progress: &mut dyn Progress,
    ) -> Result<Option<Delta>, String> {
        let work: i64 = schedule.iter().map(Pairs::count).sum();
        if work == 0 {
            return Ok(Some(Delta {
                changed: false,
                added: Vec::new(),
                removed: HashSet::new(),
            }));
        }
        progress.step_started(step, work);

        // The pairs are cut into the same chunks on every machine, then each chunk into
        // windows and pieces. Worker threads expand the pieces of a window at once, keeping
        // only children that pass the checks that don't depend on order. The leftovers are
        // then checked against the best child so far and recorded one by one, in pair order,
        // exactly as a single thread would. So the answer never depends on the thread count.
        let chunk = batch_size(work);
        let window = WINDOW_PER_THREAD * self.pool.current_num_threads();
        let mut filter = PreFilter::default();
        let mut costs: HashMap<GroupKey, CostFrontier<usize>> = HashMap::new();
        let mut new_candidates = Vec::new();
        // Candidates later beaten for every attack set they held (C# `IsOutdated`).
        let mut outdated: Vec<bool> = Vec::new();
        let mut dropped = Vec::new();
        self.terminals.clear();
        let mut terminal_seen = HashSet::new();
        let mut done = 0i64;
        let mut failure = None;
        let mut canceled = false;
        // Taken out so `self` can be borrowed while walking it.
        let parts = std::mem::take(schedule);
        for part in &parts {
            let finished = part.for_each_chunk(chunk, |pairs| {
                for window in pairs.chunks(window) {
                    let pieces = self.expand_window(step, window);
                    for piece in pieces {
                        match piece {
                            Ok(kept) => {
                                for k in kept {
                                    if k.finalist {
                                        let id = self.bred_node(&k.draft);
                                        self.retain_finalist(id);
                                    }
                                    if !self.preserve {
                                        if k.candidate && filter.admit(k.key, k.draft.effort) {
                                            new_candidates.push(self.bred_node(&k.draft));
                                            outdated.push(false);
                                        }
                                        continue;
                                    }
                                    let mut id = None;
                                    if k.terminal {
                                        let made = self.bred_node(&k.draft);
                                        id = Some(made);
                                        match self.retain_terminal(made) {
                                            Ok(Some(t)) if terminal_seen.insert(t) => {
                                                self.terminals.push(t);
                                            }
                                            Ok(_) => {}
                                            Err(e) => {
                                                failure = Some(e);
                                                return false;
                                            }
                                        }
                                    }
                                    if !k.candidate {
                                        continue;
                                    }
                                    let index = new_candidates.len();
                                    dropped.clear();
                                    let kept_here = costs
                                        .entry(k.key)
                                        .or_insert_with(|| CostFrontier::new(self.attacks.active()))
                                        .try_add(
                                            index,
                                            k.draft.attacks.masks,
                                            k.draft.cost(),
                                            &mut dropped,
                                        );
                                    if kept_here {
                                        let id = id.unwrap_or_else(|| self.bred_node(&k.draft));
                                        new_candidates.push(id);
                                        outdated.push(false);
                                        for &i in &dropped {
                                            outdated[i] = true;
                                        }
                                    }
                                }
                            }
                            Err(e) => {
                                failure = Some(e);
                                return false;
                            }
                        }
                    }
                    done += window.len() as i64;
                    if !progress.worked(done) {
                        canceled = true;
                        return false;
                    }
                }
                true
            });
            if !finished {
                break;
            }
        }
        if let Some(e) = failure {
            return Err(e);
        }
        if canceled || !progress.step_finished(done) {
            return Ok(None);
        }

        // C# sorts by `PalId` (Paldeck number, then regular before variant); stable.
        let mut retained = self.frontier.all();
        retained.sort_by_key(|&id| {
            let pal = &self.data.pals[self.arena.get(id).pal as usize];
            (pal.dex_no, pal.is_variant)
        });
        // C# `ObserveTerminal`, before the step's candidates.
        let terminals = std::mem::take(&mut self.terminals);
        self.observe(&terminals);
        let delta = self.merge(new_candidates, &outdated);
        retained.retain(|id| !delta.removed.contains(id));
        self.sort_by_effort(&mut retained);
        *schedule = vec![
            Pairs::Cross(retained, delta.added.clone()),
            Pairs::Same(delta.added.clone()),
        ];
        for &id in &delta.added {
            self.add_to_frontier(id);
        }
        Ok(Some(delta))
    }

    /// C# `OrderForExpansion`: by effort, stable.
    fn sort_by_effort(&self, ids: &mut [NodeId]) {
        ids.sort_by_key(|&id| self.arena.get(id).effort);
    }

    /// Expands a window of pairs on the worker threads. Each piece's children come back
    /// in pair order, the pieces in window order.
    fn expand_window(
        &self,
        step: i32,
        pairs: &[(NodeId, NodeId)],
    ) -> Vec<Result<Vec<Kept>, String>> {
        use rayon::prelude::*;
        // With one thread, work right here: handing it to a pool thread and back only
        // costs time (memory made on one thread and freed on another is slow to free).
        if self.pool.current_num_threads() == 1 {
            return pairs
                .chunks(PIECE)
                .map(|piece| self.expand_piece(step, piece))
                .collect();
        }
        self.pool.install(|| {
            pairs
                .par_chunks(PIECE)
                .map(|piece| self.expand_piece(step, piece))
                .collect()
        })
    }

    /// C# `CandidateExpander` plus the parts of `CandidatePreFilter.TryAdd` that don't
    /// depend on order: over the time limit, no better than the frontier, or slower than
    /// a child with the same key earlier in this piece. A child dropped here would also be
    /// dropped by one thread, which compares it with every earlier child, not just this
    /// piece's.
    fn expand_piece(&self, step: i32, pairs: &[(NodeId, NodeId)]) -> Result<Vec<Kept>, String> {
        let mut drafts = Vec::new();
        let mut local = PreFilter::default();
        let mut local_costs: HashMap<GroupKey, CostFrontier<()>> = HashMap::new();
        let mut kept = Vec::new();
        let by_cost = self.preserve;
        for &(a, b) in pairs {
            drafts.clear();
            self.expand_pair(step, a, b, &mut drafts)?;
            for d in drafts.drain(..) {
                if d.effort > Ticks(self.request.settings.max_effort_ticks) {
                    continue;
                }
                let terminal =
                    self.satisfies(d.pal, Gender::Wildcard, &d.ivs, &d.effective, d.attacks);
                let key = group_key(d.pal, Gender::Wildcard, &d.effective, &d.ivs);
                let mut candidate = terminal || !self.inferior_to_frontier(&key, &d);
                if candidate {
                    candidate = if by_cost {
                        // Not the fastest or fewest-cakes child so far in this piece for any
                        // of its attack sets: one thread would drop it too.
                        local_costs
                            .entry(key.clone())
                            .or_insert_with(|| CostFrontier::new(self.attacks.active()))
                            .try_add((), d.attacks.masks, d.cost(), &mut Vec::new())
                    } else {
                        local.admit(key.clone(), d.effort)
                    };
                }
                // While keeping cake options, C# keeps every child that meets the target as a
                // result, even one it doesn't keep searching from.
                let terminal = by_cost && terminal;
                // So does surgery, for a child that would meet it after surgery.
                let finalist = self.surgery.as_ref().is_some_and(|plan| {
                    plan.is_finalist(
                        self,
                        d.pal,
                        Gender::Wildcard,
                        &d.ivs,
                        &d.effective,
                        d.attacks,
                        0,
                    )
                });
                if candidate || terminal || finalist {
                    kept.push(Kept {
                        key,
                        draft: d,
                        candidate,
                        terminal,
                        finalist,
                    });
                }
            }
        }
        Ok(kept)
    }

    /// C# `SearchFrontier.AssessCandidate` == `Inferior`. (Gold doesn't come into it: no Pal
    /// costs gold until surgery, after the search.)
    fn inferior_to_frontier(&self, key: &GroupKey, d: &Draft) -> bool {
        let Some(group) = self.frontier.group(key) else {
            return false;
        };
        group.iter().any(|&id| {
            let inc = self.arena.get(id);
            // C# `CoversCandidate(incumbent, candidate)`.
            let covered = inc.base_cakes <= d.base_cakes
                && (!self.attacks.active()
                    || inc.attacks.masks & d.attacks.masks == d.attacks.masks);
            match d.effort.cmp(&inc.effort) {
                Ordering::Less => false,
                Ordering::Greater => covered,
                Ordering::Equal => match total_max_iv(&d.ivs).cmp(&total_max_iv(&inc.ivs)) {
                    Ordering::Greater => false,
                    Ordering::Less => covered,
                    Ordering::Equal => {
                        let (dmin, imin) = (iv_total(&d.ivs, false), iv_total(&inc.ivs, false));
                        let better =
                            dmin > imin || (self.preserve && dmin == imin && d.levels < inc.levels);
                        !better && covered
                    }
                },
            }
        })
    }

    /// C# `CandidateExpander.ExpandBatch` for one pair: every child worth considering.
    fn expand_pair(
        &self,
        step: i32,
        a: NodeId,
        b: NodeId,
        out: &mut Vec<Draft>,
    ) -> Result<(), String> {
        let settings = &self.request.settings;
        let (pa, pb) = (self.arena.get(a), self.arena.get(b));
        // With Gender Reversers any two Pals can pair, but never a Pal with itself.
        if (!self.reversers && !compatible(pa.gender, pb.gender)) || a == b {
            return Ok(());
        }
        if pa.wild + pb.wild > settings.max_wild_pals
            || pa.steps + pb.steps >= settings.max_breeding_steps
            || i64::from(pa.gold) + i64::from(pb.gold) > i64::from(settings.max_surgery_cost)
        {
            return Ok(());
        }
        let rows = self.data.rows_for(pa.pal, pb.pal);
        let target = self.request.target.pal as usize;
        let steps_left = settings.max_solver_iterations - step - 1;
        if !rows.iter().any(|&r| {
            self.data.min_breeding_steps[self.data.breeding[r].child as usize][target] <= steps_left
        }) {
            return Ok(());
        }

        let ivs_probability =
            probabilities::ivs(self.mechanics, relevant(&pa.ivs), relevant(&pb.ivs));

        // Both parents' passives without repeats (random ones are never repeats).
        let mut parent_passives = pa.actual.clone();
        for &p in &pb.actual {
            if !parent_passives.iter().any(|q| q.same(p)) {
                parent_passives.push(p);
            }
        }
        // Passives surgery adds at the end aren't bred for (C# `context.Target`).
        let mut available_required = Vec::new();
        let mut available_optional = Vec::new();
        for &p in &parent_passives {
            if let Passive::Known(i) = p {
                if self.breeding_required.contains(&i) {
                    available_required.push(p);
                }
                if self.optional.contains(&i) {
                    available_optional.push(p);
                }
            }
        }

        // C# orders the pair by hash code; Rust by creation order.
        let ordered = |x: NodeId, y: NodeId| if x <= y { (x, y) } else { (y, x) };
        let mut gendered = Vec::new();
        if !self.reversers && (pa.gender != Gender::Wildcard || pb.gender != Gender::Wildcard) {
            let (x, y) = ordered(a, b);
            gendered.push(self.preferred_genders(x, y)?);
        } else {
            for &r in rows {
                let row = &self.data.breeding[r];
                let x = self.with_gender(a, row.gender_of(pa.pal))?;
                let y = self.with_gender(b, row.gender_of(pb.pal))?;
                let (x, y) = ordered(x, y);
                gendered.push(self.preferred_genders(x, y)?);
            }
        }

        let perms = passive_permutations(&available_required, &available_optional);
        for (p1, p2) in gendered {
            let (n1, n2) = (self.arena.get(p1), self.arena.get(p2));
            let mut child = None;
            for &r in rows {
                let row = &self.data.breeding[r];
                if row.matches(n1.pal, n1.gender, n2.pal, n2.gender) {
                    child = Some(row.child);
                }
            }
            let Some(child) = child else { continue };
            if child != self.request.target.pal && self.banned.contains(&child) {
                continue;
            }
            let ivs = IvSet {
                hp: merge_ivs(n1.ivs.hp, n2.ivs.hp),
                attack: merge_ivs(n1.ivs.attack, n2.ivs.attack),
                defense: merge_ivs(n1.ivs.defense, n2.ivs.defense),
            };
            let parent_effort = self.combine(p1, p2);
            let child_data = &self.data.pals[child as usize];
            // C# `BuildChildPal`: one child for a passive count and breeding method.
            let mut build = |wanted: &[Passive], count: usize, method: Method, probability: f32| {
                if probability * ivs_probability <= 0.0 {
                    return;
                }
                let breedings = effort::avg_required_breedings(probability, ivs_probability);
                let self_effort = effort::self_breeding_effort(
                    &settings.game_settings,
                    child_data.egg_size,
                    n1.time_factor,
                    n2.time_factor,
                    breedings,
                );
                let total = parent_effort + self_effort;
                if total > Ticks(settings.max_effort_ticks) {
                    return;
                }
                let attacks =
                    self.attacks
                        .compose(child, n1.attacks, n2.attacks, method, self.cake_policy);
                if self.attacks.active() && attacks.masks == 0 {
                    return;
                }
                let self_cakes = method.cakes_for(breedings);
                let effective = ChildPassives::new(wanted, count);
                out.push(Draft {
                    pal: child,
                    parent1: p1,
                    parent2: p2,
                    time_factor: self.time_factor(&effective),
                    effective,
                    ivs,
                    passives_probability: probability,
                    ivs_probability,
                    breedings,
                    parent_effort,
                    self_effort,
                    effort: total,
                    steps: 1 + n1.steps + n2.steps,
                    wild: n1.wild + n2.wild,
                    method,
                    attacks,
                    base_cakes: n1.base_cakes + n2.base_cakes + self_cakes,
                    expected_cakes: n1.expected_cakes + n2.expected_cakes + self_cakes,
                    levels: n1.levels + n2.levels,
                });
            };
            for wanted in &perms {
                let mut probability = 0.0f32;
                let limit = MAX_PASSIVES.min(
                    usize::try_from(
                        wanted.len() as i64 + i64::from(settings.max_bred_irrelevant_passives),
                    )
                    .unwrap_or(0),
                );
                for count in wanted.len()..=limit {
                    probability += probabilities::passives(
                        self.mechanics,
                        parent_passives.len(),
                        wanted.len(),
                        count,
                    );
                    if probability <= 0.0 {
                        continue;
                    }
                    build(wanted, count, Method::Ordinary, probability);
                }

                // With cakes for passives, or required attacks and cakes allowed, a Special
                // Cake is also tried. It forces four inherited passives, so it has its own
                // passive odds.
                if self.cake_policy == SpecialCakePolicy::AttacksAndPassives
                    || (self.attacks.active() && self.cake_policy != SpecialCakePolicy::Never)
                {
                    let probability = probabilities::passives_for_override(
                        self.mechanics,
                        parent_passives.len(),
                        wanted.len(),
                        MAX_PASSIVES,
                        MAX_PASSIVES,
                    )?;
                    if probability > 0.0 {
                        build(wanted, MAX_PASSIVES, Method::SpecialCake, probability);
                    }
                }
            }
        }
        Ok(())
    }

    /// C# `CandidateExpander.PreferredParentsGenders`: gives either-gender parents the
    /// genders that make the pair quickest to get.
    fn preferred_genders(&self, a: NodeId, b: NodeId) -> Result<(NodeId, NodeId), String> {
        let (ga, gb) = (self.arena.get(a).gender, self.arena.get(b).gender);
        let options: Vec<(NodeId, NodeId)> = match (ga == Gender::Wildcard, gb == Gender::Wildcard)
        {
            (true, true) => vec![
                (
                    self.with_gender(a, Gender::Male)?,
                    self.with_gender(b, Gender::Female)?,
                ),
                (
                    self.with_gender(a, Gender::Female)?,
                    self.with_gender(b, Gender::Male)?,
                ),
            ],
            (true, false) => vec![(self.with_gender(a, opposite(gb))?, b)],
            (false, true) => vec![(a, self.with_gender(b, opposite(ga))?)],
            (false, false) => vec![(a, b)],
        };

        // Zero doubles as "not set yet", as in C#.
        let mut optimal = Ticks::ZERO;
        let mut no_preference = true;
        for &(x, y) in &options {
            let e = self.combine(x, y);
            if optimal == Ticks::ZERO {
                optimal = e;
            } else if optimal != e {
                no_preference = false;
                if e < optimal {
                    optimal = e;
                }
            }
        }

        if no_preference {
            let (wa, wb) = (ga == Gender::Wildcard, gb == Gender::Wildcard);
            let (ea, eb) = (self.arena.get(a).effort, self.arena.get(b).effort);
            if wa && (!wb || ea < eb) {
                return Ok((self.with_gender(a, opposite(gb))?, b));
            }
            if wb && (!wa || eb <= ea) {
                return Ok((a, self.with_gender(b, opposite(ga))?));
            }
            return Ok((a, b));
        }
        options
            .into_iter()
            .find(|&(x, y)| self.combine(x, y) == optimal)
            .ok_or_else(|| {
                "No parent-gender option matched the calculated minimum effort.".to_owned()
            })
    }

    /// C# `SearchFrontier.MergeCandidates`.
    fn merge(&mut self, new_candidates: Vec<NodeId>, outdated: &[bool]) -> Delta {
        self.observe(&new_candidates);
        let new_candidates: Vec<NodeId> = new_candidates
            .into_iter()
            .zip(outdated)
            .filter(|&(_, &gone)| !gone)
            .map(|(id, _)| id)
            .collect();

        // Pre-trim in batches, then trim the combined result (as C# does in parallel).
        // Batches are the same size on every machine and come back in order.
        use rayon::prelude::*;
        let size = batch_size(new_candidates.len() as i64) as usize;
        let batched: Vec<NodeId> = self.pool.install(|| {
            new_candidates
                .par_chunks(size.max(1))
                .map(|batch| self.select_candidates(batch))
                .collect::<Vec<_>>()
                .concat()
        });
        let selected = self.select_candidates(&batched);

        // Each group's trim only reads its own frontier group, so the trims run at once;
        // the frontier is then updated group by group, in order.
        let groups: Vec<GroupTrim> = self.pool.install(|| {
            self.group_by_key(&selected)
                .into_par_iter()
                .filter(|(_, new_alts)| !self.is_completed(new_alts[0]))
                .map(|(key, new_alts)| {
                    let trimmed =
                        self.frontier
                            .group(&key)
                            .filter(|g| !g.is_empty())
                            .map(|existing| {
                                let mut combined = existing.clone();
                                for &id in &new_alts {
                                    if !combined.contains(&id) {
                                        combined.push(id);
                                    }
                                }
                                (existing.clone(), self.select_retained(&combined))
                            });
                    (key, new_alts, trimmed)
                })
                .collect()
        });

        let mut changed = false;
        let mut all_added = Vec::new();
        let mut all_removed = HashSet::new();
        for (key, new_alts, trimmed) in groups {
            match trimmed {
                Some((existing, selection)) => {
                    let mut added = Vec::new();
                    for &id in &new_alts {
                        if selection.contains(&id)
                            && !existing.contains(&id)
                            && !added.contains(&id)
                        {
                            added.push(id);
                        }
                    }
                    let removed: Vec<NodeId> = distinct(
                        existing
                            .iter()
                            .copied()
                            .filter(|id| !selection.contains(id)),
                    );
                    if !added.is_empty() {
                        all_added.extend(added);
                        changed = true;
                    }
                    if !removed.is_empty() {
                        let group = self.frontier.groups.get_mut(&key).expect("group exists");
                        group.retain(|id| !removed.contains(id));
                        all_removed.extend(removed);
                        changed = true;
                    }
                }
                None => {
                    all_added.extend(new_alts);
                    changed = true;
                }
            }
        }
        self.sort_by_effort(&mut all_added);
        Delta {
            changed,
            added: all_added,
            removed: all_removed,
        }
    }

    /// Groups by [`GroupKey`] in first-seen order (LINQ `GroupBy`).
    fn group_by_key(&self, ids: &[NodeId]) -> Vec<(GroupKey, Vec<NodeId>)> {
        let mut groups: Vec<(GroupKey, Vec<NodeId>)> = Vec::new();
        let mut index: HashMap<GroupKey, usize> = HashMap::new();
        for &id in ids {
            let key = self.key_of(id);
            match index.get(&key) {
                Some(&i) => groups[i].1.push(id),
                None => {
                    index.insert(key.clone(), groups.len());
                    groups.push((key, vec![id]));
                }
            }
        }
        groups
    }

    /// C# `CandidatePreFilter.RetainTerminal` for an either-gender child: the version
    /// with the target's gender.
    fn retain_terminal(&mut self, id: NodeId) -> Result<Option<NodeId>, String> {
        let gender = self.request.target.gender;
        if gender == Gender::Wildcard || self.arena.get(id).gender == gender {
            return Ok(Some(id));
        }
        if self.arena.get(id).gender != Gender::Wildcard && !self.reversers {
            return Ok(None);
        }
        self.ensure_variants(id);
        self.with_gender(id, gender).map(Some)
    }

    /// C# `WithGuaranteedGender` for a finalist, surgery Pals included.
    fn gendered(&mut self, id: NodeId, gender: Gender) -> Result<NodeId, String> {
        if let Kind::Surgery { .. } = self.arena.get(id).kind {
            return self.surgery_with_gender(id, gender);
        }
        self.ensure_variants(id);
        self.with_gender(id, gender)
    }

    /// C# `DefaultCandidateSelectionPolicy.SelectRetainedAlternatives`: the pruning rules'
    /// choice, plus (with required attacks) the fewest-cakes and fastest path for each
    /// set of attacks unless a kept path already covers it.
    pub fn select_retained(&self, ids: &[NodeId]) -> Vec<NodeId> {
        let ids = distinct(ids.iter().copied());
        if ids.is_empty() {
            return ids;
        }
        let mut providers = prune::select_retained(self, &ids);
        if !self.preserve {
            return providers;
        }
        let mut costs = CostFrontier::new(self.attacks.active());
        for &id in &ids {
            let n = self.arena.get(id);
            let cost = Cost {
                effort: n.effort,
                cakes: n.base_cakes,
                gold: n.gold,
                levels: n.levels,
                // C# breaks ties by hash code; Rust by creation order.
                tie: u64::from(id),
            };
            costs.try_add(id, n.attacks.masks, cost, &mut Vec::new());
        }
        for candidate in costs.holders().collect::<Vec<_>>() {
            let c = self.arena.get(candidate);
            let covered = providers.iter().any(|&p| {
                let p = self.arena.get(p);
                p.base_cakes <= c.base_cakes
                    && p.attacks.masks & c.attacks.masks == c.attacks.masks
                    // Across cake counts, a cheaper path must also be as fast.
                    && (p.base_cakes == c.base_cakes || p.effort <= c.effort)
            });
            if !covered {
                providers.push(candidate);
            }
        }
        providers
    }

    /// C# `SearchFrontier.SelectCandidates`: the best few per group.
    fn select_candidates(&self, ids: &[NodeId]) -> Vec<NodeId> {
        self.group_by_key(ids)
            .into_iter()
            .flat_map(|(_, group)| self.select_retained(&group))
            .collect()
    }

    /// C# `ResultPostProcessor.Finalize` (no attacks or cakes) and `SelectFinalResults`.
    fn finalize(&mut self) -> Result<Vec<NodeId>, String> {
        let required_gender = self.request.target.gender;
        let mut candidates = Vec::new();
        for id in distinct(self.results.iter().copied()) {
            let gender = self.arena.get(id).gender;
            // C# `EnforceRequiredGender`.
            let id = if required_gender != Gender::Wildcard && gender != required_gender {
                if gender != Gender::Wildcard && !self.reversers {
                    continue;
                }
                self.gendered(id, required_gender)?
            } else {
                id
            };
            if self.node_satisfies(id) {
                candidates.push(id);
            }
        }
        if self.attacks.active() {
            return self.finalize_with_attacks(candidates);
        }
        if self.cake_policy == SpecialCakePolicy::AttacksAndPassives {
            return Ok(self.finalize_with_passive_cakes(candidates));
        }

        let mut groups: Vec<(Ticks, Vec<NodeId>)> = Vec::new();
        for id in distinct(candidates) {
            let effort = self.arena.get(id).effort;
            match groups.iter_mut().find(|(e, _)| *e == effort) {
                Some((_, g)) => g.push(id),
                None => groups.push((effort, vec![id])),
            }
        }
        let mut results = Vec::new();
        for (_, group) in groups {
            if group.len() == 1 {
                results.extend(group);
            } else {
                results.extend(prune::select_retained(self, &group));
            }
        }
        Ok(results)
    }

    /// The name of an unknown passive (`Passive::Unknown`), as the request gave it.
    pub fn unknown_passive_name(&self, n: u32) -> Option<&str> {
        self.unknown_names
            .iter()
            .find(|&(_, &i)| i == n)
            .map(|(name, _)| name.as_str())
    }

    pub fn request(&self) -> &SolveRequest {
        self.request
    }
}

/// LINQ `Distinct`: first appearance order.
pub fn distinct(ids: impl IntoIterator<Item = NodeId>) -> Vec<NodeId> {
    let mut seen = HashSet::new();
    ids.into_iter().filter(|id| seen.insert(*id)).collect()
}

/// Per-step memory of the best child per group (C# `CandidatePreFilter.EarlyCandidateGroup`).
#[derive(Default)]
struct PreFilter {
    incumbents: HashMap<GroupKey, Ticks>,
}

impl PreFilter {
    /// C# `CandidatePreFilter.TryAdd`'s per-key check: keeps a child unless an earlier
    /// one with the same key was faster. (Cost is always 0 here, so effort decides.)
    fn admit(&mut self, key: GroupKey, effort: Ticks) -> bool {
        match self.incumbents.entry(key) {
            std::collections::hash_map::Entry::Vacant(v) => {
                v.insert(effort);
                true
            }
            std::collections::hash_map::Entry::Occupied(mut o) => match effort.cmp(o.get()) {
                Ordering::Less => {
                    o.insert(effort);
                    true
                }
                Ordering::Greater => false,
                Ordering::Equal => true,
            },
        }
    }
}

/// C# `PassiveSkillPermutations`: each set of wanted passives a child could aim for.
fn passive_permutations(required: &[Passive], optional: &[Passive]) -> Vec<Vec<Passive>> {
    if optional.is_empty() || required.len() >= MAX_PASSIVES {
        return vec![required.to_vec()];
    }
    let max = MAX_PASSIVES - required.len();
    let mut out = Vec::new();
    for size in 0..=max.min(optional.len()) {
        let mut indices: Vec<usize> = (0..size).collect();
        loop {
            let mut list: Vec<Passive> = indices.iter().map(|&i| optional[i]).collect();
            list.extend_from_slice(required);
            out.push(list);
            if size == 0 {
                break;
            }
            // Next combination in index order.
            let mut k = size;
            while k > 0 && indices[k - 1] == optional.len() - size + k - 1 {
                k -= 1;
            }
            if k == 0 {
                break;
            }
            indices[k - 1] += 1;
            for j in k..size {
                indices[j] = indices[j - 1] + 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permutations_match_csharp_order() {
        let (a, b, c) = (Passive::Known(1), Passive::Known(2), Passive::Known(3));
        let r = Passive::Known(9);
        assert_eq!(passive_permutations(&[r], &[]), vec![vec![r]]);
        assert_eq!(
            passive_permutations(&[r], &[a, b, c]),
            vec![
                vec![r],
                vec![a, r],
                vec![b, r],
                vec![c, r],
                vec![a, b, r],
                vec![a, c, r],
                vec![b, c, r],
                vec![a, b, c, r],
            ]
        );
        // Room for only one optional passive.
        assert_eq!(
            passive_permutations(&[r, r, r], &[a, b]),
            vec![vec![r, r, r], vec![a, r, r, r], vec![b, r, r, r]]
        );
    }

    #[test]
    fn pairs_cover_every_pair_once() {
        let list: Vec<NodeId> = (0..23).collect();
        for chunk in [1, 5, 16, 100] {
            let mut seen = HashSet::new();
            Pairs::Same(list.clone()).for_each_chunk(chunk, |pairs| {
                for (a, b) in pairs {
                    assert!(a <= b);
                    assert!(seen.insert((a, b)));
                }
                true
            });
            assert_eq!(seen.len(), 23 * 24 / 2);

            let other: Vec<NodeId> = (100..107).collect();
            let mut seen = HashSet::new();
            Pairs::Cross(list.clone(), other.clone()).for_each_chunk(chunk, |pairs| {
                for p in pairs {
                    assert!(seen.insert(p));
                }
                true
            });
            assert_eq!(seen.len(), 23 * 7);
        }
    }
}

/// What [`CostFrontier`] compares: time, cakes, surgery gold, training, then a tie-break (smaller wins;
/// 0 for children not made yet, so the first one stays).
#[derive(Debug, Clone, Copy)]
pub struct Cost {
    pub effort: Ticks,
    pub cakes: i32,
    pub gold: i32,
    pub levels: i32,
    pub tie: u64,
}

/// C# `CandidateCostFrontier.ComparePreference`: `Greater` when the candidate is better
/// than the current holder.
fn candidate_is_better(holder: Cost, candidate: Cost, prefer_cakes: bool) -> bool {
    let (first, second) = if prefer_cakes {
        (
            holder.cakes.cmp(&candidate.cakes),
            holder.effort.cmp(&candidate.effort),
        )
    } else {
        (
            holder.effort.cmp(&candidate.effort),
            holder.cakes.cmp(&candidate.cakes),
        )
    };
    first
        .then(second)
        .then(holder.gold.cmp(&candidate.gold))
        .then(holder.levels.cmp(&candidate.levels))
        .then(holder.tie.cmp(&candidate.tie))
        == Ordering::Greater
}

/// C# `CandidateCostFrontier`: per exact attack mask, the path with the fewest cakes
/// and the fastest path. Holders are handles of type `H`.
#[derive(Debug)]
pub struct CostFrontier<H> {
    by_mask: bool,
    cheapest: Vec<Option<(H, Cost)>>,
    fastest: Vec<Option<(H, Cost)>>,
    counts: DotnetCounts<H>,
}

impl<H: Copy + Eq> CostFrontier<H> {
    /// `by_mask`: whether required attacks are tracked (otherwise one slot).
    pub fn new(by_mask: bool) -> Self {
        let slots = if by_mask { 64 } else { 1 };
        CostFrontier {
            by_mask,
            cheapest: vec![None; slots],
            fastest: vec![None; slots],
            counts: DotnetCounts::default(),
        }
    }

    /// C# `ImprovedMasks`: the slots where this candidate would be the cheapest or fastest.
    pub fn improved(&self, masks: u64, cost: Cost) -> (u64, u64) {
        let mut masks = if self.by_mask { masks } else { 1 };
        let (mut cheap, mut fast) = (0u64, 0u64);
        while masks != 0 {
            let slot = masks.trailing_zeros() as usize;
            masks &= masks - 1;
            if self.cheapest[slot].is_none_or(|(_, c)| candidate_is_better(c, cost, true)) {
                cheap |= 1 << slot;
            }
            if self.fastest[slot].is_none_or(|(_, c)| candidate_is_better(c, cost, false)) {
                fast |= 1 << slot;
            }
        }
        (cheap, fast)
    }

    /// C# `TryAdd`. Returns whether it was kept, and pushes onto `dropped` any holder
    /// that no longer holds a slot (C# marks those outdated).
    pub fn try_add(&mut self, handle: H, masks: u64, cost: Cost, dropped: &mut Vec<H>) -> bool {
        let (cheap, fast) = self.improved(masks, cost);
        if cheap | fast == 0 {
            return false;
        }
        Self::take_slots(
            &mut self.cheapest,
            &mut self.counts,
            handle,
            cost,
            cheap,
            dropped,
        );
        Self::take_slots(
            &mut self.fastest,
            &mut self.counts,
            handle,
            cost,
            fast,
            dropped,
        );
        true
    }

    fn take_slots(
        holders: &mut [Option<(H, Cost)>],
        counts: &mut DotnetCounts<H>,
        handle: H,
        cost: Cost,
        mut masks: u64,
        dropped: &mut Vec<H>,
    ) {
        while masks != 0 {
            let slot = masks.trailing_zeros() as usize;
            masks &= masks - 1;
            if let Some((previous, _)) = holders[slot]
                && counts.decrement(previous)
            {
                dropped.push(previous);
            }
            holders[slot] = Some((handle, cost));
            counts.increment(handle);
        }
    }

    /// Every holder, in C#'s `Dictionary.Keys` order.
    pub fn holders(&self) -> impl Iterator<Item = H> + '_ {
        self.counts.keys()
    }
}

/// A count per key that lists its keys in the order a .NET `Dictionary` would: a removed
/// key's slot is reused by the next new key (most recently freed first).
#[derive(Debug)]
struct DotnetCounts<H> {
    entries: Vec<Option<(H, i32)>>,
    free: Vec<usize>,
}

impl<H> Default for DotnetCounts<H> {
    fn default() -> Self {
        DotnetCounts {
            entries: Vec::new(),
            free: Vec::new(),
        }
    }
}

impl<H: Copy + Eq> DotnetCounts<H> {
    fn position(&self, key: H) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e.is_some_and(|(k, _)| k == key))
    }

    fn increment(&mut self, key: H) {
        if let Some(i) = self.position(key) {
            if let Some((_, count)) = &mut self.entries[i] {
                *count += 1;
            }
            return;
        }
        match self.free.pop() {
            Some(i) => self.entries[i] = Some((key, 1)),
            None => self.entries.push(Some((key, 1))),
        }
    }

    /// Returns true when the count reaches 0 and the key is removed.
    fn decrement(&mut self, key: H) -> bool {
        let Some(i) = self.position(key) else {
            return false;
        };
        if let Some((_, count)) = &mut self.entries[i] {
            *count -= 1;
            if *count == 0 {
                self.entries[i] = None;
                self.free.push(i);
                return true;
            }
        }
        false
    }

    fn keys(&self) -> impl Iterator<Item = H> + '_ {
        self.entries.iter().filter_map(|e| e.map(|(k, _)| k))
    }
}
