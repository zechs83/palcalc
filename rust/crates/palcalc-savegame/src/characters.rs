//! Characters (Pals and players) as saves store them, like C#'s `CharacterInstanceVisitor.cs`:
//! the world's `.worldSaveData.CharacterSaveParameterMap` (one map entry each) and the
//! Dimensional and Global Pal Storage files' `.SaveParameterArray` (one list entry each).
//! [`RawCharacter::to_pal`] then turns one into a [`PalInstance`] (C# `ToPalInstance`).
//!
//! The C# order is kept where it decides what fails: in each entry, the values first (as C#'s
//! collectors exit), then the lists, then the entry's key.

use palcalc_data::{AttackRef, GameData, Gender, PassiveRef};
use palcalc_gvas::{Event, Guid, Handler};

use crate::collect::{Collector, Emitter};
use crate::value::Value;
use crate::{LocationType, PalInstance, PalInstanceId, PalLocation};

/// One character as the save stores it (C# `GvasCharacterInstance`).
#[derive(Debug, Clone, PartialEq)]
pub struct RawCharacter {
    /// The character's key: from the map entry (world) or the list entry (storage).
    pub instance_id: PalInstanceId,
    pub nickname: Option<String>,
    /// 1 when the save leaves it out (level 1 characters have no `Level`).
    pub level: i32,
    pub is_player: bool,
    /// The current owner, if stored.
    pub owner_player_id: Option<Guid>,
    /// Earlier owners, in stored order.
    pub old_owner_player_ids: Vec<Guid>,
    /// The species (`SheepBall`, `BOSS_SheepBall`, ...). `None` for players.
    pub character_id: Option<String>,
    /// The container the character is in. `None` for players.
    pub container_id: Option<Guid>,
    pub slot_index: i32,
    /// The stored gender (`EPalGenderType::Female`), if any.
    pub gender: Option<String>,
    pub talent_hp: Option<i32>,
    pub talent_shot: Option<i32>,
    pub talent_melee: Option<i32>,
    pub talent_defense: Option<i32>,
    /// Whether an expedition is assigned (C# keeps the ID, but only checks it's there).
    pub on_expedition_object: bool,
    pub rank: Option<i32>,
    /// Passive internal names, in stored order.
    pub passives: Vec<String>,
    /// Learned attacks (`EPalWazaID::...`), in stored order.
    pub attacks: Vec<String>,
    /// Equipped attacks, in stored order.
    pub equipped_attacks: Vec<String>,
}

// The values read for each character (C# `CharacterInstanceVisitor`'s K_ constants).
const NICKNAME: usize = 0;
const LEVEL: usize = 1;
const CHARACTER_ID: usize = 2;
const IS_PLAYER: usize = 3;
const GENDER: usize = 4;
const CONTAINER_ID: usize = 5;
const SLOT_INDEX: usize = 6;
const OWNER_PLAYER_ID: usize = 7;
const TALENT_HP: usize = 8;
const TALENT_SHOT: usize = 9;
const TALENT_MELEE: usize = 10;
const TALENT_DEFENSE: usize = 11;
const RANK: usize = 12;
const EXPEDITION: usize = 13;
const VALUE_KEYS: &[&str] = &[
    ".NickName",
    ".Level",
    ".CharacterID",
    ".IsPlayer",
    ".Gender",
    ".SlotID.ContainerId.ID",
    ".SlotID.SlotIndex",
    ".OwnerPlayerUId",
    ".Talent_HP",
    ".Talent_Shot",
    ".Talent_Melee",
    ".Talent_Defense",
    ".Rank",
    ".MapObjectConcreteInstanceIdAssignedToExpedition",
];
/// Pals without these are skipped (players don't need them).
const REQUIRED_FOR_PALS: [usize; 3] = [CHARACTER_ID, CONTAINER_ID, SLOT_INDEX];

const PLAYER_UID: usize = 0;
const INSTANCE_ID: usize = 1;

/// Where a file keeps its characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    /// Level.sav: a map from each character's key to its data.
    World,
    /// The storage files (`*_dps.sav`, GlobalPalStorage.sav): a list of entries.
    Storage,
}

