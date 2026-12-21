//! Calling the solver straight from Rust, without JSON: game data from `palcalc-data`, Pals
//! as the save reader gives them, and results that name Pals, passives, and attacks the way
//! `palcalc-data` does.
//!
//! [`SolverData`] builds the solver's game data exactly as the C# bridge does
//! (`rust/bridge/PalCalc.Solver.Rust/RustGameData.cs`), in the same order, so a search gives
//! the same answer whichever way it is started. [`SolverData::request`] turns a target,
//! settings, and Pals into the same [`SolveRequest`] C# writes (`SolveRequestWriter.cs`).
//! `tests/native_parity.rs` checks both against C#.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use palcalc_data::{
    self as data, AttackIdx, AttackRef, NOT_REACHABLE_BREEDING_STEPS, PalIdx, PassiveIdx,
    PassiveRef, RANDOM_INTERNAL_NAME,
};

use crate::attacks::{Method, Mode};
use crate::effort::EggSize;
use crate::game_data::{AttackData, BreedingRow, GameData, PalData, PassiveData};
use crate::mechanics::MechanicsData;
use crate::protocol::{
    self, GameSettings, Gender, LoadoutSlot, Location, OwnedNode, OwnedPal, ResultNode, Settings,
    SolveRequest, SolveResponse, SpecialCakePolicy, Target,
};
use crate::solve::{self, Control, Host, Status};
use crate::ticks::Ticks;

pub use crate::protocol::{AttacksJson as AttackSlots, TrainingJson as Training};

/// C# `GameConstants.MaxTotalPassives`, the limit `BreedingSolverSettings` clamps the
/// extra-passive settings to.
const MAX_TOTAL_PASSIVES: i32 = 4;

/// The solver's copy of the game data, with the way back to `palcalc-data`'s entries.
/// Build it once and use it for every search.
#[derive(Debug, Clone)]
pub struct SolverData {
    data: Arc<GameData>,
    /// The solver's Pals in its own order (C# sorts by internal index, then name).
    pals: Vec<PalIdx>,
    /// The solver's index for each `palcalc-data` Pal.
    pal_index: Vec<u32>,
    names: Names,
}

/// The solver's passives and attacks: the listed ones, then placeholders the Pals name,
/// each internal name once (C# `RustGameData`'s lists and lookups).
#[derive(Debug, Clone, Default)]
struct Names {
    passives: Vec<PassiveRef>,
    passive_index: HashMap<String, u32>,
    attacks: Vec<AttackRef>,
    attack_index: HashMap<String, u32>,
}

impl Names {
    /// The solver's index for a passive, adding it if its internal name is new.
    fn add_passive(&mut self, db: &data::GameData, passive: PassiveRef) -> u32 {
        let key = passive_key(db, &passive).to_owned();
        if let Some(&i) = self.passive_index.get(&key) {
            return i;
        }
        let i = to_u32(self.passives.len());
        self.passive_index.insert(key, i);
        self.passives.push(passive);
        i
    }

    fn add_attack(&mut self, db: &data::GameData, attack: AttackRef) -> u32 {
        let key = attack_key(db, &attack).to_owned();
        if let Some(&i) = self.attack_index.get(&key) {
            return i;
        }
        let i = to_u32(self.attacks.len());
        self.attack_index.insert(key, i);
        self.attacks.push(attack);
        i
    }
}

/// What to breed (C# `PalSpecifier`). Duplicates are fine: they are dropped like C# does.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchTarget {
    pub pal: PalIdx,
    /// [`data::Gender::Wildcard`] for either gender.
    pub gender: data::Gender,
    pub required_passives: Vec<PassiveRef>,
    pub optional_passives: Vec<PassiveRef>,
    pub required_attacks: Vec<AttackRef>,
    /// Minimum IVs; 0 means any.
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
}

