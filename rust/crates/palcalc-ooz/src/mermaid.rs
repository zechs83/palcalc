// palcalc-ooz: a Rust translation of the Kraken/Mermaid decoder in ooz.
// Copyright (C) 2016, Powzix (ooz). Translated to Rust for PalCalc, 2026.
// Licensed under the GNU General Public License, version 3 or (at your option) any later
// version. See the crate's README.md and https://www.gnu.org/licenses/.

//! Mermaid (and Selkie, which shares its format; ooz `Mermaid_DecodeQuantum` and its
//! helpers). Palworld saves use it. Each 128 KB piece is split into two 64 KB halves that
//! share the literal, near-offset, and length streams.

use crate::bits::{byte, u16le};
use crate::entropy::decode_bytes_vec;
use crate::lz::{copy_run, copy1_literal, copy8_from_input, copy8_literals, copy16, literal_run};
use crate::{Corrupt, Res, quantum_piece};

/// The streams the copy loop reads (ooz `MermaidLzTable`).
struct LzTable {
    cmd: Vec<u8>,
    /// Where the second half's commands start, and where they end.
    cmd2_offs: usize,
    cmd2_offs_end: usize,
    lit: Vec<u8>,
    lit_pos: isize,
    off16: Vec<u16>,
    off16_pos: usize,
    off32_1: Vec<u32>,
    off32_2: Vec<u32>,
    /// Lengths too long for a command byte, read straight from the input.
    length_pos: isize,
}

/// ooz `Mermaid_DecodeFarOffsets`: 3-byte offsets (4 bytes for very far ones), each no
/// further back than `offset`.
fn decode_far_offsets(
    buf: &[u8],
    src: isize,
    src_end: isize,
    count: usize,
    offset: i64,
) -> Res<(usize, Vec<u32>)> {
    let bad = Corrupt("bad Mermaid far offsets");
    let mut cur = src;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if src_end - cur < 3 {
            return Err(bad);
        }
        let mut off = byte(buf, cur) as u32
            | (byte(buf, cur + 1) as u32) << 8
            | (byte(buf, cur + 2) as u32) << 16;
        cur += 3;
        if offset >= 0xC00000 - 1 && off >= 0xc00000 {
            if cur == src_end {
                return Err(bad);
            }
            off = off.wrapping_add((byte(buf, cur) as u32) << 22);
            cur += 1;
        }
        if off as i64 > offset {
            return Err(bad);
        }
        out.push(off);
    }
    Ok(((cur - src) as usize, out))
}

/// ooz `Mermaid_ReadLzTable`.
#[allow(clippy::too_many_arguments)]
fn read_lz_table(
    mode: u32,
    buf: &[u8],
    mut src: isize,
    src_end: isize,
    out: &mut [u8],
    dst: isize,
    dst_size: usize,
    offset: i64,
) -> Res<LzTable> {
    let bad = Corrupt("bad Mermaid block");
    if mode > 1 || src_end - src < 10 {
        return Err(bad);
    }
    if offset == 0 {
        // The first 8 bytes of the output are stored as they are.
        copy8_from_input(out, dst, buf, src)?;
        src += 8;
    }

    let (n, lit) = decode_bytes_vec(buf, src, src_end, dst_size, 0)?;
    src += n as isize;
    let (n, cmd) = decode_bytes_vec(buf, src, src_end, dst_size, 0)?;
    src += n as isize;

    let cmd2_offs_end = cmd.len();
    let cmd2_offs = if dst_size <= 0x10000 {
        cmd.len()
    } else {
        if src_end - src < 2 {
            return Err(bad);
        }
        let at = u16le(buf, src) as usize;
        src += 2;
        if at > cmd2_offs_end {
            return Err(bad);
        }
        at
    };

    if src_end - src < 2 {
        return Err(bad);
    }
    let off16_count = u16le(buf, src) as usize;
    let off16: Vec<u16> = if off16_count == 0xffff {
        // Near offsets are entropy coded, high bytes first.
        src += 2;
        let (n, hi) = decode_bytes_vec(buf, src, src_end, dst_size >> 1, 0)?;
        src += n as isize;
        let (n, lo) = decode_bytes_vec(buf, src, src_end, dst_size >> 1, 0)?;
        src += n as isize;
        if lo.len() != hi.len() {
            return Err(bad);
        }
        lo.iter()
            .zip(&hi)
            .map(|(&l, &h)| (l as u16).wrapping_add((h as u16).wrapping_mul(256)))
            .collect()
    } else {
        let start = src + 2;
        src += 2 + off16_count as isize * 2;
        if src > src_end {
            return Err(bad);
        }
        (0..off16_count)
            .map(|i| u16le(buf, start + 2 * i as isize) as u16)
            .collect()
    };

    if src_end - src < 3 {
        return Err(bad);
    }
    let tmp = byte(buf, src) as u32
        | (byte(buf, src + 1) as u32) << 8
        | (byte(buf, src + 2) as u32) << 16;
    src += 3;

    let (off32_1, off32_2) = if tmp != 0 {
        let mut size_1 = (tmp >> 12) as usize;
        let mut size_2 = (tmp & 0xFFF) as usize;
        if size_1 == 4095 {
            if src_end - src < 2 {
                return Err(bad);
            }
            size_1 = u16le(buf, src) as usize;
            src += 2;
        }
        if size_2 == 4095 {
            if src_end - src < 2 {
                return Err(bad);
            }
            size_2 = u16le(buf, src) as usize;
            src += 2;
        }
        let (n, first) = decode_far_offsets(buf, src, src_end, size_1, offset)?;
        src += n as isize;
        let (n, second) = decode_far_offsets(buf, src, src_end, size_2, offset + 0x10000)?;
        src += n as isize;
        (first, second)
    } else {
        (Vec::new(), Vec::new())
    };

    Ok(LzTable {
        cmd,
        cmd2_offs,
        cmd2_offs_end,
        lit,
        lit_pos: 0,
        off16,
        off16_pos: 0,
        off32_1,
        off32_2,
        length_pos: src,
    })
}

