//! Inheritance odds for one breeding: C# `PalCalc.Solver.Probabilities` (`Passives`,
//! `IVs`, `Attacks`). Float math in the same order as C# so results match bit for bit.

use crate::mechanics::{MAX_PASSIVES, Mechanics};

/// `n` choose `k` from Pascal's triangle, as C# `Passives.Choose` (0 when k > n).
/// i32 with wrapping adds, like the C# table; real inputs are tiny (n <= 8).
pub fn choose(n: usize, k: usize) -> i32 {
    if k > n {
        return 0;
    }
    let mut row = vec![1i32];
    for _ in 0..n {
        let mut next = vec![1i32; row.len() + 1];
        for c in 1..row.len() {
            next[c] = row[c].wrapping_add(row[c - 1]);
        }
        row = next;
    }
    row[k]
}

/// Chance that a child with exactly `num_final` passives has every desired passive,
/// given `parent_count` distinct passives across both parents, `desired_count` of which
/// are wanted. C# `Passives.ProbabilityInheritedTargetPassives`.
pub fn passives(
    mechanics: &Mechanics,
    parent_count: usize,
    desired_count: usize,
    num_final: usize,
) -> f32 {
    let mut total = 0.0f32;
    for inherited in desired_count..=MAX_PASSIVES {
        total += inherited_count_roll(
            mechanics,
            parent_count,
            desired_count,
            num_final,
            inherited,
            mechanics.passive_probability_direct[inherited],
            false,
        );
    }
    total
}

/// The same with an item (Special Cake) forcing `override_count` passives.
/// C# `Passives.ProbabilityInheritedTargetPassivesForOverride`.
pub fn passives_for_override(
    mechanics: &Mechanics,
    parent_count: usize,
    desired_count: usize,
    num_final: usize,
    override_count: usize,
) -> Result<f32, String> {
    if override_count == 0 || override_count > MAX_PASSIVES {
        return Err(format!(
            "A passive override of {override_count} is out of range."
        ));
    }
    if num_final != override_count {
        return Ok(0.0);
    }
    Ok(inherited_count_roll(
        mechanics,
        parent_count,
        desired_count,
        num_final,
        override_count,
        1.0,
        true,
    ))
}

/// C# `ProbabilityForInheritedCountRoll`.
fn inherited_count_roll(
    mechanics: &Mechanics,
    parent_count: usize,
    desired_count: usize,
    num_final: usize,
    num_inherited: usize,
    inherited_count_probability: f32,
    fill_to_target: bool,
) -> f32 {
    // Rolling for more passives than the parents have just inherits all of them.
    let actual_inherited = num_inherited.min(parent_count);
    if actual_inherited < desired_count || actual_inherited > num_final {
        return 0.0;
    }

    let irrelevant_from_parent = actual_inherited - desired_count;
    let irrelevant_from_random = num_final - actual_inherited;

    let got_required = if desired_count == 0 {
        inherited_count_probability
    } else if irrelevant_from_parent == 0 {
        inherited_count_probability / choose(parent_count, desired_count) as f32
    } else {
        let with_irrelevant = choose(parent_count - desired_count, irrelevant_from_parent) as f32;
        let with_any = choose(parent_count, actual_inherited) as f32;
        (with_irrelevant / with_any) * inherited_count_probability
    };

    if fill_to_target {
        return got_required;
    }

    // With a full set of passives no more random ones can be added, so "at least" applies.
    let random = if num_final == MAX_PASSIVES {
        mechanics.passive_random_added_at_least_n[irrelevant_from_random]
    } else {
        mechanics.passive_random_added_probability[irrelevant_from_random]
    };
    got_required * random
}

/// Which of a parent's IVs are being bred for (C# `IV_Value.IsRelevant` for HP, ATK, DEF).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelevantIvs {
    pub hp: bool,
    pub attack: bool,
    pub defense: bool,
}

/// Chance of inheriting every wanted IV from parents `a` and `b`.
/// C# `IVs.ProbabilityInheritedTargetIVs`.
pub fn ivs(mechanics: &Mechanics, a: RelevantIvs, b: RelevantIvs) -> f32 {
    let hp = u8::from(a.hp) + u8::from(b.hp);
    let attack = u8::from(a.attack) + u8::from(b.attack);
    let defense = u8::from(a.defense) + u8::from(b.defense);

    let mut result =
        mechanics.probability_of_inheriting_desired_ivs(hp > 0, attack > 0, defense > 0);
    // A stat only one parent has must also come from that parent: a 50/50.
    for count in [hp, attack, defense] {
        if count == 1 {
            result *= 0.5;
        }
    }
    result
}

/// Chance a child inherits a wanted attack when each parent has one attack equipped.
/// C# `Attacks.ProbabilityInheritedTargetAttack`.
pub fn attack(
    parent1_has_target: bool,
    parent2_has_target: bool,
    parent1_has_noop: bool,
    parent2_has_noop: bool,
) -> f32 {
    if !parent1_has_target && !parent2_has_target {
        return 0.0;
    }
    // A non-inheritable ("no-op") attack drops out, so the other parent's attack is certain.
    if (parent1_has_target && parent2_has_target)
        || (parent1_has_target && parent2_has_noop)
        || (parent2_has_target && parent1_has_noop)
    {
        1.0
    } else {
        0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mechanics::tests::sample;

    #[test]
    fn choose_matches_pascal() {
        assert_eq!(choose(0, 0), 1);
        assert_eq!(choose(4, 2), 6);
        assert_eq!(choose(8, 3), 56);
        assert_eq!(choose(2, 3), 0);
    }

    #[test]
    fn passive_odds_are_probabilities() {
        let m = Mechanics::new(&sample()).unwrap();
        for parents in 0..=8 {
            for desired in 0..=parents.min(4) {
                let total: f32 = (0..=4).map(|n| passives(&m, parents, desired, n)).sum();
                assert!(
                    (0.0..=1.0001).contains(&total),
                    "{parents} {desired} {total}"
                );
            }
        }
    }

    #[test]
    fn override_must_be_in_range() {
        let m = Mechanics::new(&sample()).unwrap();
        assert!(passives_for_override(&m, 2, 1, 4, 0).is_err());
        assert_eq!(passives_for_override(&m, 2, 1, 3, 4).unwrap(), 0.0);
    }

    #[test]
    fn iv_odds_halve_for_single_parent_stats() {
        let m = Mechanics::new(&sample()).unwrap();
        let hp = RelevantIvs {
            hp: true,
            ..Default::default()
        };
        let both = ivs(&m, hp, hp);
        let one = ivs(&m, hp, RelevantIvs::default());
        assert_eq!(one, both * 0.5);
    }

    #[test]
    fn attack_odds() {
        assert_eq!(attack(false, false, true, true), 0.0);
        assert_eq!(attack(true, false, false, false), 0.5);
        assert_eq!(attack(true, false, false, true), 1.0);
        assert_eq!(attack(true, true, false, false), 1.0);
    }
}
