//! Math helpers optimized for embedded devices.

/// Calculate a percentage of a sample while keeping sample-scale precision.
pub fn percentage(sample: i16, percentage: i16) -> i16 {
    let sample_up_scale: i32 = sample as i32 * 1000;
    (sample_up_scale / 100 * percentage as i32 / 1000) as i16
}

pub(crate) fn envelope_level(sample: i16, level: u32) -> i16 {
    (sample as i32 * level as i32 / (1 << 16)) as i16
}

const FX_SHIFT: u16 = 16;

/// Multiply, shift right by 16 bits, and saturate the result to `i64`.
pub fn fixed_mul(a: i64, b: i64) -> i64 {
    if let Some(product) = a.checked_mul(b) {
        product >> FX_SHIFT
    } else {
        ((a as i128 * b as i128) >> FX_SHIFT).clamp(i64::MIN as i128, i64::MAX as i128) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::{envelope_level, percentage};

    const LEVEL_SCALE: u32 = 1 << 16;

    #[test]
    fn envelope_scaler_handles_silence_full_level_and_signed_extrema() {
        assert_eq!(envelope_level(i16::MAX, 0), 0);
        assert_eq!(envelope_level(i16::MIN, 0), 0);
        assert_eq!(envelope_level(i16::MAX, LEVEL_SCALE), i16::MAX);
        assert_eq!(envelope_level(i16::MIN, LEVEL_SCALE), i16::MIN);
    }

    #[test]
    fn envelope_scaler_matches_whole_percent_levels() {
        for level_percentage in [0, 25, 50, 75, 100] {
            let level = level_percentage as u32 * LEVEL_SCALE / 100;
            let expected = (30_000_i32 * level_percentage / 100) as i16;
            assert_eq!(envelope_level(30_000, level), expected);
        }
    }

    #[test]
    fn fractional_envelope_level_preserves_sub_percent_gain() {
        let fractional_level = LEVEL_SCALE * 50_500 / 100_000;
        assert!(envelope_level(30_000, fractional_level) > percentage(30_000, 50));
        assert!(envelope_level(-30_000, fractional_level) < percentage(-30_000, 50));
    }
}
