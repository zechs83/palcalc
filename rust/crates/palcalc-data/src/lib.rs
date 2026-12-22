//! Palworld game data for Rusty PalCalc: every Pal, passive, attack, and element, and the
//! breeding table, read from upstream's `PalCalc.Model/db.json` and `breeding.json` as-is
//! (both are packed into the program). It does what the C# `PalDB`, `PalBreedingDB`, and
//! `PalExtensions` lookups do, with the same answers; `tests/csharp_parity.rs` compares the
//! two.
//!
//! Entries point at each other by position ([`PalIdx`], [`PassiveIdx`], ...), in file order.

mod breeding;
mod load;
mod model;

use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

pub use breeding::{NOT_REACHABLE_BREEDING_STEPS, ParentPairs};
pub use model::*;

const DB_JSON: &str = include_str!("../../../../PalCalc.Model/db.json");
const BREEDING_JSON: &str = include_str!("../../../../PalCalc.Model/breeding.json");

/// The data couldn't be read: the files are broken or name something they don't list.
#[derive(Debug, Clone)]
pub struct LoadError(String);

impl LoadError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "game data: {}", self.0)
    }
}

impl std::error::Error for LoadError {}

/// What a passive's internal name or English name points to (C# returns a `PassiveSkill`,
/// a `RandomPassiveSkill`, or an `UnrecognizedPassiveSkill`).
#[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum PassiveRef {
    Known(PassiveIdx),
    /// "Any passive", for targets and wild Pals.
    Random,
    /// A passive the data doesn't list, by the name it was given.
    Unrecognized(String),
}

/// What an attack's internal name or English name points to (C# `ActiveSkill`,
/// `RandomActiveSkill`, or `UnrecognizedActiveSkill`).
#[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum AttackRef {
    Known(AttackIdx),
    /// "Any attack".
    Random,
    /// An attack the data doesn't list, by the name it was given.
    Unrecognized(String),
}

/// What an element's internal name points to (C# `PalElement` or `UnrecognizedPalElement`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ElementRef {
    Known(ElementIdx),
    Unrecognized(String),
}

/// The internal name C# gives "any passive" and "any attack" (`__VIRT_RAND__`).
pub const RANDOM_INTERNAL_NAME: &str = "__VIRT_RAND__";

/// Every list from db.json and breeding.json, with lookups.
#[derive(Debug)]
pub struct GameData {
    /// The data's version (db.json `Version`).
    pub version: Option<String>,
    pub pals: Vec<Pal>,
    /// Internal names of the human characters a save can contain.
    pub humans: Vec<String>,
    pub passives: Vec<PassiveSkill>,
    pub attacks: Vec<ActiveSkill>,
    pub elements: Vec<Element>,
    pub mechanics: MechanicsWeights,
    /// Every breeding combination the game allows, in file order.
    pub breeding: Vec<BreedingRow>,

    pal_by_id: HashMap<PalId, PalIdx>,
    /// Internal names lowercased (C# compares them ignoring case).
    pal_by_internal: HashMap<String, PalIdx>,
    breeding_tables: breeding::Tables,
}

static EMBEDDED: LazyLock<GameData> = LazyLock::new(|| {
    GameData::from_json(DB_JSON, BREEDING_JSON).expect("the packed-in game data reads")
});

