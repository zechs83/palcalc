// palcalc-ooz: a Rust translation of the Kraken/Mermaid decoder in ooz.
// Copyright (C) 2016, Powzix (ooz). Translated to Rust for PalCalc, 2026.
// Licensed under the GNU General Public License, version 3 or (at your option) any later
// version. See the crate's README.md and https://www.gnu.org/licenses/.

//! Bit readers (ooz `BitReader`). Positions are signed so a reader can step before the start
//! of the buffer the way ooz's pointers do; reading outside the buffer gives 0 instead of
//! touching other memory. Shifts by a data-dependent amount wrap like x86 does (ooz is built
//! for x86-64), so a damaged stream gives the same garbage, never a panic.

/// Byte at `pos`, or 0 outside the buffer.
#[inline]
pub(crate) fn byte(buf: &[u8], pos: isize) -> u8 {
    if pos >= 0 && (pos as usize) < buf.len() {
        buf[pos as usize]
    } else {
        0
    }
}

/// Little-endian u16 at `pos` (bytes outside the buffer read as 0).
#[inline]
pub(crate) fn u16le(buf: &[u8], pos: isize) -> u32 {
    if pos >= 0 && (pos as usize) + 2 <= buf.len() {
        let p = pos as usize;
        u16::from_le_bytes([buf[p], buf[p + 1]]) as u32
    } else {
        byte(buf, pos) as u32 | (byte(buf, pos + 1) as u32) << 8
    }
}

/// Little-endian u32 at `pos` (bytes outside the buffer read as 0).
#[inline]
pub(crate) fn u32le(buf: &[u8], pos: isize) -> u32 {
    if pos >= 0 && (pos as usize) + 4 <= buf.len() {
        let p = pos as usize;
        u32::from_le_bytes([buf[p], buf[p + 1], buf[p + 2], buf[p + 3]])
    } else {
        u32::from_le_bytes([
            byte(buf, pos),
            byte(buf, pos + 1),
            byte(buf, pos + 2),
            byte(buf, pos + 3),
        ])
    }
}

#[inline]
pub(crate) fn shl(x: u32, n: i32) -> u32 {
    x.wrapping_shl(n as u32)
}

#[inline]
pub(crate) fn shr(x: u32, n: i32) -> u32 {
    x.wrapping_shr(n as u32)
}

/// Index of the highest set bit (x86 `bsr`); `None` for 0, where `bsr` leaves its output
/// undefined.
#[inline]
pub(crate) fn bsr(x: u32) -> Option<u32> {
    if x == 0 {
        None
    } else {
        Some(31 - x.leading_zeros())
    }
}

/// ooz `BitReader`: keeps at least 24 bits in `bits`, most significant first. Reads
/// forward from `p` up to `p_end`, or backward from `p` down to `p_end`.
#[derive(Clone, Copy)]
pub(crate) struct BitReader {
    pub p: isize,
    pub p_end: isize,
    pub bits: u32,
    /// Where the next byte lands in `bits` (ooz `bitpos`).
    pub bitpos: i32,
}

impl BitReader {
    /// A reader at `p` with nothing loaded yet; call `refill` (or `refill_backwards`).
    pub fn new(p: isize, p_end: isize) -> Self {
        Self {
            p,
            p_end,
            bits: 0,
            bitpos: 24,
        }
    }

    pub fn refill(&mut self, buf: &[u8]) {
        while self.bitpos > 0 {
            let b = if self.p < self.p_end {
                byte(buf, self.p)
            } else {
                0
            };
            self.bits |= shl(b as u32, self.bitpos);
            self.bitpos -= 8;
            self.p += 1;
        }
    }

    pub fn refill_backwards(&mut self, buf: &[u8]) {
        while self.bitpos > 0 {
            self.p -= 1;
            let b = if self.p >= self.p_end {
                byte(buf, self.p)
            } else {
                0
            };
            self.bits |= shl(b as u32, self.bitpos);
            self.bitpos -= 8;
        }
    }

