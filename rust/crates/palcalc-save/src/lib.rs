//! Opens Palworld save files (`Level.sav`, player saves, and the rest): reads the small
//! header in front of the save data and unpacks it, like PalCalc.SaveReader's
//! `CompressedSAV.cs`.
//!
//! The header is the unpacked length (4 bytes), the packed length (4 bytes), then a 4-byte
//! marker:
//! - `PlM1`: Oodle (Steam saves since 2025), unpacked by [`palcalc_ooz`].
//! - `PlZ2`: zlib twice; `PlZ1` and any other `PlZ`/`PlM` marker: zlib once (as the C# code
//!   does).
//! - `CNK`: an Xbox / Game Pass save. These aren't supported.
//!
//! Unlike the C# code, a save that doesn't unpack cleanly is an error here instead of
//! being read as it is.

use std::fmt;
use std::io::Read;
use std::path::Path;

/// How the save data is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Oodle,
    SingleZlib,
    DoubleZlib,
}

/// The header in front of the save data (C# `CompressedSAVHeader`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub uncompressed_len: i32,
    pub compressed_len: i32,
    pub compression: Compression,
}

/// Where the save data starts, after the header.
const HEADER_LEN: usize = 12;

/// Why a save couldn't be opened.
#[derive(Debug)]
pub enum Error {
    /// The file couldn't be read.
    Io(std::io::Error),
    /// The file doesn't start like a Palworld save.
    NotASave,
    /// An Xbox / Game Pass save.
    GamePass,
    /// The header gives a length that can't be right.
    BadHeader,
    /// The Oodle data is damaged or uses an unsupported method.
    Oodle(palcalc_ooz::Error),
    /// The zlib data is damaged.
    Zlib(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "the save couldn't be read: {e}"),
            Error::NotASave => f.write_str("this isn't a Palworld save file"),
            Error::GamePass => f.write_str("Xbox and Game Pass saves aren't supported"),
            Error::BadHeader => f.write_str("the save file's header is damaged"),
            Error::Oodle(e) => write!(f, "the save couldn't be unpacked: {e}"),
            Error::Zlib(e) => write!(f, "the save couldn't be unpacked: {e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) | Error::Zlib(e) => Some(e),
            Error::Oodle(e) => Some(e),
            _ => None,
        }
    }
}

/// The kind of marker (C# `TypeMarker`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    PlZ1,
    PlZ2,
    PlZOther,
    PlM1,
    PlMOther,
    Cnk,
}

fn marker(bytes: &[u8]) -> Option<Marker> {
    match bytes {
        b"PlZ1" => Some(Marker::PlZ1),
        b"PlZ2" => Some(Marker::PlZ2),
        [b'P', b'l', b'Z', _] => Some(Marker::PlZOther),
        b"PlM1" => Some(Marker::PlM1),
        [b'P', b'l', b'M', _] => Some(Marker::PlMOther),
        [b'C', b'N', b'K', _] => Some(Marker::Cnk),
        _ => None,
    }
}

/// Reads the header (C# `CompressedSAVHeader.Read`).
pub fn read_header(save: &[u8]) -> Result<Header, Error> {
    if save.len() < HEADER_LEN {
        return Err(Error::NotASave);
    }
    let int = |at: usize| i32::from_le_bytes(save[at..at + 4].try_into().expect("4 bytes"));
    let compression = match marker(&save[8..12]) {
        None => return Err(Error::NotASave),
        Some(Marker::Cnk) => return Err(Error::GamePass),
        Some(Marker::PlZ2) => Compression::DoubleZlib,
        Some(Marker::PlM1) => Compression::Oodle,
        Some(Marker::PlZ1 | Marker::PlZOther | Marker::PlMOther) => Compression::SingleZlib,
    };
    Ok(Header {
        uncompressed_len: int(0),
        compressed_len: int(4),
        compression,
    })
}

/// Whether the bytes start like a packed save (C# `HasSaveCompression`). Saves without
/// this header are plain save data.
pub fn has_save_compression(save: &[u8]) -> bool {
    save.len() >= HEADER_LEN && marker(&save[8..12]).is_some()
}

