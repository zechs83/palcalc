//! The JSON shapes C# and Rust exchange for one search, also used as the search's input
//! when Rust calls the solver directly (`native.rs` builds a [`SolveRequest`]).
//! `rust/bridge/PROTOCOL.md` describes them for humans; the C# side is `PalCalc.Solver.Rust/SolveRequestWriter.cs`
//! and `RustResultReader.cs`. Unknown fields are rejected so the two sides can't drift
//! apart silently.

use serde::{Deserialize, Serialize};

use crate::attacks::{Method, Mode};

use crate::candidates::{AttackProfile, Candidate, IvValue, OwnedCandidate, Training};
use crate::ticks::Ticks;

/// Same meaning as C# `PalGender`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gender {
    Male,
    Female,
    /// Either gender.
    Wildcard,
    /// Pairs with a `Wildcard` parent; only appears inside the breeding search.
    OppositeWildcard,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SolveRequest {
    /// Handle from `pcs_load_game_data` (0 when Rust passes the game data directly).
    pub game_data: u64,
    pub target: Target,
    pub settings: Settings,
    /// Every Pal the search may use as-is. Results point back here by index.
    pub owned_pals: Vec<OwnedPal>,
    /// How often to report progress, like C# `BreedingSolver.StatusUpdateInterval`.
    pub status_interval_ms: u64,
}

/// C# `PalSpecifier`, already normalized (no duplicates; optional excludes required).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Target {
    pub pal: u32,
    pub gender: Gender,
    pub required_passives: Vec<u32>,
    pub optional_passives: Vec<u32>,
    pub required_attacks: Vec<u32>,
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
}

/// C# `BreedingSolverSettings`. Owned-Pal matching and the starting list read some of
/// it; the breeding search reads the rest (some settings are refused until later phases).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub game_settings: GameSettings,
    pub max_breeding_steps: i32,
    pub max_solver_iterations: i32,
    pub max_wild_pals: i32,
    pub allowed_wild_pals: Vec<u32>,
    pub banned_bred_pals: Vec<u32>,
    pub max_input_irrelevant_passives: i32,
    pub max_bred_irrelevant_passives: i32,
    /// Paths slower than this are dropped (.NET ticks).
    pub max_effort_ticks: i64,
    /// Worker threads; 0 or less means every core, and more than the cores is capped.
    /// The results are the same whatever the number.
    pub max_threads: i32,
    pub max_surgery_cost: i32,
    pub surgery_passives: Vec<u32>,
    pub skip_surgery_passives_during_search: bool,
    pub use_gender_reversers: bool,
    pub special_cake_policy: SpecialCakePolicy,
    pub train_pals: bool,
}

/// C# `GameSettings`: the timers that turn a path into hours. Times are .NET ticks
/// (100 ns) so they arrive exactly as C# holds them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GameSettings {
    pub breeding_time_ticks: i64,
    pub multiple_breeding_farms: bool,
    pub massive_egg_incubation_time_ticks: i64,
    pub multiple_incubators: bool,
}

impl GameSettings {
    pub fn breeding_time(&self) -> Ticks {
        Ticks(self.breeding_time_ticks)
    }

    pub fn massive_egg_incubation_time(&self) -> Ticks {
        Ticks(self.massive_egg_incubation_time_ticks)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpecialCakePolicy {
    Never,
    AttackInheritanceOnly,
    AttacksAndPassives,
}

/// One Pal from the save (C# `PalInstance`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnedPal {
    pub pal: u32,
    pub gender: Gender,
    /// Passive indexes. A passive the game data doesn't know is `null`: it can't
    /// match the target but still counts as an extra passive.
    pub passives: Vec<Option<u32>>,
    /// Attacks it has learned beyond leveling (fruit, etc.). Unknown ones are left out.
    pub active_skills: Vec<u32>,
    /// It has an attack the game data doesn't list. Like C#, that counts as a
    /// non-inheritable ("no-op") attack.
    pub has_unlisted_attack: bool,
    /// Where it is; used to prefer the handiest of several look-alike Pals.
    pub location: Location,
    /// Who owns it (any id); paths that borrow from fewer players are preferred.
    #[serde(default)]
    pub owner: String,
    /// Names of the `null` passives, in order, so two Pals with the same unknown
    /// passive count it once when bred together (C# compares passives by name).
    #[serde(default)]
    pub unknown_passives: Vec<String>,
    pub level: u32,
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
}

/// C# `LocationType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Location {
    PlayerParty,
    Palbox,
    Base,
    ViewingCage,
    Custom,
    DimensionalPalStorage,
    GlobalPalStorage,
}

