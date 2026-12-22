//! Required attacks during a search: C# `AttackTargetContext` and `AttackProfileComposer`.
//!
//! Each required attack is one bit of a mask (bit N = the target's Nth distinct required
//! attack). An [`AttackProfile`] lists which exact masks a Pal can end up with.

use std::sync::OnceLock;

use crate::candidates::AttackProfile;
use crate::game_data::GameData;
use crate::protocol::{SolveRequest, SpecialCakePolicy};

/// C# `PalSpecifier.MaxRequiredAttacks`: masks fit in 6 bits.
pub const MASK_BITS: usize = 6;
const MASK_COUNT: usize = 1 << MASK_BITS;
/// Palworld lets a parent equip three attacks.
const MAX_EQUIPPED: u32 = 3;

/// How a child gets its wanted attacks (C# `AttackInheritanceMode`), in C#'s order.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// None inherited; only the child's own level-1 attacks.
    Baseline,
    /// Ordinary breeding passes on one attack.
    Normal,
    /// A Special Cake passes on every equipped attack.
    InheritAll,
}

/// How a child was bred (C# `BreedingMethod`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Ordinary,
    SpecialCake,
}

impl Method {
    /// C# `BreedingOutcome.Allows`.
    pub fn allows(self, mode: Mode) -> bool {
        match self {
            Method::Ordinary => matches!(mode, Mode::Baseline | Mode::Normal),
            Method::SpecialCake => mode == Mode::InheritAll,
        }
    }

    /// C# `BreedingOutcome.SpecialCakesFor`: one cake per attempt.
    pub fn cakes_for(self, attempts: i32) -> i32 {
        match self {
            Method::Ordinary => 0,
            Method::SpecialCake => attempts,
        }
    }
}

/// C# `AttackTargetContext` for one search.
#[derive(Debug, Default)]
pub struct Targets {
    /// The target's required attacks without repeats; bit N is `required[N]`.
    pub required: Vec<u32>,
    pub full_mask: u8,
    pub inheritable_mask: u8,
    /// Per Pal: its level-1 attacks.
    pub level1: Vec<Vec<u32>>,
    /// Per Pal: the mask of its level-1 attacks.
    pub level1_mask: Vec<u8>,
    /// Per Pal: whether a level-1 attack can't be passed on (only with required attacks).
    pub level1_noop: Vec<bool>,
}

impl Targets {
    pub fn new(request: &SolveRequest, data: &GameData) -> Self {
        let mut required = Vec::new();
        for &a in &request.target.required_attacks {
            if !required.contains(&a) {
                required.push(a);
            }
        }
        let mut t = Targets {
            full_mask: ((1u32 << required.len()) - 1) as u8,
            required,
            ..Targets::default()
        };
        t.inheritable_mask = t.mask_of(
            t.required
                .iter()
                .copied()
                .filter(|&a| data.attacks[a as usize].can_inherit),
        );
        for pal in &data.pals {
            // C# `Pal.Level1ActiveSkills`: attacks learned at exactly level 1, in order.
            let level1: Vec<u32> = pal
                .attack_leveling
                .iter()
                .filter(|&&(_, level)| level == 1)
                .map(|&(a, _)| a)
                .collect();
            t.level1_mask.push(t.mask_of(level1.iter().copied()));
            t.level1_noop.push(
                t.active()
                    && level1
                        .iter()
                        .any(|&a| !data.attacks[a as usize].can_inherit),
            );
            t.level1.push(level1);
        }
        t
    }

    /// Whether the target has required attacks (C# `HasRequiredAttacks`).
    pub fn active(&self) -> bool {
        !self.required.is_empty()
    }

    /// C# `MaskOf`.
    pub fn mask_of(&self, attacks: impl IntoIterator<Item = u32>) -> u8 {
        let mut mask = 0u8;
        for attack in attacks {
            if let Some(i) = self.required.iter().position(|&a| a == attack) {
                mask |= 1 << i;
            }
        }
        mask
    }

