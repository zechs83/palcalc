//! Everything C#'s `LevelSaveFile.ReadRawCharacterData` reads from `Level.sav`, in one pass:
//! characters (characters.rs), Pal containers (`PalContainerVisitor`), guilds
//! (`GroupVisitor`), bases (`BaseVisitor`), and map objects (`MapObjectVisitor`).
//!
//! Each reader copies its C# visitor's rules: which paths it looks at (some ignoring case,
//! some not), which entries it starts and ends, and where C# would throw.

use palcalc_gvas::{Event, GroupType, Guid, Handler, Vector};

use crate::characters::{CharacterReader, Source};
use crate::collect::Collector;
use crate::value::Value;
use crate::{PalInstanceId, RawCharacter};

/// One slot of a Pal container (C# `PalContainerSlot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerSlot {
    /// The Pal in it; `None` for an empty slot.
    pub instance_id: Option<PalInstanceId>,
    pub slot_index: i32,
}

/// A Pal container as stored (C# `RawPalContainerContents`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerContents {
    pub id: String,
    /// Its size (`SlotNum`), or the number of slots listed when it isn't stored.
    pub max_entries: i32,
    pub slots: Vec<ContainerSlot>,
}

/// A player guild (C# `GuildInstance`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuildInstance {
    pub id: String,
    pub internal_name: String,
    pub name: Option<String>,
    pub owner_id: String,
    pub member_ids: Vec<String>,
}

/// A base as stored (C# `GvasBaseInstance`). Values its blocks don't give stay zero.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RawBase {
    /// The base's ID (the map key), as text.
    pub id: Option<String>,
    pub position: Vector,
    pub state: u8,
    pub owner_group_id: Guid,
    pub owner_map_object_instance_id: Guid,
    pub current_order_type: u8,
    /// The container its working Pals are in.
    pub container_id: Guid,
}

/// A map object of the kinds PalCalc reads: Palboxes, viewing cages, and the storage
/// terminals (C# `GvasMapObject`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapObject {
    pub world_location: Vector,
    /// `PalBoxV2`, `DisplayCharacter`, `GlobalPalStorage`, or `DimensionPalStorage`.
    pub object_id: Option<String>,
    pub instance_id: Guid,
    pub concrete_model_instance_id: Guid,
    pub owner_base_id: Guid,
    pub owner_group_id: Guid,
    pub builder_player_id: Guid,
    pub current_hp: i32,
    pub max_hp: i32,
    /// The container it holds Pals in, if any.
    pub pal_container_id: Option<Guid>,
}

/// The map object kind of viewing cages.
pub const VIEWING_CAGE_OBJECT_ID: &str = "DisplayCharacter";
/// The map objects kept (C# passes these to `MapObjectVisitor`).
const WANTED_OBJECTS: [&str; 4] = [
    "PalBoxV2",
    VIEWING_CAGE_OBJECT_ID,
    "GlobalPalStorage",
    "DimensionPalStorage",
];

/// What `Level.sav` holds, as stored (C# `RawLevelSaveData`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RawWorld {
    pub characters: Vec<RawCharacter>,
    pub containers: Vec<ContainerContents>,
    pub guilds: Vec<GuildInstance>,
    pub bases: Vec<RawBase>,
    pub map_objects: Vec<MapObject>,
}

const NULL_REFERENCE: &str = "Object reference not set to an instance of an object.";

fn starts_with_ignoring_ascii_case(text: &str, start: &str) -> bool {
    text.len() >= start.len()
        && text.is_char_boundary(start.len())
        && text[..start.len()].eq_ignore_ascii_case(start)
}

// --- Containers ---

const CONTAINERS: &str = ".worldSaveData.CharacterContainerSaveData";
const SLOTS: &str = ".worldSaveData.CharacterContainerSaveData.Value.Slots";
const CONTAINER_KEYS: &[&str] = &[".Key.ID", ".Value.SlotNum"];

struct ContainerEntry {
    values: Collector,
    slots: Vec<ContainerSlot>,
    /// The slot being read (C# only starts one for lists of structures).
    slot: Option<ContainerSlot>,
    /// Slots without a stored index, numbered in order.
    unnumbered: i32,
    struct_slots: bool,
}

#[derive(Default)]
struct ContainerReader {
    entry: Option<ContainerEntry>,
    containers: Vec<ContainerContents>,
}