/// The paths found. Paths share most of their Pals, so each Pal is sent once in `nodes`
/// (parents before children) and referred to by its place in that list.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SolveResponse {
    pub nodes: Vec<ResultNode>,
    /// The paths, best first, as indexes into `nodes`.
    pub results: Vec<usize>,
    pub is_canceled: bool,
}

impl SolveResponse {
    /// The last Pal of each path.
    pub fn result_nodes(&self) -> impl Iterator<Item = &ResultNode> {
        self.results.iter().map(|&i| &self.nodes[i])
    }
}

/// One node of a breeding path. A result is a tree of these, linked by indexes into
/// `SolveResponse::nodes`. `gender` is left out for "either gender".
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ResultNode {
    /// A Pal already in the save.
    Owned(OwnedNode),
    /// A male and a female copy usable as either gender.
    #[serde(rename_all = "camelCase")]
    CompositeOwned {
        male: OwnedNode,
        female: OwnedNode,
        #[serde(skip_serializing_if = "Option::is_none")]
        gender: Option<Gender>,
    },
    /// A wild Pal to catch.
    #[serde(rename_all = "camelCase")]
    Wild {
        pal: u32,
        random_passives: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        attacks: Option<AttacksJson>,
        #[serde(skip_serializing_if = "Option::is_none")]
        training: Option<TrainingJson>,
        #[serde(skip_serializing_if = "Option::is_none")]
        gender: Option<Gender>,
    },
    /// A Pal bred from two parents.
    #[serde(rename_all = "camelCase")]
    Bred {
        pal: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        gender: Option<Gender>,
        /// Indexes into `SolveResponse::nodes`, always earlier than this node.
        parent1: usize,
        parent2: usize,
        /// Wanted passives; `null` is a random one.
        passives: Vec<Option<u32>>,
        /// HP, ATK, DEF as `[relevant (0/1), min, max]`.
        ivs: [[i32; 3]; 3],
        passives_probability: f32,
        ivs_probability: f32,
        /// Eggs needed for either gender; C# adjusts it for `gender`. With
        /// `inheritance`, the exact eggs for this gender, used as they are.
        avg_required_breedings: i32,
        /// `"ordinary"` or `"specialCake"` (one cake per egg).
        method: Method,
        #[serde(skip_serializing_if = "Option::is_none")]
        attacks: Option<AttacksJson>,
        /// The attack loadouts picked at the end of a search with required attacks.
        #[serde(skip_serializing_if = "Option::is_none")]
        inheritance: Option<InheritanceJson>,
        /// Rust's total time for this Pal, so tests can check C# gets the same.
        effort_ticks: i64,
        /// Rust's Special Cake count for the path with this gender (C#
        /// `ExpectedSpecialCakes`), for the same check.
        expected_cakes: i32,
    },
    /// A Pal given passives at the surgery table (C# `SurgeryTablePalReference`).
    #[serde(rename_all = "camelCase")]
    Surgery {
        /// Index into `SolveResponse::nodes` of the Pal operated on, which may itself be a
        /// surgery Pal; C# builds `new SurgeryTablePalReference(input, operations)`.
        input: usize,
        operations: Vec<SurgeryOpJson>,
        /// Rust's effective passives and gold (C# `TotalCost`), so tests can check C# gets
        /// the same; C# doesn't use them.
        passives: Vec<Option<u32>>,
        gold: i32,
    },
}

