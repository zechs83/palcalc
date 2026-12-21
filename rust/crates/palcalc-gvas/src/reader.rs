//! Reads numbers, text, and IDs from save data, the way C#'s `BinaryReader` and
//! `FArchiveReader` do, including what they do at the end of the data:
//! - Numbers and IDs past the end are errors.
//! - [`Reader::bytes_up_to`] (C#'s `ReadBytes`) gives fewer bytes instead, without an error.
//!   C#'s guild reader relies on this when it tries the older layouts.

use std::borrow::Cow;

use crate::{Color, Error, Guid, LinearColor, Quat, Transform, Vector};

/// A position in a piece of save data (the whole save, or a block of bytes inside it).
#[derive(Clone)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    pub(crate) fn set_pos(&mut self, pos: usize) {
        self.pos = pos.min(self.data.len());
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub(crate) fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    pub(crate) fn invalid(&self, message: impl Into<String>) -> Error {
        Error::Invalid {
            offset: self.pos,
            message: message.into(),
        }
    }

    /// Exactly `n` bytes, or an error at the end of the data.
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        if n > self.remaining() {
            return Err(Error::End { offset: self.pos });
        }
        let bytes = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(bytes)
    }

    /// Up to `n` bytes: fewer at the end of the data, like C#'s `BinaryReader.ReadBytes`.
    pub(crate) fn bytes_up_to(&mut self, n: usize) -> &'a [u8] {
        let n = n.min(self.remaining());
        let bytes = &self.data[self.pos..self.pos + n];
        self.pos += n;
        bytes
    }

    /// Jumps over `n` bytes; an error if the data ends first.
    pub(crate) fn skip(&mut self, n: u64) -> Result<(), Error> {
        match usize::try_from(n) {
            Ok(n) if n <= self.remaining() => {
                self.pos += n;
                Ok(())
            }
            _ => Err(Error::End { offset: self.pos }),
        }
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let bytes = self.take(N)?;
        let mut out = [0; N];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.array::<1>()?[0])
    }

    /// C#'s `ReadBoolean`: any byte other than 0 is true.
    pub(crate) fn bool(&mut self) -> Result<bool, Error> {
        Ok(self.u8()? != 0)
    }

    pub(crate) fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub(crate) fn i32(&mut self) -> Result<i32, Error> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub(crate) fn i64(&mut self) -> Result<i64, Error> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    pub(crate) fn u64(&mut self) -> Result<u64, Error> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    pub(crate) fn f32(&mut self) -> Result<f32, Error> {
        Ok(f32::from_le_bytes(self.array()?))
    }

    pub(crate) fn f64(&mut self) -> Result<f64, Error> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    pub(crate) fn guid(&mut self) -> Result<Guid, Error> {
        Ok(Guid(self.array()?))
    }

    /// A flag byte, then an ID if the flag is set.
    pub(crate) fn optional_guid(&mut self) -> Result<Option<Guid>, Error> {
        Ok(if self.bool()? {
            Some(self.guid()?)
        } else {
            None
        })
    }

    /// A count (4 bytes), then that many entries. Like C#'s `ReadArray`, it doesn't reserve
    /// room for the whole count first: a damaged count just runs into the end of the data.
    pub(crate) fn list<T>(
        &mut self,
        mut entry: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let count = self.u32()?;
        let mut out = Vec::with_capacity((count as usize).min(self.remaining()));
        for _ in 0..count {
            out.push(entry(self)?);
        }
        Ok(out)
    }

    /// Unreal's text: a signed length, then that many single bytes (positive) or 2-byte
    /// UTF-16 characters (negative), counting a final 0 that isn't part of the text.
    ///
    /// Single bytes are read as ASCII like C#'s `Encoding.ASCII`, so bytes above 127 become
    /// `?`. Broken UTF-16 becomes U+FFFD, also like C#.
    pub(crate) fn string(&mut self) -> Result<Cow<'a, str>, Error> {
        let start = self.pos;
        let size = self.i32()?;
        if size == 0 {
            return Ok(Cow::Borrowed(""));
        }
        // C# works this out in 32 bits without overflow checks, so huge negative sizes wrap
        // around to a negative byte count, which C#'s ReadBytes refuses.
        let (byte_count, wide) = if size < 0 {
            (size.wrapping_neg().wrapping_mul(2), true)
        } else {
            (size, false)
        };
        let text_len = byte_count - if wide { 2 } else { 1 };
        if byte_count < 0 || text_len < 0 {
            return Err(Error::Invalid {
                offset: start,
                message: format!("text length {size} is impossible"),
            });
        }
        let bytes = self.bytes_up_to(byte_count as usize);
        let text_len = text_len as usize;
        if bytes.len() < text_len {
            return Err(Error::End { offset: self.pos });
        }
        let text = &bytes[..text_len];
        if wide {
            let units = text
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&c| u16::from_le_bytes(c));
            Ok(Cow::Owned(
                char::decode_utf16(units)
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect(),
            ))
        } else if text.is_ascii() {
            Ok(Cow::Borrowed(
                std::str::from_utf8(text).expect("ASCII is UTF-8"),
            ))
        } else {
            Ok(Cow::Owned(
                text.iter()
                    .map(|&b| if b.is_ascii() { b as char } else { '?' })
                    .collect(),
            ))
        }
    }

    pub(crate) fn vector(&mut self) -> Result<Vector, Error> {
        Ok(Vector {
            x: self.f64()?,
            y: self.f64()?,
            z: self.f64()?,
        })
    }

    pub(crate) fn quat(&mut self) -> Result<Quat, Error> {
        Ok(Quat {
            x: self.f64()?,
            y: self.f64()?,
            z: self.f64()?,
            w: self.f64()?,
        })
    }

    pub(crate) fn linear_color(&mut self) -> Result<LinearColor, Error> {
        Ok(LinearColor {
            r: self.f32()?,
            g: self.f32()?,
            b: self.f32()?,
            a: self.f32()?,
        })
    }

    /// Stored blue, green, red, alpha.
    pub(crate) fn color(&mut self) -> Result<Color, Error> {
        Ok(Color {
            b: self.u8()?,
            g: self.u8()?,
            r: self.u8()?,
            a: self.u8()?,
        })
    }

    pub(crate) fn transform(&mut self) -> Result<Transform, Error> {
        Ok(Transform {
            rotation: self.quat()?,
            translation: self.vector()?,
            scale: self.vector()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> Result<String, Error> {
        Reader::new(bytes).string().map(|s| s.into_owned())
    }

    #[test]
    fn text_in_both_encodings() {
        assert_eq!(text(&[0, 0, 0, 0]).unwrap(), "");
        assert_eq!(text(b"\x04\0\0\0abc\0").unwrap(), "abc");
        // -3: two UTF-16 characters and the final 0.
        assert_eq!(
            text(b"\xfd\xff\xff\xff\x41\x00\xe9\x00\x00\x00").unwrap(),
            "A\u{e9}"
        );
        // Bytes above 127 are `?` (C#'s ASCII), a lone surrogate is U+FFFD.
        assert_eq!(text(b"\x03\0\0\0a\xe9\0").unwrap(), "a?");
        assert_eq!(
            text(b"\xfe\xff\xff\xff\x00\xd8\x00\x00").unwrap(),
            "\u{fffd}"
        );
    }

    #[test]
    fn text_at_the_end_of_the_data() {
        // Only the final 0 missing: C#'s ReadBytes gives the short array and it still reads.
        assert_eq!(text(b"\x04\0\0\0abc").unwrap(), "abc");
        assert!(text(b"\x04\0\0\0ab").is_err());
        assert!(text(b"\x00\x00\x00\x80").is_err());
        assert!(text(b"\x01\x00\x00\xc0").is_err());
        assert!(text(b"\x04\0").is_err());
    }

    #[test]
    fn ids_read_like_unreal() {
        let bytes: Vec<u8> = (0..16).collect();
        let id = Reader::new(&bytes).guid().unwrap();
        assert_eq!(id.to_string(), "03020100-0706-0504-0b0a-09080f0e0d0c");
    }

    #[test]
    fn short_reads() {
        let mut r = Reader::new(&[1, 2, 3]);
        assert_eq!(r.bytes_up_to(5), &[1, 2, 3]);
        assert!(r.u8().is_err());
        let mut r = Reader::new(&[1, 2, 3]);
        assert!(r.i32().is_err());
        assert!(r.skip(4).is_err());
        assert!(r.skip(3).is_ok());
        // A huge count runs into the end of the data instead of reserving memory.
        let mut r = Reader::new(&[0xff, 0xff, 0xff, 0xff, 1]);
        assert!(r.list(|r| r.u8()).is_err());
    }
}