    pub fn read_bit(&mut self, buf: &[u8]) -> u32 {
        self.refill(buf);
        self.read_bit_no_refill()
    }

    pub fn read_bit_no_refill(&mut self) -> u32 {
        let r = self.bits >> 31;
        self.bits <<= 1;
        self.bitpos += 1;
        r
    }

    /// `n` bits, 1 to 32.
    pub fn read_bits_no_refill(&mut self, n: i32) -> u32 {
        let r = shr(self.bits, 32 - n);
        self.bits = shl(self.bits, n);
        self.bitpos += n;
        r
    }

    /// `n` bits, 0 to 31.
    pub fn read_bits_no_refill_zero(&mut self, n: i32) -> u32 {
        let r = shr(self.bits >> 1, 31 - n);
        self.bits = shl(self.bits, n);
        self.bitpos += n;
        r
    }

    pub fn read_more_than_24_bits(&mut self, buf: &[u8], n: i32) -> u32 {
        let rv = if n <= 24 {
            self.read_bits_no_refill_zero(n)
        } else {
            let hi = shl(self.read_bits_no_refill(24), n - 24);
            self.refill(buf);
            hi.wrapping_add(self.read_bits_no_refill(n - 24))
        };
        self.refill(buf);
        rv
    }

    pub fn read_more_than_24_bits_b(&mut self, buf: &[u8], n: i32) -> u32 {
        let rv = if n <= 24 {
            self.read_bits_no_refill_zero(n)
        } else {
            let hi = shl(self.read_bits_no_refill(24), n - 24);
            self.refill_backwards(buf);
            hi.wrapping_add(self.read_bits_no_refill(n - 24))
        };
        self.refill_backwards(buf);
        rv
    }

    /// An offset code for `v` (ooz `BitReader_ReadDistance`).
    pub fn read_distance(&mut self, buf: &[u8], v: u32, backwards: bool) -> u32 {
        let mut rv;
        if v < 0xF0 {
            let n = ((v >> 4) + 4) as i32;
            let w = (self.bits | 1).rotate_left(n as u32);
            self.bitpos += n;
            let m = shl(2, n).wrapping_sub(1);
            self.bits = w & !m;
            rv = ((w & m) << 4).wrapping_add(v & 0xF).wrapping_sub(248);
        } else {
            let n = (v - 0xF0 + 4) as i32;
            let w = (self.bits | 1).rotate_left(n as u32);
            self.bitpos += n;
            let m = shl(2, n).wrapping_sub(1);
            self.bits = w & !m;
            rv = 8322816u32.wrapping_add((w & m).wrapping_shl(12));
            if backwards {
                self.refill_backwards(buf);
            } else {
                self.refill(buf);
            }
            rv = rv.wrapping_add(self.bits >> 20);
            self.bitpos += 12;
            self.bits <<= 12;
        }
        if backwards {
            self.refill_backwards(buf);
        } else {
            self.refill(buf);
        }
        rv
    }

    /// A length code (ooz `BitReader_ReadLength`); `None` when the code is too long.
    pub fn read_length(&mut self, buf: &[u8], backwards: bool) -> Option<u32> {
        let mut n = 31 - bsr(self.bits)? as i32;
        if n > 12 {
            return None;
        }
        self.bitpos += n;
        self.bits <<= n;
        if backwards {
            self.refill_backwards(buf);
        } else {
            self.refill(buf);
        }
        n += 7;
        self.bitpos += n;
        let rv = shr(self.bits, 32 - n).wrapping_sub(64);
        self.bits = shl(self.bits, n);
        if backwards {
            self.refill_backwards(buf);
        } else {
            self.refill(buf);
        }
        Some(rv)
    }

    /// Where the next unread byte is, for a forward reader (ooz `p - (24 - bitpos) / 8`).
    pub fn byte_pos(&self) -> isize {
        self.p - ((24 - self.bitpos) / 8) as isize
    }
}