/// One surgery operation: adds passive `add`, taking off the passive at place `replace`
/// in the input's actual passives (C# `ActualPassives`) if given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurgeryOpJson {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace: Option<usize>,
    pub add: u32,
}

/// C# `MaterializedAttackInheritance`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InheritanceJson {
    pub mode: Mode,
    pub parent1_loadout: Vec<LoadoutSlot>,
    pub parent2_loadout: Vec<LoadoutSlot>,
    /// Wanted attacks the child inherits (attack indexes).
    pub inherited: Vec<u32>,
    /// Those plus the child's level-1 attacks.
    pub child_learned: Vec<u32>,
    pub attack_probability: f32,
}

/// One attack a parent equips: an attack index, `"any"` (any attack will do), or
/// `"noop"` (one it knows that can't be passed on; C# picks it from the Pal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum LoadoutSlot {
    Attack(u32),
    Marker(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnedNode {
    /// Index into `SolveRequest::owned_pals`.
    pub owned: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attacks: Option<AttacksJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub training: Option<TrainingJson>,
    /// The gender a Gender Reverser gives it; left out when it keeps its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gender: Option<Gender>,
}

/// C# `AttackProfile`; left out when attacks aren't part of the search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AttacksJson {
    pub noop: bool,
    pub masks: Vec<u8>,
}

/// C# `LevelRequirements`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrainingJson {
    pub from: u32,
    pub to: u32,
}

pub(crate) fn attacks_json(profile: AttackProfile) -> Option<AttacksJson> {
    (profile != AttackProfile::INACTIVE).then(|| AttacksJson {
        noop: profile.noop,
        masks: profile.mask_list(),
    })
}

pub(crate) fn training_json(training: Option<Training>) -> Option<TrainingJson> {
    training.map(|t| TrainingJson {
        from: t.from,
        to: t.to,
    })
}

pub fn owned_node(c: &OwnedCandidate) -> OwnedNode {
    OwnedNode {
        owned: c.owned,
        attacks: attacks_json(c.attacks),
        training: training_json(c.training),
        gender: None,
    }
}

impl From<&Candidate> for ResultNode {
    fn from(candidate: &Candidate) -> Self {
        match candidate {
            Candidate::Owned(c) => ResultNode::Owned(owned_node(c)),
            Candidate::Composite { male, female } => ResultNode::CompositeOwned {
                male: owned_node(male),
                female: owned_node(female),
                gender: None,
            },
            Candidate::Wild(w) => ResultNode::Wild {
                pal: w.pal,
                random_passives: w.num_random,
                attacks: attacks_json(w.attacks),
                training: training_json(w.training),
                gender: None,
            },
        }
    }
}

/// Test-only view of a starting Pal (`pcs_start_candidates`): the node plus the values
/// Rust worked out, so tests can check them against C#.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateDebug {
    pub node: ResultNode,
    /// Catch effort in ticks (0 for owned Pals).
    pub effort_ticks: i64,
    /// Effective passives; `null` is a random/unwanted slot.
    pub passives: Vec<Option<u32>>,
    /// HP, ATK, DEF as [relevant (0/1), min, max]; for a pair, merged like C#.
    pub ivs: [[i32; 3]; 3],
}

pub(crate) fn iv_json(v: IvValue) -> [i32; 3] {
    [i32::from(v.relevant), v.min, v.max]
}

impl From<&Candidate> for CandidateDebug {
    fn from(candidate: &Candidate) -> Self {
        let (effort_ticks, passives, ivs) = match candidate {
            Candidate::Owned(c) => (0, c.effective_passives.clone(), c.ivs),
            Candidate::Composite { male, female } => (
                0,
                crate::candidates::composite_passives(male, female),
                crate::candidates::composite_ivs(male, female),
            ),
            Candidate::Wild(w) => (
                w.effort.0,
                w.effective_passives(),
                crate::candidates::IvSet::RANDOM,
            ),
        };
        CandidateDebug {
            node: candidate.into(),
            effort_ticks,
            passives,
            ivs: [iv_json(ivs.hp), iv_json(ivs.attack), iv_json(ivs.defense)],
        }
    }
}