impl Source {
    /// The path of the map or list.
    fn path(self) -> &'static str {
        match self {
            Source::World => ".worldSaveData.CharacterSaveParameterMap",
            Source::Storage => ".SaveParameterArray",
        }
    }

    /// The keys holding the character's key, after [`Source::path`].
    fn id_keys(self) -> &'static [&'static str] {
        match self {
            Source::World => &[".Key.PlayerUId", ".Key.InstanceId"],
            Source::Storage => &[
                ".SaveParameterArray.InstanceId.PlayerUId",
                ".SaveParameterArray.InstanceId.InstanceId",
            ],
        }
    }

    /// Where each character's values are.
    fn values_path(self) -> String {
        match self {
            Source::World => format!("{}.Value.RawData.SaveParameter", self.path()),
            Source::Storage => format!("{}.SaveParameterArray.SaveParameter", self.path()),
        }
    }
}

/// What C# keeps while reading one entry.
struct Entry {
    ids: Collector,
    values: Collector,
    passives: (Emitter, Vec<String>),
    attacks: (Emitter, Vec<String>),
    equipped: (Emitter, Vec<String>),
    old_owners: (Emitter, Vec<Guid>),
}

/// Reads the characters out of a save's events.
pub(crate) struct CharacterReader {
    source: Source,
    entry: Option<Entry>,
    /// For storage files: whether the list at [`Source::path`] holds structures.
    struct_list: bool,
    pub(crate) characters: Vec<RawCharacter>,
    /// The first thing that would have thrown in C#.
    pub(crate) error: Option<String>,
    pub(crate) warnings: Vec<String>,
}

impl CharacterReader {
    pub(crate) fn new(source: Source) -> Self {
        CharacterReader {
            source,
            entry: None,
            struct_list: false,
            characters: Vec::new(),
            error: None,
            warnings: Vec::new(),
        }
    }

    fn begin_entry(&mut self) {
        let values = self.source.values_path();
        self.entry = Some(Entry {
            ids: Collector::new(self.source.path(), self.source.id_keys(), false),
            values: Collector::new(values.clone(), VALUE_KEYS, false),
            passives: (
                Emitter::new(values.clone(), ".PassiveSkillList"),
                Vec::new(),
            ),
            attacks: (Emitter::new(values.clone(), ".MasteredWaza"), Vec::new()),
            equipped: (Emitter::new(values.clone(), ".EquipWaza"), Vec::new()),
            old_owners: (
                Emitter::new(values, ".OldOwnerPlayerUIds.OldOwnerPlayerUIds"),
                Vec::new(),
            ),
        });
    }

    fn end_entry(&mut self) {
        let Some(entry) = self.entry.take() else {
            // C#'s list reader only starts an entry for lists of structures; for a list of
            // names or IDs it still ends one, on a character that was never started.
            self.fail("Object reference not set to an instance of an object.".into());
            return;
        };
        match self.finish(entry) {
            Ok(Some(c)) => self.characters.push(c),
            Ok(None) => {}
            Err(e) => self.fail(e),
        }
    }

    fn fail(&mut self, error: String) {
        if self.error.is_none() {
            self.error = Some(error);
        }
    }

    /// C#'s steps at the end of an entry: the values' collector exits (and may drop the
    /// character), the lists are added, then the key is read.
    fn finish(&mut self, entry: Entry) -> Result<Option<RawCharacter>, String> {
        let v = &entry.values;
        let is_player = v.get(IS_PLAYER).map_or(Ok(false), Value::as_bool)?;
        let level = v.get(LEVEL).map_or(Ok(1), Value::to_i32)?;
        let opt_i32 = |key| v.get(key).map(Value::to_i32).transpose();

        let mut c = RawCharacter {
            instance_id: PalInstanceId::default(),
            nickname: None,
            level,
            is_player,
            owner_player_id: None,
            old_owner_player_ids: Vec::new(),
            character_id: None,
            container_id: None,
            slot_index: 0,
            gender: None,
            talent_hp: None,
            talent_shot: None,
            talent_melee: None,
            talent_defense: None,
            on_expedition_object: false,
            rank: None,
            passives: Vec::new(),
            attacks: Vec::new(),
            equipped_attacks: Vec::new(),
        };
        if is_player {
            c.nickname = Some(v.require(NICKNAME)?.as_str()?.to_owned());
        } else {
            let missing: Vec<&str> = REQUIRED_FOR_PALS
                .iter()
                .filter(|&&k| v.get(k).is_none())
                .map(|&k| VALUE_KEYS[k])
                .collect();
            if !missing.is_empty() {
                self.warnings.push(format!(
                    "character instance is missing {}, skipping",
                    missing.join(", ")
                ));
                return Ok(None);
            }
            c.nickname = v.get(NICKNAME).map(Value::to_text).transpose()?;
            c.owner_player_id = v.get(OWNER_PLAYER_ID).map(Value::as_guid).transpose()?;
            c.character_id = Some(v.require(CHARACTER_ID)?.as_str()?.to_owned());
            c.gender = v
                .get(GENDER)
                .map(|g| g.as_str().map(str::to_owned))
                .transpose()?;
            c.container_id = Some(v.require(CONTAINER_ID)?.as_guid()?);
            c.slot_index = v.require(SLOT_INDEX)?.to_i32()?;
            c.talent_hp = opt_i32(TALENT_HP)?;
            c.talent_melee = opt_i32(TALENT_MELEE)?;
            c.talent_shot = opt_i32(TALENT_SHOT)?;
            c.talent_defense = opt_i32(TALENT_DEFENSE)?;
            c.on_expedition_object = v.get(EXPEDITION).is_some();
            c.rank = opt_i32(RANK)?;
        }
        c.passives = entry.passives.1;
        c.attacks = entry.attacks.1;
        c.equipped_attacks = entry.equipped.1;
        c.old_owner_player_ids = entry.old_owners.1;

        // C#: `new((Guid?)ids[PlayerUId] ?? Guid.Empty, (Guid)ids[InstanceId])`.
        c.instance_id = PalInstanceId {
            player_uid: entry.ids.require(PLAYER_UID)?.as_guid()?,
            instance_id: entry.ids.require(INSTANCE_ID)?.as_guid()?,
        };
        Ok(Some(c))
    }

