//! The Pals a search starts from: C# `InitialPalBuilder.Build`.
//!
//! - Owned Pals that can reach the target within the step limit and don't carry too
//!   many unwanted passives.
//! - Level-up training variants for Pals that learn a wanted attack by leveling.
//! - Look-alike owned Pals merged: per (state, gender) the "best" copy is kept, by
//!   fewest passives, handiest location, highest IV total, least training.
//! - A male and female with the same state become one "either gender" pair.
//! - Wild catches of allowed species nobody owns, with 0..N random passives,
//!   within the effort limit.
//!
//! Output order follows C# (LINQ `GroupBy` keeps first-appearance order, `OrderBy` is stable).

use std::collections::{HashMap, HashSet};

use crate::effort;
use crate::game_data::GameData;
use crate::mechanics::MAX_PASSIVES;
use crate::protocol::{Gender, OwnedPal, SolveRequest};
use crate::ticks::Ticks;

/// C# `AttackProfile`: which exact sets of wanted attacks (bit N = mask N) are possible,
/// and whether the Pal has a non-inheritable ("no-op") attack. All zero = attacks not tracked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AttackProfile {
    pub masks: u64,
    pub noop: bool,
}

impl AttackProfile {
    /// Attacks aren't part of this search.
    pub const INACTIVE: AttackProfile = AttackProfile {
        masks: 0,
        noop: false,
    };

    pub fn single(noop: bool, mask: u8) -> Self {
        AttackProfile {
            masks: 1u64 << mask,
            noop,
        }
    }

    /// The masks in ascending order (C# `AttackProfile.Masks`).
    pub fn mask_list(&self) -> Vec<u8> {
        (0..64u8)
            .filter(|m| self.masks & (1u64 << m) != 0)
            .collect()
    }
}

/// C# `IV_Value`. A random IV is (false, -1, -1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IvValue {
    pub relevant: bool,
    pub min: i32,
    pub max: i32,
}

impl IvValue {
    pub const RANDOM: IvValue = IvValue {
        relevant: false,
        min: -1,
        max: -1,
    };

    /// An owned Pal's exact IV; relevant when the target asks for at least `minimum`.
    fn owned(minimum: i32, value: i32) -> Self {
        IvValue {
            relevant: minimum != 0 && value >= minimum,
            min: value,
            max: value,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IvSet {
    pub hp: IvValue,
    pub attack: IvValue,
    pub defense: IvValue,
}

impl IvSet {
    pub const RANDOM: IvSet = IvSet {
        hp: IvValue::RANDOM,
        attack: IvValue::RANDOM,
        defense: IvValue::RANDOM,
    };

    /// Bits: 1 HP, 2 ATK, 4 DEF (C# `RelevantIVKey`).
    pub fn relevance(&self) -> u8 {
        u8::from(self.hp.relevant)
            | u8::from(self.attack.relevant) << 1
            | u8::from(self.defense.relevant) << 2
    }
}

/// Train from one level to another to learn the wanted attacks (C# `LevelRequirements`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Training {
    pub from: u32,
    pub to: u32,
}

/// One owned Pal as a search input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedCandidate {
    /// Index into the request's `ownedPals`.
    pub owned: usize,
    pub pal: u32,
    pub gender: Gender,
    /// Its passives with unwanted ones turned into `None` ("random"), C# `ToDedicatedPassives`.
    pub effective_passives: Vec<Option<u32>>,
    pub ivs: IvSet,
    pub attacks: AttackProfile,
    pub training: Option<Training>,
}

/// A wild Pal to catch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WildCandidate {
    pub pal: u32,
    /// Passives every wild one has.
    pub guaranteed: Vec<u32>,
    /// Extra random passives accepted on the catch.
    pub num_random: usize,
    pub attacks: AttackProfile,
    pub training: Option<Training>,
    /// Time to catch one with at most `num_random` random passives.
    pub effort: Ticks,
}