/// How to search (C# `BreedingSolverSettings`, without the game data and Pals).
#[derive(Debug, Clone, PartialEq)]
pub struct SearchSettings {
    pub game_settings: GameSettings,
    pub max_breeding_steps: i32,
    pub max_solver_iterations: i32,
    pub max_wild_pals: i32,
    pub allowed_wild_pals: Vec<PalIdx>,
    pub banned_bred_pals: Vec<PalIdx>,
    /// Kept between 0 and 4, like C#.
    pub max_input_irrelevant_passives: i32,
    pub max_bred_irrelevant_passives: i32,
    /// Paths slower than this are dropped.
    pub max_effort: Ticks,
    /// 0 or less means every core; more than the cores is capped. Results don't change.
    pub max_threads: i32,
    pub max_surgery_cost: i32,
    /// Passives surgery may add. Ones the game data doesn't list are ignored.
    pub surgery_passives: Vec<PassiveRef>,
    pub skip_surgery_passives_during_search: bool,
    pub use_gender_reversers: bool,
    pub special_cake_policy: SpecialCakePolicy,
    pub train_pals: bool,
}

/// One Pal the search may use (the parts of a save's `PalInstance` it reads).
#[derive(Debug, Clone, PartialEq)]
pub struct SourcePal {
    pub pal: PalIdx,
    /// Pals saved without a gender ([`data::Gender::None`]) are left out, like C#.
    pub gender: data::Gender,
    pub passives: Vec<PassiveRef>,
    pub attacks: Vec<AttackRef>,
    pub location: Location,
    pub owner: Option<String>,
    pub level: i32,
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
}

/// A search ready to run: the request, and where each of its Pals came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub request: SolveRequest,
    /// For each of `request.owned_pals`, its place in the list given to
    /// [`SolverData::request`].
    pub sources: Vec<usize>,
}

/// The paths found. Paths share most of their Pals, so each Pal is listed once in `steps`
/// (parents before children) and the paths point into that list.
#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    pub steps: Vec<Step>,
    /// The paths, best first, as places in `steps`.
    pub paths: Vec<usize>,
    pub is_canceled: bool,
}