impl GameData {
    /// The game data packed into the program, read on first use (about a tenth of a second).
    pub fn embedded() -> &'static GameData {
        &EMBEDDED
    }

    /// A fingerprint of the packed-in db.json and breeding.json (FNV-1a, 64-bit). Saved
    /// results store Pals, passives, and attacks by position in this data, so they're
    /// only good while the fingerprint is the same.
    pub fn embedded_fingerprint() -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in DB_JSON.bytes().chain([0]).chain(BREEDING_JSON.bytes()) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash
    }

    /// Reads game data from the text of db.json and breeding.json.
    pub fn from_json(db_json: &str, breeding_json: &str) -> Result<GameData, LoadError> {
        load::read(db_json, breeding_json)
    }

    pub(crate) fn assemble(
        version: Option<String>,
        pals: Vec<Pal>,
        humans: Vec<String>,
        passives: Vec<PassiveSkill>,
        attacks: Vec<ActiveSkill>,
        elements: Vec<Element>,
        mechanics: MechanicsWeights,
    ) -> Result<GameData, LoadError> {
        let mut pal_by_id = HashMap::new();
        let mut pal_by_internal = HashMap::new();
        for (i, pal) in pals.iter().enumerate() {
            if pal_by_id.insert(pal.id, PalIdx::at(i)).is_some() {
                return Err(LoadError::new(format!("two Pals have ID {}", pal.id)));
            }
            if pal_by_internal
                .insert(pal.internal_name.to_lowercase(), PalIdx::at(i))
                .is_some()
            {
                return Err(LoadError::new(format!(
                    "two Pals have internal name '{}'",
                    pal.internal_name
                )));
            }
        }
        Ok(GameData {
            version,
            pals,
            humans,
            passives,
            attacks,
            elements,
            mechanics,
            breeding: Vec::new(),
            pal_by_id,
            pal_by_internal,
            breeding_tables: breeding::Tables::default(),
        })
    }

    pub(crate) fn require_pal(&self, internal_name: &str) -> Result<PalIdx, LoadError> {
        self.pal_by_internal_name(internal_name)
            .ok_or_else(|| LoadError::new(format!("the data names unknown Pal '{internal_name}'")))
    }

    pub(crate) fn pal_by_exact_id(&self, id: PalId) -> Option<PalIdx> {
        self.pal_by_id.get(&id).copied()
    }

    // --- Pals ---

    /// The Pal at a position.
    pub fn pal(&self, pal: PalIdx) -> &Pal {
        &self.pals[pal.index()]
    }

    /// Every Pal with its position.
    pub fn pal_entries(&self) -> impl Iterator<Item = (PalIdx, &Pal)> {
        self.pals
            .iter()
            .enumerate()
            .map(|(i, p)| (PalIdx::at(i), p))
    }

    /// The Pal with this ID, or else the other form of the same number (C# `ToPal(PalId,
    /// PalDB)`, which allows for older saves that marked variants differently).
    pub fn pal_by_id(&self, id: PalId) -> Option<PalIdx> {
        self.pal_by_exact_id(id)
            .or_else(|| self.pal_by_exact_id(id.inverted_variant()))
    }

    /// The Pal with this internal name, ignoring case (C# `InternalToPal`).
    pub fn pal_by_internal_name(&self, internal_name: &str) -> Option<PalIdx> {
        self.pal_by_internal
            .get(&internal_name.to_lowercase())
            .copied()
    }

    /// Pals with this English name. A variant can share its name with the regular form.
    pub fn pals_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = PalIdx> + 'a {
        self.pal_entries()
            .filter(move |(_, p)| p.name == name)
            .map(|(i, _)| i)
    }

    /// The gender a bred egg of this Pal is most likely to have; [`Gender::Wildcard`] when
    /// even (C# `BreedingMostLikelyGender`). `None` if the data has no odds for it.
    pub fn most_likely_gender(&self, pal: PalIdx) -> Option<Gender> {
        let odds = self.pal(pal).gender_odds?;
        Some(if odds.male > odds.female {
            Gender::Male
        } else if odds.female > odds.male {
            Gender::Female
        } else {
            Gender::Wildcard
        })
    }

    /// The other gender from [`GameData::most_likely_gender`] (C# `BreedingLeastLikelyGender`).
    pub fn least_likely_gender(&self, pal: PalIdx) -> Option<Gender> {
        Some(match self.most_likely_gender(pal)? {
            Gender::Male => Gender::Female,
            Gender::Female => Gender::Male,
            other => other,
        })
    }

    /// Passives a Pal always has (C# `GuaranteedPassiveSkills`).
    pub fn guaranteed_passives(&self, pal: PalIdx) -> Vec<PassiveRef> {
        self.pal(pal)
            .guaranteed_passive_ids
            .iter()
            .map(|id| self.standard_passive_by_internal_name(id))
            .collect()
    }

    /// Every attack a Pal learns, with the level (C# `AttackLeveling`).
    pub fn attack_leveling(&self, pal: PalIdx) -> Vec<(AttackRef, i32)> {
        self.pal(pal)
            .attack_leveling
            .iter()
            .map(|a| (self.attack_by_internal_name(&a.attack_internal_id), a.level))
            .collect()
    }

    /// Attacks a Pal knows at level 1 (C# `Level1ActiveSkills`).
    pub fn level1_attacks(&self, pal: PalIdx) -> Vec<AttackRef> {
        self.attacks_where(pal, |level| level == 1)
    }

    /// Attacks a Pal knows when caught at its lowest wild level, or at level 1 when the data
    /// has no wild level (C# `WildActiveSkills`).
    pub fn wild_attacks(&self, pal: PalIdx) -> Vec<AttackRef> {
        match self.pal(pal).min_wild_level {
            Some(wild) => self.attacks_where(pal, |level| level <= wild),
            None => self.level1_attacks(pal),
        }
    }

    fn attacks_where(&self, pal: PalIdx, keep: impl Fn(i32) -> bool) -> Vec<AttackRef> {
        self.pal(pal)
            .attack_leveling
            .iter()
            .filter(|a| keep(a.level))
            .map(|a| self.attack_by_internal_name(&a.attack_internal_id))
            .collect()
    }

    /// Passives from a Pal's partner skill at rank 1–5 (C# `PartnerSkillPassives`); `None`
    /// when it has no partner skill or none at that rank. Each entry is `None` when the data
    /// doesn't list that passive.
    pub fn partner_skill_passives(
        &self,
        pal: PalIdx,
        rank: usize,
    ) -> Option<Vec<Option<PassiveIdx>>> {
        let effect = self
            .pal(pal)
            .partner_skill
            .as_ref()?
            .rank_effects
            .get(rank.checked_sub(1)?)?;
        Some(
            effect
                .iter()
                .map(|name| {
                    self.passives
                        .iter()
                        .position(|p| &p.internal_name == name)
                        .map(PassiveIdx::at)
                })
                .collect(),
        )
    }

    // --- Passives ---

    /// The passive at a position.
    pub fn passive(&self, passive: PassiveIdx) -> &PassiveSkill {
        &self.passives[passive.index()]
    }

    /// Passives a Pal can have, as opposed to ones from partner skills or items (C#
    /// `StandardPassiveSkills`).
    pub fn standard_passives(&self) -> impl Iterator<Item = PassiveIdx> + '_ {
        self.passives
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_standard)
            .map(|(i, _)| PassiveIdx::at(i))
    }

    /// Passives surgery can add (C# `SurgeryPassiveSkills`).
    pub fn surgery_passives(&self) -> impl Iterator<Item = PassiveIdx> + '_ {
        self.passives
            .iter()
            .enumerate()
            .filter(|(_, p)| p.supports_surgery)
            .map(|(i, _)| PassiveIdx::at(i))
    }

    /// The first passive with this exact internal name, standard or not.
    pub fn passive_by_internal_name(&self, internal_name: &str) -> Option<PassiveIdx> {
        self.passives
            .iter()
            .position(|p| p.internal_name == internal_name)
            .map(PassiveIdx::at)
    }

    /// C# `InternalToStandardPassive`: [`RANDOM_INTERNAL_NAME`] is "any passive"; otherwise
    /// the standard passive with this exact internal name, or unrecognized.
    pub fn standard_passive_by_internal_name(&self, internal_name: &str) -> PassiveRef {
        if internal_name == RANDOM_INTERNAL_NAME {
            return PassiveRef::Random;
        }
        self.standard_passives()
            .find(|&i| self.passive(i).internal_name == internal_name)
            .map_or_else(
                || PassiveRef::Unrecognized(internal_name.to_owned()),
                PassiveRef::Known,
            )
    }

    /// C# `ToStandardPassive`, for names typed by people or saved in settings: "(Random)" is
    /// "any passive"; then the first standard passive with this English name, ignoring case;
    /// then one with this exact internal name; else unrecognized.
    pub fn standard_passive_by_name(&self, name: &str) -> PassiveRef {
        if name == "(Random)" {
            return PassiveRef::Random;
        }
        let by_name = self
            .standard_passives()
            .find(|&i| self.passive(i).name.to_lowercase() == name.to_lowercase());
        if let Some(i) = by_name {
            return PassiveRef::Known(i);
        }
        self.standard_passives()
            .find(|&i| self.passive(i).internal_name == name)
            .map_or_else(
                || PassiveRef::Unrecognized(name.to_owned()),
                PassiveRef::Known,
            )
    }

    /// The name C# shows for a passive reference: the passive's name, "(Random)", or
    /// "'X' (unrecognized)".
    pub fn passive_ref_name(&self, passive: &PassiveRef) -> String {
        match passive {
            PassiveRef::Known(i) => self.passive(*i).name.clone(),
            PassiveRef::Random => "(Random)".to_owned(),
            PassiveRef::Unrecognized(name) => format!("'{name}' (unrecognized)"),
        }
    }

    // --- Attacks ---

    /// The attack at a position.
    pub fn attack(&self, attack: AttackIdx) -> &ActiveSkill {
        &self.attacks[attack.index()]
    }

    /// C# `InternalToActive`: [`RANDOM_INTERNAL_NAME`] is "any attack"; otherwise the attack
    /// with this exact internal name, or unrecognized.
    pub fn attack_by_internal_name(&self, internal_name: &str) -> AttackRef {
        if internal_name == RANDOM_INTERNAL_NAME {
            return AttackRef::Random;
        }
        self.attacks
            .iter()
            .position(|a| a.internal_name == internal_name)
            .map_or_else(
                || AttackRef::Unrecognized(internal_name.to_owned()),
                |i| AttackRef::Known(AttackIdx::at(i)),
            )
    }

    /// C# `ToActive`, for names typed by people or saved in settings: "Any Attack" or
    /// "(Random)" is "any attack"; then the first attack with this exact English name; then
    /// as [`GameData::attack_by_internal_name`].
    pub fn attack_by_name(&self, name: &str) -> AttackRef {
        if name == "Any Attack" || name == "(Random)" {
            return AttackRef::Random;
        }
        match self.attacks.iter().position(|a| a.name == name) {
            Some(i) => AttackRef::Known(AttackIdx::at(i)),
            None => self.attack_by_internal_name(name),
        }
    }

    /// The name C# shows for an attack reference: the attack's name, "Any Attack", or
    /// "'X' (unrecognized)".
    pub fn attack_ref_name(&self, attack: &AttackRef) -> String {
        match attack {
            AttackRef::Known(i) => self.attack(*i).name.clone(),
            AttackRef::Random => "Any Attack".to_owned(),
            AttackRef::Unrecognized(name) => format!("'{name}' (unrecognized)"),
        }
    }

    // --- Elements ---

    /// The element at a position.
    pub fn element(&self, element: ElementIdx) -> &Element {
        &self.elements[element.index()]
    }

    /// C# `ToElement`: the element with this exact internal name, or unrecognized.
    pub fn element_by_internal_name(&self, internal_name: &str) -> ElementRef {
        self.elements
            .iter()
            .position(|e| e.internal_name == internal_name)
            .map_or_else(
                || ElementRef::Unrecognized(internal_name.to_owned()),
                |i| ElementRef::Known(ElementIdx::at(i)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The fields this crate reads, per kind of entry. A newer upstream file with other
    /// fields still loads (they're skipped), but this test fails so someone checks whether
    /// PalCalc should use them.
    #[test]
    fn upstream_files_have_only_the_fields_this_crate_knows() {
        let known: &[(&str, &[&str])] = &[
            (
                "Pals",
                &[
                    "Id",
                    "Name",
                    "LocalizedNames",
                    "InternalName",
                    "InternalIndex",
                    "BreedingPower",
                    "BreedingPowerPriority",
                    "Price",
                    "MinWildLevel",
                    "MaxWildLevel",
                    "GuaranteedPassivesInternalIds",
                    "InternalAttackLeveling",
                    "PartnerSkill",
                    "Rarity",
                    "Size",
                    "Nocturnal",
                    "CraftSpeed",
                    "Hp",
                    "Defense",
                    "Attack",
                    "WalkSpeed",
                    "RunSpeed",
                    "RideSprintSpeed",
                    "TransportSpeed",
                    "MaxFullStomach",
                    "FoodAmount",
                    "Stamina",
                    "WorkSuitability",
                ],
            ),
            (
                "PassiveSkills",
                &[
                    "Name",
                    "LocalizedNames",
                    "InternalName",
                    "Rank",
                    "SurgeryCost",
                    "SurgeryRequiredItem",
                    "SupportsSurgery",
                    "Description",
                    "LocalizedDescriptions",
                    "IsStandardPassiveSkill",
                    "RandomInheritanceAllowed",
                    "RandomInheritanceWeight",
                    "TrackedEffects",
                ],
            ),
            (
                "ActiveSkills",
                &[
                    "Name",
                    "LocalizedNames",
                    "ElementInternalName",
                    "InternalName",
                    "CanInherit",
                    "HasSkillFruit",
                    "Power",
                    "CooldownSeconds",
                ],
            ),
            ("Elements", &["Name", "LocalizedNames", "InternalName"]),
        ];
        let db: serde_json::Value = serde_json::from_str(DB_JSON).unwrap();
        let top: BTreeSet<&str> = db.as_object().unwrap().keys().map(String::as_str).collect();
        let expected_top: BTreeSet<&str> = [
            "Version",
            "Pals",
            "Humans",
            "PassiveSkills",
            "ActiveSkills",
            "Elements",
            "BreedingMechanics",
            "BreedingGenderProbability",
        ]
        .into();
        assert_eq!(top, expected_top, "db.json's top-level fields changed");

        for (list, fields) in known {
            let fields: BTreeSet<&str> = fields.iter().copied().collect();
            for entry in db[list].as_array().unwrap() {
                for key in entry.as_object().unwrap().keys() {
                    assert!(
                        fields.contains(key.as_str()),
                        "db.json {list} has a new field '{key}'"
                    );
                }
            }
        }

        let breeding: serde_json::Value = serde_json::from_str(BREEDING_JSON).unwrap();
        let top: BTreeSet<&str> = breeding
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(top, ["Breeding", "MinBreedingSteps"].into());
        let row_fields: BTreeSet<&str> = [
            "Parent1InternalName",
            "Parent1Gender",
            "Parent2InternalName",
            "Parent2Gender",
            "ChildInternalName",
        ]
        .into();
        for row in breeding["Breeding"].as_array().unwrap() {
            for key in row.as_object().unwrap().keys() {
                assert!(
                    row_fields.contains(key.as_str()),
                    "breeding.json has a new row field '{key}'"
                );
            }
        }
    }

    #[test]
    fn reads_the_packed_in_data() {
        let data = GameData::embedded();
        assert!(data.pals.len() > 200);
        assert!(data.breeding.len() > 10_000);
        let lamball = data.pal_by_internal_name("sheepball").expect("Lamball");
        assert_eq!(data.pal(lamball).name, "Lamball");
        assert_eq!(data.pal_by_internal_name("SHEEPBALL"), Some(lamball));
        assert_eq!(data.pals_named("Chikipi").count(), 2);
        assert_eq!(
            data.standard_passive_by_name("not a passive"),
            PassiveRef::Unrecognized("not a passive".into())
        );
    }

    #[test]
    fn rejects_a_breeding_row_naming_an_unknown_pal() {
        let breeding = r#"{"Breeding":[{"Parent1InternalName":"Nope","Parent1Gender":"WILDCARD",
            "Parent2InternalName":"SheepBall","Parent2Gender":"WILDCARD","ChildInternalName":"SheepBall"}],
            "MinBreedingSteps":{}}"#;
        let err = GameData::from_json(DB_JSON, breeding).unwrap_err();
        assert!(err.to_string().contains("'Nope'"), "{err}");
    }
}
