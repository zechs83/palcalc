//! The JSON shapes C# and Rust exchange for one search. `rust-solver/PROTOCOL.md`
//! describes them for humans; the C# side is `PalCalc.Solver.Rust/SolveRequestWriter.cs`
//! and `RustResultReader.cs`. Unknown fields are rejected so the two sides can't drift
//! apart silently.

use serde::{Deserialize, Serialize};

use crate::ticks::Ticks;

/// Same meaning as C# `PalGender`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gender {
    Male,
    Female,
    /// Either gender.
    Wildcard,
    /// Pairs with a `Wildcard` parent; only appears inside the breeding search.
    OppositeWildcard,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SolveRequest {
    /// Handle from `pcs_load_game_data`.
    pub game_data: u64,
    pub target: Target,
    pub settings: Settings,
    /// Every Pal the search may use as-is. Results point back here by index.
    pub owned_pals: Vec<OwnedPal>,
    /// How often to report progress, like C# `BreedingSolver.StatusUpdateInterval`.
    pub status_interval_ms: u64,
}

/// C# `PalSpecifier`, already normalized (no duplicates; optional excludes required).
#[derive(Debug, Deserialize)]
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

/// C# `BreedingSolverSettings`. Phase 2 reads only what owned-Pal matching needs;
/// the breeding search ported in Phase 3 reads the rest.
#[derive(Debug, Deserialize)]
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
    pub max_effort_seconds: f64,
    /// 0 means every core.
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
#[derive(Debug, Clone, Deserialize)]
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
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnedPal {
    pub pal: u32,
    pub gender: Gender,
    /// Passive indexes. A passive the game data doesn't know is `null`: it can't
    /// match the target but still counts as an extra passive.
    pub passives: Vec<Option<u32>>,
    /// Attacks it has learned beyond leveling (fruit, etc.). Unknown ones are left out.
    pub active_skills: Vec<u32>,
    pub level: u32,
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SolveResponse {
    pub results: Vec<ResultNode>,
    pub is_canceled: bool,
}

/// One node of a breeding path. A result is a tree of these.
/// Phase 2 produces only `Owned`; the other kinds are documented in PROTOCOL.md and
/// added with the breeding search.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ResultNode {
    /// A Pal already in the save, by index into `SolveRequest::owned_pals`.
    Owned { owned: usize },
}