/// Reads a length from the length stream (commands 0–2): one byte, or one byte plus 4 times
/// a 16-bit word when the byte is over 251.
fn read_length(buf: &[u8], pos: &mut isize, src_end: isize) -> Res<isize> {
    let bad = Corrupt("Mermaid lengths cut off");
    if src_end - *pos <= 0 {
        return Err(bad);
    }
    let mut length = byte(buf, *pos) as isize;
    if length > 251 {
        if src_end - *pos < 3 {
            return Err(bad);
        }
        length += u16le(buf, *pos + 1) as isize * 4;
        *pos += 2;
    }
    *pos += 1;
    Ok(length)
}

/// How many bytes ooz's 16-at-a-time copy loops write for `length` (at least 16).
fn run_size(length: isize) -> usize {
    (length.max(1) as usize).div_ceil(16) * 16
}

/// ooz `Mermaid_Mode0` (`DELTA`: literals are added to the byte at the recent offset) and
/// `Mermaid_Mode1`: one 64 KB half. Returns where the length stream ended.
#[allow(clippy::too_many_arguments)]
fn run_half<const DELTA: bool>(
    t: &mut LzTable,
    out: &mut [u8],
    dst: isize,
    dst_size: usize,
    buf: &[u8],
    src_end: isize,
    cmds: std::ops::Range<usize>,
    second_half: bool,
    saved_dist: &mut i32,
    startoff: isize,
) -> Res<isize> {
    let bad = Corrupt("bad Mermaid copy");
    let dst_begin = dst;
    let dst_end = dst + dst_size as isize;
    let mut d = dst + startoff;
    let mut recent: isize = *saved_dist as isize;
    let mut lit = t.lit_pos;
    let mut length_pos = t.length_pos;
    let mut off16_pos = t.off16_pos;
    let off32 = if second_half { &t.off32_2 } else { &t.off32_1 };
    let mut off32_pos = 0usize;
    let lits = &t.lit;

    for &cmd in t.cmd.get(cmds).ok_or(bad)? {
        let cmd = cmd as usize;
        if cmd >= 24 {
            // A few literals, then a short match at the recent offset or a new near one.
            let new_dist = t.off16.get(off16_pos).copied().unwrap_or(0) as isize;
            let use_distance = (cmd >> 7).wrapping_sub(1);
            let litlen = (cmd & 7) as isize;
            copy8_literals::<DELTA>(out, d, lits, lit, recent)?;
            d += litlen;
            lit += litlen;
            recent ^= (use_distance as isize) & (recent ^ -new_dist);
            if use_distance & 2 != 0 {
                if off16_pos >= t.off16.len() {
                    return Err(bad);
                }
                off16_pos += 1;
            }
            copy16(out, d, d + recent)?;
            d += ((cmd >> 3) & 0xF) as isize;
        } else if cmd > 2 {
            // A match of up to 28 bytes at a far offset.
            let length = cmd as isize + 5;
            let far = *off32.get(off32_pos).ok_or(bad)?;
            off32_pos += 1;
            let from = dst_begin - far as isize;
            recent = from - d;
            if dst_end - d < length {
                return Err(bad);
            }
            copy_run(out, d, from, 32)?;
            d += length;
        } else if cmd == 0 {
            // A long run of literals.
            let length = read_length(buf, &mut length_pos, src_end)? + 64;
            if dst_end - d < length || lits.len() as isize - lit < length {
                return Err(bad);
            }
            // ooz copies 16 at a time, at least once.
            literal_run::<DELTA>(out, d, lits, lit, recent, run_size(length))?;
            d += length;
            lit += length;
        } else {
            // A long match: near (cmd 1) or far (cmd 2).
            let mut length = read_length(buf, &mut length_pos, src_end)?;
            let from = if cmd == 1 {
                length += 91;
                let near = *t.off16.get(off16_pos).ok_or(bad)?;
                off16_pos += 1;
                d - near as isize
            } else {
                length += 29;
                let far = *off32.get(off32_pos).ok_or(bad)?;
                off32_pos += 1;
                dst_begin - far as isize
            };
            recent = from - d;
            // ooz copies 16 at a time, at least once.
            copy_run(out, d, from, run_size(length))?;
            d += length;
        }
    }

    // The literals after the last command.
    let mut length = dst_end - d;
    while length >= 8 {
        copy8_literals::<DELTA>(out, d, lits, lit, recent)?;
        d += 8;
        lit += 8;
        length -= 8;
    }
    for i in 0..length {
        copy1_literal::<DELTA>(out, d + i, lits, lit + i, recent)?;
    }
    lit += length.max(0);
    // ooz doesn't check this: on damaged data it fills the output with whatever memory
    // follows the literals. Valid data never runs out, so this only turns made-up bytes
    // into an error.
    if lit > lits.len() as isize {
        return Err(Corrupt("Mermaid literals ran out"));
    }

    *saved_dist = recent as i32;
    t.length_pos = length_pos;
    t.off16_pos = off16_pos;
    t.lit_pos = lit;
    Ok(length_pos)
}

