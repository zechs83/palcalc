// palcalc-ooz: a Rust translation of the Kraken/Mermaid decoder in ooz.
// Copyright (C) 2016, Powzix (ooz). Translated to Rust for PalCalc, 2026.
// Licensed under the GNU General Public License, version 3 or (at your option) any later
// version. See the crate's README.md and https://www.gnu.org/licenses/.

//! Kraken (ooz `Kraken_DecodeQuantum` and its helpers): each 128 KB piece is either a plain
//! byte stream or literals, commands, offsets, and lengths followed by the copy loop.

use crate::bits::{BitReader, bsr, byte, shr};
use crate::entropy::decode_bytes_vec;
use crate::lz::{copy_run, copy1_literal, copy8_from_input, copy8_literals, copy16};
use crate::{Corrupt, Res, quantum_piece};

/// The streams the copy loop reads (ooz `KrakenLzTable`).
struct LzTable {
    cmd: Vec<u8>,
    offs: Vec<i32>,
    lit: Vec<u8>,
    len: Vec<i32>,
}

/// ooz `Kraken_UnpackOffsets` (without the "excess" mode ooz doesn't support either).
#[allow(clippy::too_many_arguments)]
fn unpack_offsets(
    buf: &[u8],
    src: isize,
    src_end: isize,
    packed_offs: &[u8],
    packed_offs_extra: Option<&[u8]>,
    multi_dist_scale: i32,
    packed_litlen: &[u8],
    offs: &mut Vec<i32>,
    len: &mut Vec<i32>,
) -> Res<()> {
    let bad = Corrupt("bad Kraken offsets");
    let mut bits_a = BitReader::new(src, src_end);
    bits_a.refill(buf);
    let mut bits_b = BitReader::new(src_end, src);
    bits_b.refill_backwards(buf);

    if bits_b.bits < 0x2000 {
        return Err(bad);
    }
    let mut n = 31 - bsr(bits_b.bits).ok_or(bad)? as i32;
    bits_b.bitpos += n;
    bits_b.bits <<= n;
    bits_b.refill_backwards(buf);
    n += 1;
    let u32_len_stream_size = shr(bits_b.bits, 32 - n) as i64 - 1;
    bits_b.bitpos += n;
    bits_b.bits <<= n;
    bits_b.refill_backwards(buf);

    if multi_dist_scale == 0 {
        // The original way of coding offsets: alternately from the front and the back.
        let mut it = packed_offs.iter();
        while let Some(&p) = it.next() {
            offs.push((bits_a.read_distance(buf, p as u32, false) as i32).wrapping_neg());
            let Some(&p) = it.next() else { break };
            offs.push((bits_b.read_distance(buf, p as u32, true) as i32).wrapping_neg());
        }
    } else {
        let mut it = packed_offs.iter();
        while let Some(&cmd) = it.next() {
            let cmd = cmd as u32;
            if (cmd >> 3) > 26 {
                return Err(bad);
            }
            let o = ((8 + (cmd & 7)) << (cmd >> 3))
                | bits_a.read_more_than_24_bits(buf, (cmd >> 3) as i32);
            offs.push(8i32.wrapping_sub(o as i32));
            let Some(&cmd) = it.next() else { break };
            let cmd = cmd as u32;
            if (cmd >> 3) > 26 {
                return Err(bad);
            }
            let o = ((8 + (cmd & 7)) << (cmd >> 3))
                | bits_b.read_more_than_24_bits_b(buf, (cmd >> 3) as i32);
            offs.push(8i32.wrapping_sub(o as i32));
        }
        if multi_dist_scale != 1 {
            let extra = packed_offs_extra.ok_or(bad)?;
            for (o, &low) in offs.iter_mut().zip(extra) {
                *o = multi_dist_scale.wrapping_mul(*o).wrapping_sub(low as i32);
            }
        }
    }

    // Lengths too long for a byte: at most 128 KB / 256.
    if !(0..=512).contains(&u32_len_stream_size) {
        return Err(bad);
    }
    let size = u32_len_stream_size as usize;
    let mut long_lens = vec![0u32; size];
    let mut i = 0;
    while i + 1 < size {
        long_lens[i] = bits_a.read_length(buf, false).ok_or(bad)?;
        long_lens[i + 1] = bits_b.read_length(buf, true).ok_or(bad)?;
        i += 2;
    }
    if i < size {
        long_lens[i] = bits_a.read_length(buf, false).ok_or(bad)?;
    }

    bits_a.p -= ((24 - bits_a.bitpos) >> 3) as isize;
    bits_b.p += ((24 - bits_b.bitpos) >> 3) as isize;
    if bits_a.p != bits_b.p {
        return Err(bad);
    }

    let mut next_long = 0usize;
    for &v in packed_litlen {
        let mut v = v as u32;
        if v == 255 {
            // ooz reads on past the list here; the count check below then fails.
            v = long_lens
                .get(next_long)
                .copied()
                .unwrap_or(0)
                .wrapping_add(255);
            next_long += 1;
        }
        len.push(v.wrapping_add(3) as i32);
    }
    if next_long != size {
        return Err(bad);
    }
    Ok(())
}

