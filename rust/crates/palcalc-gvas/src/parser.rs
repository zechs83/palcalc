//! Walks the properties of a save, like PalCalc.SaveReader's `FArchiveReader.cs`, and
//! reports each event to the [`Handler`].
//!
//! Each property is a name, a type name, and a size (8 bytes), then a header that depends
//! on the type, then the value. A property list ends with the name `None`.
//!
//! Differences from C#, on purpose:
//! - A handler can say it doesn't want a property ([`Handler::wants`]): it is jumped over
//!   by its size instead of being read.
//! - C#'s visitors receive a `VisitLiteralProperty` call before each single value, with the
//!   same value; nothing uses it, so there is no event for it here.

use std::borrow::Cow;

use crate::custom::{
    self, BaseCamp, CharacterContainer, Custom, Group, GroupType, MapModel, WorkerDirector,
};
use crate::events::{
    ArrayMeta, ArrayStructs, EnumMeta, Event, Handler, MapMeta, SetMeta, StructMeta,
};
use crate::reader::Reader;
use crate::{Error, type_hint};

/// What a property turned out to be, for the readers that look inside it.
enum Prop<'a> {
    Other,
    /// An `EnumProperty`'s value.
    Enum(Cow<'a, str>),
    /// A list of bytes.
    Bytes(&'a [u8]),
}

pub(crate) struct Parser<'a, 'h> {
    pub(crate) r: Reader<'a>,
    path: String,
    handler: &'h mut dyn Handler,
    check_sizes: bool,
    /// Inside a group's properties, which C# reads with no visitors and keeps whole: no
    /// events, nothing jumped over.
    silent: bool,
}

/// Reads the header in front of a property's value, which its size doesn't count.
fn skip_header(r: &mut Reader<'_>, type_name: &str) -> Result<(), Error> {
    match type_name {
        "StructProperty" => {
            r.string()?;
            r.guid()?;
        }
        "ArrayProperty" | "SetProperty" | "EnumProperty" | "ByteProperty" => {
            r.string()?;
        }
        "MapProperty" => {
            r.string()?;
            r.string()?;
        }
        "BoolProperty" => {
            r.bool()?;
        }
        "IntProperty"
        | "UInt16Property"
        | "UInt32Property"
        | "Int64Property"
        | "UInt64Property"
        | "FixedPoint64Property"
        | "FloatProperty"
        | "StrProperty"
        | "NameProperty" => {}
        _ => return Err(r.invalid(format!("Unrecognized type name: {type_name}"))),
    }
    r.optional_guid()?;
    Ok(())
}

impl<'a, 'h> Parser<'a, 'h> {
    pub(crate) fn new(r: Reader<'a>, handler: &'h mut dyn Handler, check_sizes: bool) -> Self {
        Parser {
            r,
            path: String::new(),
            handler,
            check_sizes,
            silent: false,
        }
    }

    fn emit(&mut self, event: Event<'_>) {
        if !self.silent && self.handler.matches(&self.path) {
            self.handler.event(&self.path, &event);
        }
    }

    fn wants(&self) -> bool {
        self.silent || self.handler.wants(&self.path)
    }

    /// Adds `.name` to the path; returns the length to go back to.
    fn push(&mut self, name: &str) -> usize {
        let len = self.path.len();
        self.path.push('.');
        self.path.push_str(name);
        len
    }

    fn hint_at(&mut self, name: &str) -> Option<&'static str> {
        let len = self.push(name);
        let hint = type_hint(&self.path);
        self.path.truncate(len);
        hint
    }

    /// Properties until `None` (C#'s `ReadPropertiesUntilEnd`).
    pub(crate) fn properties(&mut self) -> Result<(), Error> {
        loop {
            let name = self.r.string()?;
            if name == "None" {
                return Ok(());
            }
            let type_name = self.r.string()?;
            let size = self.r.u64()?;
            let len = self.push(&name);
            let start = self.r.pos();
            self.property(&type_name, size, false)?;
            if self.check_sizes {
                self.check_size(start, &type_name, size)?;
            }
            self.path.truncate(len);
        }
    }

    /// For tests: whether the property just read used exactly its stored size, which jumping
    /// over properties relies on.
    fn check_size(&self, start: usize, type_name: &str, size: u64) -> Result<(), Error> {
        let mut header = self.r.clone();
        header.set_pos(start);
        skip_header(&mut header, type_name)?;
        let used = (self.r.pos() - header.pos()) as u64;
        if used != size {
            return Err(Error::Invalid {
                offset: start,
                message: format!(
                    "{} ({type_name}) used {used} bytes but its size says {size}",
                    self.path
                ),
            });
        }
        Ok(())
    }

    /// One property's header and value (C#'s `ReadProperty`). `nested` is set when one of
    /// the block readers reads the list of bytes it decodes.
    fn property(&mut self, type_name: &str, size: u64, nested: bool) -> Result<Prop<'a>, Error> {
        if !nested {
            if !self.wants() {
                skip_header(&mut self.r, type_name)?;
                self.r.skip(size)?;
                return Ok(Prop::Other);
            }
            if let Some(c) = custom::custom_at(&self.path) {
                self.custom(c, type_name, size)?;
                return Ok(Prop::Other);
            }
        }
        match type_name {
            "IntProperty" => {
                self.r.optional_guid()?;
                let v = self.r.i32()?;
                self.emit(Event::Int(v));
            }
            "UInt16Property" => {
                self.r.optional_guid()?;
                let v = self.r.u16()?;
                self.emit(Event::UInt16(v));
            }
            "UInt32Property" => {
                self.r.optional_guid()?;
                let v = self.r.u32()?;
                self.emit(Event::UInt32(v));
            }
            "Int64Property" => {
                self.r.optional_guid()?;
                let v = self.r.i64()?;
                self.emit(Event::Int64(v));
            }
            "UInt64Property" => {
                self.r.optional_guid()?;
                let v = self.r.u64()?;
                self.emit(Event::UInt64(v));
            }
            "FixedPoint64Property" => {
                self.r.optional_guid()?;
                let v = self.r.i32()?;
                self.emit(Event::FixedPoint64(v));
            }
            "FloatProperty" => {
                self.r.optional_guid()?;
                let v = self.r.f32()?;
                self.emit(Event::Float(v));
            }
            "StrProperty" | "NameProperty" => {
                self.r.optional_guid()?;
                let v = self.r.string()?;
                self.emit(Event::Str(&v));
            }
            "BoolProperty" => {
                // The value comes before the ID here.
                let v = self.r.bool()?;
                self.r.optional_guid()?;
                self.emit(Event::Bool(v));
            }
            "EnumProperty" => {
                let meta = EnumMeta {
                    enum_type: self.r.string()?,
                    id: self.r.optional_guid()?,
                };
                self.emit(Event::EnumBegin(&meta));
                let v = self.r.string()?;
                self.emit(Event::Str(&v));
                self.emit(Event::EnumEnd(&meta));
                return Ok(Prop::Enum(v));
            }
            "ByteProperty" => {
                let enum_type = self.r.string()?;
                self.r.optional_guid()?;
                if enum_type == "None" {
                    let v = self.r.u8()?;
                    self.emit(Event::Byte(v));
                } else {
                    let v = self.r.string()?;
                    self.emit(Event::Str(&v));
                }
            }
            "StructProperty" => self.struct_property()?,
            "ArrayProperty" => return self.array(size),
            "MapProperty" => self.map()?,
            "SetProperty" => self.set()?,
            _ => {
                return Err(self.r.invalid(format!(
                    "Unrecognized type name: {type_name} at {}",
                    self.path
                )));
            }
        }
        Ok(Prop::Other)
    }

    fn struct_property(&mut self) -> Result<(), Error> {
        let meta = StructMeta {
            struct_type: self.r.string()?,
            struct_type_id: self.r.guid()?,
            id: self.r.optional_guid()?,
        };
        self.emit(Event::StructBegin(&meta));
        self.struct_value(&meta.struct_type)?;
        self.emit(Event::StructEnd(&meta));
        Ok(())
    }

    /// A structure's value: a few built-in types, a block reader, or a property list.
    fn struct_value(&mut self, struct_type: &str) -> Result<(), Error> {
        match struct_type {
            "DateTime" => {
                let v = self.r.u64()?;
                self.emit(Event::DateTime(v));
            }
            "Vector" => {
                let v = self.r.vector()?;
                self.emit(Event::Vector(v));
            }
            "Quat" => {
                let v = self.r.quat()?;
                self.emit(Event::Quat(v));
            }
            "LinearColor" => {
                let v = self.r.linear_color()?;
                self.emit(Event::LinearColor(v));
            }
            "Color" => {
                let v = self.r.color()?;
                self.emit(Event::Color(v));
            }
            "Guid" => {
                let v = self.r.guid()?;
                self.emit(Event::Guid(v));
            }
            _ => match custom::custom_at(&self.path) {
                Some(c) => self.custom(c, struct_type, 0)?,
                None => self.properties()?,
            },
        }
        Ok(())
    }

    /// A map key or value, or a structure in a set (C#'s `ReadPropValue`): no header.
    fn prop_value(&mut self, type_name: &str, struct_type: Option<&str>) -> Result<(), Error> {
        match type_name {
            "StructProperty" => self.struct_value(struct_type.unwrap_or("StructProperty"))?,
            "NameProperty" | "EnumProperty" => {
                let v = self.r.string()?;
                self.emit(Event::Str(&v));
            }
            "IntProperty" => {
                let v = self.r.i32()?;
                self.emit(Event::Int(v));
            }
            "BoolProperty" => {
                let v = self.r.bool()?;
                self.emit(Event::Bool(v));
            }
            "FloatProperty" => {
                let v = self.r.f32()?;
                self.emit(Event::Float(v));
            }
            "UInt16Property" => {
                let v = self.r.u16()?;
                self.emit(Event::UInt16(v));
            }
            "UInt32Property" => {
                let v = self.r.u32()?;
                self.emit(Event::UInt32(v));
            }
            "Int64Property" => {
                let v = self.r.i64()?;
                self.emit(Event::Int64(v));
            }
            _ => {
                return Err(self.r.invalid(format!(
                    "Unrecognized type name: {type_name} at {}",
                    self.path
                )));
            }
        }
        Ok(())
    }

    /// A count that C# converts to a 32-bit signed number with an overflow check.
    fn count(&mut self) -> Result<u32, Error> {
        let count = self.r.u32()?;
        if count > i32::MAX as u32 {
            return Err(self.r.invalid(format!("count {count} is too large")));
        }
        Ok(count)
    }

    fn array(&mut self, size: u64) -> Result<Prop<'a>, Error> {
        let array_type = self.r.string()?;
        let id = self.r.optional_guid()?;
        let count = self.count()?;

        if array_type == "StructProperty" {
            let prop_name = self.r.string()?;
            let prop_type = self.r.string()?;
            self.r.u64()?;
            let type_name = self.r.string()?;
            let content_id = self.r.guid()?;
            self.r.bytes_up_to(1);
            let meta = ArrayMeta {
                array_type,
                id,
                structs: Some(ArrayStructs {
                    prop_name,
                    prop_type,
                    type_name,
                    content_id,
                }),
            };
            let structs = meta.structs.as_ref().expect("just set");
            self.emit(Event::ArrayBegin(&meta));
            for i in 0..count {
                self.emit(Event::ArrayEntryBegin(i));
                let len = self.push(&structs.prop_name);
                self.struct_value(&structs.type_name)?;
                self.path.truncate(len);
                self.emit(Event::ArrayEntryEnd(i));
            }
            self.emit(Event::ArrayEnd(&meta));
            return Ok(Prop::Other);
        }

        let meta = ArrayMeta {
            array_type,
            id,
            structs: None,
        };
        self.emit(Event::ArrayBegin(&meta));
        let mut bytes = None;
        match &*meta.array_type {
            "NameProperty" | "EnumProperty" => {
                for i in 0..count {
                    let v = self.r.string()?;
                    self.emit(Event::ArrayEntryBegin(i));
                    self.emit(Event::Str(&v));
                    self.emit(Event::ArrayEntryEnd(i));
                }
            }
            "Guid" => {
                for i in 0..count {
                    let v = self.r.guid()?;
                    self.emit(Event::ArrayEntryBegin(i));
                    self.emit(Event::Guid(v));
                    self.emit(Event::ArrayEntryEnd(i));
                }
            }
            "ByteProperty" => {
                // C# subtracts without an overflow check.
                if count as u64 != size.wrapping_sub(4) {
                    return Err(self.r.invalid("Labelled ByteProperty not implemented"));
                }
                let v = self.r.bytes_up_to(count as usize);
                self.emit(Event::ByteArray(v));
                bytes = Some(v);
            }
            other => {
                return Err(self
                    .r
                    .invalid(format!("Unknown array type: {other} at {}", self.path)));
            }
        }
        self.emit(Event::ArrayEnd(&meta));
        Ok(bytes.map_or(Prop::Other, Prop::Bytes))
    }

    fn map(&mut self) -> Result<(), Error> {
        let key_type = self.r.string()?;
        let value_type = self.r.string()?;
        let id = self.r.optional_guid()?;
        self.r.u32()?;
        let count = self.r.u32()?;
        let key_struct_type =
            (key_type == "StructProperty").then(|| self.hint_at("Key").unwrap_or("Guid"));
        let value_struct_type = (value_type == "StructProperty")
            .then(|| self.hint_at("Value").unwrap_or("StructProperty"));
        let meta = MapMeta {
            key_type,
            value_type,
            key_struct_type,
            value_struct_type,
            id,
        };
        self.emit(Event::MapBegin(&meta));
        for i in 0..count {
            self.emit(Event::MapEntryBegin(i));
            let len = self.push("Key");
            self.prop_value(&meta.key_type, meta.key_struct_type)?;
            self.path.truncate(len);
            let len = self.push("Value");
            self.prop_value(&meta.value_type, meta.value_struct_type)?;
            self.path.truncate(len);
            self.emit(Event::MapEntryEnd(i));
        }
        self.emit(Event::MapEnd(&meta));
        Ok(())
    }

    fn set(&mut self) -> Result<(), Error> {
        let set_type = self.r.string()?;
        let id = self.r.optional_guid()?;
        self.r.u32()?;
        let count = self.count()?;
        let struct_type = (set_type == "StructProperty")
            .then(|| self.hint_at("StructProperty").unwrap_or("StructProperty"));
        let meta = SetMeta {
            set_type,
            struct_type,
            id,
        };
        self.emit(Event::SetBegin(&meta));
        for i in 0..count {
            self.emit(Event::SetEntryBegin(i));
            match struct_type {
                Some(struct_type) => {
                    let len = self.push("StructProperty");
                    self.struct_value(struct_type)?;
                    self.path.truncate(len);
                }
                // Not a structure: each entry is a property list at the set's own path.
                None => self.properties()?,
            }
            self.emit(Event::SetEntryEnd(i));
        }
        self.emit(Event::SetEnd(&meta));
        Ok(())
    }

    /// One of the six block readers, at its path.
    fn custom(&mut self, c: Custom, type_name: &str, size: u64) -> Result<(), Error> {
        if c == Custom::Group {
            return self.group();
        }
        // The others decode a list of bytes, read (with its events) as usual first.
        let Prop::Bytes(bytes) = self.property(type_name, size, true)? else {
            return Err(self
                .r
                .invalid(format!("expected a list of bytes at {}", self.path)));
        };
        let outer = std::mem::replace(&mut self.r, Reader::new(bytes));
        let result = self.custom_bytes(c);
        self.r = outer;
        result
    }

    fn custom_bytes(&mut self, c: Custom) -> Result<(), Error> {
        match c {
            Custom::Character => {
                self.emit(Event::CharacterBegin);
                self.properties()?;
                self.r.bytes_up_to(4);
                let group_id = self.r.guid()?;
                self.emit(Event::CharacterEnd { group_id });
            }
            Custom::Container => {
                if let Some(v) = CharacterContainer::read(&mut self.r)? {
                    self.emit(Event::CharacterContainer(&v));
                }
            }
            Custom::BaseCamp => {
                let v = BaseCamp::read(&mut self.r)?;
                self.emit(Event::BaseCamp(&v));
            }
            Custom::WorkerDirector => {
                let v = WorkerDirector::read(&mut self.r)?;
                self.emit(Event::WorkerDirector(&v));
            }
            Custom::MapModel => {
                // C# only decodes this for a visitor that wants it (or inside a group).
                if !self.silent && !self.handler.matches(&self.path) {
                    return Ok(());
                }
                let v = MapModel::read(&mut self.r)?;
                self.emit(Event::MapModel(&v));
            }
            Custom::Group => unreachable!("handled in custom()"),
        }
        Ok(())
    }

    /// A group (C#'s `GroupReader`): its properties are read whole without events, then its
    /// `RawData` bytes are decoded according to its `GroupType`.
    fn group(&mut self) -> Result<(), Error> {
        let was_silent = std::mem::replace(&mut self.silent, true);
        let mut names: Vec<Cow<'a, str>> = Vec::new();
        let mut group_type = None;
        let mut raw = None;
        loop {
            let name = self.r.string()?;
            if name == "None" {
                break;
            }
            let type_name = self.r.string()?;
            let size = self.r.u64()?;
            if names.contains(&name) {
                // C# keeps them in a dictionary, which refuses a second one.
                return Err(self
                    .r
                    .invalid(format!("group property {name} appears twice")));
            }
            let len = self.push(&name);
            let prop = self.property(&type_name, size, false)?;
            self.path.truncate(len);
            match (&*name, prop) {
                ("GroupType", Prop::Enum(v)) => group_type = Some(Some(v)),
                ("GroupType", _) => group_type = Some(None),
                ("RawData", Prop::Bytes(b)) => raw = Some(Some(b)),
                ("RawData", _) => raw = Some(None),
                _ => {}
            }
            names.push(name);
        }
        self.silent = was_silent;
        let Some(Some(group_type)) = group_type else {
            return Err(self.r.invalid("group has no GroupType enum"));
        };
        let Some(Some(raw)) = raw else {
            return Err(self.r.invalid("group has no RawData bytes"));
        };
        let group = Group::read(GroupType::from_enum_value(&group_type), raw)?;
        self.emit(Event::Group(&group));
        Ok(())
    }
}
