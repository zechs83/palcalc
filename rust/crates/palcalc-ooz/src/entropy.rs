// palcalc-ooz: a Rust translation of the Kraken/Mermaid decoder in ooz.
// Copyright (C) 2016, Powzix (ooz). Translated to Rust for PalCalc, 2026.
// Licensed under the GNU General Public License, version 3 or (at your option) any later
// version. See the crate's README.md and https://www.gnu.org/licenses/.

//! The byte-stream ("entropy") decoders Kraken and Mermaid share: a small block header,
//! then stored bytes, Huffman, tANS, RLE, or several blocks nested in one (ooz
//! `Kraken_DecodeBytes` and the functions it calls).
//!
//! ooz works on raw pointers into one scratch buffer and lets a decoded block point straight
//! into the input when it's stored. Here each decoded block is its own `Vec`, which gives
//! the same bytes. Positions are `isize` like ooz's pointers; `buf` is the whole compressed
//! input, so a read past the end of a block sees the next bytes, as it does in ooz.

use crate::bits::{BitReader, bsr, byte, shl, shr, u16le, u32le};
use crate::{Corrupt, Res};

/// How deep blocks may nest inside each other. ooz has no limit (a crafted file could
/// exhaust its stack); real data nests two or three deep.
const MAX_DEPTH: u32 = 16;

/// A block's header (ooz `Kraken_DecodeBytes` / `Kraken_GetBlockSize`).
pub(crate) struct Block {
    /// 0 stored, 1 tANS, 2/4 Huffman, 3 RLE, 5 nested.
    pub kind: u8,
    /// Where the block's own bytes start.
    pub payload: isize,
    pub src_size: usize,
    pub dst_size: usize,
}

impl Block {
    /// Bytes the header plus the block take, from `start`.
    pub fn used(&self, start: isize) -> usize {
        (self.payload - start) as usize + self.src_size
    }
}

pub(crate) fn parse_block(buf: &[u8], src: isize, src_end: isize, capacity: usize) -> Res<Block> {
    if src_end - src < 2 {
        return Err(Corrupt("block header cut off"));
    }
    let b0 = byte(buf, src) as u32;
    let b1 = byte(buf, src + 1) as u32;
    let kind = ((b0 >> 4) & 7) as u8;
    if kind == 0 {
        let (size, payload) = if b0 >= 0x80 {
            (((b0 << 8) | b1) & 0xFFF, src + 2)
        } else {
            if src_end - src < 3 {
                return Err(Corrupt("block header cut off"));
            }
            let size = (b0 << 16) | (b1 << 8) | byte(buf, src + 2) as u32;
            if size & !0x3ffff != 0 {
                return Err(Corrupt("reserved bits set"));
            }
            (size, src + 3)
        };
        let size = size as usize;
        if size > capacity || ((src_end - payload) as i64) < size as i64 {
            return Err(Corrupt("stored block too big"));
        }
        return Ok(Block {
            kind,
            payload,
            src_size: size,
            dst_size: size,
        });
    }
    if kind >= 6 {
        return Err(Corrupt("unknown block type"));
    }
    let (src_size, dst_size, payload) = if b0 >= 0x80 {
        if src_end - src < 3 {
            return Err(Corrupt("block header cut off"));
        }
        let bits = (b0 << 16) | (b1 << 8) | byte(buf, src + 2) as u32;
        let src_size = bits & 0x3ff;
        (src_size, src_size + ((bits >> 10) & 0x3ff) + 1, src + 3)
    } else {
        if src_end - src < 5 {
            return Err(Corrupt("block header cut off"));
        }
        let bits = (b1 << 24)
            | (byte(buf, src + 2) as u32) << 16
            | (byte(buf, src + 3) as u32) << 8
            | byte(buf, src + 4) as u32;
        let src_size = bits & 0x3ffff;
        let dst_size = (((bits >> 18) | (b0 << 14)) & 0x3FFFF) + 1;
        if src_size >= dst_size {
            return Err(Corrupt("block bigger than its output"));
        }
        (src_size, dst_size, src + 5)
    };
    if ((src_end - payload) as i64) < src_size as i64 || dst_size as usize > capacity {
        return Err(Corrupt("block too big"));
    }
    Ok(Block {
        kind,
        payload,
        src_size: src_size as usize,
        dst_size: dst_size as usize,
    })
}

/// Decodes one block into `out[..size]` (`out` must hold `capacity` bytes). Returns the
/// bytes used and the size. A stored block with `force_copy` false isn't copied: ooz then
/// points at the input instead, and the third value says where.
pub(crate) fn decode_bytes_into(
    buf: &[u8],
    src: isize,
    src_end: isize,
    out: &mut [u8],
    capacity: usize,
    force_copy: bool,
    depth: u32,
) -> Res<(usize, usize, Option<isize>)> {
    let block = parse_block(buf, src, src_end, capacity)?;
    let used = block.used(src);
    if block.kind == 0 {
        if !force_copy {
            return Ok((used, block.dst_size, Some(block.payload)));
        }
        let p = block.payload as usize;
        out.get_mut(..block.dst_size)
            .ok_or(Corrupt("output too small"))?
            .copy_from_slice(&buf[p..p + block.dst_size]);
        return Ok((used, block.dst_size, None));
    }
    let dst = out
        .get_mut(..block.dst_size)
        .ok_or(Corrupt("output too small"))?;
    decode_payload(buf, &block, dst, depth)?;
    Ok((used, block.dst_size, None))
}

/// Decodes one block into a new `Vec`. Returns the bytes used and the data.
pub(crate) fn decode_bytes_vec(
    buf: &[u8],
    src: isize,
    src_end: isize,
    capacity: usize,
    depth: u32,
) -> Res<(usize, Vec<u8>)> {
    let block = parse_block(buf, src, src_end, capacity)?;
    let used = block.used(src);
    if block.kind == 0 {
        let p = block.payload as usize;
        return Ok((used, buf[p..p + block.dst_size].to_vec()));
    }
    let mut out = vec![0u8; block.dst_size];
    decode_payload(buf, &block, &mut out, depth)?;
    Ok((used, out))
}

