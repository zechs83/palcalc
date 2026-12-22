//! The game data's entries: Pals, passives, attacks, elements, and breeding weights. Each
//! mirrors a C# class in `PalCalc.Model` (named on each type) and keeps its fields.

use std::fmt;

/// Position of a Pal in [`crate::GameData::pals`] (db.json order, like C# `PalDB.Pals`).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, serde::Serialize, serde::Deserialize,
)]
pub struct PalIdx(pub u32);

/// Position of a passive in [`crate::GameData::passives`] (db.json order).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, serde::Serialize, serde::Deserialize,
)]
pub struct PassiveIdx(pub u32);

/// Position of an attack in [`crate::GameData::attacks`] (db.json order).
#[derive(
    Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, serde::Serialize, serde::Deserialize,
)]
pub struct AttackIdx(pub u32);

/// Position of an element in [`crate::GameData::elements`] (db.json order).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ElementIdx(pub u32);

/// Position of a row in [`crate::GameData::breeding`] (breeding.json order).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct RowIdx(pub u32);

macro_rules! index_helpers {
    ($($name:ident),*) => {$(
        impl $name {
            /// The position as a `usize`, for indexing the list it points into.
            pub fn index(self) -> usize {
                self.0 as usize
            }

            pub(crate) fn at(i: usize) -> Self {
                Self(u32::try_from(i).expect("fewer than 4 billion entries"))
            }
        }
    )*};
}
index_helpers!(PalIdx, PassiveIdx, AttackIdx, ElementIdx, RowIdx);

/// Paldeck number plus whether it's the variant form (C# `PalId`). Orders by number, then
/// the regular form before the variant, like C# `PalId.CompareTo`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct PalId {
    pub dex_no: i32,
    pub is_variant: bool,
}

impl PalId {
    /// The same number with the other form (C# `PalId.InvertedVariant`).
    pub fn inverted_variant(self) -> Self {
        Self {
            is_variant: !self.is_variant,
            ..self
        }
    }
}

impl fmt::Display for PalId {
    /// "12" or "12.1", like C# `PalId.ToString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.dex_no)?;
        if self.is_variant {
            write!(f, ".1")?;
        }
        Ok(())
    }
}

/// A Pal's gender as PalCalc uses it (C# `PalGender`). The game only has male and female;
/// the others are for breeding rules and for Pals saved without one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub enum Gender {
    Male,
    Female,
    /// Either gender.
    Wildcard,
    /// The opposite of whatever the Pal paired with a [`Gender::Wildcard`] one has.
    OppositeWildcard,
    /// Saved without a gender (rare; upstream issue #78).
    None,
}

impl Gender {
    /// The name used in the data files and by C# (`MALE`, `FEMALE`, ...).
    pub fn code(self) -> &'static str {
        match self {
            Gender::Male => "MALE",
            Gender::Female => "FEMALE",
            Gender::Wildcard => "WILDCARD",
            Gender::OppositeWildcard => "OPPOSITE_WILDCARD",
            Gender::None => "NONE",
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "MALE" => Gender::Male,
            "FEMALE" => Gender::Female,
            "WILDCARD" => Gender::Wildcard,
            "OPPOSITE_WILDCARD" => Gender::OppositeWildcard,
            "NONE" => Gender::None,
            _ => return None,
        })
    }

    /// C# `PalExtensions.OppositeGender`; `None` for [`Gender::None`], which has no opposite.
    pub fn opposite(self) -> Option<Self> {
        Some(match self {
            Gender::Male => Gender::Female,
            Gender::Female => Gender::Male,
            Gender::Wildcard => Gender::OppositeWildcard,
            Gender::OppositeWildcard => Gender::Wildcard,
            Gender::None => return None,
        })
    }
}

/// A Pal with a gender (C# `GenderedPal`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GenderedPal {
    pub pal: PalIdx,
    pub gender: Gender,
}

/// Names by language code ("en", "pt-BR", ...), in file order. Codes compare without regard
/// to case, like the C# dictionaries.
#[derive(Clone, Default, Debug)]
pub struct Localized(pub Vec<(String, String)>);