impl ContainerReader {
    fn event(&mut self, path: &str, event: &Event<'_>, r: &mut Common) {
        if path == CONTAINERS {
            match event {
                Event::MapEntryBegin(_) => {
                    self.entry = Some(ContainerEntry {
                        values: Collector::new(CONTAINERS, CONTAINER_KEYS, true),
                        slots: Vec::new(),
                        slot: None,
                        unnumbered: 0,
                        struct_slots: false,
                    });
                    return;
                }
                Event::MapEntryEnd(_) => {
                    if let Some(entry) = self.entry.take() {
                        match finish_container(entry) {
                            Ok(c) => self.containers.push(c),
                            Err(e) => r.fail(e),
                        }
                    }
                    return;
                }
                _ => {}
            }
        }
        let Some(entry) = &mut self.entry else {
            return;
        };
        entry.values.visit(path, event, &mut r.warnings);
        // C# `SlotInstanceIdEmittingVisitor`: everything under the slot list.
        if !path.starts_with(SLOTS) {
            return;
        }
        match event {
            Event::ArrayBegin(meta) if path == SLOTS => entry.struct_slots = meta.structs.is_some(),
            Event::ArrayEntryBegin(_) if path == SLOTS => {
                if entry.struct_slots {
                    entry.slot = Some(ContainerSlot {
                        instance_id: None,
                        slot_index: -1,
                    });
                }
            }
            Event::ArrayEntryEnd(_) if path == SLOTS => match entry.slot.take() {
                None => r.fail(NULL_REFERENCE.into()),
                Some(mut slot) => {
                    if slot.slot_index < 0 {
                        slot.slot_index = entry.unnumbered;
                        entry.unnumbered += 1;
                    }
                    entry.slots.push(slot);
                }
            },
            Event::CharacterContainer(c) => match &mut entry.slot {
                None => r.fail(NULL_REFERENCE.into()),
                Some(slot) => {
                    let id = PalInstanceId {
                        player_uid: c.player_uid,
                        instance_id: c.instance_id,
                    };
                    if id != PalInstanceId::default() {
                        slot.instance_id = Some(id);
                    }
                }
            },
            _ => {
                // The slot's index, while a slot is open (C# only adds this emitter then).
                let Some(slot) = &mut entry.slot else {
                    return;
                };
                if path.strip_prefix(SLOTS) != Some(".Slots.SlotIndex") {
                    return;
                }
                if let Some(v) = Value::emitted(event) {
                    match v.to_i32() {
                        Ok(i) => slot.slot_index = i,
                        Err(e) => r.fail(e),
                    }
                }
            }
        }
    }
}

fn finish_container(entry: ContainerEntry) -> Result<ContainerContents, String> {
    let id = entry.values.require(0)?.to_text()?;
    let max_entries = match entry.values.get(1) {
        Some(v) => v.to_i32()?,
        None => entry.slots.len() as i32,
    };
    Ok(ContainerContents {
        id,
        max_entries,
        slots: entry.slots,
    })
}

// --- Guilds ---

const GROUPS: &str = ".worldSaveData.GroupSaveDataMap.Value";

fn guild(path: &str, event: &Event<'_>, guilds: &mut Vec<GuildInstance>, r: &mut Common) {
    let Event::Group(g) = event else {
        return;
    };
    if path != GROUPS || g.group_type != GroupType::Guild {
        return;
    }
    // (C# compares a `byte?` with 0: a missing one counts as different)
    if g.org_type != Some(0) {
        return;
    }
    let Some(members) = &g.members else {
        r.fail("Value cannot be null. (Parameter 'source')".into());
        return;
    };
    guilds.push(GuildInstance {
        id: g.id.to_string(),
        internal_name: g.group_name.clone(),
        name: g.guild_name.clone(),
        // (C# prints a missing `Guid?` as "")
        owner_id: g
            .admin_player_uid
            .map(|id| id.to_string())
            .unwrap_or_default(),
        member_ids: members.iter().map(|m| m.player_uid.to_string()).collect(),
    });
}

// --- Bases ---

const BASES: &str = ".worldSaveData.BaseCampSaveData";

#[derive(Default)]
struct BaseReader {
    base: Option<RawBase>,
    bases: Vec<RawBase>,
}

