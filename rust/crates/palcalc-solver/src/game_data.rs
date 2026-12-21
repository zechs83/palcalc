//! Game data the solver needs (Pals, passives, attacks, breeding table). C# sends it once
//! as JSON and it is kept here under a numeric handle so each search doesn't resend ~10 MB;
//! Rust callers build the same lists from `palcalc-data` instead (`native.rs`).
//!
//! Everything refers to other entries by index into these lists, in the order C# assigns
//! when it builds the JSON (see `rust/bridge/PROTOCOL.md`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use serde::Deserialize;

use crate::effort::{EggSize, GenderOdds};
use crate::mechanics::{Mechanics, MechanicsData};
use crate::protocol::Gender;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GameData {
    /// Inheritance weights; see [`GameData::mechanics`] for the derived odds.
    #[serde(rename = "mechanics")]
    pub mechanics_data: MechanicsData,
    #[serde(skip)]
    mechanics: Option<Mechanics>,
    pub pals: Vec<PalData>,
    pub passives: Vec<PassiveData>,
    pub attacks: Vec<AttackData>,
    /// One row per breeding combination the game allows.
    pub breeding: Vec<BreedingRow>,
    /// `min_breeding_steps[a][b]`: fewest breedings from Pal `a` to Pal `b`
    /// (C# `PalBreedingDB.MinBreedingSteps`; 10000 when unreachable).
    pub min_breeding_steps: Vec<Vec<i32>>,
    /// Breeding rows by parent pair, built on load (C# `PalBreedingDB.BreedingByParent`).
    #[serde(skip)]
    by_parents: HashMap<(u32, u32), Vec<usize>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PalData {
    pub internal_name: String,
    pub name: String,
    /// Paldeck number; with `is_variant` it orders Pals like C# `PalId`.
    pub dex_no: i32,
    /// Attacks learned by leveling: (attack index, level).
    pub attack_leveling: Vec<(u32, u32)>,
    pub guaranteed_passives: Vec<u32>,
    pub min_wild_level: Option<u32>,
    /// Sell price; pricier Pals take longer to catch.
    pub price: i32,
    /// A variant like "Wixen Noct".
    pub is_variant: bool,
    pub egg_size: EggSize,
    pub male_probability: f32,
    pub female_probability: f32,
}

impl PalData {
    pub fn gender_odds(&self) -> GenderOdds {
        GenderOdds {
            male: self.male_probability,
            female: self.female_probability,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PassiveData {
    pub internal_name: String,
    pub name: String,
    pub supports_surgery: bool,
    pub surgery_cost: i32,
    /// Effects the solver tracks (C# `PassiveSkillEffect.TrackedEffects`), e.g. `BreedSpeed`.
    pub effects: Vec<String>,
}

impl PassiveData {
    /// Philanthropist and the like: halves breeding time (C# `ToTimeFactor`).
    pub fn has_breed_speed(&self) -> bool {
        self.effects.iter().any(|e| e == "BreedSpeed")
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttackData {
    pub internal_name: String,
    pub name: String,
    pub can_inherit: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BreedingRow {
    pub parent1: u32,
    pub parent1_gender: Gender,
    pub parent2: u32,
    pub parent2_gender: Gender,
    pub child: u32,
}

impl BreedingRow {
    /// C# `BreedingResult.RequiredGenderOf`: the gender this row asks of `parent`.
    pub fn gender_of(&self, parent: u32) -> Gender {
        if parent == self.parent1 {
            self.parent1_gender
        } else {
            self.parent2_gender
        }
    }

    /// C# `BreedingResult.Matches`: whether these parents, in either order, fit the row.
    pub fn matches(&self, a: u32, a_gender: Gender, b: u32, b_gender: Gender) -> bool {
        let fits = |row: Gender, actual: Gender| {
            matches!(row, Gender::Wildcard | Gender::OppositeWildcard) || row == actual
        };
        if self.parent1 == a && self.parent2 == b {
            fits(self.parent1_gender, a_gender) && fits(self.parent2_gender, b_gender)
        } else if self.parent1 == b && self.parent2 == a {
            fits(self.parent1_gender, b_gender) && fits(self.parent2_gender, a_gender)
        } else {
            false
        }
    }
}

impl GameData {
    /// Parses and checks game data. Every index must point at a real entry, so later
    /// code can index the lists without bounds surprises.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let data: GameData =
            serde_json::from_str(json).map_err(|e| format!("The game data isn't valid: {e}"))?;
        data.finish()
    }

    /// Game data built in Rust (see `native.rs`), checked like JSON from C#.
    pub(crate) fn from_parts(
        mechanics_data: MechanicsData,
        pals: Vec<PalData>,
        passives: Vec<PassiveData>,
        attacks: Vec<AttackData>,
        breeding: Vec<BreedingRow>,
        min_breeding_steps: Vec<Vec<i32>>,
    ) -> Result<Self, String> {
        GameData {
            mechanics_data,
            mechanics: None,
            pals,
            passives,
            attacks,
            breeding,
            min_breeding_steps,
            by_parents: HashMap::new(),
        }
        .finish()
    }

    /// Checks the lists and builds the derived tables.
    fn finish(mut self) -> Result<Self, String> {
        self.validate()?;
        self.mechanics = Some(Mechanics::new(&self.mechanics_data)?);
        // Rows for a pair, in table order, whichever parent is listed first.
        self.by_parents.clear();
        for (i, row) in self.breeding.iter().enumerate() {
            self.by_parents
                .entry((row.parent1, row.parent2))
                .or_default()
                .push(i);
            if row.parent1 != row.parent2 {
                self.by_parents
                    .entry((row.parent2, row.parent1))
                    .or_default()
                    .push(i);
            }
        }
        Ok(self)
    }

    /// The breeding rows for two parent species, in table order (empty if none).
    pub fn rows_for(&self, a: u32, b: u32) -> &[usize] {
        self.by_parents.get(&(a, b)).map_or(&[], Vec::as_slice)
    }

    /// Inheritance odds, derived once when the data was loaded.
    pub fn mechanics(&self) -> &Mechanics {
        self.mechanics
            .as_ref()
            .expect("from_json always sets the mechanics")
    }

    fn validate(&self) -> Result<(), String> {
        if self.pals.is_empty() {
            return Err("The game data has no Pals.".to_owned());
        }

        let pals = self.pals.len();
        let passives = self.passives.len();
        let attacks = self.attacks.len();
        let check = |what: &str, index: u32, len: usize| {
            if (index as usize) < len {
                Ok(())
            } else {
                Err(format!(
                    "The game data refers to {what} #{index}, but there are only {len}."
                ))
            }
        };

        for pal in &self.pals {
            for &(attack, _) in &pal.attack_leveling {
                check("attack", attack, attacks)?;
            }
            for &passive in &pal.guaranteed_passives {
                check("passive", passive, passives)?;
            }
        }
        if self.min_breeding_steps.len() != pals
            || self.min_breeding_steps.iter().any(|row| row.len() != pals)
        {
            return Err(format!(
                "The breeding-steps table must be {pals} by {pals}."
            ));
        }
        for row in &self.breeding {
            check("Pal", row.parent1, pals)?;
            check("Pal", row.parent2, pals)?;
            check("Pal", row.child, pals)?;
        }
        Ok(())
    }
}

static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);
static LOADED: LazyLock<Mutex<HashMap<u64, Arc<GameData>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Keeps `data` and returns its handle. Handles start at 1, so 0 never names game data.
pub fn store(data: GameData) -> u64 {
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    lock().insert(handle, Arc::new(data));
    handle
}

/// The game data for `handle`. Searches hold their own `Arc`, so unloading while a
/// search runs is safe: the data lives until that search ends.
pub fn get(handle: u64) -> Option<Arc<GameData>> {
    lock().get(&handle).cloned()
}

/// Forgets `handle`. Returns false if it wasn't loaded.
pub fn remove(handle: u64) -> bool {
    lock().remove(&handle).is_some()
}

fn lock() -> std::sync::MutexGuard<'static, HashMap<u64, Arc<GameData>>> {
    // A panic while holding the lock can't leave the map half-updated (each
    // operation is a single insert/get/remove), so a poisoned lock is still usable.
    LOADED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A tiny world: Anubis (0), Lamball (1), Chikipi (2); passives Swift (0), Legend (1),
    /// Lucky (2); attacks Fire Ball (0, inheritable), Signature (1, not inheritable).
    pub(crate) fn sample_json() -> String {
        r#"{
          "mechanics": {"ivInheritanceWeights":[50,40,10],"passiveInheritanceWeights":[[1,40],[2,30],[3,20],[4,10]],"passiveRandomWeights":[[0,40],[1,30],[2,20],[3,10]]},
          "pals": [
            {"internalName":"Anubis","name":"Anubis","dexNo":100,"attackLeveling":[[0,1],[1,30]],"guaranteedPassives":[],"minWildLevel":null,"price":4000,"isVariant":false,"eggSize":"huge","maleProbability":0.5,"femaleProbability":0.5},
            {"internalName":"SheepBall","name":"Lamball","dexNo":1,"attackLeveling":[],"guaranteedPassives":[],"minWildLevel":1,"price":1000,"isVariant":false,"eggSize":"normal","maleProbability":0.5,"femaleProbability":0.5},
            {"internalName":"ChickenPal","name":"Chikipi","dexNo":2,"attackLeveling":[],"guaranteedPassives":[2],"minWildLevel":1,"price":1000,"isVariant":false,"eggSize":"normal","maleProbability":0.5,"femaleProbability":0.5}
          ],
          "passives": [
            {"internalName":"MoveSpeed_up_2","name":"Swift","supportsSurgery":true,"surgeryCost":10000,"effects":[]},
            {"internalName":"Legend","name":"Legend","supportsSurgery":false,"surgeryCost":0,"effects":[]},
            {"internalName":"Rare","name":"Lucky","supportsSurgery":false,"surgeryCost":0,"effects":[]}
          ],
          "attacks": [
            {"internalName":"FireBall","name":"Fire Ball","canInherit":true},
            {"internalName":"Unique","name":"Signature","canInherit":false}
          ],
          "breeding": [
            {"parent1":1,"parent1Gender":"wildcard","parent2":2,"parent2Gender":"wildcard","child":0}
          ],
          "minBreedingSteps": [[0,10000,10000],[1,0,10000],[1,10000,0]]
        }"#
        .to_owned()
    }

    #[test]
    fn sample_loads() {
        let data = GameData::from_json(&sample_json()).unwrap();
        assert_eq!(data.pals.len(), 3);
        assert_eq!(data.breeding.len(), 1);
    }

    #[test]
    fn bad_index_is_rejected() {
        let json = sample_json().replace(r#""child":0"#, r#""child":9"#);
        let err = GameData::from_json(&json).unwrap_err();
        assert!(err.contains("Pal #9"), "{err}");
    }

    #[test]
    fn unknown_field_is_rejected() {
        // Catches C# and Rust drifting apart on the format.
        let json = sample_json().replace(r#""pals""#, r#""typo":1,"pals""#);
        assert!(GameData::from_json(&json).is_err());
    }

    #[test]
    fn store_get_remove() {
        let handle = store(GameData::from_json(&sample_json()).unwrap());
        assert_ne!(handle, 0);
        assert!(get(handle).is_some());
        assert!(remove(handle));
        assert!(get(handle).is_none());
        assert!(!remove(handle));
    }
}