impl WildCandidate {
    /// Guaranteed passives, then one `None` per random passive (C# `EffectivePassives`).
    pub fn effective_passives(&self) -> Vec<Option<u32>> {
        self.guaranteed
            .iter()
            .map(|&p| Some(p))
            .chain(std::iter::repeat_n(None, self.num_random))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Candidate {
    Owned(OwnedCandidate),
    /// A male and a female with the same wanted passives, IVs, and attacks: either gender.
    Composite {
        male: OwnedCandidate,
        female: OwnedCandidate,
    },
    Wild(WildCandidate),
}

/// A pair's passives: whichever copy has more effective passives, the female on a tie
/// (C# `CompositeOwnedPalReference`).
pub fn composite_passives(male: &OwnedCandidate, female: &OwnedCandidate) -> Vec<Option<u32>> {
    if male.effective_passives.len() > female.effective_passives.len() {
        male.effective_passives.clone()
    } else {
        female.effective_passives.clone()
    }
}

/// A pair's IVs: each stat merged into a range, or random if either copy's is random.
pub fn composite_ivs(male: &OwnedCandidate, female: &OwnedCandidate) -> IvSet {
    fn merge(a: IvValue, b: IvValue) -> IvValue {
        if a == IvValue::RANDOM || b == IvValue::RANDOM {
            IvValue::RANDOM
        } else if a == b {
            a
        } else {
            IvValue {
                relevant: a.relevant,
                min: a.min.min(b.min),
                max: a.max.max(b.max),
            }
        }
    }
    IvSet {
        hp: merge(male.ivs.hp, female.ivs.hp),
        attack: merge(male.ivs.attack, female.ivs.attack),
        defense: merge(male.ivs.defense, female.ivs.defense),
    }
}

/// Everything the builder needs about the search, resolved once.
struct Context<'a> {
    request: &'a SolveRequest,
    data: &'a GameData,
    desired: HashSet<u32>,
    /// Required attacks in order; bit N of a mask is `required_attacks[N]`.
    required_attacks: Vec<u32>,
}

impl Context<'_> {
    fn has_required_attacks(&self) -> bool {
        !self.required_attacks.is_empty()
    }

    /// C# `AttackTargetContext.MaskOf`.
    fn mask_of(&self, attacks: impl IntoIterator<Item = u32>) -> u8 {
        let mut mask = 0u8;
        for attack in attacks {
            if let Some(i) = self.required_attacks.iter().position(|&a| a == attack) {
                mask |= 1 << i;
            }
        }
        mask
    }

    fn can_inherit(&self, attack: u32) -> bool {
        self.data.attacks[attack as usize].can_inherit
    }

    fn within_breeding_steps(&self, pal: u32) -> bool {
        self.data.min_breeding_steps[pal as usize][self.request.target.pal as usize]
            <= self.request.settings.max_breeding_steps
    }
}

/// C# `InitialPalBuilder.Build`. `Err` where C# would throw.
pub fn build(request: &SolveRequest, data: &GameData) -> Result<Vec<Candidate>, String> {
    let target = &request.target;
    let mut required_attacks = Vec::new();
    for &a in &target.required_attacks {
        if !required_attacks.contains(&a) {
            required_attacks.push(a);
        }
    }
    let ctx = Context {
        request,
        data,
        desired: target
            .required_passives
            .iter()
            .chain(&target.optional_passives)
            .copied()
            .collect(),
        required_attacks,
    };

    let mut result = owned_candidates(&ctx)?;
    if request.settings.max_wild_pals > 0 {
        wild_candidates(&ctx, &mut result)?;
    }
    Ok(result)
}

/// One owned Pal with no training (also what a 0-step search result is).
pub fn owned_candidate(request: &SolveRequest, data: &GameData, index: usize) -> OwnedCandidate {
    let target = &request.target;
    let desired: HashSet<u32> = target
        .required_passives
        .iter()
        .chain(&target.optional_passives)
        .copied()
        .collect();
    let mut required_attacks = Vec::new();
    for &a in &target.required_attacks {
        if !required_attacks.contains(&a) {
            required_attacks.push(a);
        }
    }
    let ctx = Context {
        request,
        data,
        desired,
        required_attacks,
    };
    base_owned(&ctx, index, &request.owned_pals[index])
}