/// ooz `Mermaid_ProcessLzRuns`: the two 64 KB halves of a 128 KB piece.
#[allow(clippy::too_many_arguments)]
fn process_lz_runs(
    t: &mut LzTable,
    mode: u32,
    buf: &[u8],
    src_end: isize,
    out: &mut [u8],
    mut dst: isize,
    mut dst_size: usize,
    offset: i64,
) -> Res<()> {
    let mut saved_dist: i32 = -8;
    let mut src_cur = 0isize;
    for iteration in 0..2 {
        let cur = dst_size.min(0x10000);
        let cmds = if iteration == 0 {
            0..t.cmd2_offs
        } else {
            t.cmd2_offs..t.cmd2_offs_end
        };
        let startoff = if offset == 0 && iteration == 0 { 8 } else { 0 };
        let second = iteration == 1;
        let dist = &mut saved_dist;
        src_cur = if mode == 0 {
            run_half::<true>(t, out, dst, cur, buf, src_end, cmds, second, dist, startoff)?
        } else {
            run_half::<false>(t, out, dst, cur, buf, src_end, cmds, second, dist, startoff)?
        };
        dst += cur as isize;
        dst_size -= cur;
        if dst_size == 0 {
            break;
        }
    }
    if src_cur != src_end {
        return Err(Corrupt("Mermaid lengths don't end with the block"));
    }
    Ok(())
}

/// ooz `Mermaid_DecodeQuantum`: decodes `out[dst..dst_end]` from `buf[src..src_end]`.
/// Returns the bytes used.
pub(crate) fn decode_quantum(
    buf: &[u8],
    src: isize,
    src_end: isize,
    out: &mut [u8],
    dst: isize,
    dst_end: isize,
) -> Res<usize> {
    quantum_piece(buf, src, src_end, out, dst, dst_end, |piece| {
        let offset = piece.dst as i64;
        let mut t = read_lz_table(
            piece.mode,
            buf,
            piece.src,
            piece.src_end,
            piece.out,
            piece.dst,
            piece.dst_count,
            offset,
        )?;
        process_lz_runs(
            &mut t,
            piece.mode,
            buf,
            piece.src_end,
            piece.out,
            piece.dst,
            piece.dst_count,
            offset,
        )
    })
}
