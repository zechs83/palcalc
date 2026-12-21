//! Reads the data inside Palworld saves: Unreal Engine's GVAS format, after
//! [`palcalc_save`](../palcalc_save/index.html) has unpacked it. Like PalCalc.SaveReader's
//! `GvasFile.cs`, `FArchiveReader.cs`, and `FArchive/Custom/`.
//!
//! A save is a header, then a tree of named, typed properties. Nothing keeps the whole tree:
//! the reader walks it and reports what it meets to a [`Handler`] as [`Event`]s, each with
//! its path (`.worldSaveData.CharacterSaveParameterMap.Value.RawData`, ...). A handler can
//! skip parts it doesn't need ([`Handler::wants`]).
//!
//! Turning these events into Pals, players, and guilds comes in a later crate.

#![forbid(unsafe_code)]

use std::fmt;

mod custom;
mod events;
mod hints;
mod parser;
mod reader;

pub use custom::{
    BaseCamp, CharacterContainer, EntityInstanceId, Group, GroupType, GuildRolePermission,
    MapModel, PlayerReference, WorkerDirector,
};
pub use events::{ArrayMeta, ArrayStructs, EnumMeta, Event, Handler, MapMeta, SetMeta, StructMeta};
pub use hints::{TYPE_HINTS, type_hint};

use parser::Parser;
use reader::Reader;

/// An ID, kept as the 16 bytes stored in the save.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Guid(pub [u8; 16]);

impl fmt::Display for Guid {
    /// Unreal stores an ID as four little-endian 32-bit numbers. Written like C#'s
    /// `FArchiveReader.ParseGuid(...).ToString()`: `00112233-4455-6677-8899-aabbccddeeff`
    /// with the numbers in order.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let w = |i: usize| u32::from_le_bytes(self.0[i * 4..i * 4 + 4].try_into().expect("4"));
        let (a, b, c, d) = (w(0), w(1), w(2), w(3));
        write!(
            f,
            "{a:08x}-{:04x}-{:04x}-{:04x}-{:04x}{d:08x}",
            b >> 16,
            b & 0xffff,
            c >> 16,
            c & 0xffff
        )
    }
}

impl fmt::Debug for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// A position (`Vector`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// A rotation (`Quat`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Quat {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

/// A `LinearColor`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LinearColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// A `Color`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Color {
    pub b: u8,
    pub g: u8,
    pub r: u8,
    pub a: u8,
}

/// A rotation, position, and scale, as stored in some blocks.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Transform {
    pub rotation: Quat,
    pub translation: Vector,
    pub scale: Vector,
}

/// Why save data couldn't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The data ended in the middle of something. Offsets count from the start of the save,
    /// or of the block of bytes being decoded.
    End { offset: usize },
    /// Something the reader doesn't understand.
    Invalid { offset: usize, message: String },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::End { offset } => write!(f, "the save data ends too soon (at byte {offset})"),
            Error::Invalid { offset, message } => write!(f, "{message} (at byte {offset})"),
        }
    }
}

impl std::error::Error for Error {}

/// The GVAS header at the start of the data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub save_game_version: i32,
    pub package_file_version_ue4: i32,
    pub package_file_version_ue5: i32,
    pub engine_version_major: u16,
    pub engine_version_minor: u16,
    pub engine_version_patch: u16,
    pub engine_version_changelist: u32,
    pub engine_version_branch: String,
    pub custom_version_format: i32,
    pub custom_versions: Vec<(Guid, i32)>,
    pub save_game_class_name: String,
}

/// `GVAS` read as a little-endian number.
const MAGIC: i32 = 0x53415647;

impl Header {
    fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        let magic = r.i32()?;
        if magic != MAGIC {
            return Err(r.invalid(format!(
                "Incorrect magic bytes - expected {MAGIC}, got {magic}"
            )));
        }
        let save_game_version = r.i32()?;
        if save_game_version != 3 {
            return Err(r.invalid(format!(
                "Unexpected SaveGameVersion - expected 3, got {save_game_version}"
            )));
        }
        let package_file_version_ue4 = r.i32()?;
        let package_file_version_ue5 = r.i32()?;
        let engine_version_major = r.u16()?;
        let engine_version_minor = r.u16()?;
        let engine_version_patch = r.u16()?;
        let engine_version_changelist = r.u32()?;
        let engine_version_branch = r.string()?.into_owned();
        let custom_version_format = r.i32()?;
        if custom_version_format != 3 {
            return Err(r.invalid(format!(
                "Unexpected CustomVersionFormat - expected 3, got {custom_version_format}"
            )));
        }
        let custom_versions = r.list(|r| Ok((r.guid()?, r.i32()?)))?;
        let save_game_class_name = r.string()?.into_owned();
        Ok(Header {
            save_game_version,
            package_file_version_ue4,
            package_file_version_ue5,
            engine_version_major,
            engine_version_minor,
            engine_version_patch,
            engine_version_changelist,
            engine_version_branch,
            custom_version_format,
            custom_versions,
            save_game_class_name,
        })
    }
}

/// Extra settings for [`read_with`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Check that every property read uses exactly the size stored for it (what jumping over
    /// unwanted properties relies on). For tests.
    pub check_sizes: bool,
}

/// Reads only the header at the start of unpacked save data.
pub fn read_header(data: &[u8]) -> Result<Header, Error> {
    Header::read(&mut Reader::new(data))
}

/// Reads unpacked save data, reporting what it meets to `handler`. Returns the header.
pub fn read(data: &[u8], handler: &mut dyn Handler) -> Result<Header, Error> {
    read_with(data, handler, Options::default())
}

/// [`read`], with [`Options`].
pub fn read_with(
    data: &[u8],
    handler: &mut dyn Handler,
    options: Options,
) -> Result<Header, Error> {
    let mut r = Reader::new(data);
    let header = Header::read(&mut r)?;
    let mut parser = Parser::new(r, handler, options.check_sizes);
    parser.properties()?;
    Ok(header)
}

/// Whether the data starts like a GVAS save (C#'s `GvasFile.IsValidGvas`): the right
/// magic bytes and versions, without reading further.
pub fn is_valid(data: &[u8]) -> bool {
    fn check(r: &mut Reader<'_>) -> Result<bool, Error> {
        if r.i32()? != MAGIC || r.i32()? != 3 {
            return Ok(false);
        }
        r.i32()?;
        r.i32()?;
        r.u16()?;
        r.u16()?;
        r.u16()?;
        r.u32()?;
        r.string()?;
        Ok(r.i32()? == 3)
    }
    check(&mut Reader::new(data)).unwrap_or(false)
}