impl Localized {
    /// The text for a language code, if the data has one.
    pub fn get(&self, language: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(code, _)| code.eq_ignore_ascii_case(language))
            .map(|(_, text)| text.as_str())
    }
}

/// C# `PalSize`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PalSize {
    None,
    XS,
    S,
    M,
    L,
    XL,
}

/// Egg size, which sets how long an egg takes to hatch (C# `EggSize`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EggSize {
    None,
    Normal,
    Large,
    Huge,
}

impl EggSize {
    /// The size for a Pal's rarity (C# `Pal.EggSize`, from `GameConstants.EggSizeMinRarity`:
    /// Normal from 0, Large from 5, Huge from 8).
    pub fn for_rarity(rarity: i32) -> Self {
        if rarity >= 8 {
            EggSize::Huge
        } else if rarity >= 5 {
            EggSize::Large
        } else {
            // C# finds no size below rarity 0 and throws; Normal is the nearest answer.
            EggSize::Normal
        }
    }

    /// The C# enum name.
    pub fn name(self) -> &'static str {
        match self {
            EggSize::None => "None",
            EggSize::Normal => "Normal",
            EggSize::Large => "Large",
            EggSize::Huge => "Huge",
        }
    }
}

/// Base work a Pal can do (C# `WorkType`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkType {
    Kindling,
    Watering,
    Planting,
    GenerateElectricity,
    Handiwork,
    Gathering,
    Lumbering,
    Mining,
    MedicineProduction,
    Cooling,
    Transporting,
    Farming,
}

/// An attack a Pal learns at a level (C# `PalInternalAttackLevel`).
#[derive(Clone, Debug)]
pub struct AttackLevel {
    pub attack_internal_id: String,
    pub level: i32,
}

/// A partner skill's effects by rank 1–5 (C# `PartnerSkill`): each rank lists passive
/// internal names.
#[derive(Clone, Debug)]
pub struct PartnerSkill {
    pub rank_effects: Vec<Vec<String>>,
}

/// One Pal species (C# `Pal`).
#[derive(Clone, Debug)]
pub struct Pal {
    pub id: PalId,
    /// English name. Not unique: a variant can share it (two "Chikipi").
    pub name: String,
    pub localized_names: Option<Localized>,
    pub internal_name: String,
    /// Position in the game's own Pal list (not the Paldeck number).
    pub internal_index: i32,
    pub breeding_power: i32,
    pub breeding_power_priority: i32,
    pub price: i32,
    pub min_wild_level: Option<i32>,
    pub max_wild_level: Option<i32>,
    pub guaranteed_passive_ids: Vec<String>,
    pub attack_leveling: Vec<AttackLevel>,
    pub partner_skill: Option<PartnerSkill>,
    pub rarity: i32,
    pub size: PalSize,
    pub nocturnal: bool,
    pub craft_speed: i32,
    pub hp: i32,
    pub defense: i32,
    pub attack: i32,
    pub walk_speed: i32,
    pub run_speed: i32,
    pub ride_sprint_speed: i32,
    pub transport_speed: i32,
    pub max_full_stomach: i32,
    pub food_amount: i32,
    pub stamina: i32,
    /// Level for each kind of work, in file order; `None` when the data has none.
    pub work_suitability: Option<Vec<(WorkType, i32)>>,
    /// Odds that a bred egg of this Pal is male or female (from db.json's
    /// `BreedingGenderProbability`); `None` if the data leaves this Pal out.
    pub gender_odds: Option<GenderOdds>,
}

impl Pal {
    /// C# `Pal.EggSize`.
    pub fn egg_size(&self) -> EggSize {
        EggSize::for_rarity(self.rarity)
    }
}

/// Odds that a bred egg hatches male or female.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GenderOdds {
    pub male: f32,
    pub female: f32,
}

/// A passive skill's effect PalCalc follows (C# `PassiveSkillEffect`).
#[derive(Clone, Debug)]
pub struct PassiveEffect {
    pub internal_name: String,
    pub strength: f32,
}

impl PassiveEffect {
    /// Breeds faster (e.g. Philanthropist).
    pub const BREED_SPEED: &str = "BreedSpeed";
    /// Captured Pals get the same passives (e.g. Birds of a Feather).
    pub const SYNC_CAPTURED_PASSIVES: &str = "SyncroPassiveWhenCapture";
}