    /// Passes a value to the entry's collectors. List values are converted as they come, as
    /// C# does (so a bad one fails even if the character is dropped later).
    fn visit_value(&mut self, path: &str, event: &Event<'_>) {
        let Some(entry) = &mut self.entry else {
            return;
        };
        entry.ids.visit(path, event, &mut self.warnings);
        entry.values.visit(path, event, &mut self.warnings);
        let mut error = None;
        for (emitter, list) in [&mut entry.passives, &mut entry.attacks, &mut entry.equipped] {
            if let Some(value) = emitter.visit(path, event) {
                match value.to_text() {
                    Ok(text) => list.push(text),
                    Err(e) => error = Some(e),
                }
            }
        }
        if let Some(value) = entry.old_owners.0.visit(path, event) {
            match value.as_guid() {
                Ok(id) => entry.old_owners.1.push(id),
                Err(e) => error = Some(e),
            }
        }
        if let Some(e) = error {
            self.fail(e);
        }
    }
}

// No `wants`: C# reads the whole file, so a damaged part elsewhere fails here too.
impl Handler for CharacterReader {
    fn event(&mut self, path: &str, event: &Event<'_>) {
        if self.error.is_some() {
            return;
        }
        let at_list = path == self.source.path();
        match (self.source, event) {
            (Source::World, Event::MapEntryBegin(_)) if at_list => self.begin_entry(),
            (Source::World, Event::MapEntryEnd(_)) if at_list => self.end_entry(),
            (Source::Storage, Event::ArrayBegin(meta)) if at_list => {
                self.struct_list = meta.structs.is_some();
            }
            (Source::Storage, Event::ArrayEntryBegin(_)) if at_list => {
                if self.struct_list {
                    self.begin_entry();
                }
            }
            (Source::Storage, Event::ArrayEntryEnd(_)) if at_list => self.end_entry(),
            _ => self.visit_value(path, event),
        }
    }
}

