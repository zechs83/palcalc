//! Test-only: evaluates the solver's formulas one by one so C# tests can compare each
//! against the C# version (`pcs_check_math`). The search never uses this.
//!
//! Floats come back as their raw bits (`f32::to_bits`) so comparisons are exact;
//! times come back as ticks. A call that C# would reject comes back as `null`.

use serde::Deserialize;

use crate::effort::{self, ParentEffort};
use crate::game_data::{self, GameData};
use crate::probabilities::{self, RelevantIvs};
use crate::protocol::{GameSettings, Gender};
use crate::ticks::Ticks;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckRequest {
    pub game_data: u64,
    pub game_settings: GameSettings,
    pub calls: Vec<Call>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "fn", rename_all = "camelCase", deny_unknown_fields)]
pub enum Call {
    /// One entry of a derived odds table.
    Mechanics {
        table: Table,
        index: usize,
    },
    Choose {
        n: usize,
        k: usize,
    },
    #[serde(rename_all = "camelCase")]
    Passives {
        parent_count: usize,
        desired_count: usize,
        num_final: usize,
    },
    #[serde(rename_all = "camelCase")]
    PassivesOverride {
        parent_count: usize,
        desired_count: usize,
        num_final: usize,
        override_count: usize,
    },
    /// HP, ATK, DEF relevance for each parent.
    Ivs {
        a: [bool; 3],
        b: [bool; 3],
    },
    #[serde(rename_all = "camelCase")]
    Attack {
        p1_target: bool,
        p2_target: bool,
        p1_noop: bool,
        p2_noop: bool,
    },
    Incubation {
        pal: usize,
    },
    CatchTime {
        pal: usize,
    },
    #[serde(rename_all = "camelCase")]
    WildEffort {
        pal: usize,
        num_random: usize,
        total_passives: usize,
    },
    /// A parent is bred when its `pN` is a Pal index (its egg size matters), owned/wild when null.
    #[serde(rename_all = "camelCase")]
    CombineEffort {
        p1: Option<usize>,
        p1_effort: i64,
        p2: Option<usize>,
        p2_effort: i64,
    },
    #[serde(rename_all = "camelCase")]
    SelfEffort {
        pal: usize,
        factor1: f32,
        factor2: f32,
        required: i32,
    },
    #[serde(rename_all = "camelCase")]
    RequiredBreedings {
        passives_probability: f32,
        ivs_probability: f32,
    },
    #[serde(rename_all = "camelCase")]
    GuaranteedGender {
        pal: usize,
        base: i32,
        gender: Gender,
        use_reverser: bool,
    },
    /// Time factor of a passive list (by passive index).
    TimeFactor {
        passives: Vec<usize>,
    },
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Table {
    Direct,
    RandomAdded,
    WildAtMostN,
    AtLeastN,
    RandomAddedAtLeastN,
    /// Index bits: 1 HP, 2 ATK, 4 DEF.
    IvDesired,
}

/// Runs every call. Index errors are reported as one message for the whole batch.
pub fn run(request: &CheckRequest) -> Result<Vec<Option<i64>>, String> {
    let data = game_data::get(request.game_data).ok_or("That game data isn't loaded.")?;
    request
        .calls
        .iter()
        .map(|call| eval(call, &data, &request.game_settings))
        .collect()
}

fn bits(value: f32) -> Option<i64> {
    Some(i64::from(value.to_bits()))
}

fn eval(call: &Call, data: &GameData, settings: &GameSettings) -> Result<Option<i64>, String> {
    let m = data.mechanics();
    let pal = |i: usize| data.pals.get(i).ok_or(format!("No Pal #{i}."));
    Ok(match *call {
        Call::Mechanics { table, index } => {
            let value = match table {
                Table::Direct => m.passive_probability_direct.get(index),
                Table::RandomAdded => m.passive_random_added_probability.get(index),
                Table::WildAtMostN => m.passives_wild_at_most_n.get(index),
                Table::AtLeastN => m.passive_probability_at_least_n.get(index),
                Table::RandomAddedAtLeastN => m.passive_random_added_at_least_n.get(index),
                Table::IvDesired => {
                    return Ok(bits(m.probability_of_inheriting_desired_ivs(
                        index & 1 != 0,
                        index & 2 != 0,
                        index & 4 != 0,
                    )));
                }
            };
            value.copied().and_then(bits)
        }
        Call::Choose { n, k } => Some(i64::from(probabilities::choose(n, k))),
        Call::Passives {
            parent_count,
            desired_count,
            num_final,
        } => bits(probabilities::passives(
            m,
            parent_count,
            desired_count,
            num_final,
        )),
        Call::PassivesOverride {
            parent_count,
            desired_count,
            num_final,
            override_count,
        } => probabilities::passives_for_override(
            m,
            parent_count,
            desired_count,
            num_final,
            override_count,
        )
        .ok()
        .and_then(bits),
        Call::Ivs { a, b } => {
            let relevant = |x: [bool; 3]| RelevantIvs {
                hp: x[0],
                attack: x[1],
                defense: x[2],
            };
            bits(probabilities::ivs(m, relevant(a), relevant(b)))
        }
        Call::Attack {
            p1_target,
            p2_target,
            p1_noop,
            p2_noop,
        } => bits(probabilities::attack(
            p1_target, p2_target, p1_noop, p2_noop,
        )),
        Call::Incubation { pal: i } => Some(effort::incubation_time(pal(i)?.egg_size, settings).0),
        Call::CatchTime { pal: i } => {
            let p = pal(i)?;
            Some(effort::time_to_catch(p.price, p.is_variant).0)
        }
        Call::WildEffort {
            pal: i,
            num_random,
            total_passives,
        } => {
            let p = pal(i)?;
            Some(effort::wild_effort(m, p.price, p.is_variant, num_random, total_passives).0)
        }
        Call::CombineEffort {
            p1,
            p1_effort,
            p2,
            p2_effort,
        } => {
            let parent = |p: Option<usize>, e: i64| -> Result<ParentEffort, String> {
                Ok(ParentEffort {
                    bred_egg: p.map(pal).transpose()?.map(|x| x.egg_size),
                    effort: Ticks(e),
                })
            };
            Some(
                effort::combine_parent_effort(
                    settings,
                    parent(p1, p1_effort)?,
                    parent(p2, p2_effort)?,
                )
                .0,
            )
        }
        Call::SelfEffort {
            pal: i,
            factor1,
            factor2,
            required,
        } => Some(
            effort::self_breeding_effort(settings, pal(i)?.egg_size, factor1, factor2, required).0,
        ),
        Call::RequiredBreedings {
            passives_probability,
            ivs_probability,
        } => Some(i64::from(effort::avg_required_breedings(
            passives_probability,
            ivs_probability,
        ))),
        Call::GuaranteedGender {
            pal: i,
            base,
            gender,
            use_reverser,
        } => Some(i64::from(effort::with_guaranteed_gender(
            pal(i)?.gender_odds(),
            base,
            gender,
            use_reverser,
        ))),
        Call::TimeFactor { ref passives } => {
            let mut breed_speed = false;
            for &p in passives {
                breed_speed |= data
                    .passives
                    .get(p)
                    .ok_or(format!("No passive #{p}."))?
                    .has_breed_speed();
            }
            bits(effort::time_factor(breed_speed))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::tests::sample_json;

    #[test]
    fn evaluates_a_batch() {
        let handle = game_data::store(GameData::from_json(&sample_json()).unwrap());
        let json = format!(
            r#"{{"gameData":{handle},
                "gameSettings":{{"breedingTimeTicks":3000000000,"multipleBreedingFarms":false,"massiveEggIncubationTimeTicks":72000000000,"multipleIncubators":true}},
                "calls":[{{"fn":"choose","n":4,"k":2}},
                         {{"fn":"attack","p1Target":true,"p2Target":false,"p1Noop":false,"p2Noop":false}},
                         {{"fn":"passivesOverride","parentCount":2,"desiredCount":1,"numFinal":4,"overrideCount":9}},
                         {{"fn":"incubation","pal":1}}]}}"#
        );
        let request: CheckRequest = serde_json::from_str(&json).unwrap();
        let results = run(&request).unwrap();
        game_data::remove(handle);

        assert_eq!(results[0], Some(6));
        assert_eq!(results[1], Some(i64::from(0.5f32.to_bits())));
        assert_eq!(results[2], None);
        assert_eq!(results[3], Some(6_000_000_000)); // 2 h / 12 = 10 min
    }
}