    /// The required attacks in a mask, lowest bit first (C# `AttacksForMask`).
    pub fn attacks_of(&self, mask: u8) -> Vec<u32> {
        (0..self.required.len())
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| self.required[i])
            .collect()
    }

    /// C# `AttackProfileComposer.Compose`: which masks a child of these parents can get.
    pub fn compose(
        &self,
        child: u32,
        first: AttackProfile,
        second: AttackProfile,
        method: Method,
        policy: SpecialCakePolicy,
    ) -> AttackProfile {
        if !self.active() {
            return AttackProfile::INACTIVE;
        }
        let innate = self.level1_mask[child as usize];
        let noop = self.level1_noop[child as usize];
        let mut masks = 0u64;
        if first.masks == 0 || second.masks == 0 {
            return AttackProfile { masks, noop };
        }
        match method {
            Method::Ordinary => {
                masks = 1u64 << innate;
                // One attack at most is passed on, from either parent.
                let mut available =
                    (available(first) | available(second)) & self.inheritable_mask & !innate;
                while available != 0 {
                    let bit = available.isolate_lowest_one();
                    available &= available - 1;
                    masks |= 1u64 << (innate | bit);
                }
            }
            Method::SpecialCake if policy != SpecialCakePolicy::Never => {
                for f in bits(first.masks) {
                    for s in bits(second.masks) {
                        let (fm, sm) = (f & self.inheritable_mask, s & self.inheritable_mask);
                        for &loadouts in cake_masks(fm, sm) {
                            let inherited = (loadouts >> 8) as u8 | loadouts as u8;
                            if allows_special_cake(policy, innate, inherited) {
                                masks |= 1u64 << (innate | inherited);
                            }
                        }
                    }
                }
            }
            Method::SpecialCake => {}
        }
        AttackProfile { masks, noop }
    }
}

/// The masks in a profile, lowest first.
pub fn bits(masks: u64) -> impl Iterator<Item = u8> {
    (0..64u8).filter(move |m| masks & (1u64 << m) != 0)
}

/// Every wanted attack in any of a profile's masks.
fn available(profile: AttackProfile) -> u8 {
    bits(profile.masks).fold(0, |acc, m| acc | m)
}

/// C# `AttackProfile.Contains`: some mask has every attack in `required`.
pub fn contains(profile: AttackProfile, required: u8) -> bool {
    bits(profile.masks).any(|m| m & required == required)
}

/// C# `AttackProfileComposer.AllowsSpecialCake`. With "attacks only", a cake is only
/// worth it when two or more wanted attacks need passing on (level-1 ones are free).
pub fn allows_special_cake(policy: SpecialCakePolicy, innate: u8, inherited: u8) -> bool {
    match policy {
        SpecialCakePolicy::Never => false,
        SpecialCakePolicy::AttackInheritanceOnly => (inherited & !innate).count_ones() > 1,
        SpecialCakePolicy::AttacksAndPassives => true,
    }
}

/// C# `AttackProfileComposer.CakeMasksFor`: for two parents' learned masks, the
/// largest sets of wanted attacks a Special Cake can pass on, each as one legal
/// loadout (parent 1 in the high byte, parent 2 in the low byte).
pub fn cake_masks(parent1: u8, parent2: u8) -> &'static [u16] {
    static TABLE: OnceLock<Vec<Vec<u16>>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = Vec::with_capacity(MASK_COUNT * MASK_COUNT);
        for p1 in 0..MASK_COUNT as u8 {
            for p2 in 0..MASK_COUNT as u8 {
                table.push(enumerate_cake_masks(p1, p2));
            }
        }
        table
    });
    &table[(parent1 as usize) << MASK_BITS | parent2 as usize]
}

/// C# `EnumerateCakeMasks`.
fn enumerate_cake_masks(parent1: u8, parent2: u8) -> Vec<u16> {
    let mut out = Vec::new();
    let available = parent1 | parent2;
    for child in 0..MASK_COUNT as u8 {
        if child & !available != 0 || !cake_mask_feasible(parent1, parent2, child) {
            continue;
        }
        let missing = available & !child;
        let maximal = (0..MASK_BITS)
            .map(|i| 1u8 << i)
            .all(|bit| missing & bit == 0 || !cake_mask_feasible(parent1, parent2, child | bit));
        if maximal {
            out.push(cake_loadouts(parent1, parent2, child));
        }
    }
    out
}

/// Attacks only one parent knows must fit that parent's three slots.
fn cake_mask_feasible(parent1: u8, parent2: u8, child: u8) -> bool {
    child.count_ones() <= MASK_BITS as u32
        && (child & !parent2).count_ones() <= MAX_EQUIPPED
        && (child & !parent1).count_ones() <= MAX_EQUIPPED
}

fn cake_loadouts(parent1: u8, parent2: u8, child: u8) -> u16 {
    let mut l1 = child & parent1;
    let mut l2 = child & parent2;
    trim_duplicates(&mut l1, l2);
    trim_duplicates(&mut l2, l1);
    u16::from(l1) << 8 | u16::from(l2)
}

