//! How long things take: breeding, incubating, catching, and the extra eggs needed for
//! a particular gender. C# `BredPalReferenceEffort`, `EggSize.IncubationTime`,
//! `BreedingMechanics.TimeToCatch`, `WildPalReference`, and `BredPalReference`.
//! Times are [`Ticks`] so they match C#'s `TimeSpan` exactly.

use serde::Deserialize;

use crate::mechanics::{MAX_PASSIVES, Mechanics};
use crate::protocol::{GameSettings, Gender};
use crate::ticks::Ticks;

/// C# `EggSize`, from a Pal's rarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EggSize {
    /// Can't hatch.
    None,
    Normal,
    Large,
    Huge,
}

/// C# `EggSize.IncubationTime`: the massive-egg time divided by a size factor.
pub fn incubation_time(egg: EggSize, settings: &GameSettings) -> Ticks {
    let modifier = match egg {
        EggSize::None => 0.000_001,
        EggSize::Normal => 12.0,
        EggSize::Large => 2.0,
        EggSize::Huge => 1.0,
    };
    settings.massive_egg_incubation_time().div_f64(modifier)
}

/// C# `GameSettings.AvgBreedingTime` (`BreedingTime * 2`).
pub fn avg_breeding_time(settings: &GameSettings) -> Ticks {
    settings.breeding_time().mul_f64(2.0)
}

/// C# `BreedingMechanics.TimeToCatch`: 3 minutes plus extra for pricey and variant Pals.
pub fn time_to_catch(price: i32, is_variant: bool) -> Ticks {
    let rarity =
        (price.wrapping_sub(1000)).max(0) as f32 / 100.0f32 + if is_variant { 5.0f32 } else { 0.0 };
    Ticks::from_minutes_f64(3.0) + Ticks::from_minutes_f64(f64::from(rarity))
}

/// C# `WildPalReference` effort: catch time divided by the chance that a catch has at most
/// `num_random` random passives. A full set of passives (`total_passives == 4`) accepts any catch.
pub fn wild_effort(
    mechanics: &Mechanics,
    price: i32,
    is_variant: bool,
    num_random: usize,
    total_passives: usize,
) -> Ticks {
    let capture = if total_passives == MAX_PASSIVES {
        1.0f32
    } else {
        mechanics.passives_wild_at_most_n[num_random.min(MAX_PASSIVES)]
    };
    time_to_catch(price, is_variant).div_f64(f64::from(capture))
}

/// One parent's share of the combined effort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParentEffort {
    /// `Some(egg size)` when the parent is itself bred; `None` for owned or wild Pals.
    pub bred_egg: Option<EggSize>,
    pub effort: Ticks,
}

/// C# `BredPalReferenceEffort.CombineParentEffort`: how long until both parents are ready.
pub fn combine_parent_effort(settings: &GameSettings, p1: ParentEffort, p2: ParentEffort) -> Ticks {
    let (Some(egg1), Some(egg2)) = (p1.bred_egg, p2.bred_egg) else {
        return p1.effort + p2.effort;
    };
    if settings.multiple_breeding_farms {
        return p1.effort.max(p2.effort);
    }
    if !settings.multiple_incubators {
        return p1.effort + p2.effort;
    }
    // One farm lays the eggs in turn; they incubate side by side.
    let first1 = single_farm_effort(settings, egg1, p1.effort, p2.effort);
    let first2 = single_farm_effort(settings, egg2, p2.effort, p1.effort);
    if first1 < first2 { first1 } else { first2 }
}

fn single_farm_effort(
    settings: &GameSettings,
    first_egg: EggSize,
    first: Ticks,
    second: Ticks,
) -> Ticks {
    let second_done = first - incubation_time(first_egg, settings) + second;
    if second_done > first {
        second_done
    } else {
        first
    }
}

/// C# `BredPalReferenceEffort.CalculateSelfBreedingEffort`: time to breed and hatch
/// `required_breedings` eggs of a Pal with this egg size.
pub fn self_breeding_effort(
    settings: &GameSettings,
    egg: EggSize,
    parent1_time_factor: f32,
    parent2_time_factor: f32,
    required_breedings: i32,
) -> Ticks {
    let time_per_breed = avg_breeding_time(settings)
        .mul_f64(f64::from(parent1_time_factor))
        .mul_f64(f64::from(parent2_time_factor));
    let total_breeding = time_per_breed.mul_f64(f64::from(required_breedings));
    let incubation = incubation_time(egg, settings);

    if settings.multiple_incubators {
        return total_breeding + incubation;
    }
    let all_incubation_with_breeding =
        incubation.mul_f64(f64::from(required_breedings)) + time_per_breed;
    let all_breeding_with_incubation = total_breeding + incubation;
    if all_incubation_with_breeding > all_breeding_with_incubation {
        all_incubation_with_breeding
    } else {
        all_breeding_with_incubation
    }
}

