//! What the reader reports while it walks a save: each value it meets, and where groups of
//! values (structures, lists, maps, sets) begin and end, each with the path where it was
//! found. This is the C# `IVisitor` interface, one method per event; C#'s visitors that
//! start other visitors become plain state kept by the [`Handler`].

use std::borrow::Cow;

use crate::custom::{BaseCamp, CharacterContainer, Group, MapModel, WorkerDirector};
use crate::{Color, Guid, LinearColor, Quat, Vector};

/// Receives the reader's events.
///
/// Paths are the property names from the start of the save, each after a `.`, as in C#:
/// `.worldSaveData.CharacterSaveParameterMap.Value.RawData`. Map keys and values add `.Key`
/// and `.Value`; list entries add the list's entry name; sets of structures add
/// `.StructProperty`.
pub trait Handler {
    /// Whether this handler takes the events at exactly `path` (C#'s `IVisitor.Matches`).
    fn matches(&self, path: &str) -> bool {
        let _ = path;
        true
    }

    /// Whether this handler may want anything at `path` or below it. When it says no, the
    /// reader jumps over the whole property by its stored size, without reading it (the C#
    /// reader reads everything). The default reads everything.
    fn wants(&self, path: &str) -> bool {
        let _ = path;
        true
    }

    /// One event at `path`. Only called when [`Handler::matches`] said yes.
    fn event(&mut self, path: &str, event: &Event<'_>);
}

/// One thing the reader met. Values borrow from the save where they can.
#[derive(Debug, Clone, PartialEq)]
pub enum Event<'e> {
    Byte(u8),
    Int(i32),
    UInt16(u16),
    UInt32(u32),
    Int64(i64),
    UInt64(u64),
    /// A `FixedPoint64Property`. The C# reader reads 4 bytes of it (and reports it through
    /// `VisitDouble`, as a whole number); so does this one. None appear in known saves.
    FixedPoint64(i32),
    Float(f32),
    /// Text: a `StrProperty`, `NameProperty`, the value of an `EnumProperty`, a
    /// `ByteProperty` with an enum type, or one entry of a list of names or enums.
    Str(&'e str),
    Bool(bool),
    Guid(Guid),
    DateTime(u64),
    Vector(Vector),
    Quat(Quat),
    LinearColor(LinearColor),
    Color(Color),
    /// A list of bytes, all at once (often a block with more data inside).
    ByteArray(&'e [u8]),

    EnumBegin(&'e EnumMeta<'e>),
    EnumEnd(&'e EnumMeta<'e>),
    StructBegin(&'e StructMeta<'e>),
    StructEnd(&'e StructMeta<'e>),
    ArrayBegin(&'e ArrayMeta<'e>),
    ArrayEnd(&'e ArrayMeta<'e>),
    /// Reported at the list's own path; the entry's values come at the entry path.
    ArrayEntryBegin(u32),
    ArrayEntryEnd(u32),
    MapBegin(&'e MapMeta<'e>),
    MapEnd(&'e MapMeta<'e>),
    MapEntryBegin(u32),
    MapEntryEnd(u32),
    SetBegin(&'e SetMeta<'e>),
    SetEnd(&'e SetMeta<'e>),
    SetEntryBegin(u32),
    SetEntryEnd(u32),

    /// One character's data (a Pal or a player) starts: the block at
    /// `.worldSaveData.CharacterSaveParameterMap.Value.RawData`, whose properties follow.
    CharacterBegin,
    /// The character's data ended; the ID after it is its group.
    CharacterEnd {
        group_id: Guid,
    },
    /// The six blocks below have no property names inside; each is read whole.
    CharacterContainer(&'e CharacterContainer),
    Group(&'e Group),
    BaseCamp(&'e BaseCamp),
    WorkerDirector(&'e WorkerDirector),
    MapModel(&'e MapModel),
}

/// An `EnumProperty`.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumMeta<'a> {
    pub enum_type: Cow<'a, str>,
    pub id: Option<Guid>,
}

/// A `StructProperty`.
#[derive(Debug, Clone, PartialEq)]
pub struct StructMeta<'a> {
    pub struct_type: Cow<'a, str>,
    pub struct_type_id: Guid,
    pub id: Option<Guid>,
}

/// An `ArrayProperty`.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrayMeta<'a> {
    /// The entries' type, such as `StructProperty`, `NameProperty`, or `ByteProperty`.
    pub array_type: Cow<'a, str>,
    pub id: Option<Guid>,
    /// For lists of structures: the header in front of the entries.
    pub structs: Option<ArrayStructs<'a>>,
}

/// The header in front of a list of structures.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrayStructs<'a> {
    /// The entries' name, added to the path of each entry's values.
    pub prop_name: Cow<'a, str>,
    pub prop_type: Cow<'a, str>,
    /// The structures' type, such as `Vector` or a game type.
    pub type_name: Cow<'a, str>,
    pub content_id: Guid,
}

/// A `MapProperty`.
#[derive(Debug, Clone, PartialEq)]
pub struct MapMeta<'a> {
    pub key_type: Cow<'a, str>,
    pub value_type: Cow<'a, str>,
    /// For structure keys and values, their type; maps don't store it, so it comes from
    /// the table in [`crate::type_hint`] (or `Guid` keys and property-list values).
    pub key_struct_type: Option<&'static str>,
    pub value_struct_type: Option<&'static str>,
    pub id: Option<Guid>,
}

/// A `SetProperty`.
#[derive(Debug, Clone, PartialEq)]
pub struct SetMeta<'a> {
    pub set_type: Cow<'a, str>,
    /// For sets of structures, their type (from [`crate::type_hint`], like maps).
    pub struct_type: Option<&'static str>,
    pub id: Option<Guid>,
}