fn base_owned(ctx: &Context, index: usize, pal: &OwnedPal) -> OwnedCandidate {
    let target = &ctx.request.target;
    let attacks = if ctx.has_required_attacks() {
        // C# `PalInstance.AvailableActiveSkills`: learned plus learned-by-level.
        let leveling = &ctx.data.pals[pal.pal as usize].attack_leveling;
        let mut learned: Vec<u32> = pal.active_skills.clone();
        for &(attack, level) in leveling {
            if level <= pal.level && !learned.contains(&attack) {
                learned.push(attack);
            }
        }
        let noop = pal.has_unlisted_attack || learned.iter().any(|&a| !ctx.can_inherit(a));
        AttackProfile::single(noop, ctx.mask_of(learned))
    } else {
        AttackProfile::INACTIVE
    };

    OwnedCandidate {
        owned: index,
        pal: pal.pal,
        gender: pal.gender,
        effective_passives: pal
            .passives
            .iter()
            .map(|p| p.filter(|p| ctx.desired.contains(p)))
            .collect(),
        ivs: IvSet {
            hp: IvValue::owned(target.iv_hp, pal.iv_hp),
            attack: IvValue::owned(target.iv_attack, pal.iv_attack),
            defense: IvValue::owned(target.iv_defense, pal.iv_defense),
        },
        attacks,
        training: None,
    }
}

/// C# `p.PassiveSkills.Except(desired).Count()`: distinct unwanted passives; each unknown one counts.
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

/// C# `InitialOwnedState`: what makes two owned Pals interchangeable (gender aside).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OwnedState {
    pal: u32,
    /// Wanted passives the Pal actually has, sorted (C# `PassiveSetKey`).
    passives: Vec<u32>,
    ivs: u8,
    attacks: AttackProfile,
    requires_training: bool,
}

fn state_of(c: &OwnedCandidate) -> OwnedState {
    let mut passives: Vec<u32> = c.effective_passives.iter().flatten().copied().collect();
    passives.sort_unstable();
    passives.dedup();
    OwnedState {
        pal: c.pal,
        passives,
        ivs: c.ivs.relevance(),
        attacks: c.attacks,
        requires_training: c.training.is_some(),
    }
}

/// C# `PreferredLocationPruning.LocationOrderingOf`: lower is handier.
fn location_order(location: crate::protocol::Location) -> i64 {
    use crate::protocol::Location::*;
    match location {
        Palbox => 0,
        DimensionalPalStorage => 1,
        Base | ViewingCage => 100,
        PlayerParty => 10_000,
        GlobalPalStorage => 1_000_000,
        Custom => 100_000_000,
    }
}