/// One passive skill (C# `PassiveSkill`).
#[derive(Clone, Debug)]
pub struct PassiveSkill {
    pub name: String,
    pub localized_names: Option<Localized>,
    pub internal_name: String,
    pub rank: i32,
    /// Gold to add this passive by surgery (0 when it can't be).
    pub surgery_cost: i32,
    pub surgery_required_item: Option<String>,
    pub supports_surgery: bool,
    pub description: Option<String>,
    pub localized_descriptions: Option<Localized>,
    /// A passive a Pal can have, rather than e.g. one tied to a partner skill.
    pub is_standard: bool,
    /// Can be picked when a Pal gets a random passive.
    pub random_inheritance_allowed: bool,
    pub random_inheritance_weight: i32,
    pub tracked_effects: Vec<PassiveEffect>,
}

/// One attack (C# `ActiveSkill`).
#[derive(Clone, Debug)]
pub struct ActiveSkill {
    pub name: String,
    pub localized_names: Option<Localized>,
    pub element_internal_name: Option<String>,
    /// The element named by `element_internal_name`, if the data lists it.
    pub element: Option<ElementIdx>,
    pub internal_name: String,
    pub can_inherit: bool,
    pub has_skill_fruit: bool,
    pub power: i32,
    pub cooldown_seconds: f32,
}

/// One element (C# `PalElement`).
#[derive(Clone, Debug)]
pub struct Element {
    pub name: String,
    pub localized_names: Option<Localized>,
    pub internal_name: String,
}

/// Breeding weights as the data gives them (C# `BreedingMechanics` constructor inputs). The
/// odds derived from them live in the solver.
#[derive(Clone, Debug)]
pub struct MechanicsWeights {
    /// Weights for inheriting 1, 2, 3 IVs.
    pub iv_inheritance: Vec<i32>,
    /// Weight for inheriting N of the parents' passives, by N.
    pub passive_inheritance: Vec<(i32, i32)>,
    /// Weight for N random passives being added, by N.
    pub passive_random: Vec<(i32, i32)>,
}

/// One breeding combination (C# `BreedingResult`). A gender other than
/// [`Gender::Wildcard`] means that parent must have it (Wixen and Kativa).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BreedingRow {
    pub parent1: GenderedPal,
    pub parent2: GenderedPal,
    pub child: PalIdx,
}

impl BreedingRow {
    /// C# `BreedingResult.OtherParent(Pal)`.
    pub fn other_parent(&self, parent: PalIdx) -> Option<GenderedPal> {
        if self.parent1.pal == parent {
            Some(self.parent2)
        } else if self.parent2.pal == parent {
            Some(self.parent1)
        } else {
            None
        }
    }

    /// C# `BreedingResult.OtherParent(GenderedPal)`.
    pub fn other_gendered_parent(&self, parent: GenderedPal) -> Option<GenderedPal> {
        if self.parent1 == parent {
            Some(self.parent2)
        } else if self.parent2 == parent {
            Some(self.parent1)
        } else {
            None
        }
    }

    /// The gender this row needs `parent` to have (C# `RequiredGenderOf`).
    pub fn required_gender_of(&self, parent: PalIdx) -> Option<Gender> {
        if self.parent1.pal == parent {
            Some(self.parent1.gender)
        } else if self.parent2.pal == parent {
            Some(self.parent2.gender)
        } else {
            None
        }
    }

    /// Whether these two parents, in either order, can breed this row (C# `Matches`).
    pub fn matches(&self, a: GenderedPal, b: GenderedPal) -> bool {
        let fits = |need: Gender, have: Gender| {
            matches!(need, Gender::Wildcard | Gender::OppositeWildcard) || need == have
        };
        if self.parent1.pal == a.pal && self.parent2.pal == b.pal {
            fits(self.parent1.gender, a.gender) && fits(self.parent2.gender, b.gender)
        } else if self.parent1.pal == b.pal && self.parent2.pal == a.pal {
            fits(self.parent1.gender, b.gender) && fits(self.parent2.gender, a.gender)
        } else {
            false
        }
    }
}
