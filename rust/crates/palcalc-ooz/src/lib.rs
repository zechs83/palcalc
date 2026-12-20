// palcalc-ooz: a Rust translation of the Kraken/Mermaid decoder in ooz.
// Copyright (C) 2016, Powzix (ooz). Translated to Rust for PalCalc, 2026.
//
// This program is free software: you can redistribute it and/or modify it under the terms
// of the GNU General Public License as published by the Free Software Foundation, either
// version 3 of the License, or (at your option) any later version.
//
// This program is distributed in the hope that it will be useful, but WITHOUT ANY
// WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A
// PARTICULAR PURPOSE. See the GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with this
// program. If not, see <https://www.gnu.org/licenses/>.

//! Decompresses Oodle Kraken and Mermaid data, the compression Palworld saves use (`PlM`
//! saves). A translation of the decoder in ooz (powzix/ooz, by way of rarten/ooz and
//! zao/ooz), from commit `ff5aeb9e45e362e8d6bb1199aa82406285dd2a18` (kept at
//! <https://github.com/zechs83/ooz>), the same code as the `libooz` library PalCalc used
//! before. It gives the same bytes as that library; `tests/` checks this.
//!
//! Only Kraken and Mermaid (and Selkie, which Mermaid reads) are included. Leviathan,
//! LZNA, and Bitknit give [`Error::Unsupported`]. Damaged data gives [`Error::Corrupt`],
//! never a crash: there is no `unsafe` code, and every read and write is checked.

#![forbid(unsafe_code)]

mod bits;
mod entropy;
mod kraken;
mod lz;
mod mermaid;

use std::fmt;

use bits::byte;

/// Why data couldn't be decompressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The data is damaged, cut short, or isn't Oodle data. The text says where it failed.
    Corrupt(&'static str),
    /// Oodle data compressed with a method this crate doesn't include.
    Unsupported(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Corrupt(what) => write!(f, "the compressed data is damaged ({what})"),
            Error::Unsupported(what) => write!(f, "{what} compression isn't supported"),
        }
    }
}

impl std::error::Error for Error {}

/// A decoding failure inside the crate; becomes [`Error::Corrupt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Corrupt(pub &'static str);

pub(crate) type Res<T> = Result<T, Corrupt>;

impl From<Corrupt> for Error {
    fn from(c: Corrupt) -> Self {
        Error::Corrupt(c.0)
    }
}

/// Room past the end of the output for ooz's 8-byte copies, which run up to a few dozen
/// bytes past the bytes they need (the C# caller gave libooz 128).
const SAFE_SPACE: usize = 128;

/// Decompresses `src`, which must decompress to exactly `decompressed_len` bytes and use
/// all of `src` (ooz `Kraken_Decompress`).
pub fn decompress(src: &[u8], decompressed_len: usize) -> Result<Vec<u8>, Error> {
    let mut out = vec![0u8; decompressed_len + SAFE_SPACE];
    let mut header = None;
    let mut pos = 0usize;
    let mut offset = 0usize;
    while offset < decompressed_len {
        let (src_used, dst_used) = decode_step(
            src,
            pos,
            &mut header,
            &mut out,
            offset,
            decompressed_len - offset,
        )?;
        if src_used == 0 {
            return Err(Error::Corrupt("data cut off"));
        }
        pos += src_used;
        offset += dst_used;
    }
    if pos != src.len() {
        return Err(Error::Corrupt("data left over"));
    }
    out.truncate(decompressed_len);
    Ok(out)
}

/// The header in front of each 256 KB block (ooz `KrakenHeader`).
#[derive(Clone, Copy)]
struct Header {
    decoder_type: u8,
    uncompressed: bool,
    use_checksums: bool,
}