/// Unpacks a save file's bytes (C# `CompressedSAV.WithDecompressedSave`).
pub fn decompress(save: &[u8]) -> Result<Vec<u8>, Error> {
    let header = read_header(save)?;
    let data = &save[HEADER_LEN..];
    match header.compression {
        Compression::Oodle => {
            let packed = usize::try_from(header.compressed_len).map_err(|_| Error::BadHeader)?;
            let unpacked =
                usize::try_from(header.uncompressed_len).map_err(|_| Error::BadHeader)?;
            // The C# code reads the packed length's bytes and ignores anything after them.
            let packed = data.get(..packed).ok_or(Error::BadHeader)?;
            palcalc_ooz::decompress(packed, unpacked).map_err(Error::Oodle)
        }
        Compression::SingleZlib => inflate(data),
        Compression::DoubleZlib => inflate(&inflate(data)?),
    }
}

/// One zlib stream; anything after its end is ignored, as SharpZipLib's
/// `InflaterInputStream` does.
fn inflate(data: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data)
        .read_to_end(&mut out)
        .map_err(Error::Zlib)?;
    Ok(out)
}

/// How many times to read a save before giving up: the game may be writing it (C#
/// `MaxRetryAttempts`).
const READ_ATTEMPTS: usize = 3;

/// Reads and unpacks a save file. Like the C# code, a file that can't be read or doesn't
/// start like a save is read again, up to 3 times, in case the game was writing it.
pub fn read_save_file(path: &Path) -> Result<Vec<u8>, Error> {
    let mut attempt = 1;
    let bytes = loop {
        let result = std::fs::read(path).map_err(Error::Io).and_then(|bytes| {
            read_header(&bytes)?;
            Ok(bytes)
        });
        match result {
            Ok(bytes) => break bytes,
            Err(Error::Io(_) | Error::NotASave) if attempt < READ_ATTEMPTS => attempt += 1,
            Err(e) => return Err(e),
        }
    };
    decompress(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(data).expect("compress");
        e.finish().expect("compress")
    }

    fn container(unpacked: usize, packed: &[u8], marker: &[u8; 4]) -> Vec<u8> {
        let mut out = (unpacked as i32).to_le_bytes().to_vec();
        out.extend_from_slice(&(packed.len() as i32).to_le_bytes());
        out.extend_from_slice(marker);
        out.extend_from_slice(packed);
        out
    }

    const DATA: &[u8] = b"GVAS save data for Lamball and Cattiva, Lamball and Cattiva";

    #[test]
    fn single_zlib() {
        for marker in [b"PlZ1", b"PlZ9", b"PlM2"] {
            let save = container(DATA.len(), &zlib(DATA), marker);
            assert_eq!(
                read_header(&save).unwrap().compression,
                Compression::SingleZlib
            );
            assert_eq!(decompress(&save).unwrap(), DATA);
        }
    }

    #[test]
    fn double_zlib() {
        let save = container(DATA.len(), &zlib(&zlib(DATA)), b"PlZ2");
        assert_eq!(decompress(&save).unwrap(), DATA);
    }

    #[test]
    fn data_after_the_zlib_stream_is_ignored() {
        let mut packed = zlib(DATA);
        packed.extend_from_slice(b"extra");
        assert_eq!(
            decompress(&container(DATA.len(), &packed, b"PlZ1")).unwrap(),
            DATA
        );
    }

    #[test]
    fn oodle() {
        // A full-size stored Mermaid quantum: block header, quantum header, the bytes.
        let packed = [&[0x8C, 0x0A, 0, 0, 4][..], b"Lamba"].concat();
        let mut save = container(5, &packed, b"PlM1");
        assert_eq!(decompress(&save).unwrap(), b"Lamba");
        // Bytes after the packed length are ignored.
        save.extend_from_slice(b"extra");
        assert_eq!(decompress(&save).unwrap(), b"Lamba");
        // A packed length past the end of the file is an error.
        save[4] = 200;
        assert!(matches!(decompress(&save), Err(Error::BadHeader)));
    }

    #[test]
    fn not_a_save_and_game_pass() {
        assert!(matches!(
            decompress(b"GVAS\0\0\0\0\0\0\0\0"),
            Err(Error::NotASave)
        ));
        assert!(matches!(decompress(b"PlZ1"), Err(Error::NotASave)));
        assert!(!has_save_compression(b"GVAS\0\0\0\0\0\0\0\0"));
        let save = container(DATA.len(), &zlib(DATA), b"CNK0");
        assert!(has_save_compression(&save));
        assert!(matches!(decompress(&save), Err(Error::GamePass)));
    }

    #[test]
    fn damaged_zlib_is_an_error() {
        let mut packed = zlib(DATA);
        packed.truncate(packed.len() / 2);
        assert!(matches!(
            decompress(&container(DATA.len(), &packed, b"PlZ1")),
            Err(Error::Zlib(_))
        ));
    }
}
