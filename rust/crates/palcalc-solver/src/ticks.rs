//! Durations the way .NET's `TimeSpan` computes them, so times match C# to the tick.
//!
//! A tick is 100 nanoseconds. The C# solver multiplies and divides `TimeSpan`s by
//! `float`/`double` values; .NET does that in `double` and rounds half to even
//! (`TimeSpan.Multiply` / `Divide`), while `TimeSpan.FromMinutes(double)` truncates.
//! .NET throws on overflow; here results saturate instead, which only matters for
//! paths far beyond any effort limit the app allows.

use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};

/// .NET `TimeSpan`: a signed count of 100 ns ticks.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct Ticks(pub i64);

pub const TICKS_PER_MINUTE: i64 = 600_000_000;

impl Ticks {
    pub const ZERO: Ticks = Ticks(0);

    /// `TimeSpan.FromMinutes(double)`: scales to ticks and truncates toward zero.
    pub fn from_minutes_f64(minutes: f64) -> Ticks {
        from_double_ticks((minutes * TICKS_PER_MINUTE as f64).trunc())
    }

    /// `TimeSpan * double` (`TimeSpan.Multiply`): rounds half to even.
    pub fn mul_f64(self, factor: f64) -> Ticks {
        from_double_ticks((self.0 as f64 * factor).round_ties_even())
    }

    /// `TimeSpan / double` (`TimeSpan.Divide`): rounds half to even.
    pub fn div_f64(self, divisor: f64) -> Ticks {
        from_double_ticks((self.0 as f64 / divisor).round_ties_even())
    }
}

fn from_double_ticks(ticks: f64) -> Ticks {
    // `as` saturates at the i64 limits and maps NaN to 0.
    Ticks(ticks as i64)
}

impl Add for Ticks {
    type Output = Ticks;
    fn add(self, rhs: Ticks) -> Ticks {
        Ticks(self.0.saturating_add(rhs.0))
    }
}

impl Sub for Ticks {
    type Output = Ticks;
    fn sub(self, rhs: Ticks) -> Ticks {
        Ticks(self.0.saturating_sub(rhs.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiply_rounds_half_to_even() {
        assert_eq!(Ticks(5).mul_f64(0.5), Ticks(2)); // 2.5 -> 2
        assert_eq!(Ticks(7).mul_f64(0.5), Ticks(4)); // 3.5 -> 4
    }

    #[test]
    fn from_minutes_truncates() {
        assert_eq!(Ticks::from_minutes_f64(3.0), Ticks(3 * TICKS_PER_MINUTE));
        assert_eq!(Ticks::from_minutes_f64(1e-12), Ticks(0));
    }

    #[test]
    fn overflow_saturates() {
        assert_eq!(Ticks(i64::MAX).mul_f64(2.0), Ticks(i64::MAX));
        assert_eq!(Ticks(i64::MAX) + Ticks(1), Ticks(i64::MAX));
    }
}