/// C# `BredPalReference`'s `AvgRequiredBreedings`: eggs needed on average to get both
/// the passives and the IVs. A zero chance is "never" (`i32::MAX`).
pub fn avg_required_breedings(passives_probability: f32, ivs_probability: f32) -> i32 {
    if passives_probability <= 0.0 || ivs_probability <= 0.0 {
        return i32::MAX;
    }
    // f32 division like C#, then Math.Ceiling and a saturating cast.
    f64::from(1.0f32 / (passives_probability * ivs_probability)).ceil() as i32
}

/// A Pal species' chance of hatching male or female (C# `PalDB.BreedingGenderProbability`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GenderOdds {
    pub male: f32,
    pub female: f32,
}

impl GenderOdds {
    fn of(&self, gender: Gender) -> f32 {
        match gender {
            Gender::Male => self.male,
            Gender::Female => self.female,
            // Never looked up by C#; a wildcard needs no extra eggs.
            Gender::Wildcard | Gender::OppositeWildcard => 1.0,
        }
    }

    /// C# `PalDB.BreedingMostLikelyGender`: a tie is `Wildcard`.
    fn most_likely(&self) -> Gender {
        if self.male > self.female {
            Gender::Male
        } else if self.female > self.male {
            Gender::Female
        } else {
            Gender::Wildcard
        }
    }
}

/// C# `BredPalReferenceEffort.WithGuaranteedGender`: eggs needed to also get `gender`.
pub fn with_guaranteed_gender(
    odds: GenderOdds,
    base: i32,
    gender: Gender,
    use_reverser: bool,
) -> i32 {
    if gender == Gender::Wildcard || use_reverser {
        return base;
    }
    if gender == Gender::OppositeWildcard {
        return match odds.most_likely() {
            // Assume the other parent got the likelier gender, so this one needs the rarer.
            Gender::Male => ceil_div(base, odds.female),
            Gender::Female => ceil_div(base, odds.male),
            // 50/50: twice the eggs. C# int math wraps on overflow.
            _ => base.wrapping_mul(2),
        };
    }
    ceil_div(base, odds.of(gender))
}

/// `(int)Math.Ceiling(base / probability)` with C#'s int/float division.
fn ceil_div(base: i32, probability: f32) -> i32 {
    f64::from(base as f32 / probability).ceil() as i32
}

/// C# `ToTimeFactor`: Pals with a breed-speed passive (Philanthropist) halve breeding time.
pub fn time_factor(has_breed_speed_passive: bool) -> f32 {
    if has_breed_speed_passive { 0.5 } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ticks::TICKS_PER_MINUTE;

    fn settings(farms: bool, incubators: bool) -> GameSettings {
        GameSettings {
            breeding_time_ticks: 5 * TICKS_PER_MINUTE,
            multiple_breeding_farms: farms,
            massive_egg_incubation_time_ticks: 120 * TICKS_PER_MINUTE,
            multiple_incubators: incubators,
        }
    }

    #[test]
    fn normal_egg_takes_a_twelfth() {
        assert_eq!(
            incubation_time(EggSize::Normal, &settings(false, true)),
            Ticks(10 * TICKS_PER_MINUTE)
        );
    }

    #[test]
    fn catch_time() {
        assert_eq!(time_to_catch(500, false), Ticks(3 * TICKS_PER_MINUTE));
        assert_eq!(time_to_catch(1200, true), Ticks(10 * TICKS_PER_MINUTE));
    }

    #[test]
    fn owned_parents_just_add() {
        let s = settings(true, true);
        let a = ParentEffort {
            bred_egg: None,
            effort: Ticks(5),
        };
        let b = ParentEffort {
            bred_egg: Some(EggSize::Normal),
            effort: Ticks(7),
        };
        assert_eq!(combine_parent_effort(&s, a, b), Ticks(12));
    }

    #[test]
    fn many_farms_run_in_parallel() {
        let s = settings(true, true);
        let a = ParentEffort {
            bred_egg: Some(EggSize::Normal),
            effort: Ticks(5),
        };
        let b = ParentEffort {
            bred_egg: Some(EggSize::Normal),
            effort: Ticks(7),
        };
        assert_eq!(combine_parent_effort(&s, a, b), Ticks(7));
    }

    #[test]
    fn zero_chance_is_never() {
        assert_eq!(avg_required_breedings(0.0, 0.5), i32::MAX);
        assert_eq!(avg_required_breedings(0.25, 1.0), 4);
    }

    #[test]
    fn gender_needs_more_eggs() {
        let odds = GenderOdds {
            male: 0.5,
            female: 0.5,
        };
        assert_eq!(with_guaranteed_gender(odds, 3, Gender::Male, false), 6);
        assert_eq!(with_guaranteed_gender(odds, 3, Gender::Male, true), 3);
        assert_eq!(
            with_guaranteed_gender(odds, 3, Gender::OppositeWildcard, false),
            6
        );
        let skewed = GenderOdds {
            male: 0.75,
            female: 0.25,
        };
        assert_eq!(
            with_guaranteed_gender(skewed, 3, Gender::OppositeWildcard, false),
            12
        );
    }
}
