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

/// The start of the unpacked data: up to `max` bytes, or as far as it unpacks. C# checks a
/// save is valid by unpacking it as a stream and reading only its start, so damage (or a
/// missing part) further in doesn't count there. Oodle data has no such start: it's
/// unpacked whole, as in C#.
pub fn decompress_start(save: &[u8], max: usize) -> Result<Vec<u8>, Error> {
    let header = read_header(save)?;
    let data = &save[HEADER_LEN..];
    let start = |reader: &mut dyn Read| {
        let mut out = Vec::new();
        let mut chunk = [0; 256];
        while out.len() < max {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => out.extend_from_slice(&chunk[..n]),
            }
        }
        out.truncate(max);
        out
    };
    Ok(match header.compression {
        Compression::Oodle => decompress(save)?,
        Compression::SingleZlib => start(&mut flate2::read::ZlibDecoder::new(data)),
        Compression::DoubleZlib => start(&mut flate2::read::ZlibDecoder::new(
            flate2::read::ZlibDecoder::new(data),
        )),
    })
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
    read_save_parts(&[path])
}

/// Reads and unpacks a save stored in parts, in order (C# `CompressedSAV.WithDecompressedSave`
/// with several files: `Level.sav`, `Level-1.sav`, ...). The first part must start like a
/// save. C# reads a header from every part but only goes back to the start of the first, so
/// each later part is joined from where reading its header stopped (see
/// [`header_bytes_read`]). Read again up to 3 times on a read error, as C# does.
pub fn read_save_parts<P: AsRef<Path>>(paths: &[P]) -> Result<Vec<u8>, Error> {
    let mut attempt = 1;
    let bytes = loop {
        match join_parts(paths) {
            Ok(bytes) => break bytes,
            Err(Error::Io(_) | Error::NotASave | Error::BadHeader) if attempt < READ_ATTEMPTS => {
                attempt += 1
            }
            Err(e) => return Err(e),
        }
    };
    decompress(&bytes)
}

fn join_parts<P: AsRef<Path>>(paths: &[P]) -> Result<Vec<u8>, Error> {
    let Some((first, rest)) = paths.split_first() else {
        // (C# reads a header from nothing and fails)
        return Err(Error::NotASave);
    };
    let mut bytes = std::fs::read(first).map_err(Error::Io)?;
    read_header(&bytes)?;
    for path in rest {
        let part = std::fs::read(path).map_err(Error::Io)?;
        let from = header_bytes_read(&part).ok_or(Error::BadHeader)?;
        bytes.extend_from_slice(&part[from..]);
    }
    Ok(bytes)
}

/// How far C#'s `CompressedSAVHeader.Read` moves into a file: the two lengths (it fails
/// without them: `None`), up to 4 marker bytes, and for an Xbox `CNK` marker 8 more bytes and
/// a second marker, going back 12 bytes when that second one isn't a marker (`None` if that
/// is before the start). Short reads at the end of the file don't fail, as in C#.
fn header_bytes_read(part: &[u8]) -> Option<usize> {
    if part.len() < 8 {
        return None;
    }
    let mut at = part.len().min(HEADER_LEN);
    if marker_prefix(&part[8..at]) == Some(Marker::Cnk) {
        at = (at + 8).min(part.len());
        let end = (at + 4).min(part.len());
        let second = marker_prefix(&part[at..end]);
        at = end;
        if second.is_none() {
            at = at.checked_sub(12)?;
        }
    }
    Some(at)
}

/// C#'s `ParseTypeMarker` on what may be fewer than 4 bytes (it compares text, so `PlZ`
/// alone still counts as a `PlZ` marker). Bytes above 127 read as `?`, as in C#.
fn marker_prefix(bytes: &[u8]) -> Option<Marker> {
    if bytes.len() == 4 {
        return marker(bytes);
    }
    match bytes {
        [b'P', b'l', b'Z', ..] => Some(Marker::PlZOther),
        [b'C', b'N', b'K', ..] => Some(Marker::Cnk),
        [b'P', b'l', b'M', ..] => Some(Marker::PlMOther),
        _ => None,
    }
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

    #[test]
    fn the_start_unpacks_without_the_rest() {
        let packed = container(DATA.len(), &zlib(DATA), b"PlZ1");
        assert_eq!(decompress_start(&packed, 4).expect("start"), &DATA[..4]);
        assert_eq!(decompress_start(&packed, 1000).expect("all"), DATA);
        let cut = &packed[..packed.len() - 10];
        assert!(decompress(cut).is_err());
        let start = decompress_start(cut, 1000).expect("start");
        assert!(!start.is_empty() && DATA.starts_with(&start));
    }

    #[test]
    fn later_parts_join_after_their_header() {
        assert_eq!(header_bytes_read(b"1234567"), None);
        assert_eq!(header_bytes_read(b"12345678"), Some(8));
        assert_eq!(header_bytes_read(b"12345678abcdef"), Some(12));
        assert_eq!(header_bytes_read(b"12345678CNK0abcdefghPlZ1rest"), Some(24));
        assert_eq!(header_bytes_read(b"12345678CNK0abcdefghjunkrest"), Some(12));
        assert_eq!(header_bytes_read(b"12345678CNK"), None);

        let packed = container(DATA.len(), &zlib(DATA), b"PlZ1");
        let dir = std::env::temp_dir().join(format!("palcalc-save-parts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let (a, b) = packed.split_at(20);
        let mut second = b"12345678abcd".to_vec();
        second.extend_from_slice(b);
        std::fs::write(dir.join("a"), a).expect("write");
        std::fs::write(dir.join("b"), &second).expect("write");
        let read = read_save_parts(&[dir.join("a"), dir.join("b")]);
        std::fs::remove_dir_all(&dir).expect("clean up");
        assert_eq!(read.expect("joined"), DATA);
    }
}