fn decode_payload(buf: &[u8], block: &Block, out: &mut [u8], depth: u32) -> Res<()> {
    if depth > MAX_DEPTH {
        return Err(Corrupt("blocks nested too deep"));
    }
    let src = block.payload;
    let size = block.src_size;
    let used = match block.kind {
        2 | 4 => decode_huffman(buf, src, size, out, block.kind >> 1)?,
        5 => decode_recursive(buf, src, size, out, depth)?,
        3 => decode_rle(buf, src, size, out, depth)?,
        1 => decode_tans(buf, src, size, out)?,
        _ => return Err(Corrupt("unknown block type")),
    };
    if used != size {
        return Err(Corrupt("block size mismatch"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Huffman (ooz `Kraken_DecodeBytes_Type12`)

/// Codes of each length start here in `syms` (ooz `code_prefix_org`).
const CODE_PREFIX_ORG: [u32; 12] = [
    0x0, 0x0, 0x2, 0x6, 0xE, 0x1E, 0x3E, 0x7E, 0xFE, 0x1FE, 0x2FE, 0x3FE,
];

fn push_sym(syms: &mut [u8; 1280], prefix: &mut [u32; 12], codelen: usize, sym: i32) -> Res<()> {
    let at = prefix[codelen] as usize;
    *syms.get_mut(at).ok_or(Corrupt("too many symbols"))? = sym as u8;
    prefix[codelen] += 1;
    Ok(())
}

/// ooz `Huff_ReadCodeLengthsOld`.
fn read_code_lengths_old(
    bits: &mut BitReader,
    buf: &[u8],
    syms: &mut [u8; 1280],
    prefix: &mut [u32; 12],
) -> Res<i32> {
    let bad = Corrupt("bad Huffman code lengths");
    if bits.read_bit_no_refill() != 0 {
        let mut sym: i32 = 0;
        let mut num_symbols: i32 = 0;
        let mut avg_bits_x4: i32 = 32;
        let forced_bits = bits.read_bits_no_refill(2) as i32;
        let thres_for_valid_gamma_bits = 1u32 << (31 - (20u32 >> forced_bits));
        let mut skip_zeros = bits.read_bit(buf) != 0;
        loop {
            if !skip_zeros {
                // A run of symbols with no code.
                if bits.bits & 0xff000000 == 0 {
                    return Err(bad);
                }
                let n = 2 * (bits.bits.leading_zeros() as i32 + 1);
                sym += bits.read_bits_no_refill(n) as i32 - 2 + 1;
                if sym >= 256 {
                    break;
                }
            }
            skip_zeros = false;
            bits.refill(buf);
            // How many symbols follow with codes.
            if bits.bits & 0xff000000 == 0 {
                return Err(bad);
            }
            let n_bits = 2 * (bits.bits.leading_zeros() as i32 + 1);
            let mut n = bits.read_bits_no_refill(n_bits) as i32 - 2 + 1;
            if sym + n > 256 {
                return Err(bad);
            }
            bits.refill(buf);
            num_symbols += n;
            loop {
                if bits.bits < thres_for_valid_gamma_bits {
                    return Err(bad);
                }
                let lz = bits.bits.leading_zeros() as i32;
                let v = (bits.read_bits_no_refill(lz + forced_bits + 1) as i32)
                    .wrapping_add((lz - 1).wrapping_shl(forced_bits as u32));
                let codelen = (-(v & 1) ^ (v >> 1)) + ((avg_bits_x4 + 2) >> 2);
                if !(1..=11).contains(&codelen) {
                    return Err(bad);
                }
                avg_bits_x4 = codelen + ((3 * avg_bits_x4 + 2) >> 2);
                bits.refill(buf);
                push_sym(syms, prefix, codelen as usize, sym)?;
                sym += 1;
                n -= 1;
                if n == 0 {
                    break;
                }
            }
            if sym == 256 {
                break;
            }
        }
        if sym == 256 && num_symbols >= 2 {
            Ok(num_symbols)
        } else {
            Err(bad)
        }
    } else {
        // A short list of symbols, each with its code length.
        let num_symbols = bits.read_bits_no_refill(8) as i32;
        if num_symbols == 0 {
            return Err(bad);
        }
        if num_symbols == 1 {
            syms[0] = bits.read_bits_no_refill(8) as u8;
        } else {
            let codelen_bits = bits.read_bits_no_refill(3) as i32;
            if codelen_bits > 4 {
                return Err(bad);
            }
            for _ in 0..num_symbols {
                bits.refill(buf);
                let sym = bits.read_bits_no_refill(8) as i32;
                let codelen = bits.read_bits_no_refill_zero(codelen_bits) as i32 + 1;
                if codelen > 11 {
                    return Err(bad);
                }
                push_sym(syms, prefix, codelen as usize, sym)?;
            }
        }
        Ok(num_symbols)
    }
}

/// ooz `BitReader_ReadFluff`.
fn read_fluff(bits: &mut BitReader, num_symbols: i32) -> i32 {
    if num_symbols == 256 {
        return 0;
    }
    let mut x = 257 - num_symbols;
    if x > num_symbols {
        x = num_symbols;
    }
    x *= 2;
    // x is at least 2, so x - 1 has a set bit.
    let y = bsr((x - 1) as u32).unwrap_or(0) as i32 + 1;
    let v = shr(bits.bits, 32 - y);
    let z = (1u32 << y).wrapping_sub(x as u32);
    if (v >> 1) >= z {
        bits.bits = shl(bits.bits, y);
        bits.bitpos += y;
        v.wrapping_sub(z) as i32
    } else {
        bits.bits = shl(bits.bits, y - 1);
        bits.bitpos += y - 1;
        (v >> 1) as i32
    }
}

/// ooz `BitReader2`: a byte position plus how many bits of that byte are used.
struct BitReader2 {
    p: isize,
    p_end: isize,
    bitpos: u32,
}

#[rustfmt::skip]
static RICE_CODE_BITS_2_VALUE: [u32; 256] = [
  0x80000000, 0x00000007, 0x10000006, 0x00000006, 0x20000005, 0x00000105, 0x10000005, 0x00000005,
  0x30000004, 0x00000204, 0x10000104, 0x00000104, 0x20000004, 0x00010004, 0x10000004, 0x00000004,
  0x40000003, 0x00000303, 0x10000203, 0x00000203, 0x20000103, 0x00010103, 0x10000103, 0x00000103,
  0x30000003, 0x00020003, 0x10010003, 0x00010003, 0x20000003, 0x01000003, 0x10000003, 0x00000003,
  0x50000002, 0x00000402, 0x10000302, 0x00000302, 0x20000202, 0x00010202, 0x10000202, 0x00000202,
  0x30000102, 0x00020102, 0x10010102, 0x00010102, 0x20000102, 0x01000102, 0x10000102, 0x00000102,
  0x40000002, 0x00030002, 0x10020002, 0x00020002, 0x20010002, 0x01010002, 0x10010002, 0x00010002,
  0x30000002, 0x02000002, 0x11000002, 0x01000002, 0x20000002, 0x00000012, 0x10000002, 0x00000002,
  0x60000001, 0x00000501, 0x10000401, 0x00000401, 0x20000301, 0x00010301, 0x10000301, 0x00000301,
  0x30000201, 0x00020201, 0x10010201, 0x00010201, 0x20000201, 0x01000201, 0x10000201, 0x00000201,
  0x40000101, 0x00030101, 0x10020101, 0x00020101, 0x20010101, 0x01010101, 0x10010101, 0x00010101,
  0x30000101, 0x02000101, 0x11000101, 0x01000101, 0x20000101, 0x00000111, 0x10000101, 0x00000101,
  0x50000001, 0x00040001, 0x10030001, 0x00030001, 0x20020001, 0x01020001, 0x10020001, 0x00020001,
  0x30010001, 0x02010001, 0x11010001, 0x01010001, 0x20010001, 0x00010011, 0x10010001, 0x00010001,
  0x40000001, 0x03000001, 0x12000001, 0x02000001, 0x21000001, 0x01000011, 0x11000001, 0x01000001,
  0x30000001, 0x00000021, 0x10000011, 0x00000011, 0x20000001, 0x00001001, 0x10000001, 0x00000001,
  0x70000000, 0x00000600, 0x10000500, 0x00000500, 0x20000400, 0x00010400, 0x10000400, 0x00000400,
  0x30000300, 0x00020300, 0x10010300, 0x00010300, 0x20000300, 0x01000300, 0x10000300, 0x00000300,
  0x40000200, 0x00030200, 0x10020200, 0x00020200, 0x20010200, 0x01010200, 0x10010200, 0x00010200,
  0x30000200, 0x02000200, 0x11000200, 0x01000200, 0x20000200, 0x00000210, 0x10000200, 0x00000200,
  0x50000100, 0x00040100, 0x10030100, 0x00030100, 0x20020100, 0x01020100, 0x10020100, 0x00020100,
  0x30010100, 0x02010100, 0x11010100, 0x01010100, 0x20010100, 0x00010110, 0x10010100, 0x00010100,
  0x40000100, 0x03000100, 0x12000100, 0x02000100, 0x21000100, 0x01000110, 0x11000100, 0x01000100,
  0x30000100, 0x00000120, 0x10000110, 0x00000110, 0x20000100, 0x00001100, 0x10000100, 0x00000100,
  0x60000000, 0x00050000, 0x10040000, 0x00040000, 0x20030000, 0x01030000, 0x10030000, 0x00030000,
  0x30020000, 0x02020000, 0x11020000, 0x01020000, 0x20020000, 0x00020010, 0x10020000, 0x00020000,
  0x40010000, 0x03010000, 0x12010000, 0x02010000, 0x21010000, 0x01010010, 0x11010000, 0x01010000,
  0x30010000, 0x00010020, 0x10010010, 0x00010010, 0x20010000, 0x00011000, 0x10010000, 0x00010000,
  0x50000000, 0x04000000, 0x13000000, 0x03000000, 0x22000000, 0x02000010, 0x12000000, 0x02000000,
  0x31000000, 0x01000020, 0x11000010, 0x01000010, 0x21000000, 0x01001000, 0x11000000, 0x01000000,
  0x40000000, 0x00000030, 0x10000020, 0x00000020, 0x20000010, 0x00001010, 0x10000010, 0x00000010,
  0x30000000, 0x00002000, 0x10001000, 0x00001000, 0x20000000, 0x00100000, 0x10000000, 0x00000000,
];

#[rustfmt::skip]
static RICE_CODE_BITS_2_LEN: [u8; 256] = [
  0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4, 1, 2, 2, 3, 2, 3, 3, 4, 2, 3, 3, 4, 3, 4, 4, 5,
  1, 2, 2, 3, 2, 3, 3, 4, 2, 3, 3, 4, 3, 4, 4, 5, 2, 3, 3, 4, 3, 4, 4, 5, 3, 4, 4, 5, 4, 5, 5, 6,
  1, 2, 2, 3, 2, 3, 3, 4, 2, 3, 3, 4, 3, 4, 4, 5, 2, 3, 3, 4, 3, 4, 4, 5, 3, 4, 4, 5, 4, 5, 5, 6,
  2, 3, 3, 4, 3, 4, 4, 5, 3, 4, 4, 5, 4, 5, 5, 6, 3, 4, 4, 5, 4, 5, 5, 6, 4, 5, 5, 6, 5, 6, 6, 7,
  1, 2, 2, 3, 2, 3, 3, 4, 2, 3, 3, 4, 3, 4, 4, 5, 2, 3, 3, 4, 3, 4, 4, 5, 3, 4, 4, 5, 4, 5, 5, 6,
  2, 3, 3, 4, 3, 4, 4, 5, 3, 4, 4, 5, 4, 5, 5, 6, 3, 4, 4, 5, 4, 5, 5, 6, 4, 5, 5, 6, 5, 6, 6, 7,
  2, 3, 3, 4, 3, 4, 4, 5, 3, 4, 4, 5, 4, 5, 5, 6, 3, 4, 4, 5, 4, 5, 5, 6, 4, 5, 5, 6, 5, 6, 6, 7,
  3, 4, 4, 5, 4, 5, 5, 6, 4, 5, 5, 6, 5, 6, 6, 7, 4, 5, 5, 6, 5, 6, 6, 7, 5, 6, 6, 7, 6, 7, 7, 8,
];

fn write_u32(dst: &mut [u8], at: usize, v: u32) -> Res<()> {
    dst.get_mut(at..at + 4)
        .ok_or(Corrupt("rice values overflow"))?
        .copy_from_slice(&v.to_le_bytes());
    Ok(())
}

/// ooz `DecodeGolombRiceLengths`: `size` Rice-coded values into `dst`. `dst` needs 8 spare
/// bytes past `size`, which ooz writes and later overwrites.
fn decode_golomb_rice_lengths(
    buf: &[u8],
    dst: &mut [u8],
    size: usize,
    br: &mut BitReader2,
) -> Res<()> {
    let bad = Corrupt("bad Rice code");
    let mut p = br.p;
    if p >= br.p_end {
        return Err(bad);
    }
    let mut count: i32 = -(br.bitpos as i32);
    let mut v: u32 = (byte(buf, p) as u32) & (255 >> br.bitpos);
    p += 1;
    let mut d = 0usize;
    loop {
        if v == 0 {
            count += 8;
        } else {
            let x = RICE_CODE_BITS_2_VALUE[v as usize];
            write_u32(dst, d, (count as u32).wrapping_add(x & 0x0f0f0f0f))?;
            write_u32(dst, d + 4, (x >> 4) & 0x0f0f0f0f)?;
            d += RICE_CODE_BITS_2_LEN[v as usize] as usize;
            if d >= size {
                break;
            }
            count = (x >> 28) as i32;
        }
        if p >= br.p_end {
            return Err(bad);
        }
        v = byte(buf, p) as u32;
        p += 1;
    }
    // Went too far: step back over the values past the end.
    if d > size {
        let mut n = d - size;
        loop {
            v &= v.wrapping_sub(1);
            n -= 1;
            if n == 0 {
                break;
            }
        }
    }
    // Step back if the byte isn't finished.
    let mut bitpos = 0;
    if v & 1 == 0 {
        p -= 1;
        if v == 0 {
            // ooz takes the lowest set bit of 0 here, which has no defined answer.
            return Err(bad);
        }
        bitpos = 8 - v.trailing_zeros();
    }
    br.p = p;
    br.bitpos = bitpos;
    Ok(())
}

/// ooz `DecodeGolombRiceBits`: adds `bitcount` (1–3) more low bits to each of `size`
/// values. Works 8 values at a time, like ooz, so `dst` needs 8 spare bytes past `size`.
fn decode_golomb_rice_bits(
    buf: &[u8],
    dst: &mut [u8],
    size: usize,
    bitcount: u32,
    br: &mut BitReader2,
) -> Res<()> {
    if bitcount == 0 {
        return Ok(());
    }
    let mut p = br.p;
    let bitpos = br.bitpos;
    let bits_required = bitpos as u64 + bitcount as u64 * size as u64;
    let bytes_required = (bits_required + 7) >> 3;
    if bytes_required as i64 > (br.p_end - p) as i64 {
        return Err(Corrupt("Rice bits cut off"));
    }
    br.p = p + (bits_required >> 3) as isize;
    br.bitpos = (bits_required & 7) as u32;

    // Whole groups of 8, and the 8 bytes past the end that are saved and put back.
    if dst.len() < (size.div_ceil(8) * 8).max(size + 8) {
        return Err(Corrupt("Rice values overflow"));
    }
    let mut bak = [0u8; 8];
    bak.copy_from_slice(&dst[size..size + 8]);

    let mut d = 0usize;
    loop {
        let be = u32le(buf, p).swap_bytes();
        let (bits, multiplier) = match bitcount {
            1 => {
                let mut bits = ((be >> (24 - bitpos)) & 0xff) as u64;
                p += 1;
                bits = (bits | (bits << 28)) & 0xF0000000F;
                bits = (bits | (bits << 14)) & 0x3000300030003;
                bits = (bits | (bits << 7)) & 0x0101010101010101;
                (bits, 2u64)
            }
            2 => {
                let mut bits = ((be >> (16 - bitpos)) & 0xffff) as u64;
                p += 2;
                bits = (bits | (bits << 24)) & 0xFF000000FF;
                bits = (bits | (bits << 12)) & 0xF000F000F000F;
                bits = (bits | (bits << 6)) & 0x0303030303030303;
                (bits, 4u64)
            }
            _ => {
                let mut bits = ((be >> (8 - bitpos)) & 0xffffff) as u64;
                p += 3;
                bits = (bits | (bits << 20)) & 0xFFF00000FFF;
                bits = (bits | (bits << 10)) & 0x3F003F003F003F;
                bits = (bits | (bits << 5)) & 0x0707070707070707;
                (bits, 8u64)
            }
        };
        let chunk: &mut [u8; 8] = (&mut dst[d..d + 8]).try_into().expect("8 bytes");
        let value = u64::from_le_bytes(*chunk)
            .wrapping_mul(multiplier)
            .wrapping_add(bits.swap_bytes());
        *chunk = value.to_le_bytes();
        d += 8;
        if d >= size {
            break;
        }
    }
    dst[size..size + 8].copy_from_slice(&bak);
    Ok(())
}

/// A run of symbols with codes (ooz `HuffRange`).
#[derive(Clone, Copy, Default)]
struct HuffRange {
    symbol: i32,
    num: i32,
}

/// ooz `Huff_ConvertToRanges`: which symbols have codes, from the values after the code
/// lengths. Returns how many ranges were filled.
fn convert_to_ranges(
    buf: &[u8],
    range: &mut [HuffRange],
    num_symbols: i32,
    p: i32,
    symlen: &[u8],
    bits: &mut BitReader,
) -> Res<usize> {
    let bad = Corrupt("bad symbol ranges");
    let num_ranges = (p >> 1) as usize;
    let mut k = 0usize;
    let mut sym_idx: i32 = 0;
    let len_at = |k: usize| symlen.get(k).copied().ok_or(bad);
    // Starts with a gap?
    if p & 1 != 0 {
        bits.refill(buf);
        let v = len_at(k)? as i32;
        k += 1;
        if v >= 8 {
            return Err(bad);
        }
        sym_idx = bits.read_bits_no_refill(v + 1) as i32 + (1 << (v + 1)) - 1;
    }
    let mut syms_used: i32 = 0;
    if range.len() <= num_ranges {
        return Err(bad);
    }
    for r in range.iter_mut().take(num_ranges) {
        bits.refill(buf);
        let v = len_at(k)? as i32;
        if v >= 9 {
            return Err(bad);
        }
        let num = bits.read_bits_no_refill_zero(v) as i32 + (1 << v);
        let v = len_at(k + 1)? as i32;
        if v >= 8 {
            return Err(bad);
        }
        let space = bits.read_bits_no_refill(v + 1) as i32 + (1 << (v + 1)) - 1;
        *r = HuffRange {
            symbol: sym_idx,
            num,
        };
        syms_used += num;
        sym_idx += num + space;
        k += 2;
    }
    if sym_idx >= 256 || syms_used >= num_symbols || sym_idx + num_symbols - syms_used > 256 {
        return Err(bad);
    }
    range[num_ranges] = HuffRange {
        symbol: sym_idx,
        num: num_symbols - syms_used,
    };
    Ok(num_ranges + 1)
}

/// A second reader at the same spot as `bits` (ooz builds one for the Rice codes). The
/// `cast_first` form matches where ooz converts to unsigned before shifting.
fn bit_reader2_from(bits: &BitReader, cast_first: bool) -> BitReader2 {
    let back = 24 - bits.bitpos + 7;
    let back = if cast_first {
        ((back as u32) >> 3) as isize
    } else {
        (back >> 3) as isize
    };
    BitReader2 {
        p: bits.p - back,
        p_end: bits.p_end,
        bitpos: ((bits.bitpos - 24) & 7) as u32,
    }
}

/// Moves `bits` to where `br2` stopped (ooz "reset the bits decoder").
fn resume_from(bits: &mut BitReader, buf: &[u8], br2: &BitReader2) {
    bits.bitpos = 24;
    bits.p = br2.p;
    bits.bits = 0;
    bits.refill(buf);
    bits.bits = shl(bits.bits, br2.bitpos as i32);
    bits.bitpos += br2.bitpos as i32;
}

/// ooz `Huff_ReadCodeLengthsNew`.
fn read_code_lengths_new(
    bits: &mut BitReader,
    buf: &[u8],
    syms: &mut [u8; 1280],
    prefix: &mut [u32; 12],
) -> Res<i32> {
    let bad = Corrupt("bad Huffman code lengths");
    let forced_bits = bits.read_bits_no_refill(2);
    let num_symbols = bits.read_bits_no_refill(8) as i32 + 1;
    let fluff = read_fluff(bits, num_symbols);

    let mut code_len = [0u8; 512 + 32];
    let mut br2 = bit_reader2_from(bits, false);
    let total = (num_symbols + fluff) as usize;
    decode_golomb_rice_lengths(buf, &mut code_len, total, &mut br2)?;
    code_len.get_mut(total..total + 16).ok_or(bad)?.fill(0);
    decode_golomb_rice_bits(
        buf,
        &mut code_len,
        num_symbols as usize,
        forced_bits,
        &mut br2,
    )?;
    resume_from(bits, buf, &br2);

    let mut running_sum: u32 = 0x1e;
    for len in code_len.iter_mut().take(num_symbols as usize) {
        let v = *len as i32;
        let v = -(v & 1) ^ (v >> 1);
        *len = (v as u32).wrapping_add(running_sum >> 2).wrapping_add(1) as u8;
        if *len < 1 || *len > 11 {
            return Err(bad);
        }
        running_sum = running_sum.wrapping_add(v as u32);
    }

    let mut range = [HuffRange::default(); 128];
    let ranges = convert_to_ranges(
        buf,
        &mut range,
        num_symbols,
        fluff,
        &code_len[num_symbols as usize..],
        bits,
    )?;
    let mut cp = 0usize;
    for r in &range[..ranges] {
        for sym in r.symbol..r.symbol + r.num {
            push_sym(syms, prefix, code_len[cp] as usize, sym)?;
            cp += 1;
        }
    }
    Ok(num_symbols)
}

/// ooz `Huff_MakeLut`: code length and symbol for every 11-bit pattern (most significant
/// bit first).
fn make_lut(prefix_cur: &[u32; 12], syms: &[u8; 1280]) -> Res<([u8; 2048], [u8; 2048])> {
    let bad = Corrupt("bad Huffman table");
    let mut bits2len = [0u8; 2048];
    let mut bits2sym = [0u8; 2048];
    let mut currslot = 0usize;
    for i in 1..11usize {
        let start = CODE_PREFIX_ORG[i] as usize;
        let count = prefix_cur[i].wrapping_sub(CODE_PREFIX_ORG[i]) as usize;
        if count != 0 {
            let stepsize = 1usize << (11 - i);
            let num_to_set = count << (11 - i);
            if currslot + num_to_set > 2048 {
                return Err(bad);
            }
            bits2len[currslot..currslot + num_to_set].fill(i as u8);
            for j in 0..count {
                let s = *syms.get(start + j).ok_or(bad)?;
                let at = currslot + j * stepsize;
                bits2sym[at..at + stepsize].fill(s);
            }
            currslot += num_to_set;
        }
    }
    let count11 = prefix_cur[11].wrapping_sub(CODE_PREFIX_ORG[11]) as usize;
    if count11 != 0 {
        if currslot + count11 > 2048 {
            return Err(bad);
        }
        bits2len[currslot..currslot + count11].fill(11);
        let start = CODE_PREFIX_ORG[11] as usize;
        bits2sym[currslot..currslot + count11]
            .copy_from_slice(syms.get(start..start + count11).ok_or(bad)?);
        currslot += count11;
    }
    if currslot == 2048 {
        Ok((bits2len, bits2sym))
    } else {
        Err(bad)
    }
}

/// ooz `ReverseBitsArray2048`: the same table indexed by the 11 bits in reverse order, for
/// reading codes least significant bit first.
fn reverse_bits_2048(input: &[u8; 2048]) -> [u8; 2048] {
    let mut out = [0u8; 2048];
    for (i, o) in out.iter_mut().enumerate() {
        *o = input[(i as u32).reverse_bits() as usize >> 21];
    }
    out
}

struct HuffLut {
    bits2len: [u8; 2048],
    bits2sym: [u8; 2048],
}

/// ooz `Kraken_DecodeBytesCore`: three interleaved Huffman streams, two read forward
/// (from `src` and `src_mid`) and one backward (from `src_end`).
fn huffman_core(
    buf: &[u8],
    out: &mut [u8],
    src: isize,
    src_mid: isize,
    src_end: isize,
    lut: &HuffLut,
) -> Res<()> {
    let bad = Corrupt("bad Huffman data");
    let (mut src, mut src_mid, mut src_end) = (src, src_mid, src_end);
    let src_mid_org = src_mid;
    let (mut src_bits, mut src_mid_bits, mut src_end_bits) = (0u32, 0u32, 0u32);
    let (mut src_bitpos, mut src_mid_bitpos, mut src_end_bitpos) = (0i32, 0i32, 0i32);
    let mut dst = 0usize;
    let dst_end = out.len();

    if src > src_mid {
        return Err(bad);
    }

    macro_rules! step {
        ($bits:ident, $bitpos:ident) => {{
            let k = ($bits & 0x7FF) as usize;
            let n = lut.bits2len[k] as i32;
            $bits = shr($bits, n);
            $bitpos -= n;
            lut.bits2sym[k]
        }};
    }

    if src_end - src_mid >= 4 && dst_end - dst >= 6 {
        let dst_end = dst_end - 5;
        src_end -= 4;
        while dst < dst_end && src <= src_mid && src_mid <= src_end {
            src_bits |= shl(u32le(buf, src), src_bitpos);
            src += ((31 - src_bitpos) >> 3) as isize;

            src_end_bits |= shl(u32le(buf, src_end).swap_bytes(), src_end_bitpos);
            src_end -= ((31 - src_end_bitpos) >> 3) as isize;

            src_mid_bits |= shl(u32le(buf, src_mid), src_mid_bitpos);
            src_mid += ((31 - src_mid_bitpos) >> 3) as isize;

            src_bitpos |= 0x18;
            src_end_bitpos |= 0x18;
            src_mid_bitpos |= 0x18;

            let o: &mut [u8; 6] = (&mut out[dst..dst + 6]).try_into().expect("6 bytes");
            o[0] = step!(src_bits, src_bitpos);
            o[1] = step!(src_end_bits, src_end_bitpos);
            o[2] = step!(src_mid_bits, src_mid_bitpos);
            o[3] = step!(src_bits, src_bitpos);
            o[4] = step!(src_end_bits, src_end_bitpos);
            o[5] = step!(src_mid_bits, src_mid_bitpos);
            dst += 6;
        }

        src -= (src_bitpos >> 3) as isize;
        src_bitpos &= 7;

        src_end += 4 + (src_end_bitpos >> 3) as isize;
        src_end_bitpos &= 7;

        src_mid -= (src_mid_bitpos >> 3) as isize;
        src_mid_bitpos &= 7;
    }
    loop {
        if dst >= dst_end {
            break;
        }
        if src_mid - src <= 1 {
            if src_mid - src == 1 {
                src_bits |= shl(byte(buf, src) as u32, src_bitpos);
            }
        } else {
            src_bits |= shl(u16le(buf, src), src_bitpos);
        }
        out[dst] = step!(src_bits, src_bitpos);
        dst += 1;
        src += ((7 - src_bitpos) >> 3) as isize;
        src_bitpos &= 7;

        if dst < dst_end {
            if src_end - src_mid <= 1 {
                if src_end - src_mid == 1 {
                    src_end_bits |= shl(byte(buf, src_mid) as u32, src_end_bitpos);
                    src_mid_bits |= shl(byte(buf, src_mid) as u32, src_mid_bitpos);
                }
            } else {
                let v = u16le(buf, src_end - 2);
                src_end_bits |= shl(((v >> 8) | (v << 8)) & 0xffff, src_end_bitpos);
                src_mid_bits |= shl(u16le(buf, src_mid), src_mid_bitpos);
            }
            out[dst] = step!(src_end_bits, src_end_bitpos);
            dst += 1;
            src_end -= ((7 - src_end_bitpos) >> 3) as isize;
            src_end_bitpos &= 7;
            if dst < dst_end {
                out[dst] = step!(src_mid_bits, src_mid_bitpos);
                dst += 1;
                src_mid += ((7 - src_mid_bitpos) >> 3) as isize;
                src_mid_bitpos &= 7;
            }
        }
        if src > src_mid || src_mid > src_end {
            return Err(bad);
        }
    }
    if src != src_mid_org || src_end != src_mid {
        return Err(bad);
    }
    Ok(())
}

/// ooz `Kraken_DecodeBytes_Type12`: Huffman with one (`typ` 1) or two (`typ` 2) sets of
/// three streams. Returns the bytes used.
fn decode_huffman(buf: &[u8], src: isize, src_size: usize, out: &mut [u8], typ: u8) -> Res<usize> {
    let bad = Corrupt("bad Huffman block");
    let src_end = src + src_size as isize;
    let mut bits = BitReader::new(src, src_end);
    bits.refill(buf);

    let mut prefix = CODE_PREFIX_ORG;
    let mut syms = [0u8; 1280];
    let num_syms = if bits.read_bit_no_refill() == 0 {
        read_code_lengths_old(&mut bits, buf, &mut syms, &mut prefix)?
    } else if bits.read_bit_no_refill() == 0 {
        read_code_lengths_new(&mut bits, buf, &mut syms, &mut prefix)?
    } else {
        return Err(bad);
    };
    if num_syms < 1 {
        return Err(bad);
    }
    let mut src = bits.byte_pos();

    if num_syms == 1 {
        // ooz fills the output with the one symbol but then reports a size that never
        // matches the block, so the block fails.
        return Err(Corrupt("single-symbol Huffman block"));
    }

    let (len, sym) = make_lut(&prefix, &syms)?;
    let lut = HuffLut {
        bits2len: reverse_bits_2048(&len),
        bits2sym: reverse_bits_2048(&sym),
    };

    if typ == 1 {
        if src + 3 > src_end {
            return Err(bad);
        }
        let split_mid = u16le(buf, src) as isize;
        src += 2;
        huffman_core(buf, out, src, src + split_mid, src_end, &lut)?;
    } else {
        if src + 6 > src_end {
            return Err(bad);
        }
        let half_output_size = out.len().div_ceil(2);
        let split_mid = (u32le(buf, src) & 0xFFFFFF) as isize;
        src += 3;
        if split_mid > src_end - src {
            return Err(bad);
        }
        let src_mid = src + split_mid;
        let split_left = u16le(buf, src) as isize;
        src += 2;
        if src_mid - src < split_left + 2 || src_end - src_mid < 3 {
            return Err(bad);
        }
        let split_right = u16le(buf, src_mid) as isize;
        if src_end - (src_mid + 2) < split_right + 2 {
            return Err(bad);
        }
        let (first, second) = out.split_at_mut(half_output_size);
        huffman_core(buf, first, src, src + split_left, src_mid, &lut)?;
        huffman_core(
            buf,
            second,
            src_mid + 2,
            src_mid + 2 + split_right,
            src_end,
            &lut,
        )?;
    }
    Ok(src_size)
}

// ---------------------------------------------------------------------------------------
// Several blocks in one (ooz `Krak_DecodeRecursive`, `Kraken_DecodeMultiArray`)

fn decode_recursive(
    buf: &[u8],
    src: isize,
    src_size: usize,
    out: &mut [u8],
    depth: u32,
) -> Res<usize> {
    let bad = Corrupt("bad nested block");
    let src_org = src;
    let src_end = src + src_size as isize;
    if src_size < 6 {
        return Err(bad);
    }
    let first = byte(buf, src);
    let mut n = first & 0x7f;
    if n < 2 {
        return Err(bad);
    }
    if first & 0x80 == 0 {
        let mut src = src + 1;
        let mut d = 0usize;
        loop {
            let capacity = out.len() - d;
            let (used, size, _) =
                decode_bytes_into(buf, src, src_end, &mut out[d..], capacity, true, depth + 1)?;
            d += size;
            src += used as isize;
            n -= 1;
            if n == 0 {
                break;
            }
        }
        if d != out.len() {
            return Err(bad);
        }
        Ok((src - src_org) as usize)
    } else {
        let (used, decoded_size) = decode_multi_array(buf, src, src_end, out, depth)?;
        if decoded_size != out.len() {
            return Err(bad);
        }
        Ok(used)
    }
}

const BITMASKS: [u32; 32] = {
    let mut m = [0u32; 32];
    let mut i = 0;
    while i < 32 {
        m[i] = if i == 31 { u32::MAX } else { (2u32 << i) - 1 };
        i += 1;
    }
    m
};

/// ooz `Kraken_DecodeMultiArray` for one output array (the only way Kraken and Mermaid
/// use it): pieces of several decoded blocks put together. Returns the bytes used and the
/// total size of the pieces.
fn decode_multi_array(
    buf: &[u8],
    src: isize,
    src_end: isize,
    out: &mut [u8],
    depth: u32,
) -> Res<(usize, usize)> {
    let bad = Corrupt("bad multi-array block");
    let array_count: i32 = 1;
    let src_org = src;
    let mut src = src;
    if src_end - src < 4 {
        return Err(bad);
    }
    let mut num_arrays_in_file = byte(buf, src) as usize;
    src += 1;
    if num_arrays_in_file & 0x80 == 0 {
        return Err(bad);
    }
    num_arrays_in_file &= 0x3f;

    let mut total_size = 0usize;
    if num_arrays_in_file == 0 {
        let mut d = 0usize;
        for _ in 0..array_count {
            let capacity = out.len() - d;
            let (used, size, _) =
                decode_bytes_into(buf, src, src_end, &mut out[d..], capacity, true, depth + 1)?;
            d += size;
            src += used as isize;
            total_size += size;
        }
        return Ok(((src - src_org) as usize, total_size));
    }

    let mut entropy: Vec<(Vec<u8>, usize)> = Vec::with_capacity(num_arrays_in_file);
    for _ in 0..num_arrays_in_file {
        // ooz bounds each by the scratch space left (0x6C000 at most).
        let (used, data) = decode_bytes_vec(buf, src, src_end, 0x6C000, depth + 1)?;
        total_size += data.len();
        src += used as isize;
        entropy.push((data, 0));
    }

    if src_end - src < 3 {
        return Err(bad);
    }
    let q = u16le(buf, src);
    src += 2;

    let num_indexes = parse_block(buf, src, src_end, total_size)?.dst_size;
    let mut num_lens = num_indexes as i64 - array_count as i64;
    if num_lens < 1 {
        return Err(bad);
    }

    let mut interval_lenlog2: Vec<u8>;
    let interval_indexes: Vec<u8>;
    if q & 0x8000 != 0 {
        let (n, data) = decode_bytes_vec(buf, src, src_end, num_indexes, depth + 1)?;
        if data.len() != num_indexes {
            return Err(bad);
        }
        src += n as isize;
        interval_lenlog2 = data.iter().map(|t| t >> 4).collect();
        interval_indexes = data.iter().map(|t| t & 0xF).collect();
        num_lens = num_indexes as i64;
    } else {
        let lenlog2_chunksize = num_indexes - array_count as usize;
        let (n, data) = decode_bytes_vec(buf, src, src_end, num_indexes, depth + 1)?;
        if data.len() != num_indexes {
            return Err(bad);
        }
        src += n as isize;
        interval_indexes = data;
        let (n, data) = decode_bytes_vec(buf, src, src_end, lenlog2_chunksize, depth + 1)?;
        if data.len() != lenlog2_chunksize {
            return Err(bad);
        }
        src += n as isize;
        if data.iter().any(|&v| v > 16) {
            return Err(bad);
        }
        interval_lenlog2 = data;
        interval_lenlog2.resize(num_indexes, 0);
    }
    let num_lens = num_lens as usize;

    let varbits_complen = (q & 0x3FFF) as isize;
    if src_end - src < varbits_complen {
        return Err(bad);
    }
    let mut f = src;
    let mut bits_f: u32 = 0;
    let mut bitpos_f: i32 = 24;
    let src_end_actual = src + varbits_complen;
    let mut b = src_end_actual;
    let mut bits_b: u32 = 0;
    let mut bitpos_b: i32 = 24;

    let mut decoded_intervals = vec![0u32; num_lens];
    let mut i = 0usize;
    while i + 2 <= num_lens {
        bits_f |= shr(u32le(buf, f).swap_bytes(), 24 - bitpos_f);
        f += ((bitpos_f + 7) >> 3) as isize;

        bits_b |= shr(u32le(buf, b - 4), 24 - bitpos_b);
        b -= ((bitpos_b + 7) >> 3) as isize;

        let numbits_f = interval_lenlog2[i] as i32;
        let numbits_b = interval_lenlog2[i + 1] as i32;

        bits_f = (bits_f | 1).rotate_left(numbits_f as u32);
        bitpos_f += numbits_f - 8 * ((bitpos_f + 7) >> 3);

        bits_b = (bits_b | 1).rotate_left(numbits_b as u32);
        bitpos_b += numbits_b - 8 * ((bitpos_b + 7) >> 3);

        let mask_f = BITMASKS[numbits_f as usize & 31];
        let mask_b = BITMASKS[numbits_b as usize & 31];
        decoded_intervals[i] = bits_f & mask_f;
        bits_f &= !mask_f;
        decoded_intervals[i + 1] = bits_b & mask_b;
        bits_b &= !mask_b;
        i += 2;
    }
    // The loop above reads two at a time; read the last one.
    if i < num_lens {
        bits_f |= shr(u32le(buf, f).swap_bytes(), 24 - bitpos_f);
        let numbits_f = interval_lenlog2[i] as i32;
        bits_f = (bits_f | 1).rotate_left(numbits_f as u32);
        decoded_intervals[i] = bits_f & BITMASKS[numbits_f as usize & 31];
    }

    if interval_indexes[num_indexes - 1] != 0 {
        return Err(bad);
    }

    let mut indi = 0usize;
    let mut leni = 0usize;
    let increment_leni = usize::from(q & 0x8000 != 0);
    let mut d = 0usize;
    for _ in 0..array_count {
        if indi >= num_indexes {
            return Err(bad);
        }
        loop {
            let source = *interval_indexes.get(indi).ok_or(bad)? as usize;
            indi += 1;
            if source == 0 {
                break;
            }
            if source > num_arrays_in_file || leni >= num_lens {
                return Err(bad);
            }
            let cur_len = decoded_intervals[leni] as i32;
            leni += 1;
            let (data, pos) = &mut entropy[source - 1];
            let bytes_left = (data.len() - *pos) as i64;
            if cur_len < 0 || cur_len as i64 > bytes_left || cur_len as i64 > (out.len() - d) as i64
            {
                return Err(bad);
            }
            let cur_len = cur_len as usize;
            out[d..d + cur_len].copy_from_slice(&data[*pos..*pos + cur_len]);
            *pos += cur_len;
            d += cur_len;
        }
        leni += increment_leni;
    }
    if indi != num_indexes || leni != num_lens {
        return Err(bad);
    }
    if entropy.iter().any(|(data, pos)| *pos != data.len()) {
        return Err(bad);
    }
    Ok(((src_end_actual - src_org) as usize, total_size))
}

// ---------------------------------------------------------------------------------------
// RLE (ooz `Krak_DecodeRLE`)

fn decode_rle(buf: &[u8], src: isize, src_size: usize, out: &mut [u8], depth: u32) -> Res<usize> {
    let bad = Corrupt("bad RLE block");
    if src_size <= 1 {
        if src_size != 1 {
            return Err(bad);
        }
        out.fill(byte(buf, src));
        return Ok(1);
    }
    let src_end = src + src_size as isize;
    // The commands, read from both ends: copies from the front, command bytes from the back.
    let cmd: Vec<u8> = if byte(buf, src) != 0 {
        // The first part is itself a block, starting at the first byte.
        let (n, mut decoded) = decode_bytes_vec(buf, src, src_end, 0x6C000, depth + 1)?;
        if n == 0 {
            return Err(bad);
        }
        let s = src as usize;
        decoded.extend_from_slice(&buf[s + n..s + src_size]);
        decoded
    } else {
        let s = src as usize;
        buf[s + 1..s + src_size].to_vec()
    };
    let mut cmd_ptr: isize = 0;
    let mut cmd_end: isize = cmd.len() as isize;
    let dst_end = out.len() as i64;
    let mut d = 0usize;
    let mut rle_byte = 0u8;

    let mut copy_and_fill = |d: &mut usize,
                             cmd_ptr: &mut isize,
                             cmd_end: isize,
                             copy: u32,
                             rle: u32,
                             rle_byte: u8|
     -> Res<()> {
        if dst_end - (*d as i64) < copy as i64 + rle as i64
            || ((cmd_end - *cmd_ptr) as i64) < copy as i64
        {
            return Err(bad);
        }
        let (c, r, p) = (copy as usize, rle as usize, *cmd_ptr as usize);
        out[*d..*d + c].copy_from_slice(&cmd[p..p + c]);
        *cmd_ptr += c as isize;
        *d += c;
        out[*d..*d + r].fill(rle_byte);
        *d += r;
        Ok(())
    };

    while cmd_ptr < cmd_end {
        let c = byte(&cmd, cmd_end - 1) as u32;
        if c.wrapping_sub(1) >= 0x2f {
            cmd_end -= 1;
            let copy = (u32::MAX - c) & 0xF;
            let rle = c >> 4;
            copy_and_fill(&mut d, &mut cmd_ptr, cmd_end, copy, rle, rle_byte)?;
        } else if c >= 0x10 {
            let data = u16le(&cmd, cmd_end - 2).wrapping_sub(4096);
            cmd_end -= 2;
            copy_and_fill(
                &mut d,
                &mut cmd_ptr,
                cmd_end,
                data & 0x3F,
                data >> 6,
                rle_byte,
            )?;
        } else if c == 1 {
            rle_byte = byte(&cmd, cmd_ptr);
            cmd_ptr += 1;
            cmd_end -= 1;
        } else if c >= 9 {
            let rle = u16le(&cmd, cmd_end - 2)
                .wrapping_sub(0x8ff)
                .wrapping_mul(128);
            cmd_end -= 2;
            copy_and_fill(&mut d, &mut cmd_ptr, cmd_end, 0, rle, rle_byte)?;
        } else {
            let copy = u16le(&cmd, cmd_end - 2).wrapping_sub(511).wrapping_mul(64);
            cmd_end -= 2;
            copy_and_fill(&mut d, &mut cmd_ptr, cmd_end, copy, 0, rle_byte)?;
        }
    }
    if cmd_end != cmd_ptr || d as i64 != dst_end {
        return Err(bad);
    }
    Ok(src_size)
}

// ---------------------------------------------------------------------------------------
// tANS (ooz `Krak_DecodeTans` and the functions it calls)

/// ooz `TansData`: symbols with weight 1 (`a`) and the rest as `symbol << 16 | weight`
/// (`b`).
struct TansData {
    a: Vec<u8>,
    b: Vec<u32>,
}

/// ooz `Tans_DecodeTable`.
fn tans_decode_table(bits: &mut BitReader, buf: &[u8], l_bits: i32) -> Res<TansData> {
    let bad = Corrupt("bad tANS table");
    bits.refill(buf);
    let l: u32 = 1 << l_bits;
    let mut a = Vec::new();
    let mut b = Vec::new();
    if bits.read_bit_no_refill() != 0 {
        let q = bits.read_bits_no_refill(3) as i32;
        let num_symbols = bits.read_bits_no_refill(8) as i32 + 1;
        if num_symbols < 2 {
            return Err(bad);
        }
        let fluff = read_fluff(bits, num_symbols);
        let total_rice_values = (fluff + num_symbols) as usize;
        let mut rice = [0u8; 512 + 32];
        let mut br2 = bit_reader2_from(bits, true);
        decode_golomb_rice_lengths(buf, &mut rice, total_rice_values, &mut br2)?;
        rice.get_mut(total_rice_values..total_rice_values + 16)
            .ok_or(bad)?
            .fill(0);
        resume_from(bits, buf, &br2);

        let mut range = [HuffRange::default(); 133];
        let ranges = convert_to_ranges(
            buf,
            &mut range,
            num_symbols,
            fluff,
            &rice[num_symbols as usize..],
            bits,
        )?;
        bits.refill(buf);

        let mut cur_rice = 0usize;
        let mut average: i32 = 6;
        let mut somesum: i32 = 0;
        for r in &range[..ranges] {
            for symbol in r.symbol..r.symbol + r.num {
                bits.refill(buf);
                let nextra = q + rice[cur_rice] as i32;
                cur_rice += 1;
                if nextra > 15 {
                    return Err(bad);
                }
                let mut v =
                    (bits.read_bits_no_refill_zero(nextra) as i32) + (1 << nextra) - (1 << q);
                let average_div4 = average >> 2;
                let mut limit = 2 * average_div4;
                if v <= limit {
                    v = average_div4.wrapping_add((-(v & 1) as u32 ^ ((v as u32) >> 1)) as i32);
                }
                if limit > v {
                    limit = v;
                }
                v += 1;
                average += limit - average_div4;
                if v == 1 {
                    a.push(symbol as u8);
                } else if v >= 2 {
                    b.push(((symbol as u32) << 16).wrapping_add(v as u32));
                }
                somesum = somesum.wrapping_add(v);
            }
        }
        if a.len() + b.len() > 256 || somesum as u32 != l {
            return Err(bad);
        }
        Ok(TansData { a, b })
    } else {
        let mut seen = [false; 256];
        let mut count = bits.read_bits_no_refill(3) as i32 + 1;
        let bits_per_sym = bsr(l_bits as u32).unwrap_or(0) as i32 + 1;
        let max_delta_bits = bits.read_bits_no_refill(bits_per_sym) as i32;
        if max_delta_bits == 0 || max_delta_bits > l_bits {
            return Err(bad);
        }
        let mut weight: i32 = 0;
        let mut total_weights: i32 = 0;
        loop {
            bits.refill(buf);
            let sym = bits.read_bits_no_refill(8) as usize;
            if seen[sym] {
                return Err(bad);
            }
            let delta = bits.read_bits_no_refill(max_delta_bits) as i32;
            weight += delta;
            if weight == 0 {
                return Err(bad);
            }
            seen[sym] = true;
            if weight == 1 {
                a.push(sym as u8);
            } else {
                b.push(((sym as u32) << 16).wrapping_add(weight as u32));
            }
            total_weights += weight;
            count -= 1;
            if count == 0 {
                break;
            }
        }
        bits.refill(buf);
        let sym = bits.read_bits_no_refill(8) as usize;
        if seen[sym] {
            return Err(bad);
        }
        let left = l.wrapping_sub(total_weights as u32);
        if left < weight as u32 || left <= 1 {
            return Err(bad);
        }
        b.push(((sym as u32) << 16).wrapping_add(left));
        a.sort_unstable();
        b.sort_unstable();
        Ok(TansData { a, b })
    }
}

/// ooz `TansLutEnt`.
#[derive(Clone, Copy, Default)]
struct TansLutEnt {
    x: u32,
    bits_x: u8,
    symbol: u8,
    w: u16,
}

/// ooz `Tans_InitLut`.
fn tans_init_lut(t: &TansData, l_bits: i32) -> Res<Vec<TansLutEnt>> {
    let bad = Corrupt("bad tANS table");
    let l = 1usize << l_bits;
    let mut lut = vec![TansLutEnt::default(); l];
    let slots_left = l.checked_sub(t.a.len()).ok_or(bad)?;

    let sa = slots_left >> 2;
    let mut pointers = [0usize; 4];
    let mut sb = sa + usize::from((slots_left & 3) > 0);
    pointers[1] = sb;
    sb += sa + usize::from((slots_left & 3) > 1);
    pointers[2] = sb;
    sb += sa + usize::from((slots_left & 3) > 2);
    pointers[3] = sb;

    // Symbols with weight 1.
    for (i, &symbol) in t.a.iter().enumerate() {
        lut[slots_left + i] = TansLutEnt {
            x: (1 << l_bits) - 1,
            bits_x: l_bits as u8,
            symbol,
            w: 0,
        };
    }

    let mut put = |at: &mut usize, e: TansLutEnt| -> Res<()> {
        *lut.get_mut(*at).ok_or(bad)? = e;
        *at += 1;
        Ok(())
    };

    // Symbols with weight 2 or more.
    let mut weights_sum: i32 = 0;
    for &entry in &t.b {
        let weight = (entry & 0xffff) as i32;
        let symbol = (entry >> 16) as u8;
        if weight > 4 {
            let sym_bits = bsr(weight as u32).unwrap_or(0) as i32;
            let mut z = l_bits - sym_bits;
            let mut le = TansLutEnt {
                symbol,
                bits_x: z as u8,
                x: shl(1, z).wrapping_sub(1),
                w: (((l - 1) as u32) & shl(weight as u32, z)) as u16,
            };
            let mut what_to_add: u32 = shl(1, z);
            let mut x = (1 << (sym_bits + 1)) - weight;
            for (j, pointer) in pointers.iter_mut().enumerate() {
                let y = (weight + ((weights_sum - j as i32 - 1) & 3)) >> 2;
                if x >= y {
                    for _ in 0..y {
                        put(pointer, le)?;
                        le.w = le.w.wrapping_add(what_to_add as u16);
                    }
                    x -= y;
                } else {
                    for _ in 0..x {
                        put(pointer, le)?;
                        le.w = le.w.wrapping_add(what_to_add as u16);
                    }
                    z -= 1;
                    what_to_add >>= 1;
                    le.bits_x = z as u8;
                    le.w = 0;
                    le.x >>= 1;
                    for _ in 0..(y - x) {
                        put(pointer, le)?;
                        le.w = le.w.wrapping_add(what_to_add as u16);
                    }
                    x = weight;
                }
            }
        } else {
            if weight <= 0 {
                return Err(bad);
            }
            let mut bits: u32 = ((1u32 << weight) - 1) << (weights_sum & 3);
            bits |= bits >> 4;
            for ww in weight as u32..2 * weight as u32 {
                let idx = bits.trailing_zeros() as usize;
                bits &= bits.wrapping_sub(1);
                let pointer = pointers.get_mut(idx).ok_or(bad)?;
                let weight_bits = bsr(ww).unwrap_or(0) as i32;
                let shift = l_bits - weight_bits;
                put(
                    pointer,
                    TansLutEnt {
                        symbol,
                        bits_x: shift as u8,
                        x: shl(1, shift).wrapping_sub(1),
                        w: (((l - 1) as u32) & shl(ww, shift)) as u16,
                    },
                )?;
            }
        }
        weights_sum += weight;
    }
    Ok(lut)
}

/// ooz `Krak_DecodeTans`: five interleaved tANS states, read from both ends.
fn decode_tans(buf: &[u8], src: isize, src_size: usize, out: &mut [u8]) -> Res<usize> {
    let bad = Corrupt("bad tANS block");
    let dst_size = out.len();
    if src_size < 8 || dst_size < 5 {
        return Err(bad);
    }
    let mut src_end = src + src_size as isize;
    let mut br = BitReader::new(src, src_end);
    br.refill(buf);
    // Reserved bit.
    if br.read_bit_no_refill() != 0 {
        return Err(bad);
    }
    let l_bits = br.read_bits_no_refill(2) as i32 + 8;
    let table = tans_decode_table(&mut br, buf, l_bits)?;
    let mut src = br.byte_pos();
    if src >= src_end {
        return Err(bad);
    }
    let lut = tans_init_lut(&table, l_bits)?;

    // The starting states.
    let l_mask: u32 = (1 << l_bits) - 1;
    let mut bits_f = u32le(buf, src);
    src += 4;
    let bits_b = u32le(buf, src_end - 4).swap_bytes();
    src_end -= 4;
    let mut bitpos_f: u32 = 32;
    let mut bitpos_b: u32 = 32;
    let mut bits_b = bits_b;

    let mut state = [0u32; 5];
    state[0] = bits_f & l_mask;
    state[1] = bits_b & l_mask;
    bits_f >>= l_bits;
    bitpos_f -= l_bits as u32;
    bits_b >>= l_bits;
    bitpos_b -= l_bits as u32;

    state[2] = bits_f & l_mask;
    state[3] = bits_b & l_mask;
    bits_f >>= l_bits;
    bitpos_f -= l_bits as u32;
    bits_b >>= l_bits;
    bitpos_b -= l_bits as u32;

    bits_f |= u32le(buf, src).wrapping_shl(bitpos_f);
    src += ((31 - bitpos_f) >> 3) as isize;
    bitpos_f |= 24;

    state[4] = bits_f & l_mask;
    bits_f >>= l_bits;
    bitpos_f -= l_bits as u32;

    let mut ptr_f = src - (bitpos_f >> 3) as isize;
    let mut bitpos_f = (bitpos_f & 7) as i32;
    let mut ptr_b = src_end + (bitpos_b >> 3) as isize;
    let mut bitpos_b = (bitpos_b & 7) as i32;

    // ooz `Tans_Decode`.
    let dst_end = dst_size - 5;
    let mut dst = 0usize;
    if ptr_f > ptr_b {
        return Err(bad);
    }
    macro_rules! forward_bits {
        () => {
            bits_f |= shl(u32le(buf, ptr_f), bitpos_f);
            ptr_f += ((31 - bitpos_f) >> 3) as isize;
            bitpos_f |= 24;
        };
    }
    macro_rules! backward_bits {
        () => {
            bits_b |= shl(u32le(buf, ptr_b - 4).swap_bytes(), bitpos_b);
            ptr_b -= ((31 - bitpos_b) >> 3) as isize;
            bitpos_b |= 24;
        };
    }
    macro_rules! round {
        ($s:expr, $bits:ident, $bitpos:ident) => {{
            let e = *lut.get(state[$s] as usize).ok_or(bad)?;
            out[dst] = e.symbol;
            dst += 1;
            $bitpos -= e.bits_x as i32;
            state[$s] = ($bits & e.x).wrapping_add(e.w as u32);
            $bits = shr($bits, e.bits_x as i32);
            dst >= dst_end
        }};
    }
    if dst < dst_end {
        loop {
            forward_bits!();
            if round!(0, bits_f, bitpos_f) {
                break;
            }
            if round!(1, bits_f, bitpos_f) {
                break;
            }
            forward_bits!();
            if round!(2, bits_f, bitpos_f) {
                break;
            }
            if round!(3, bits_f, bitpos_f) {
                break;
            }
            forward_bits!();
            if round!(4, bits_f, bitpos_f) {
                break;
            }
            backward_bits!();
            if round!(0, bits_b, bitpos_b) {
                break;
            }
            if round!(1, bits_b, bitpos_b) {
                break;
            }
            backward_bits!();
            if round!(2, bits_b, bitpos_b) {
                break;
            }
            if round!(3, bits_b, bitpos_b) {
                break;
            }
            backward_bits!();
            if round!(4, bits_b, bitpos_b) {
                break;
            }
        }
    }
    if ptr_b - ptr_f + (bitpos_f >> 3) as isize + (bitpos_b >> 3) as isize != 0 {
        return Err(bad);
    }
    if state.iter().fold(0, |acc, s| acc | s) & !0xFF != 0 {
        return Err(bad);
    }
    for (i, s) in state.iter().enumerate() {
        out[dst_end + i] = *s as u8;
    }
    Ok(src_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ooz builds the reversed table with SSE shuffles; check the plain version against a
    /// direct translation of those shuffles.
    #[test]
    fn reverse_bits_matches_the_sse_shuffles() {
        let input: [u8; 2048] = std::array::from_fn(|i| (i * 7 + i / 256) as u8);
        let offsets: [usize; 32] = [
            0, 0x80, 0x40, 0xC0, 0x20, 0xA0, 0x60, 0xE0, 0x10, 0x90, 0x50, 0xD0, 0x30, 0xB0, 0x70,
            0xF0, 0x08, 0x88, 0x48, 0xC8, 0x28, 0xA8, 0x68, 0xE8, 0x18, 0x98, 0x58, 0xD8, 0x38,
            0xB8, 0x78, 0xF8,
        ];
        let unpack = |a: &[u8; 16], b: &[u8; 16], high: bool| -> [u8; 16] {
            let base = if high { 8 } else { 0 };
            std::array::from_fn(|k| {
                if k % 2 == 0 {
                    a[base + k / 2]
                } else {
                    b[base + k / 2]
                }
            })
        };
        let load8 = |at: usize| -> [u8; 16] {
            std::array::from_fn(|k| if k < 8 { input[at + k] } else { 0 })
        };
        let mut expected = [0u8; 2048];
        for (i, &j) in offsets.iter().enumerate() {
            let t0 = unpack(&load8(j), &load8(j + 256), false);
            let t1 = unpack(&load8(j + 512), &load8(j + 768), false);
            let t2 = unpack(&load8(j + 1024), &load8(j + 1280), false);
            let t3 = unpack(&load8(j + 1536), &load8(j + 1792), false);
            let s0 = unpack(&t0, &t1, false);
            let s1 = unpack(&t2, &t3, false);
            let s2 = unpack(&t0, &t1, true);
            let s3 = unpack(&t2, &t3, true);
            let r = [
                unpack(&s0, &s1, false),
                unpack(&s2, &s3, false),
                unpack(&s0, &s1, true),
                unpack(&s2, &s3, true),
            ];
            for (n, v) in r.iter().enumerate() {
                let o = i * 8 + n * 256;
                expected[o..o + 8].copy_from_slice(&v[..8]);
                expected[o + 1024..o + 1032].copy_from_slice(&v[8..]);
            }
        }
        assert_eq!(reverse_bits_2048(&input), expected);
    }
}