/// ooz `Kraken_ReadLzTable`.
#[allow(clippy::too_many_arguments)]
fn read_lz_table(
    mode: u32,
    buf: &[u8],
    mut src: isize,
    src_end: isize,
    out: &mut [u8],
    dst: isize,
    dst_size: usize,
    offset: isize,
    depth: u32,
) -> Res<LzTable> {
    let bad = Corrupt("bad Kraken block");
    if mode > 1 || src_end - src < 13 {
        return Err(bad);
    }
    if offset == 0 {
        // The first 8 bytes of the output are stored as they are.
        copy8_from_input(out, dst, buf, src)?;
        src += 8;
    }
    if byte(buf, src) & 0x80 != 0 {
        // "Excess bytes" mode (or a reserved flag); ooz doesn't support it either.
        return Err(Corrupt("Kraken excess bytes aren't supported"));
    }

    let (n, lit) = decode_bytes_vec(buf, src, src_end, dst_size, depth)?;
    src += n as isize;
    let (n, cmd) = decode_bytes_vec(buf, src, src_end, dst_size, depth)?;
    src += n as isize;

    if src_end - src < 3 {
        return Err(bad);
    }
    let mut offs_scaling = 0i32;
    let packed_offs;
    let mut packed_offs_extra = None;
    if byte(buf, src) & 0x80 != 0 {
        // Offsets are coded with two tables.
        offs_scaling = byte(buf, src) as i32 - 127;
        src += 1;
        let (n, data) = decode_bytes_vec(buf, src, src_end, cmd.len(), depth)?;
        src += n as isize;
        packed_offs = data;
        if offs_scaling != 1 {
            let (n, extra) = decode_bytes_vec(buf, src, src_end, packed_offs.len(), depth)?;
            if extra.len() != packed_offs.len() {
                return Err(bad);
            }
            src += n as isize;
            packed_offs_extra = Some(extra);
        }
    } else {
        let (n, data) = decode_bytes_vec(buf, src, src_end, cmd.len(), depth)?;
        src += n as isize;
        packed_offs = data;
    }

    // Lengths: at most a quarter of the output.
    let (n, packed_len) = decode_bytes_vec(buf, src, src_end, dst_size >> 2, depth)?;
    src += n as isize;

    let mut offs = Vec::with_capacity(packed_offs.len());
    let mut len = Vec::with_capacity(packed_len.len());
    unpack_offsets(
        buf,
        src,
        src_end,
        &packed_offs,
        packed_offs_extra.as_deref(),
        offs_scaling,
        &packed_len,
        &mut offs,
        &mut len,
    )?;
    Ok(LzTable {
        cmd,
        offs,
        lit,
        len,
    })
}