impl BaseReader {
    fn event(&mut self, path: &str, event: &Event<'_>, r: &mut Common) {
        if path == BASES {
            match event {
                Event::MapEntryBegin(_) => {
                    if self.base.is_some() {
                        r.warnings.push(
                            "Started a new Base entry before the previous Base was finished".into(),
                        );
                    }
                    self.base = Some(RawBase::default());
                    return;
                }
                Event::MapEntryEnd(_) => {
                    match self.base.take() {
                        Some(b) => self.bases.push(b),
                        None => r
                            .warnings
                            .push("Reached end of Base entry but no data was being tracked".into()),
                    }
                    return;
                }
                _ => {}
            }
        }
        let Some(base) = &mut self.base else {
            return;
        };
        let Some(rest) = path.strip_prefix(BASES) else {
            return;
        };
        match (rest, event) {
            (".Value.RawData", Event::BaseCamp(b)) => {
                base.position = b.transform.translation;
                base.owner_map_object_instance_id = b.owner_map_object_instance_id;
                base.owner_group_id = b.group_id_belong_to;
                base.state = b.state;
            }
            (".Value.WorkerDirector.RawData", Event::WorkerDirector(w)) => {
                base.container_id = w.container_id;
                base.current_order_type = w.current_order_type;
            }
            (".Key", _) => {
                if let Some(v) = Value::emitted(event) {
                    match v.to_text() {
                        Ok(id) => base.id = Some(id),
                        Err(e) => r.fail(e),
                    }
                }
            }
            _ => {}
        }
    }
}

// --- Map objects ---

const MAP_OBJECTS: &str = ".worldSaveData.MapObjectSaveData";
const MAP_OBJECT: &str = ".worldSaveData.MapObjectSaveData.MapObjectSaveData";
const MAP_OBJECT_ID: &str = ".worldSaveData.MapObjectSaveData.MapObjectSaveData.MapObjectId";
const MODEL: &str = ".worldSaveData.MapObjectSaveData.MapObjectSaveData.Model.RawData";
const MODULE_KEY: &str =
    ".worldSaveData.MapObjectSaveData.MapObjectSaveData.ConcreteModel.ModuleMap.Key";
const CONTAINER_MODULE: &str = "EPalMapObjectConcreteModelModuleType::CharacterContainer";

/// C# `MapObjectEntryVisitor`: one map object being read.
struct MapObjectEntry {
    object: MapObject,
    /// Not a wanted kind: C# stops looking at the rest (but its ID).
    rejected: bool,
    /// Just after the container module's key: the next bytes are its container ID.
    collecting: bool,
    container_bytes: Option<Vec<u8>>,
}

impl MapObjectEntry {
    /// Whether C#'s entry visitor takes events at `path`.
    fn matches(&self, path: &str) -> bool {
        (!self.rejected && starts_with_ignoring_ascii_case(path, MAP_OBJECT))
            || path.eq_ignore_ascii_case(MAP_OBJECT_ID)
    }

    fn event(&mut self, path: &str, event: &Event<'_>) {
        if !self.matches(path) {
            return;
        }
        let eq = |p: &str| path.eq_ignore_ascii_case(p);
        // `path` is the entry's path followed by `rest`, ignoring case.
        let at = |rest: &str| {
            path.len() == MAP_OBJECT.len() + rest.len()
                && path.is_char_boundary(MAP_OBJECT.len())
                && path[..MAP_OBJECT.len()].eq_ignore_ascii_case(MAP_OBJECT)
                && path[MAP_OBJECT.len()..].eq_ignore_ascii_case(rest)
        };
        match event {
            Event::Str(v) => {
                if eq(MAP_OBJECT_ID) {
                    self.object.object_id = Some((*v).to_owned());
                    self.rejected = !WANTED_OBJECTS.contains(v);
                } else if path == MODULE_KEY && *v == CONTAINER_MODULE {
                    self.collecting = true;
                }
            }
            Event::ByteArray(bytes) => {
                if self.collecting && !bytes.is_empty() {
                    self.container_bytes = Some(bytes.to_vec());
                }
            }
            Event::ArrayEnd(_) => self.collecting = false,
            Event::Vector(v) if at(".WorldLocation") => self.object.world_location = *v,
            Event::Guid(g) if at(".MapObjectInstanceId") => self.object.instance_id = *g,
            Event::Guid(g) if at(".MapObjectConcreteModelInstanceId") => {
                self.object.concrete_model_instance_id = *g;
            }
            Event::MapModel(m) if path == MODEL => {
                self.object.owner_base_id = m.base_camp_id_belong_to;
                self.object.owner_group_id = m.group_id_belong_to;
                self.object.builder_player_id = m.build_player_uid;
                self.object.current_hp = m.current_hp;
                self.object.max_hp = m.max_hp;
            }
            _ => {}
        }
    }