/// One Pal of a breeding path.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// A Pal already in the save.
    Owned(OwnedStep),
    /// A male and a female copy usable as either gender.
    CompositeOwned {
        male: OwnedStep,
        female: OwnedStep,
        gender: data::Gender,
    },
    /// A wild Pal to catch.
    Wild {
        pal: PalIdx,
        random_passives: usize,
        attacks: Option<AttackSlots>,
        training: Option<Training>,
        gender: data::Gender,
    },
    /// A Pal bred from two parents.
    Bred(Box<BredStep>),
    /// A Pal given passives at the surgery table.
    Surgery {
        /// Place in [`Solution::steps`] of the Pal operated on.
        input: usize,
        operations: Vec<SurgeryOp>,
        /// The passives it ends with; `None` is a random one.
        passives: Vec<Option<PassiveRef>>,
        /// Gold for this Pal and every operation before it.
        gold: i32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct OwnedStep {
    /// Place in the list of Pals given to [`SolverData::request`].
    pub source: usize,
    pub attacks: Option<AttackSlots>,
    pub training: Option<Training>,
    /// The gender a Gender Reverser gives it; `None` when it keeps its own.
    pub gender: Option<data::Gender>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BredStep {
    pub pal: PalIdx,
    pub gender: data::Gender,
    /// Places in [`Solution::steps`], always earlier than this one.
    pub parent1: usize,
    pub parent2: usize,
    /// Wanted passives; `None` is a random one.
    pub passives: Vec<Option<PassiveRef>>,
    /// HP, ATK, DEF.
    pub ivs: [IvRange; 3],
    pub passives_probability: f32,
    pub ivs_probability: f32,
    /// Eggs needed for either gender (C# adjusts it for a wanted gender), or with
    /// `inheritance`, the exact eggs for this gender.
    pub avg_required_breedings: i32,
    pub method: Method,
    pub attacks: Option<AttackSlots>,
    pub inheritance: Option<Inheritance>,
    /// Total time for this Pal, its parents included.
    pub effort: Ticks,
    /// Special Cakes for the path to this Pal.
    pub expected_cakes: i32,
}

/// An IV after breeding: `min..=max`, and whether the target cares about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IvRange {
    pub relevant: bool,
    pub min: i32,
    pub max: i32,
}

/// The attacks each parent equips so the child inherits the wanted ones.
#[derive(Debug, Clone, PartialEq)]
pub struct Inheritance {
    pub mode: Mode,
    pub parent1_loadout: Vec<Loadout>,
    pub parent2_loadout: Vec<Loadout>,
    pub inherited: Vec<AttackRef>,
    /// The inherited attacks plus the child's level-1 attacks.
    pub child_learned: Vec<AttackRef>,
    pub attack_probability: f32,
}

/// One attack a parent equips.
#[derive(Debug, Clone, PartialEq)]
pub enum Loadout {
    Attack(AttackRef),
    /// Any attack will do.
    Any,
    /// One it knows that can't be passed on.
    NoOp,
}

/// One surgery operation: adds `add`, taking off the passive at place `replace` of the
/// input's own passives if given.
#[derive(Debug, Clone, PartialEq)]
pub struct SurgeryOp {
    pub replace: Option<usize>,
    pub add: PassiveRef,
}

/// A [`Host`] that ignores progress and never pauses or cancels.
#[derive(Debug, Clone, Copy, Default)]
pub struct Quiet;

impl Host for Quiet {
    fn status(&self, _status: &Status) {}

    fn control(&self) -> Control {
        Control::Run
    }
}

impl SolverData {
    /// Builds the solver's game data from `palcalc-data`, like the C# bridge's
    /// `RustGameData.Load`.
    pub fn new(db: &data::GameData) -> Result<Self, String> {
        // C#: Pals by InternalIndex, then InternalName (ordinal); OrderBy is stable.
        let mut pals: Vec<PalIdx> = (0..db.pals.len()).map(idx::<PalIdx>).collect();
        pals.sort_by(|&a, &b| {
            let (a, b) = (db.pal(a), db.pal(b));
            a.internal_index
                .cmp(&b.internal_index)
                .then_with(|| a.internal_name.cmp(&b.internal_name))
        });
        let mut pal_index = vec![0; db.pals.len()];
        for (i, &pal) in pals.iter().enumerate() {
            pal_index[pal.index()] = to_u32(i);
        }

        // The listed passives and attacks, the first of each internal name.
        let mut names = Names::default();
        for i in 0..db.passives.len() {
            names.add_passive(db, PassiveRef::Known(idx(i)));
        }
        for i in 0..db.attacks.len() {
            names.add_attack(db, AttackRef::Known(idx(i)));
        }

        // Pals name attacks and passives the data may not list; C# adds placeholders for
        // those after the listed ones, in Pal order, attacks before passives.
        let mut pal_data = Vec::with_capacity(pals.len());
        for &pal in &pals {
            let p = db.pal(pal);
            let mut attack_leveling = Vec::new();
            for entry in &p.attack_leveling {
                let attack =
                    names.add_attack(db, db.attack_by_internal_name(&entry.attack_internal_id));
                let level = u32::try_from(entry.level).map_err(|_| {
                    format!("{} learns an attack at level {}.", p.name, entry.level)
                })?;
                attack_leveling.push((attack, level));
            }
            let guaranteed_passives = p
                .guaranteed_passive_ids
                .iter()
                .map(|id| names.add_passive(db, db.standard_passive_by_internal_name(id)))
                .collect();
            let min_wild_level = p
                .min_wild_level
                .map(|level| {
                    u32::try_from(level).map_err(|_| format!("{} has wild level {level}.", p.name))
                })
                .transpose()?;
            let (male_probability, female_probability) = p
                .gender_odds
                .map_or((0.5, 0.5), |odds| (odds.male, odds.female));
            pal_data.push(PalData {
                internal_name: p.internal_name.clone(),
                name: p.name.clone(),
                dex_no: p.id.dex_no,
                attack_leveling,
                guaranteed_passives,
                min_wild_level,
                price: p.price,
                is_variant: p.id.is_variant,
                egg_size: egg_size(p.egg_size()),
                male_probability,
                female_probability,
            });
        }

        let passives = names.passives.iter().map(|r| passive_data(db, r)).collect();
        let attacks = names.attacks.iter().map(|r| attack_data(db, r)).collect();

        let breeding = db
            .breeding
            .iter()
            .map(|row| {
                Ok(BreedingRow {
                    parent1: pal_index[row.parent1.pal.index()],
                    parent1_gender: gender(row.parent1.gender)?,
                    parent2: pal_index[row.parent2.pal.index()],
                    parent2_gender: gender(row.parent2.gender)?,
                    child: pal_index[row.child.index()],
                })
            })
            .collect::<Result<Vec<_>, String>>()?;

        let min_breeding_steps = pals
            .iter()
            .map(|&from| {
                pals.iter()
                    .map(|&to| {
                        db.min_breeding_steps(from, to)
                            .unwrap_or(NOT_REACHABLE_BREEDING_STEPS)
                    })
                    .collect()
            })
            .collect();

        // C# writes the weights ordered by count.
        let sorted = |weights: &[(i32, i32)]| {
            let mut weights = weights.to_vec();
            weights.sort_by_key(|&(count, _)| count);
            weights
        };
        let mechanics = MechanicsData {
            iv_inheritance_weights: db.mechanics.iv_inheritance.clone(),
            passive_inheritance_weights: sorted(&db.mechanics.passive_inheritance),
            passive_random_weights: sorted(&db.mechanics.passive_random),
        };

        let data = GameData::from_parts(
            mechanics,
            pal_data,
            passives,
            attacks,
            breeding,
            min_breeding_steps,
        )?;
        Ok(SolverData {
            data: Arc::new(data),
            pals,
            pal_index,
            names,
        })
    }

    /// The solver's game data.
    pub fn game_data(&self) -> &GameData {
        &self.data
    }

    /// The `palcalc-data` Pal for one of the solver's Pal indexes.
    pub fn pal(&self, index: u32) -> PalIdx {
        self.pals[index as usize]
    }

    /// The solver's index for a `palcalc-data` Pal.
    pub fn pal_index(&self, pal: PalIdx) -> u32 {
        self.pal_index[pal.index()]
    }

    /// The passive for one of the solver's passive indexes.
    pub fn passive(&self, index: u32) -> &PassiveRef {
        &self.names.passives[index as usize]
    }

    /// The attack for one of the solver's attack indexes.
    pub fn attack(&self, index: u32) -> &AttackRef {
        &self.names.attacks[index as usize]
    }

    /// The search request for a target, settings, and Pals (C# `SolveRequestWriter`).
    /// Fails if the target names a passive or attack the game data doesn't list.
    pub fn request(
        &self,
        db: &data::GameData,
        target: &SearchTarget,
        settings: &SearchSettings,
        pals: &[SourcePal],
        status_interval: Duration,
    ) -> Result<Prepared, String> {
        // C# PalSpecifier.NormalizedCopy: duplicates dropped, optional excludes required.
        let required = distinct(&target.required_passives, |p| passive_key(db, p).to_owned());
        let optional: Vec<PassiveRef> =
            distinct(&target.optional_passives, |p| passive_key(db, p).to_owned())
                .into_iter()
                .filter(|p| {
                    !required
                        .iter()
                        .any(|r| same(passive_key(db, p), passive_key(db, r)))
                })
                .collect();
        let required_attacks = distinct(&target.required_attacks, |a| attack_key(db, a).to_owned());

        let known_passives = |list: &[PassiveRef]| {
            list.iter()
                .map(|p| {
                    self.passive_index_of(db, p).ok_or_else(|| {
                        format!(
                            "The passive {} isn't in the game data.",
                            db.passive_ref_name(p)
                        )
                    })
                })
                .collect::<Result<Vec<_>, String>>()
        };
        let target = Target {
            pal: self.pal_index(target.pal),
            gender: gender(target.gender)?,
            required_passives: known_passives(&required)?,
            optional_passives: known_passives(&optional)?,
            required_attacks: required_attacks
                .iter()
                .map(|a| {
                    self.attack_index_of(db, a).ok_or_else(|| {
                        format!(
                            "The attack {} isn't in the game data.",
                            db.attack_ref_name(a)
                        )
                    })
                })
                .collect::<Result<_, String>>()?,
            iv_hp: target.iv_hp,
            iv_attack: target.iv_attack,
            iv_defense: target.iv_defense,
        };

        let pal_list = |list: &[PalIdx]| list.iter().map(|&p| self.pal_index(p)).collect();
        let s = settings;
        let settings = Settings {
            game_settings: s.game_settings.clone(),
            max_breeding_steps: s.max_breeding_steps,
            max_solver_iterations: s.max_solver_iterations,
            max_wild_pals: s.max_wild_pals,
            allowed_wild_pals: pal_list(&s.allowed_wild_pals),
            banned_bred_pals: pal_list(&s.banned_bred_pals),
            max_input_irrelevant_passives: s
                .max_input_irrelevant_passives
                .clamp(0, MAX_TOTAL_PASSIVES),
            max_bred_irrelevant_passives: s
                .max_bred_irrelevant_passives
                .clamp(0, MAX_TOTAL_PASSIVES),
            max_effort_ticks: s.max_effort.0,
            max_threads: threads(s.max_threads),
            max_surgery_cost: s.max_surgery_cost,
            // Unlisted surgery passives are skipped, not refused.
            surgery_passives: s
                .surgery_passives
                .iter()
                .filter_map(|p| self.passive_index_of(db, p))
                .collect(),
            skip_surgery_passives_during_search: s.skip_surgery_passives_during_search,
            use_gender_reversers: s.use_gender_reversers,
            special_cake_policy: s.special_cake_policy,
            train_pals: s.train_pals,
        };

        let mut owned_pals = Vec::new();
        let mut sources = Vec::new();
        for (i, pal) in pals.iter().enumerate() {
            // C# BreedingSolverSettings leaves out Pals saved without a gender.
            if pal.gender == data::Gender::None {
                continue;
            }
            owned_pals.push(self.owned_pal(db, pal)?);
            sources.push(i);
        }

        Ok(Prepared {
            request: SolveRequest {
                game_data: 0,
                target,
                settings,
                owned_pals,
                status_interval_ms: u64::try_from(status_interval.as_millis()).unwrap_or(u64::MAX),
            },
            sources,
        })
    }

    /// Runs a prepared search; progress and Pause/Cancel go through `host`.
    pub fn solve(&self, prepared: &Prepared, host: &dyn Host) -> Result<Solution, String> {
        let response = solve::solve_with(&self.data, &prepared.request, host)?;
        Ok(self.solution(&response, &prepared.sources))
    }

    /// The search's answer with `palcalc-data`'s Pals, passives, and attacks, and owned
    /// Pals as places in the caller's list (`sources` from [`Prepared`]).
    pub fn solution(&self, response: &SolveResponse, sources: &[usize]) -> Solution {
        Solution {
            steps: response
                .nodes
                .iter()
                .map(|node| self.step(node, sources))
                .collect(),
            paths: response.results.clone(),
            is_canceled: response.is_canceled,
        }
    }

    fn step(&self, node: &ResultNode, sources: &[usize]) -> Step {
        let owned = |n: &OwnedNode| OwnedStep {
            source: sources[n.owned],
            attacks: n.attacks.clone(),
            training: n.training.clone(),
            gender: n.gender.map(data_gender),
        };
        let passives = |list: &[Option<u32>]| {
            list.iter()
                .map(|p| p.map(|i| self.passive(i).clone()))
                .collect()
        };
        match node {
            ResultNode::Owned(n) => Step::Owned(owned(n)),
            ResultNode::CompositeOwned {
                male,
                female,
                gender,
            } => Step::CompositeOwned {
                male: owned(male),
                female: owned(female),
                gender: maybe_gender(*gender),
            },
            ResultNode::Wild {
                pal,
                random_passives,
                attacks,
                training,
                gender,
            } => Step::Wild {
                pal: self.pal(*pal),
                random_passives: *random_passives,
                attacks: attacks.clone(),
                training: training.clone(),
                gender: maybe_gender(*gender),
            },
            ResultNode::Bred {
                pal,
                gender,
                parent1,
                parent2,
                passives: wanted,
                ivs,
                passives_probability,
                ivs_probability,
                avg_required_breedings,
                method,
                attacks,
                inheritance,
                effort_ticks,
                expected_cakes,
            } => Step::Bred(Box::new(BredStep {
                pal: self.pal(*pal),
                gender: maybe_gender(*gender),
                parent1: *parent1,
                parent2: *parent2,
                passives: passives(wanted),
                ivs: ivs.map(|[relevant, min, max]| IvRange {
                    relevant: relevant != 0,
                    min,
                    max,
                }),
                passives_probability: *passives_probability,
                ivs_probability: *ivs_probability,
                avg_required_breedings: *avg_required_breedings,
                method: *method,
                attacks: attacks.clone(),
                inheritance: inheritance.as_ref().map(|i| {
                    let loadout = |slots: &[LoadoutSlot]| {
                        slots
                            .iter()
                            .map(|slot| match slot {
                                LoadoutSlot::Attack(a) => Loadout::Attack(self.attack(*a).clone()),
                                LoadoutSlot::Marker("noop") => Loadout::NoOp,
                                LoadoutSlot::Marker(_) => Loadout::Any,
                            })
                            .collect()
                    };
                    let attacks =
                        |list: &[u32]| list.iter().map(|&a| self.attack(a).clone()).collect();
                    Inheritance {
                        mode: i.mode,
                        parent1_loadout: loadout(&i.parent1_loadout),
                        parent2_loadout: loadout(&i.parent2_loadout),
                        inherited: attacks(&i.inherited),
                        child_learned: attacks(&i.child_learned),
                        attack_probability: i.attack_probability,
                    }
                }),
                effort: Ticks(*effort_ticks),
                expected_cakes: *expected_cakes,
            })),
            ResultNode::Surgery {
                input,
                operations,
                passives: actual,
                gold,
            } => Step::Surgery {
                input: *input,
                operations: operations
                    .iter()
                    .map(|op| SurgeryOp {
                        replace: op.replace,
                        add: self.passive(op.add).clone(),
                    })
                    .collect(),
                passives: passives(actual),
                gold: *gold,
            },
        }
    }

    /// C# `SolveRequestWriter`'s owned-Pal entry.
    fn owned_pal(&self, db: &data::GameData, pal: &SourcePal) -> Result<OwnedPal, String> {
        let mut passives = Vec::new();
        let mut unknown_passives = Vec::new();
        for passive in &pal.passives {
            let index = self.passive_index_of(db, passive);
            if index.is_none() {
                // C# compares passives by name, so two Pals sharing an unknown passive
                // pass it on as one.
                unknown_passives.push(passive_key(db, passive).to_owned());
            }
            passives.push(index);
        }
        let mut active_skills = Vec::new();
        let mut has_unlisted_attack = false;
        for attack in &pal.attacks {
            match self.attack_index_of(db, attack) {
                Some(a) => active_skills.push(a),
                // An unlisted attack C# can't pass on counts as a "no-op" attack; "any
                // attack" can be passed on.
                None => has_unlisted_attack |= !matches!(attack, AttackRef::Random),
            }
        }
        Ok(OwnedPal {
            pal: self.pal_index(pal.pal),
            gender: gender(pal.gender)?,
            passives,
            active_skills,
            has_unlisted_attack,
            location: pal.location,
            owner: pal.owner.clone().unwrap_or_default(),
            unknown_passives,
            level: u32::try_from(pal.level).unwrap_or(0),
            iv_hp: pal.iv_hp,
            iv_attack: pal.iv_attack,
            iv_defense: pal.iv_defense,
        })
    }

    /// C# `RustGameData.IndexOf(PassiveSkill)`: by internal name.
    fn passive_index_of(&self, db: &data::GameData, passive: &PassiveRef) -> Option<u32> {
        self.names
            .passive_index
            .get(passive_key(db, passive))
            .copied()
    }

    fn attack_index_of(&self, db: &data::GameData, attack: &AttackRef) -> Option<u32> {
        self.names.attack_index.get(attack_key(db, attack)).copied()
    }
}

impl From<data::Gender> for protocol::Gender {
    /// [`data::Gender::None`] becomes a wildcard; requests refuse it before this is used.
    fn from(gender: data::Gender) -> Self {
        match gender {
            data::Gender::Male => Gender::Male,
            data::Gender::Female => Gender::Female,
            data::Gender::OppositeWildcard => Gender::OppositeWildcard,
            data::Gender::Wildcard | data::Gender::None => Gender::Wildcard,
        }
    }
}

/// C# `ProtocolNames.Gender`, which refuses a Pal saved without a gender.
fn gender(gender: data::Gender) -> Result<Gender, String> {
    match gender {
        data::Gender::None => Err("A Pal or target has no gender set.".to_owned()),
        other => Ok(other.into()),
    }
}

fn data_gender(gender: Gender) -> data::Gender {
    match gender {
        Gender::Male => data::Gender::Male,
        Gender::Female => data::Gender::Female,
        Gender::Wildcard => data::Gender::Wildcard,
        Gender::OppositeWildcard => data::Gender::OppositeWildcard,
    }
}

/// A result node's gender, where "left out" means either gender.
fn maybe_gender(gender: Option<Gender>) -> data::Gender {
    gender.map_or(data::Gender::Wildcard, data_gender)
}

fn egg_size(size: data::EggSize) -> EggSize {
    match size {
        data::EggSize::None => EggSize::None,
        data::EggSize::Normal => EggSize::Normal,
        data::EggSize::Large => EggSize::Large,
        data::EggSize::Huge => EggSize::Huge,
    }
}

/// C# `BreedingSolverSettings.MaxThreads`: 0 or less is every core, else at most that.
fn threads(max_threads: i32) -> i32 {
    let cores = std::thread::available_parallelism()
        .map_or(1, |n| i32::try_from(n.get()).unwrap_or(i32::MAX));
    if max_threads <= 0 {
        cores
    } else {
        max_threads.clamp(1, cores)
    }
}

/// The internal name C# compares passives by. "Any passive" has one too, but C# never
/// counts two of those as the same.
fn passive_key<'a>(db: &'a data::GameData, passive: &'a PassiveRef) -> &'a str {
    match passive {
        PassiveRef::Known(i) => &db.passive(*i).internal_name,
        PassiveRef::Random => RANDOM_INTERNAL_NAME,
        PassiveRef::Unrecognized(name) => name,
    }
}

fn attack_key<'a>(db: &'a data::GameData, attack: &'a AttackRef) -> &'a str {
    match attack {
        AttackRef::Known(i) => &db.attack(*i).internal_name,
        AttackRef::Random => RANDOM_INTERNAL_NAME,
        AttackRef::Unrecognized(name) => name,
    }
}

/// C# `Equals` for passives and attacks: same internal name, except that each "any" is
/// only equal to itself (C# compares those by reference).
fn same(a: &str, b: &str) -> bool {
    a == b && a != RANDOM_INTERNAL_NAME
}

/// C# `Distinct`: the first of each, in order.
fn distinct<T: Clone>(items: &[T], key: impl Fn(&T) -> String) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for item in items {
        if !out.iter().any(|kept| same(&key(kept), &key(item))) {
            out.push(item.clone());
        }
    }
    out
}