/// ooz `Kraken_DecodeStep`: one 256 KB block. Returns the input and output bytes used;
/// `(0, 0)` means the input ends too early.
fn decode_step(
    src: &[u8],
    pos: usize,
    header: &mut Option<Header>,
    out: &mut [u8],
    offset: usize,
    dst_bytes_left: usize,
) -> Result<(usize, usize), Error> {
    let src_end = src.len() as isize;
    let src_in = pos as isize;
    let mut p = src_in;

    if offset & 0x3FFFF == 0 {
        let b = byte(src, p);
        if b & 0xF != 0xC || (b >> 4) & 3 != 0 {
            return Err(Error::Corrupt("not an Oodle block header"));
        }
        let b1 = byte(src, p + 1);
        let decoder_type = b1 & 0x7F;
        if ![5, 6, 10, 11, 12].contains(&decoder_type) {
            return Err(Error::Corrupt("unknown Oodle compressor"));
        }
        *header = Some(Header {
            decoder_type,
            uncompressed: (b >> 6) & 1 != 0,
            use_checksums: b1 >> 7 != 0,
        });
        p += 2;
    }
    let hdr = header.ok_or(Error::Corrupt("missing block header"))?;

    let is_kraken_decoder = matches!(hdr.decoder_type, 6 | 10 | 12);
    let dst_bytes_left = dst_bytes_left.min(if is_kraken_decoder { 0x40000 } else { 0x4000 });

    if hdr.uncompressed {
        if ((src_end - p) as i64) < dst_bytes_left as i64 {
            return Ok((0, 0));
        }
        let s = p as usize;
        out[offset..offset + dst_bytes_left].copy_from_slice(&src[s..s + dst_bytes_left]);
        return Ok(((p - src_in) as usize + dst_bytes_left, dst_bytes_left));
    }

    match hdr.decoder_type {
        5 => return Err(Error::Unsupported("Oodle LZNA")),
        11 => return Err(Error::Unsupported("Oodle Bitknit")),
        _ => {}
    }

    // The quantum header (ooz `Kraken_ParseQuantumHeader`).
    let v = (byte(src, p) as u32) << 16 | (byte(src, p + 1) as u32) << 8 | byte(src, p + 2) as u32;
    let size = v & 0x3FFFF;
    let (compressed_size, checksum) = if size != 0x3ffff {
        if hdr.use_checksums {
            let c = (byte(src, p + 3) as u32) << 16
                | (byte(src, p + 4) as u32) << 8
                | byte(src, p + 5) as u32;
            p += 6;
            (size as usize + 1, c)
        } else {
            p += 3;
            (size as usize + 1, 0)
        }
    } else if v >> 18 == 1 {
        // The whole block is one byte repeated.
        let c = byte(src, p + 3) as u32;
        p += 4;
        (0, c)
    } else {
        return Err(Error::Corrupt("bad quantum header"));
    };

    if p > src_end {
        return Err(Error::Corrupt("data cut off"));
    }
    if ((src_end - p) as u64) < compressed_size as u64 {
        return Ok((0, 0));
    }
    if compressed_size > dst_bytes_left {
        return Err(Error::Corrupt("block bigger than its output"));
    }
    if compressed_size == 0 {
        out[offset..offset + dst_bytes_left].fill(checksum as u8);
        return Ok(((p - src_in) as usize, dst_bytes_left));
    }
    // ooz has no checksum code (it treats every checksum as 0), so checksummed data only
    // passes when the checksum happens to be 0. Kept as is to give the same answers.
    if hdr.use_checksums && checksum != 0 {
        return Err(Error::Corrupt("checksums aren't supported"));
    }
    if compressed_size == dst_bytes_left {
        let s = p as usize;
        out[offset..offset + dst_bytes_left].copy_from_slice(&src[s..s + dst_bytes_left]);
        return Ok(((p - src_in) as usize + dst_bytes_left, dst_bytes_left));
    }

    let q_end = p + compressed_size as isize;
    let dst = offset as isize;
    let dst_end = dst + dst_bytes_left as isize;
    let n = match hdr.decoder_type {
        6 => kraken::decode_quantum(src, p, q_end, out, dst, dst_end)?,
        10 => mermaid::decode_quantum(src, p, q_end, out, dst, dst_end)?,
        _ => return Err(Error::Unsupported("Oodle Leviathan")),
    };
    if n != compressed_size {
        return Err(Error::Corrupt("block size mismatch"));
    }
    Ok(((p - src_in) as usize + n, dst_bytes_left))
}

/// One 128 KB piece of a quantum that has match copying, handed to the Kraken or Mermaid
/// copy stage.
pub(crate) struct Piece<'a> {
    /// 0: literals are added to an earlier byte; 1: copied as they are.
    pub mode: u32,
    pub src: isize,
    pub src_end: isize,
    pub out: &'a mut [u8],
    /// Where the piece starts in the output (also how much output comes before it).
    pub dst: isize,
    pub dst_count: usize,
}

/// The loop Kraken and Mermaid share (ooz `Kraken_DecodeQuantum` /
/// `Mermaid_DecodeQuantum`): the quantum is cut into 128 KB pieces, each a plain byte
/// stream, stored bytes, or match copying (`lz`). Returns the input bytes used.
pub(crate) fn quantum_piece(
    buf: &[u8],
    src: isize,
    src_end: isize,
    out: &mut [u8],
    dst: isize,
    dst_end: isize,
    mut lz: impl FnMut(Piece) -> Res<()>,
) -> Res<usize> {
    let src_in = src;
    let mut src = src;
    let mut dst = dst;
    while dst_end - dst != 0 {
        let dst_count = (dst_end - dst).min(0x20000) as usize;
        if src_end - src < 4 {
            return Err(Corrupt("piece header cut off"));
        }
        let chunkhdr = (byte(buf, src + 2) as u32)
            | (byte(buf, src + 1) as u32) << 8
            | (byte(buf, src) as u32) << 16;
        let src_used;
        if chunkhdr & 0x800000 == 0 {
            // A plain byte stream, no match copying.
            let d = dst as usize;
            let (used, size, in_src) = entropy::decode_bytes_into(
                buf,
                src,
                src_end,
                &mut out[d..d + dst_count],
                dst_count,
                false,
                0,
            )?;
            if size != dst_count {
                return Err(Corrupt("piece size mismatch"));
            }
            // A stored block here isn't copied: ooz only points at it and leaves the output
            // as it was. Real Oodle data stores bytes the other way (below), so this doesn't
            // come up; it's kept to give the same answers.
            let _ = in_src;
            src_used = used as isize;
        } else {
            src += 3;
            src_used = (chunkhdr & 0x7FFFF) as isize;
            let mode = (chunkhdr >> 19) & 0xF;
            if src_end - src < src_used {
                return Err(Corrupt("piece cut off"));
            }
            if (src_used as usize) < dst_count {
                lz(Piece {
                    mode,
                    src,
                    src_end: src + src_used,
                    out,
                    dst,
                    dst_count,
                })?;
            } else if src_used as usize > dst_count || mode != 0 {
                return Err(Corrupt("bad stored piece"));
            } else {
                let (s, d) = (src as usize, dst as usize);
                out[d..d + dst_count].copy_from_slice(&buf[s..s + dst_count]);
            }
        }
        src += src_used;
        dst += dst_count as isize;
    }
    Ok((src - src_in) as usize)
}