fn owned_candidates(ctx: &Context) -> Result<Vec<Candidate>, String> {
    let settings = &ctx.request.settings;

    // Every allowed owned Pal, each followed by its training variants.
    let mut all = Vec::new();
    for (index, pal) in ctx.request.owned_pals.iter().enumerate() {
        if !ctx.within_breeding_steps(pal.pal)
            || irrelevant_passive_count(pal, &ctx.desired) > settings.max_input_irrelevant_passives
        {
            continue;
        }
        let base = base_owned(ctx, index, pal);
        let variants = training_variants(ctx, pal.level, pal.pal, base.attacks);
        all.push(base.clone());
        for (attacks, training) in variants {
            all.push(OwnedCandidate {
                attacks,
                training: Some(training),
                ..base.clone()
            });
        }
    }

    // Keep the best copy per (state, gender), in first-appearance order.
    let mut groups: Vec<((OwnedState, Gender), Vec<OwnedCandidate>)> = Vec::new();
    let mut group_index: HashMap<(OwnedState, Gender), usize> = HashMap::new();
    for c in all {
        let key = (state_of(&c), c.gender);
        match group_index.get(&key) {
            Some(&i) => groups[i].1.push(c),
            None => {
                group_index.insert(key.clone(), groups.len());
                groups.push((key, vec![c]));
            }
        }
    }
    let best: Vec<OwnedCandidate> = groups
        .into_iter()
        .map(|(_, members)| {
            // `min_by_key` keeps the first of equal keys, like a stable OrderBy(..).First().
            members
                .into_iter()
                .min_by_key(|c| {
                    let pal = &ctx.request.owned_pals[c.owned];
                    let iv_sum =
                        i64::from(pal.iv_hp) + i64::from(pal.iv_attack) + i64::from(pal.iv_defense);
                    let trained = c
                        .training
                        .map_or(0, |t| i64::from(t.to) - i64::from(t.from));
                    (
                        pal.passives.len(),
                        location_order(pal.location),
                        -iv_sum,
                        trained,
                    )
                })
                .expect("groups are never empty")
        })
        .collect();

    // Pair the genders of each state.
    let mut by_state: Vec<(OwnedState, Vec<OwnedCandidate>)> = Vec::new();
    let mut state_index: HashMap<OwnedState, usize> = HashMap::new();
    for c in best {
        let key = state_of(&c);
        match state_index.get(&key) {
            Some(&i) => by_state[i].1.push(c),
            None => {
                state_index.insert(key.clone(), by_state.len());
                by_state.push((key, vec![c]));
            }
        }
    }

    let mut result = Vec::new();
    for (_, group) in by_state {
        combine_genders(group, &mut result)?;
    }
    Ok(result)
}

/// C# `CombineGenders`.
fn combine_genders(group: Vec<OwnedCandidate>, out: &mut Vec<Candidate>) -> Result<(), String> {
    if group.len() == 1 || group.iter().any(|c| c.training.is_some()) {
        out.extend(group.into_iter().map(Candidate::Owned));
        return Ok(());
    }
    let single = |gender: Gender| -> Result<OwnedCandidate, String> {
        let mut matching = group.iter().filter(|c| c.gender == gender);
        match (matching.next(), matching.next()) {
            (Some(c), None) => Ok(c.clone()),
            _ => Err("Owned Pals with an unexpected gender mix can't be paired.".to_owned()),
        }
    };
    if group.len() != 2 {
        return Err("Owned Pals with an unexpected gender mix can't be paired.".to_owned());
    }
    let male = single(Gender::Male)?;
    let female = single(Gender::Female)?;

    if male.attacks != female.attacks {
        out.push(Candidate::Owned(male));
        out.push(Candidate::Owned(female));
        return Ok(());
    }

    // Same multiset of effective passive names (C# EffectivePassivesHash).
    let mut male_passives = male.effective_passives.clone();
    let mut female_passives = female.effective_passives.clone();
    male_passives.sort_unstable();
    female_passives.sort_unstable();
    let same_passives = male_passives == female_passives;

    if same_passives {
        out.push(Candidate::Composite { male, female });
    } else {
        out.push(Candidate::Owned(male.clone()));
        out.push(Candidate::Owned(female.clone()));
        out.push(Candidate::Composite { male, female });
    }
    Ok(())
}

/// C# `TrainingVariants` (without the untrained original): each level that adds a
/// wanted attack, with the attack profile after training to it.
fn training_variants(
    ctx: &Context,
    initial_level: u32,
    pal: u32,
    profile: AttackProfile,
) -> Vec<(AttackProfile, Training)> {
    let settings = &ctx.request.settings;
    if !ctx.has_required_attacks() || !settings.train_pals {
        return Vec::new();
    }
    let schedule = &ctx.data.pals[pal as usize].attack_leveling;
    let initial_mask = profile.mask_list().first().copied().unwrap_or(0);

    let mut levels: Vec<u32> = schedule
        .iter()
        .filter(|&&(attack, level)| {
            level > initial_level && ctx.mask_of([attack]) & !initial_mask != 0
        })
        .map(|&(_, level)| level)
        .collect();
    levels.sort_unstable();
    levels.dedup();

    let mut previous = initial_mask;
    let mut variants = Vec::new();
    for final_level in levels {
        let gained: Vec<u32> = schedule
            .iter()
            .filter(|&&(_, level)| level > initial_level && level <= final_level)
            .map(|&(attack, _)| attack)
            .collect();
        let mask = initial_mask | ctx.mask_of(gained.iter().copied());
        if mask == previous {
            continue;
        }
        previous = mask;
        let noop = profile.noop || gained.iter().any(|&a| !ctx.can_inherit(a));
        variants.push((
            AttackProfile::single(noop, mask),
            Training {
                from: initial_level,
                to: final_level,
            },
        ));
    }
    variants
}

