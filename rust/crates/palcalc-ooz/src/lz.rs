// palcalc-ooz: a Rust translation of the Kraken/Mermaid decoder in ooz.
// Copyright (C) 2016, Powzix (ooz). Translated to Rust for PalCalc, 2026.
// Licensed under the GNU General Public License, version 3 or (at your option) any later
// version. See the crate's README.md and https://www.gnu.org/licenses/.

//! The 8-byte copies ooz's match loops are built from (`COPY_64`, `COPY_64_ADD`). ooz copies
//! 8 bytes at a time and lets each copy run past the bytes it needs; later copies overwrite
//! the extra. Doing the same here keeps overlapping copies byte-for-byte identical. Every
//! copy is bounds-checked: on damaged data ooz would write outside its buffer, this gives
//! an error.

use crate::{Corrupt, Res};

const OUT_OF_RANGE: Corrupt = Corrupt("a copy goes outside the output");

/// 8 bytes of the output at `at`.
#[inline(always)]
fn load_out(out: &[u8], at: isize) -> Res<u64> {
    let at = usize::try_from(at).map_err(|_| OUT_OF_RANGE)?;
    match out.get(at..at + 8) {
        Some(s) => Ok(u64::from_le_bytes(s.try_into().expect("8 bytes"))),
        None => Err(OUT_OF_RANGE),
    }
}

/// 8 literal bytes at `at`, zeros past the end (ooz reads whatever follows the literals;
/// those bytes are always overwritten).
#[inline(always)]
fn load_lit(lit: &[u8], at: isize) -> Res<u64> {
    let at = usize::try_from(at).map_err(|_| OUT_OF_RANGE)?;
    match lit.get(at..at + 8) {
        Some(s) => Ok(u64::from_le_bytes(s.try_into().expect("8 bytes"))),
        None => Ok(load_lit_tail(lit, at)),
    }
}

#[cold]
fn load_lit_tail(lit: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(std::array::from_fn(|i| {
        lit.get(at + i).copied().unwrap_or(0)
    }))
}

#[inline(always)]
fn store(out: &mut [u8], at: isize, v: u64) -> Res<()> {
    let at = usize::try_from(at).map_err(|_| OUT_OF_RANGE)?;
    out.get_mut(at..at + 8)
        .ok_or(OUT_OF_RANGE)?
        .copy_from_slice(&v.to_le_bytes());
    Ok(())
}

/// Two `COPY_64`s in a row: `out[d..d + 8]` from `out[s..]`, then `out[d + 8..d + 16]`
/// from `out[s + 8..]` (read after the first write, as in ooz). One bounds check.
#[inline(always)]
pub(crate) fn copy16(out: &mut [u8], d: isize, s: isize) -> Res<()> {
    let (Ok(du), Ok(su)) = (usize::try_from(d), usize::try_from(s)) else {
        return Err(OUT_OF_RANGE);
    };
    if du.max(su) + 16 > out.len() {
        return Err(OUT_OF_RANGE);
    }
    let a: [u8; 8] = out[su..su + 8].try_into().expect("8 bytes");
    out[du..du + 8].copy_from_slice(&a);
    let b: [u8; 8] = out[su + 8..su + 16].try_into().expect("8 bytes");
    out[du + 8..du + 16].copy_from_slice(&b);
    Ok(())
}

/// What a run of `COPY_64`s does: `len` bytes (a multiple of 8) to `out[d..]` from
/// `out[s..]`, 8 at a time, each 8 read before they're written. One bounds check.
///
/// When the source is at least 8 bytes behind, each 8 bytes read are already final, so
/// this is a plain forward byte copy: done in growing blocks (the copied bytes repeat
/// every `d - s` bytes), which is much faster for long runs.
pub(crate) fn copy_run(out: &mut [u8], d: isize, s: isize, len: usize) -> Res<()> {
    let (Ok(du), Ok(su)) = (usize::try_from(d), usize::try_from(s)) else {
        return Err(OUT_OF_RANGE);
    };
    if du.max(su) + len > out.len() {
        return Err(OUT_OF_RANGE);
    }
    if su + 8 <= du {
        let dist = du - su;
        let mut done = 0;
        while done < len {
            // out[x] == out[x - k * dist] for every x from `du`: copy from the earliest
            // whole period, so each block can be as long as everything copied so far.
            let back = (du + done - su) / dist * dist;
            let n = (len - done).min(back);
            out.copy_within(du + done - back..du + done - back + n, du + done);
            done += n;
        }
    } else {
        for k in (0..len).step_by(8) {
            let a: [u8; 8] = out[su + k..su + k + 8].try_into().expect("8 bytes");
            out[du + k..du + k + 8].copy_from_slice(&a);
        }
    }
    Ok(())
}