impl RawCharacter {
    /// The Pal this character is (C# `GvasCharacterInstance.ToPalInstance`), or `None` for
    /// humans' records, empty records (`None`), and species the game data doesn't know (with
    /// a warning). Passives and attacks the data doesn't know are kept as unrecognized (with
    /// a warning). A player's record has no species, which C# fails on, so it's an error.
    ///
    /// `external_container_id` is PalCalc's ID for a storage file's container; world Pals
    /// use their own container ID.
    pub fn to_pal(
        &self,
        db: &GameData,
        location_type: LocationType,
        external_container_id: Option<&str>,
        warnings: &mut Vec<String>,
    ) -> Result<Option<PalInstance>, String> {
        let Some(character_id) = self.character_id.as_deref() else {
            return Err("Object reference not set to an instance of an object.".into());
        };
        let species = remove_ignoring_ascii_case(character_id, "Boss_");
        if species == "None" || db.humans.contains(&species) {
            return Ok(None);
        }
        let Some(pal) = db.pal_by_internal_name(&species) else {
            warnings.push(format!("unrecognized pal '{species}', skipping"));
            return Ok(None);
        };

        let passives = self
            .passives
            .iter()
            .map(|name| {
                db.standard_passives()
                    .find(|&i| db.passive(i).internal_name == *name)
                    .map_or_else(
                        || {
                            warnings.push(format!(
                                "unrecognized passive skill '{name}' on pal {character_id}"
                            ));
                            PassiveRef::Unrecognized(name.clone())
                        },
                        PassiveRef::Known,
                    )
            })
            .collect();

        let mut attack = |stored: &String| {
            let name = stored.replace("EPalWazaID::", "");
            match db.attacks.iter().position(|a| a.internal_name == name) {
                Some(i) => AttackRef::Known(palcalc_data::AttackIdx(i as u32)),
                None => {
                    warnings.push(format!(
                        "unrecognized active skill '{name}' on pal {character_id}"
                    ));
                    AttackRef::Unrecognized(name)
                }
            }
        };
        let equipped_attacks: Vec<AttackRef> =
            self.equipped_attacks.iter().map(&mut attack).collect();
        // Learned attacks, then equipped ones (the game doesn't always list those as
        // learned), each once (C# compares attacks by internal name).
        let mut attacks: Vec<AttackRef> = Vec::new();
        for a in self
            .attacks
            .iter()
            .map(&mut attack)
            .chain(equipped_attacks.clone())
        {
            let name = attack_internal_name(db, &a);
            if !attacks.iter().any(|b| attack_internal_name(db, b) == name) {
                attacks.push(a);
            }
        }

        let gender = match &self.gender {
            None => Gender::None,
            Some(g) if g.to_ascii_lowercase().contains("female") => Gender::Female,
            Some(_) => Gender::Male,
        };

        Ok(Some(PalInstance {
            pal,
            instance_id: Some(self.instance_id),
            external_container_id: external_container_id.map(str::to_owned),
            nickname: self.nickname.clone(),
            level: self.level,
            owner_player_id: self
                .owner_player_id
                .or(self.old_owner_player_ids.first().copied())
                .map(|id| id.to_string()),
            location: PalLocation {
                container_id: match external_container_id {
                    Some(id) => id.to_owned(),
                    // (C# prints a missing `Guid?` as "")
                    None => self
                        .container_id
                        .map(|id| id.to_string())
                        .unwrap_or_default(),
                },
                location_type,
                index: self.slot_index,
            },
            gender,
            passives,
            rank: self.rank.unwrap_or(1),
            attacks,
            equipped_attacks,
            // An expedition ID can be left on Pals moved to storage, but only Palbox Pals
            // can go on one.
            is_on_expedition: location_type == LocationType::Palbox && self.on_expedition_object,
            iv_hp: self.talent_hp.unwrap_or(0),
            iv_shot: self.talent_shot.unwrap_or(0),
            iv_defense: self.talent_defense.unwrap_or(0),
            iv_melee: self.talent_melee.unwrap_or(0),
        }))
    }
}

fn attack_internal_name<'a>(db: &'a GameData, attack: &'a AttackRef) -> &'a str {
    match attack {
        AttackRef::Known(i) => &db.attack(*i).internal_name,
        AttackRef::Unrecognized(name) => name,
        AttackRef::Random => palcalc_data::RANDOM_INTERNAL_NAME,
    }
}

/// Every `what` in `text` removed, matching ASCII letters in any case, left to right (C#
/// `Replace(what, "", InvariantCultureIgnoreCase)` for the plain ASCII names saves use).
fn remove_ignoring_ascii_case(text: &str, what: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if rest.len() >= what.len()
            && rest.is_char_boundary(what.len())
            && rest[..what.len()].eq_ignore_ascii_case(what)
        {
            rest = &rest[what.len()..];
        } else {
            let c = rest.chars().next().expect("not empty");
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boss_prefixes_go_in_any_case() {
        assert_eq!(
            remove_ignoring_ascii_case("BOSS_SheepBall", "Boss_"),
            "SheepBall"
        );
        assert_eq!(remove_ignoring_ascii_case("boss_Boss_X", "Boss_"), "X");
        assert_eq!(remove_ignoring_ascii_case("BBoss__", "Boss_"), "B_");
        assert_eq!(remove_ignoring_ascii_case("Sheep", "Boss_"), "Sheep");
    }
}