/// ooz `Kraken_ProcessLzRuns_Type0` (`DELTA`: literals are added to the byte at the last
/// offset) and `_Type1` (literals copied as they are).
fn process_lz_runs<const DELTA: bool>(
    t: &LzTable,
    out: &mut [u8],
    dst: isize,
    dst_end: isize,
    dst_start: isize,
) -> Res<()> {
    let bad = Corrupt("bad Kraken copy");
    let mut d = dst;
    let mut lit: isize = 0;
    let mut len_i = 0usize;
    let mut offs_i = 0usize;
    // Slots 0–2 are only ever shuffled through; 3–5 are the recent offsets; 6 is the next
    // offset from the stream.
    let mut recent = [0i32, 0, 0, -8, -8, -8, 0];
    let mut last_offset: i32 = -8;

    for &f in &t.cmd {
        let f = f as u32;
        let mut litlen = f & 3;
        let offs_index = (f >> 6) as usize;
        let mut matchlen = (f >> 2) & 0xF;

        // ooz reads the next length and offset whether or not this command uses them.
        let next_long_length = t.len.get(len_i).copied().unwrap_or(0) as u32;
        if litlen == 3 {
            len_i += 1;
            litlen = next_long_length;
        }
        recent[6] = t.offs.get(offs_i).copied().unwrap_or(0);

        copy8_literals::<DELTA>(out, d, &t.lit, lit, last_offset as isize)?;
        if litlen > 8 {
            copy8_literals::<DELTA>(out, d + 8, &t.lit, lit + 8, last_offset as isize)?;
            if litlen > 16 {
                copy8_literals::<DELTA>(out, d + 16, &t.lit, lit + 16, last_offset as isize)?;
                while litlen > 24 {
                    copy8_literals::<DELTA>(out, d + 24, &t.lit, lit + 24, last_offset as isize)?;
                    litlen -= 8;
                    d += 8;
                    lit += 8;
                }
            }
        }
        d += litlen as isize;
        lit += litlen as isize;

        let offset = recent[offs_index + 3];
        recent[offs_index + 3] = recent[offs_index + 2];
        recent[offs_index + 2] = recent[offs_index + 1];
        recent[offs_index + 1] = recent[offs_index];
        recent[3] = offset;
        last_offset = offset;

        if offs_index == 3 {
            offs_i += 1;
        }

        // ooz compares these as unsigned: the offset must not reach before the output.
        if (offset as i64 as u64) < ((dst_start - d) as i64 as u64) {
            return Err(bad);
        }

        let from = d + offset as isize;
        if matchlen != 15 {
            copy16(out, d, from)?;
            d += matchlen as isize + 2;
        } else {
            matchlen = 14u32.wrapping_add(t.len.get(len_i).copied().unwrap_or(0) as u32);
            len_i += 1;
            if matchlen as u64 > (dst_end - d) as i64 as u64 {
                return Err(bad);
            }
            // ooz copies 24 bytes, then 8 more while over 24 are left (at least once).
            let extra = if matchlen <= 32 {
                1
            } else {
                (matchlen as usize - 24).div_ceil(8)
            };
            copy_run(out, d, from, 24 + 8 * extra)?;
            d += matchlen as isize;
        }
    }

    if offs_i != t.offs.len() || len_i != t.len.len() {
        return Err(bad);
    }
    let final_len = (dst_end - d) as u32;
    if final_len as i64 != t.lit.len() as i64 - lit as i64 {
        return Err(bad);
    }
    // The literals after the last command: 8 at a time, then one at a time, like ooz.
    let mut final_len = final_len as isize;
    while final_len >= 8 {
        copy8_literals::<DELTA>(out, d, &t.lit, lit, last_offset as isize)?;
        d += 8;
        lit += 8;
        final_len -= 8;
    }
    for i in 0..final_len {
        copy1_literal::<DELTA>(out, d + i, &t.lit, lit + i, last_offset as isize)?;
    }
    Ok(())
}

/// ooz `Kraken_DecodeQuantum`: decodes `out[dst..dst_end]` from `buf[src..src_end]`.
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
        let t = read_lz_table(
            piece.mode,
            buf,
            piece.src,
            piece.src_end,
            piece.out,
            piece.dst,
            piece.dst_count,
            piece.dst,
            0,
        )?;
        let start = if piece.dst == 0 { 8 } else { 0 };
        let (dst, dst_end) = (piece.dst + start, piece.dst + piece.dst_count as isize);
        if piece.mode == 0 {
            process_lz_runs::<true>(&t, piece.out, dst, dst_end, 0)
        } else {
            process_lz_runs::<false>(&t, piece.out, dst, dst_end, 0)
        }
    })
}
