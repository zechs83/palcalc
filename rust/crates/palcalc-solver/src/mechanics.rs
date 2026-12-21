//! Palworld's inheritance odds: C# `PalCalc.Model.BreedingMechanics`.
//!
//! Float math follows C# exactly: `float` (f32) arithmetic in the same order, and LINQ
//! `Sum` over floats accumulates in `double` before converting back to `float`.

use serde::Deserialize;

/// C# `GameConstants.MaxTotalPassives`.
pub const MAX_PASSIVES: usize = 4;

/// The raw weights, as stored in the game database.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MechanicsData {
    /// Weights for the three IV-inheritance branches.
    pub iv_inheritance_weights: Vec<i32>,
    /// (number of passives inherited from the parents, weight).
    pub passive_inheritance_weights: Vec<(i32, i32)>,
    /// (number of random passives added, weight).
    pub passive_random_weights: Vec<(i32, i32)>,
}

/// Odds derived once from [`MechanicsData`].
#[derive(Debug, Clone)]
pub struct Mechanics {
    /// Chance of inheriting exactly N passives from the parents (N = 0..=4).
    pub passive_probability_direct: [f32; MAX_PASSIVES + 1],
    /// Chance of exactly N random passives being added (N = 0..=4).
    pub passive_random_added_probability: [f32; MAX_PASSIVES + 1],
    /// Chance a wild Pal has at most N random passives (N = 0..=4).
    pub passives_wild_at_most_n: [f32; MAX_PASSIVES + 1],
    /// Chance of inheriting at least N passives (index 0 unused, like C#'s 1..=4 keys).
    pub passive_probability_at_least_n: [f32; MAX_PASSIVES + 1],
    /// Chance of at least N random passives (N = 0..=4).
    pub passive_random_added_at_least_n: [f32; MAX_PASSIVES + 1],
    /// See [`Mechanics::probability_of_inheriting_desired_ivs`]. Bit 0 HP, bit 1 ATK, bit 2 DEF.
    iv_desired_probabilities: [f32; 8],
}

impl Mechanics {
    pub fn new(data: &MechanicsData) -> Result<Self, String> {
        if data.iv_inheritance_weights.len() != 3 {
            return Err(format!(
                "The game data needs 3 IV inheritance weights, but has {}.",
                data.iv_inheritance_weights.len()
            ));
        }

        let passive_probability_direct = norm_from_weights(&data.passive_inheritance_weights);
        let passive_random_added_probability = norm_from_weights(&data.passive_random_weights);

        // C# hard-codes these (native PassiveSkillAppendNumWeights [10, 76, 10, 3, 1]).
        let passives_wild_at_most_n = [0.10, 0.86, 0.96, 0.99, 1.0];

        let mut passive_probability_at_least_n = [0.0; MAX_PASSIVES + 1];
        for (count, slot) in passive_probability_at_least_n
            .iter_mut()
            .enumerate()
            .skip(1)
        {
            *slot = sum_f32(&passive_probability_direct[count..]);
        }
        let mut passive_random_added_at_least_n = [0.0; MAX_PASSIVES + 1];
        for (count, slot) in passive_random_added_at_least_n.iter_mut().enumerate() {
            *slot = sum_f32(&passive_random_added_probability[count..]);
        }

        Ok(Mechanics {
            passive_probability_direct,
            passive_random_added_probability,
            passives_wild_at_most_n,
            passive_probability_at_least_n,
            passive_random_added_at_least_n,
            iv_desired_probabilities: desired_iv_probabilities(&data.iv_inheritance_weights),
        })
    }

    /// Chance the stats taken from the parents include every requested stat
    /// (C# `ProbabilityOfInheritingDesiredIVs`).
    pub fn probability_of_inheriting_desired_ivs(
        &self,
        hp: bool,
        attack: bool,
        defense: bool,
    ) -> f32 {
        self.iv_desired_probabilities
            [usize::from(hp) | usize::from(attack) << 1 | usize::from(defense) << 2]
    }
}

/// C# `NormFromWeights(0, 4, weights)`: weight / total, 0 for missing keys.
fn norm_from_weights(weights: &[(i32, i32)]) -> [f32; MAX_PASSIVES + 1] {
    let total: i32 = weights.iter().map(|&(_, w)| w).fold(0, i32::wrapping_add);
    let mut result = [0.0; MAX_PASSIVES + 1];
    for (key, slot) in result.iter_mut().enumerate() {
        // Dictionary semantics: a repeated key would have failed in C#; the first wins here.
        if let Some(&(_, w)) = weights.iter().find(|&&(k, _)| k as usize == key && k >= 0) {
            *slot = w as f32 / total as f32;
        }
    }
    result
}

/// LINQ `Sum` with a float selector: adds in `double`, returns `float`.
fn sum_f32(values: &[f32]) -> f32 {
    values.iter().map(|&v| f64::from(v)).sum::<f64>() as f32
}

/// C# `BuildDesiredIVProbabilities`. The game picks one of three branches by weight:
/// one random stat; one of {all, HP+DEF, HP+ATK}; or all three.
fn desired_iv_probabilities(weights: &[i32]) -> [f32; 8] {
    const HP: usize = 1;
    const ATTACK: usize = 2;
    const DEFENSE: usize = 4;
    let branches: [&[usize]; 3] = [
        &[HP, ATTACK, DEFENSE],
        &[HP | ATTACK | DEFENSE, HP | DEFENSE, HP | ATTACK],
        &[HP | ATTACK | DEFENSE],
    ];
    let total: i32 = weights.iter().fold(0, |a, &w| a.wrapping_add(w));

    let mut result = [0.0f32; 8];
    // No requested stats: always a "success".
    result[0] = 1.0;
    for (outcome, slot) in result.iter_mut().enumerate().skip(1) {
        for (branch, sets) in branches.iter().enumerate() {
            let branch_probability = weights[branch] as f32 / total as f32;
            let matching = sets.iter().filter(|&&set| set & outcome == outcome).count();
            // Same order as C#: (p * count) / length, each step in float.
            *slot += branch_probability * matching as f32 / sets.len() as f32;
        }
    }
    result
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample() -> MechanicsData {
        MechanicsData {
            iv_inheritance_weights: vec![50, 40, 10],
            passive_inheritance_weights: vec![(1, 40), (2, 30), (3, 20), (4, 10)],
            passive_random_weights: vec![(0, 40), (1, 30), (2, 20), (3, 10)],
        }
    }

    #[test]
    fn direct_probabilities_sum_to_one() {
        let m = Mechanics::new(&sample()).unwrap();
        assert_eq!(m.passive_probability_direct[0], 0.0);
        assert!((m.passive_probability_direct.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!((m.passive_probability_at_least_n[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn no_requested_ivs_always_succeeds() {
        let m = Mechanics::new(&sample()).unwrap();
        assert_eq!(
            m.probability_of_inheriting_desired_ivs(false, false, false),
            1.0
        );
        let all = m.probability_of_inheriting_desired_ivs(true, true, true);
        let hp = m.probability_of_inheriting_desired_ivs(true, false, false);
        assert!(all < hp);
    }

    #[test]
    fn wrong_weight_count_is_rejected() {
        let mut data = sample();
        data.iv_inheritance_weights.pop();
        assert!(Mechanics::new(&data).is_err());
    }
}