fn passive_data(db: &data::GameData, passive: &PassiveRef) -> PassiveData {
    match passive {
        PassiveRef::Known(i) => {
            let p = db.passive(*i);
            PassiveData {
                internal_name: p.internal_name.clone(),
                name: p.name.clone(),
                supports_surgery: p.supports_surgery,
                surgery_cost: p.surgery_cost,
                effects: p
                    .tracked_effects
                    .iter()
                    .map(|e| e.internal_name.clone())
                    .collect(),
            }
        }
        // C# placeholders: no surgery, no effects.
        other => PassiveData {
            internal_name: passive_key(db, other).to_owned(),
            name: db.passive_ref_name(other),
            supports_surgery: false,
            surgery_cost: 0,
            effects: Vec::new(),
        },
    }
}

fn attack_data(db: &data::GameData, attack: &AttackRef) -> AttackData {
    AttackData {
        internal_name: attack_key(db, attack).to_owned(),
        name: db.attack_ref_name(attack),
        can_inherit: match attack {
            AttackRef::Known(i) => db.attack(*i).can_inherit,
            // C# RandomActiveSkill can be inherited; an unrecognized one can't.
            AttackRef::Random => true,
            AttackRef::Unrecognized(_) => false,
        },
    }
}

trait FromIndex {
    fn from_u32(i: u32) -> Self;
}

impl FromIndex for PalIdx {
    fn from_u32(i: u32) -> Self {
        PalIdx(i)
    }
}

impl FromIndex for PassiveIdx {
    fn from_u32(i: u32) -> Self {
        PassiveIdx(i)
    }
}

impl FromIndex for AttackIdx {
    fn from_u32(i: u32) -> Self {
        AttackIdx(i)
    }
}

fn idx<T: FromIndex>(i: usize) -> T {
    T::from_u32(to_u32(i))
}

fn to_u32(i: usize) -> u32 {
    u32::try_from(i).expect("fewer than 4 billion entries")
}