    /// C#'s `Exit`: the container ID from its bytes (the first 16; fewer is a warning).
    fn finish(mut self, warnings: &mut Vec<String>) -> MapObject {
        self.object.pal_container_id = self.container_bytes.and_then(|b| match b.get(..16) {
            Some(id) => Some(Guid(id.try_into().expect("16 bytes"))),
            None => {
                warnings.push("Error while trying to parse map object container ID".into());
                None
            }
        });
        self.object
    }
}

#[derive(Default)]
struct MapObjectReader {
    entry: Option<MapObjectEntry>,
    struct_list: bool,
    objects: Vec<MapObject>,
}

impl MapObjectReader {
    fn event(&mut self, path: &str, event: &Event<'_>, r: &mut Common) {
        if path == MAP_OBJECTS {
            match event {
                Event::ArrayBegin(meta) => self.struct_list = meta.structs.is_some(),
                // C# only starts an entry for lists of structures.
                Event::ArrayEntryBegin(_) if self.struct_list => {
                    if self.entry.is_some() {
                        r.warnings.push(
                            "Starting new map object entry but the previous entry wasn't finished"
                                .into(),
                        );
                    }
                    self.entry = Some(MapObjectEntry {
                        object: MapObject::default(),
                        rejected: false,
                        collecting: false,
                        container_bytes: None,
                    });
                    return;
                }
                Event::ArrayEntryEnd(_) => {
                    match self.entry.take() {
                        None => r.warnings.push(
                            "Reached end of map object entry but no data was being tracked".into(),
                        ),
                        Some(entry) => {
                            let object = entry.finish(&mut r.warnings);
                            if object
                                .object_id
                                .as_deref()
                                .is_some_and(|id| WANTED_OBJECTS.contains(&id))
                            {
                                self.objects.push(object);
                            }
                        }
                    }
                    return;
                }
                _ => {}
            }
        }
        if let Some(entry) = &mut self.entry {
            entry.event(path, event);
        }
    }
}

// --- All of them ---

/// What the readers share: the first failure and the warnings.
#[derive(Default)]
struct Common {
    error: Option<String>,
    warnings: Vec<String>,
}

impl Common {
    fn fail(&mut self, error: String) {
        if self.error.is_none() {
            self.error = Some(error);
        }
    }
}

pub(crate) struct WorldReader {
    characters: CharacterReader,
    containers: ContainerReader,
    guilds: Vec<GuildInstance>,
    bases: BaseReader,
    map_objects: MapObjectReader,
    common: Common,
}

impl WorldReader {
    pub(crate) fn new() -> Self {
        WorldReader {
            characters: CharacterReader::new(Source::World),
            containers: ContainerReader::default(),
            guilds: Vec::new(),
            bases: BaseReader::default(),
            map_objects: MapObjectReader::default(),
            common: Common::default(),
        }
    }

    /// What was read, or the first thing C# would have thrown on; warnings go to `warnings`.
    pub(crate) fn finish(mut self, warnings: &mut Vec<String>) -> Result<RawWorld, String> {
        // (the readers look at different parts of the file, so their warnings are kept apart)
        warnings.append(&mut self.common.warnings);
        warnings.append(&mut self.characters.warnings);
        if let Some(e) = self.common.error.or(self.characters.error) {
            return Err(e);
        }
        Ok(RawWorld {
            characters: self.characters.characters,
            containers: self.containers.containers,
            guilds: self.guilds,
            bases: self.bases.bases,
            map_objects: self.map_objects.objects,
        })
    }
}

impl Handler for WorldReader {
    /// Every path, but a map object's model: C# only decodes that block when a visitor wants
    /// it, which here is the current map object's, until it turns out to be an unwanted kind.
    /// (Saying no here also hides the model's other events, which no C# visitor takes
    /// either.)
    fn matches(&self, path: &str) -> bool {
        if path != MODEL {
            return true;
        }
        self.map_objects
            .entry
            .as_ref()
            .is_some_and(|e| e.matches(path))
    }

    /// Each reader in C#'s visitor order. C# stops reading at the first exception, so
    /// nothing is read after a failure.
    fn event(&mut self, path: &str, event: &Event<'_>) {
        let failed = |r: &Self| r.common.error.is_some() || r.characters.error.is_some();
        if failed(self) {
            return;
        }
        self.containers.event(path, event, &mut self.common);
        if failed(self) {
            return;
        }
        self.characters.event(path, event);
        if failed(self) {
            return;
        }
        guild(path, event, &mut self.guilds, &mut self.common);
        self.bases.event(path, event, &mut self.common);
        if failed(self) {
            return;
        }
        self.map_objects.event(path, event, &mut self.common);
    }
}