/// Drops attacks the other parent also carries until three are left.
fn trim_duplicates(loadout: &mut u8, other: u8) {
    while loadout.count_ones() > MAX_EQUIPPED {
        let duplicate = *loadout & other;
        *loadout &= !(1u8 << duplicate.trailing_zeros());
    }
}

/// One way a child gets a mask of attacks (C# `AttackCompositionChoice`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    /// The parents' profile masks this choice uses.
    pub parent1_mask: u8,
    pub parent2_mask: u8,
    pub mode: Mode,
    /// The wanted attacks each parent equips and passes on.
    pub parent1_targets: u8,
    pub parent2_targets: u8,
    pub child_mask: u8,
}

impl Choice {
    /// C# `CompareWitnesses`: the order used to pick between equally good choices.
    pub fn order(&self) -> (Mode, u8, u8, u8, u8) {
        (
            self.mode,
            self.parent1_targets,
            self.parent2_targets,
            self.parent1_mask,
            self.parent2_mask,
        )
    }
}

impl Targets {
    /// C# `AttackResultMaterializer.EnumerateChoices`, in its order.
    pub fn choices(
        &self,
        child: u32,
        first: AttackProfile,
        second: AttackProfile,
        method: Method,
        base_probability: f32,
        policy: SpecialCakePolicy,
    ) -> Vec<Choice> {
        let mut out = Vec::new();
        if !self.active() || base_probability <= 0.0 {
            return out;
        }
        let innate = self.level1_mask[child as usize];
        let make = |f: u8, s: u8, mode: Mode, t1: u8, t2: u8, child_mask: u8| {
            if !method.allows(mode)
                || (mode == Mode::InheritAll && !allows_special_cake(policy, innate, t1 | t2))
            {
                return None;
            }
            Some(Choice {
                parent1_mask: f,
                parent2_mask: s,
                mode,
                parent1_targets: t1,
                parent2_targets: t2,
                child_mask,
            })
        };
        for f in bits(first.masks) {
            for s in bits(second.masks) {
                out.extend(make(f, s, Mode::Baseline, 0, 0, innate));

                let (p1, p2) = (f & self.inheritable_mask, s & self.inheritable_mask);
                let mut normal = (p1 | p2) & !innate;
                while normal != 0 {
                    let bit = normal.isolate_lowest_one();
                    normal &= !bit;
                    out.extend(make(
                        f,
                        s,
                        Mode::Normal,
                        if p1 & bit != 0 { bit } else { 0 },
                        if p2 & bit != 0 { bit } else { 0 },
                        innate | bit,
                    ));
                }

                if policy == SpecialCakePolicy::Never || !method.allows(Mode::InheritAll) {
                    continue;
                }
                for &loadouts in cake_masks(p1, p2) {
                    let (l1, l2) = ((loadouts >> 8) as u8, loadouts as u8);
                    out.extend(make(f, s, Mode::InheritAll, l1, l2, innate | l1 | l2));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cake_masks_keep_only_the_largest_legal_sets() {
        // Parent 1 knows attacks 0-3, parent 2 knows none: only three fit one parent.
        let sets = cake_masks(0b1111, 0);
        assert_eq!(sets.len(), 4);
        assert!(
            sets.iter()
                .all(|&l| (l >> 8) as u8 & 0b1111 == (l >> 8) as u8)
        );
        assert!(
            sets.iter()
                .all(|&l| ((l >> 8) as u8).count_ones() == 3 && l as u8 == 0)
        );
        // Shared attacks can come from either parent, so all six fit.
        let all = cake_masks(0b11_1111, 0b11_1111);
        assert_eq!(all.len(), 1);
        let (l1, l2) = ((all[0] >> 8) as u8, all[0] as u8);
        assert_eq!(l1 | l2, 0b11_1111);
        assert!(l1.count_ones() <= 3 && l2.count_ones() <= 3);
    }

    #[test]
    fn attack_only_cakes_need_two_inherited_attacks() {
        let policy = SpecialCakePolicy::AttackInheritanceOnly;
        assert!(!allows_special_cake(policy, 0, 0b01));
        assert!(allows_special_cake(policy, 0, 0b11));
        // A level-1 attack doesn't count.
        assert!(!allows_special_cake(policy, 0b01, 0b11));
        assert!(allows_special_cake(
            SpecialCakePolicy::AttacksAndPassives,
            0,
            0
        ));
        assert!(!allows_special_cake(SpecialCakePolicy::Never, 0, 0b111));
    }
}