/// `len` literals (a multiple of 8) to `out[d..]` from `lit[l..]`, 8 at a time like
/// ooz's runs of `COPY_64` / `COPY_64_ADD` (see [`copy8_literals`]).
pub(crate) fn literal_run<const DELTA: bool>(
    out: &mut [u8],
    d: isize,
    lit: &[u8],
    l: isize,
    recent: isize,
    len: usize,
) -> Res<()> {
    if !DELTA {
        let (Ok(du), Ok(lu)) = (usize::try_from(d), usize::try_from(l)) else {
            return Err(OUT_OF_RANGE);
        };
        let dst = out.get_mut(du..du + len).ok_or(OUT_OF_RANGE)?;
        let have = lit.len().saturating_sub(lu).min(len);
        dst[..have].copy_from_slice(&lit[lu..lu + have]);
        dst[have..].fill(0);
        return Ok(());
    }
    for k in (0..len as isize).step_by(8) {
        copy8_literals::<true>(out, d + k, lit, l + k, recent)?;
    }
    Ok(())
}

/// 8 literals to `d` (`COPY_64`), or with `DELTA` each added to the byte at `d + recent`
/// (`COPY_64_ADD`, the delta-literal modes: Kraken type 0, Mermaid mode 0).
#[inline(always)]
pub(crate) fn copy8_literals<const DELTA: bool>(
    out: &mut [u8],
    d: isize,
    lit: &[u8],
    l: isize,
    recent: isize,
) -> Res<()> {
    let v = load_lit(lit, l)?;
    if DELTA {
        let a = v.to_le_bytes();
        let b = load_out(out, d + recent)?.to_le_bytes();
        store(
            out,
            d,
            u64::from_le_bytes(std::array::from_fn(|i| a[i].wrapping_add(b[i]))),
        )
    } else {
        store(out, d, v)
    }
}

/// One literal: `out[d] = lit[l]`, plus `out[d + recent]` with `DELTA`.
#[inline(always)]
pub(crate) fn copy1_literal<const DELTA: bool>(
    out: &mut [u8],
    d: isize,
    lit: &[u8],
    l: isize,
    recent: isize,
) -> Res<()> {
    let l = usize::try_from(l).map_err(|_| OUT_OF_RANGE)?;
    let mut v = lit.get(l).copied().unwrap_or(0);
    if DELTA {
        let r = usize::try_from(d + recent).map_err(|_| OUT_OF_RANGE)?;
        v = v.wrapping_add(*out.get(r).ok_or(OUT_OF_RANGE)?);
    }
    let d = usize::try_from(d).map_err(|_| OUT_OF_RANGE)?;
    *out.get_mut(d).ok_or(OUT_OF_RANGE)? = v;
    Ok(())
}

/// The 8 literal bytes of the stored start of the output (ooz `COPY_64(dst, src)` in
/// `ReadLzTable`), from the input.
pub(crate) fn copy8_from_input(out: &mut [u8], d: isize, buf: &[u8], s: isize) -> Res<()> {
    let v = load_lit(buf, s)?;
    store(out, d, v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ooz's copy loop as written: 8 bytes read, then 8 written, again and again.
    fn reference(out: &mut [u8], d: usize, s: usize, len: usize) {
        for k in (0..len).step_by(8) {
            let chunk: Vec<u8> = out[s + k..s + k + 8].to_vec();
            out[d + k..d + k + 8].copy_from_slice(&chunk);
        }
    }

    /// `copy_run` gives the same bytes as ooz's loop for every distance, including
    /// overlapping ones closer than 8 bytes (which take a different path).
    #[test]
    fn copy_run_matches_ooz_for_every_distance() {
        let start: Vec<u8> = (0..600u32).map(|i| (i * 31 % 251) as u8).collect();
        for dist in 1..80usize {
            for len in [8, 16, 24, 64, 200] {
                let d = 100;
                let mut expected = start.clone();
                reference(&mut expected, d, d - dist, len);
                let mut got = start.clone();
                copy_run(&mut got, d as isize, (d - dist) as isize, len).expect("in range");
                assert_eq!(got, expected, "distance {dist}, length {len}");
            }
        }
        // A source ahead of the destination (only damaged data does this).
        let mut expected = start.clone();
        reference(&mut expected, 100, 103, 64);
        let mut got = start.clone();
        copy_run(&mut got, 100, 103, 64).expect("in range");
        assert_eq!(got, expected);
    }

    #[test]
    fn copies_outside_the_output_are_errors() {
        let mut out = vec![0u8; 64];
        assert!(copy_run(&mut out, 60, 0, 8).is_err());
        assert!(copy_run(&mut out, 8, -1, 8).is_err());
        assert!(copy16(&mut out, 50, 0).is_err());
        assert!(copy8_literals::<true>(&mut out, 8, &[1; 8], 0, -9).is_err());
        assert!(copy1_literal::<false>(&mut out, 64, &[1], 0, 0).is_err());
    }
}
