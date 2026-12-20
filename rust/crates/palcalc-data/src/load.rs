//! Reads db.json and breeding.json. Field names and defaults follow the C# classes, which
//! Newtonsoft.Json fills: a missing field keeps the class's default, and fields the code
//! doesn't know are skipped, so a newer upstream file still loads. (`tests` in lib.rs lists
//! the fields, so a new one gets noticed.)

use std::collections::HashMap;

use serde::Deserialize;

use crate::model::*;
use crate::{GameData, LoadError};

/// Reads `null` as the default. (In C#, a list the file sets to `null` stays `null`, but
/// nothing in PalCalc treats that differently from an empty list.)
fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawDb {
    version: Option<String>,
    pals: Vec<RawPal>,
    humans: Vec<String>,
    passive_skills: Vec<RawPassive>,
    active_skills: Vec<RawAttack>,
    elements: Vec<RawElement>,
    breeding_gender_probability: HashMap<String, HashMap<String, f32>>,
    breeding_mechanics: RawMechanics,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawPalId {
    pal_dex_no: i32,
    is_variant: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawPal {
    id: RawPalId,
    name: String,
    #[serde(default)]
    localized_names: Option<Pairs<String>>,
    internal_name: String,
    #[serde(default)]
    internal_index: i32,
    #[serde(default)]
    breeding_power: i32,
    #[serde(default)]
    breeding_power_priority: i32,
    #[serde(default)]
    price: i32,
    #[serde(default)]
    min_wild_level: Option<i32>,
    #[serde(default)]
    max_wild_level: Option<i32>,
    #[serde(default, deserialize_with = "null_default")]
    guaranteed_passives_internal_ids: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    internal_attack_leveling: Vec<RawAttackLevel>,
    #[serde(default)]
    partner_skill: Option<RawPartnerSkill>,
    #[serde(default)]
    rarity: i32,
    #[serde(default)]
    size: Option<String>,
    #[serde(default)]
    nocturnal: bool,
    #[serde(default)]
    craft_speed: i32,
    #[serde(default)]
    hp: i32,
    #[serde(default)]
    defense: i32,
    #[serde(default)]
    attack: i32,
    #[serde(default)]
    walk_speed: i32,
    #[serde(default)]
    run_speed: i32,
    #[serde(default)]
    ride_sprint_speed: i32,
    #[serde(default)]
    transport_speed: i32,
    #[serde(default)]
    max_full_stomach: i32,
    #[serde(default)]
    food_amount: i32,
    #[serde(default)]
    stamina: i32,
    #[serde(default)]
    work_suitability: Option<Pairs<i32>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawAttackLevel {
    attack_internal_id: String,
    level: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawPartnerSkill {
    #[serde(default, deserialize_with = "null_default")]
    rank_effects: Vec<RawRankEffect>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawRankEffect {
    #[serde(default, deserialize_with = "null_default")]
    passive_internal_names: Vec<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawPassive {
    name: String,
    #[serde(default)]
    localized_names: Option<Pairs<String>>,
    internal_name: String,
    #[serde(default)]
    rank: i32,
    #[serde(default)]
    surgery_cost: i32,
    #[serde(default)]
    surgery_required_item: Option<String>,
    #[serde(default)]
    supports_surgery: bool,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    localized_descriptions: Option<Pairs<String>>,
    #[serde(default = "default_true")]
    is_standard_passive_skill: bool,
    #[serde(default)]
    random_inheritance_allowed: bool,
    #[serde(default)]
    random_inheritance_weight: i32,
    #[serde(default, deserialize_with = "null_default")]
    tracked_effects: Vec<RawEffect>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawEffect {
    internal_name: String,
    #[serde(default)]
    effect_strength: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawAttack {
    name: String,
    #[serde(default)]
    localized_names: Option<Pairs<String>>,
    #[serde(default)]
    element_internal_name: Option<String>,
    internal_name: String,
    #[serde(default)]
    can_inherit: bool,
    #[serde(default)]
    has_skill_fruit: bool,
    #[serde(default)]
    power: i32,
    #[serde(default)]
    cooldown_seconds: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawElement {
    name: String,
    #[serde(default)]
    localized_names: Option<Pairs<String>>,
    internal_name: String,
}

#[derive(Deserialize)]
struct RawMechanics {
    #[serde(rename = "IVInheritanceWeights")]
    iv_inheritance_weights: Vec<i32>,
    #[serde(rename = "PassiveInheritanceWeights")]
    passive_inheritance_weights: Pairs<i32>,
    #[serde(rename = "PassiveRandomWeights")]
    passive_random_weights: Pairs<i32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawBreedingDb {
    breeding: Vec<RawRow>,
    min_breeding_steps: Pairs<Pairs<i32>>,
}

/// A breeding row names each Pal by internal name or (older files) by `PalId`.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawRow {
    #[serde(rename = "Parent1ID", default)]
    parent1_id: Option<RawPalId>,
    #[serde(default)]
    parent1_internal_name: Option<String>,
    parent1_gender: String,
    #[serde(rename = "Parent2ID", default)]
    parent2_id: Option<RawPalId>,
    #[serde(default)]
    parent2_internal_name: Option<String>,
    parent2_gender: String,
    #[serde(rename = "ChildID", default)]
    child_id: Option<RawPalId>,
    #[serde(default)]
    child_internal_name: Option<String>,
}

/// A JSON object read as a `(key, value)` list, keeping file order.
struct Pairs<V>(Vec<(String, V)>);

impl<'de, V: Deserialize<'de>> Deserialize<'de> for Pairs<V> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Visit<V>(std::marker::PhantomData<V>);
        impl<'de, V: Deserialize<'de>> serde::de::Visitor<'de> for Visit<V> {
            type Value = Pairs<V>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Pairs<V>, A::Error> {
                let mut pairs = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    pairs.push(entry);
                }
                Ok(Pairs(pairs))
            }
        }
        d.deserialize_map(Visit(std::marker::PhantomData))
    }
}

fn localized(pairs: Option<Pairs<String>>) -> Option<Localized> {
    pairs.map(|p| Localized(p.0))
}

fn size(name: Option<&str>) -> Result<PalSize, LoadError> {
    Ok(match name {
        None | Some("None") => PalSize::None,
        Some("XS") => PalSize::XS,
        Some("S") => PalSize::S,
        Some("M") => PalSize::M,
        Some("L") => PalSize::L,
        Some("XL") => PalSize::XL,
        Some(other) => return Err(LoadError::new(format!("unknown Pal size '{other}'"))),
    })
}

fn work_type(name: &str) -> Result<WorkType, LoadError> {
    use WorkType::*;
    Ok(match name {
        "Kindling" => Kindling,
        "Watering" => Watering,
        "Planting" => Planting,
        "GenerateElectricity" => GenerateElectricity,
        "Handiwork" => Handiwork,
        "Gathering" => Gathering,
        "Lumbering" => Lumbering,
        "Mining" => Mining,
        "MedicineProduction" => MedicineProduction,
        "Cooling" => Cooling,
        "Transporting" => Transporting,
        "Farming" => Farming,
        other => return Err(LoadError::new(format!("unknown work type '{other}'"))),
    })
}

fn gender(code: &str) -> Result<Gender, LoadError> {
    Gender::from_code(code).ok_or_else(|| LoadError::new(format!("unknown gender '{code}'")))
}

fn weight_key(key: &str) -> Result<i32, LoadError> {
    key.parse()
        .map_err(|_| LoadError::new(format!("breeding weight key '{key}' isn't a number")))
}

pub(crate) fn read(db_json: &str, breeding_json: &str) -> Result<GameData, LoadError> {
    let raw: RawDb =
        serde_json::from_str(db_json).map_err(|e| LoadError::new(format!("db.json: {e}")))?;

    let mut pals = Vec::with_capacity(raw.pals.len());
    for p in raw.pals {
        pals.push(Pal {
            id: PalId {
                dex_no: p.id.pal_dex_no,
                is_variant: p.id.is_variant,
            },
            name: p.name,
            localized_names: localized(p.localized_names),
            internal_name: p.internal_name,
            internal_index: p.internal_index,
            breeding_power: p.breeding_power,
            breeding_power_priority: p.breeding_power_priority,
            price: p.price,
            min_wild_level: p.min_wild_level,
            max_wild_level: p.max_wild_level,
            guaranteed_passive_ids: p.guaranteed_passives_internal_ids,
            attack_leveling: p
                .internal_attack_leveling
                .into_iter()
                .map(|a| AttackLevel {
                    attack_internal_id: a.attack_internal_id,
                    level: a.level,
                })
                .collect(),
            partner_skill: p.partner_skill.map(|s| PartnerSkill {
                rank_effects: s
                    .rank_effects
                    .into_iter()
                    .map(|r| r.passive_internal_names)
                    .collect(),
            }),
            rarity: p.rarity,
            size: size(p.size.as_deref())?,
            nocturnal: p.nocturnal,
            craft_speed: p.craft_speed,
            hp: p.hp,
            defense: p.defense,
            attack: p.attack,
            walk_speed: p.walk_speed,
            run_speed: p.run_speed,
            ride_sprint_speed: p.ride_sprint_speed,
            transport_speed: p.transport_speed,
            max_full_stomach: p.max_full_stomach,
            food_amount: p.food_amount,
            stamina: p.stamina,
            work_suitability: p
                .work_suitability
                .map(|w| {
                    w.0.into_iter()
                        .map(|(k, v)| Ok((work_type(&k)?, v)))
                        .collect::<Result<Vec<_>, LoadError>>()
                })
                .transpose()?,
            gender_odds: None,
        });
    }

    let elements: Vec<Element> = raw
        .elements
        .into_iter()
        .map(|e| Element {
            name: e.name,
            localized_names: localized(e.localized_names),
            internal_name: e.internal_name,
        })
        .collect();

    let attacks = raw
        .active_skills
        .into_iter()
        .map(|a| ActiveSkill {
            // C# SingleOrDefault: the one element with this internal name, if listed.
            element: a.element_internal_name.as_deref().and_then(|name| {
                elements
                    .iter()
                    .position(|e| e.internal_name == name)
                    .map(ElementIdx::at)
            }),
            name: a.name,
            localized_names: localized(a.localized_names),
            element_internal_name: a.element_internal_name,
            internal_name: a.internal_name,
            can_inherit: a.can_inherit,
            has_skill_fruit: a.has_skill_fruit,
            power: a.power,
            cooldown_seconds: a.cooldown_seconds,
        })
        .collect();

    let passives = raw
        .passive_skills
        .into_iter()
        .map(|p| PassiveSkill {
            name: p.name,
            localized_names: localized(p.localized_names),
            internal_name: p.internal_name,
            rank: p.rank,
            surgery_cost: p.surgery_cost,
            surgery_required_item: p.surgery_required_item,
            supports_surgery: p.supports_surgery,
            description: p.description,
            localized_descriptions: localized(p.localized_descriptions),
            is_standard: p.is_standard_passive_skill,
            random_inheritance_allowed: p.random_inheritance_allowed,
            random_inheritance_weight: p.random_inheritance_weight,
            tracked_effects: p
                .tracked_effects
                .into_iter()
                .map(|e| PassiveEffect {
                    internal_name: e.internal_name,
                    strength: e.effect_strength,
                })
                .collect(),
        })
        .collect();

    let weights = |list: Pairs<i32>| {
        list.0
            .into_iter()
            .map(|(k, v)| Ok((weight_key(&k)?, v)))
            .collect::<Result<Vec<_>, LoadError>>()
    };
    let mechanics = MechanicsWeights {
        iv_inheritance: raw.breeding_mechanics.iv_inheritance_weights,
        passive_inheritance: weights(raw.breeding_mechanics.passive_inheritance_weights)?,
        passive_random: weights(raw.breeding_mechanics.passive_random_weights)?,
    };

    let mut data = GameData::assemble(
        raw.version,
        pals,
        raw.humans,
        passives,
        attacks,
        elements,
        mechanics,
    )?;

    for (internal, odds) in raw.breeding_gender_probability {
        let pal = data.require_pal(&internal)?;
        let get = |code: &str| {
            odds.get(code).copied().ok_or_else(|| {
                LoadError::new(format!("gender odds for '{internal}' have no {code}"))
            })
        };
        data.pals[pal.index()].gender_odds = Some(GenderOdds {
            male: get("MALE")?,
            female: get("FEMALE")?,
        });
    }

    let raw: RawBreedingDb = serde_json::from_str(breeding_json)
        .map_err(|e| LoadError::new(format!("breeding.json: {e}")))?;

    let mut rows = Vec::with_capacity(raw.breeding.len());
    for r in raw.breeding {
        let pal = |id: Option<RawPalId>, name: Option<String>| match (id, name) {
            (Some(id), _) => {
                let id = PalId {
                    dex_no: id.pal_dex_no,
                    is_variant: id.is_variant,
                };
                data.pal_by_exact_id(id)
                    .ok_or_else(|| LoadError::new(format!("breeding.json names unknown Pal {id}")))
            }
            (None, Some(name)) => data.require_pal(&name),
            (None, None) => Err(LoadError::new("a breeding row is missing a Pal")),
        };
        rows.push(BreedingRow {
            parent1: GenderedPal {
                pal: pal(r.parent1_id, r.parent1_internal_name)?,
                gender: gender(&r.parent1_gender)?,
            },
            parent2: GenderedPal {
                pal: pal(r.parent2_id, r.parent2_internal_name)?,
                gender: gender(&r.parent2_gender)?,
            },
            child: pal(r.child_id, r.child_internal_name)?,
        });
    }

    let mut steps = Vec::new();
    for (from, row) in raw.min_breeding_steps.0 {
        let from = data.require_pal(&from)?;
        for (to, n) in row.0 {
            steps.push((from, data.require_pal(&to)?, n));
        }
    }

    data.set_breeding(rows, steps);
    Ok(data)
}