fn wild_candidates(ctx: &Context, out: &mut Vec<Candidate>) -> Result<(), String> {
    let request = ctx.request;
    let settings = &request.settings;
    let owned_species: HashSet<u32> = request.owned_pals.iter().map(|p| p.pal).collect();
    let max_effort = Ticks(settings.max_effort_ticks);

    for &pal in &settings.allowed_wild_pals {
        if owned_species.contains(&pal)
            || pal == request.target.pal
            || !ctx.within_breeding_steps(pal)
        {
            continue;
        }
        let data = &ctx.data.pals[pal as usize];
        let guaranteed = data.guaranteed_passives.clone();
        let mut distinct_irrelevant = HashSet::new();
        for &p in &guaranteed {
            if !ctx.desired.contains(&p) {
                distinct_irrelevant.insert(p);
            }
        }
        // Keep the base candidate even when its guaranteed passives exceed the limit.
        let budget = (settings.max_input_irrelevant_passives - distinct_irrelevant.len() as i32)
            .max(0) as usize;
        let free_slots = MAX_PASSIVES.checked_sub(guaranteed.len()).ok_or_else(|| {
            format!(
                "{} has more guaranteed passives than a Pal can hold.",
                data.name
            )
        })?;
        let max_random = budget.min(free_slots);

        let attacks = if ctx.has_required_attacks() {
            // C# `Pal.WildActiveSkills`: up to the lowest wild level, or the level-1 attacks.
            let wild: Vec<u32> = match data.min_wild_level {
                Some(min) => data
                    .attack_leveling
                    .iter()
                    .filter(|&&(_, l)| l <= min)
                    .map(|&(a, _)| a)
                    .collect(),
                None => data
                    .attack_leveling
                    .iter()
                    .filter(|&&(_, l)| l == 1)
                    .map(|&(a, _)| a)
                    .collect(),
            };
            AttackProfile::single(
                wild.iter().any(|&a| !ctx.can_inherit(a)),
                ctx.mask_of(wild.iter().copied()),
            )
        } else {
            AttackProfile::INACTIVE
        };

        for num_random in 0..=max_random {
            let effort = effort::wild_effort(
                ctx.data.mechanics(),
                data.price,
                data.is_variant,
                num_random,
                guaranteed.len() + num_random,
            );
            // Training variants keep the catch's effort, so one check covers them all.
            if effort > max_effort {
                continue;
            }
            let base = WildCandidate {
                pal,
                guaranteed: guaranteed.clone(),
                num_random,
                attacks,
                training: None,
                effort,
            };
            let initial_level = data.min_wild_level.unwrap_or(1);
            let variants = training_variants(ctx, initial_level, pal, attacks);
            out.push(Candidate::Wild(base.clone()));
            for (attacks, training) in variants {
                out.push(Candidate::Wild(WildCandidate {
                    attacks,
                    training: Some(training),
                    ..base.clone()
                }));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::tests::sample_json;
    use crate::solve::tests::{ANY_ANUBIS, owned, request};

    // The full rules are checked against C# in StartCandidatesParityTests; these cover the basics.

    fn data() -> GameData {
        GameData::from_json(&sample_json()).unwrap()
    }

    fn list(owned_pals: &[String]) -> Vec<Candidate> {
        let req = request(1, ANY_ANUBIS, &format!("[{}]", owned_pals.join(",")));
        build(&req, &data()).unwrap()
    }

    #[test]
    fn male_and_female_alike_become_a_pair() {
        let result = list(&[
            owned(1, "male", "[]", 1, (0, 0, 0)),
            owned(1, "female", "[]", 1, (0, 0, 0)),
        ]);
        assert_eq!(result.len(), 1);
        assert!(
            matches!(&result[0], Candidate::Composite { male, female } if male.owned == 0 && female.owned == 1)
        );
    }

    #[test]
    fn pair_with_different_unwanted_slots_keeps_both_copies_too() {
        // Swift isn't wanted, so both have the same useful passives (none) but different slots.
        let result = list(&[
            owned(1, "male", "[0]", 1, (0, 0, 0)),
            owned(1, "female", "[]", 1, (0, 0, 0)),
        ]);
        assert_eq!(result.len(), 3);
        assert!(matches!(&result[0], Candidate::Owned(c) if c.owned == 0));
        assert!(matches!(&result[1], Candidate::Owned(c) if c.owned == 1));
        assert!(matches!(&result[2], Candidate::Composite { .. }));
    }

    #[test]
    fn look_alikes_keep_the_one_with_fewer_passives() {
        let result = list(&[
            owned(1, "male", "[0,1]", 1, (0, 0, 0)),
            owned(1, "male", "[]", 1, (0, 0, 0)),
        ]);
        assert_eq!(result.len(), 1);
        assert!(matches!(&result[0], Candidate::Owned(c) if c.owned == 1));
    }

    #[test]
    fn too_many_unwanted_passives_or_too_far_are_left_out() {
        let mut req = request(
            1,
            ANY_ANUBIS,
            &format!("[{}]", owned(1, "male", "[0,1,2]", 1, (0, 0, 0))),
        );
        assert!(build(&req, &data()).unwrap().is_empty());
        req.settings.max_input_irrelevant_passives = 3;
        assert_eq!(build(&req, &data()).unwrap().len(), 1);
        req.settings.max_breeding_steps = 0;
        assert!(build(&req, &data()).unwrap().is_empty());
    }

    #[test]
    fn wild_pals_skip_owned_species_and_respect_the_passive_budget() {
        let mut req = request(
            1,
            ANY_ANUBIS,
            &format!("[{}]", owned(1, "male", "[]", 1, (0, 0, 0))),
        );
        req.settings.max_wild_pals = 1;
        req.settings.allowed_wild_pals = vec![0, 1, 2];
        let result = build(&req, &data()).unwrap();
        // Lamball is owned and Anubis is the target; Chikipi's guaranteed Lucky uses one of the
        // two unwanted slots, leaving 0 or 1 random passives.
        let wild: Vec<_> = result
            .iter()
            .filter_map(|c| match c {
                Candidate::Wild(w) => Some((w.pal, w.num_random)),
                _ => None,
            })
            .collect();
        assert_eq!(wild, vec![(2, 0), (2, 1)]);
    }

    #[test]
    fn training_adds_a_variant_that_learns_the_wanted_attack() {
        let target = ANY_ANUBIS.replace(r#""requiredAttacks":[]"#, r#""requiredAttacks":[1]"#);
        let req = request(
            1,
            &target,
            &format!("[{}]", owned(0, "male", "[]", 10, (0, 0, 0))),
        );
        let result = build(&req, &data()).unwrap();
        assert_eq!(result.len(), 2);
        assert!(
            matches!(&result[0], Candidate::Owned(c) if c.training.is_none() && c.attacks == AttackProfile::single(false, 0))
        );
        // Signature (learned at 30) can't be inherited, so the trained copy has a no-op attack.
        assert!(matches!(&result[1], Candidate::Owned(c)
            if c.training == Some(Training { from: 10, to: 30 }) && c.attacks == AttackProfile::single(true, 1)));
    }
}
