//! Low, high, band, notch, and shelving filters.
use crate::{effects::Effect, math::fixed_mul};
use alloc::{collections::TryReserveError, vec::Vec};
use serde::{Deserialize, Serialize};

extern crate alloc;

const FIXED_ONE: i64 = 1 << 16;

#[derive(Clone, Copy, Default)]
struct CacheEntry {
    key: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    damping: u32,
    valid: bool,
}

/// Types of filters available.
#[derive(Copy, Clone, Serialize, Deserialize)]
pub enum KindOfFilter {
    Low,
    High,
    Band,
    Notch,
    /// Boost or cut low frequencies using the resonance field as shelf gain.
    LowShelf,
    /// Boost or cut high frequencies using the resonance field as shelf gain.
    HighShelf,
}

/// Interpret the normalized resonance control as a shelf gain in whole decibels.
pub fn shelf_gain_db(control: u16) -> i8 {
    ((u32::from(control) * 24 + 32_767) / 65_535) as i8 - 12
}

/// Encode a shelf gain in the normalized resonance control, clamping to -12..=12 dB.
pub fn shelf_gain_control(gain_db: i8) -> u16 {
    let step = i32::from(gain_db.clamp(-12, 12)) + 12;
    ((step * 65_535 + 12) / 24) as u16
}

/// Filter roll-off steepness.
#[derive(Copy, Clone, Serialize, Deserialize, Default)]
pub enum FilterSlope {
    /// One state-variable section, or two first-order shelf sections.
    #[default]
    Db12,
    /// Two state-variable sections, or four first-order shelf sections.
    Db24,
}

/// Configuration for the filter effect.
#[derive(Copy, Clone, Serialize, Deserialize)]
pub struct FilterConfig {
    pub cutoff_frequency: u16,
    /// Resonance, or normalized -12..=12 dB gain for shelving filters.
    pub resonance: u16,
    pub kind_of_filter: KindOfFilter,
    pub enabled: bool,
    /// Filter roll-off steepness; older JSON patch files default to 12 dB/octave.
    #[serde(default)]
    pub slope: FilterSlope,
}

/// Digital filter using fixed-point state-variable and shelf sections.
pub struct Filter {
    pub config: FilterConfig,
    stages: [FilterStage; 2],
    coefficient_cache: Vec<CacheEntry>,
    cached_resonance: Option<u16>,
    cached_damping: i64,
    shelf_stages: [ShelfStage; 4],
    cached_shelf_gain: Option<(i8, u8, u64)>,
}

impl Effect for Filter {
    fn clock(&mut self, sample: i16) -> i16 {
        if self.config.enabled {
            self.filter(sample)
        } else {
            sample
        }
    }
}

impl Filter {
    /// Create a new filter with the given configuration.
    pub fn new(config: FilterConfig) -> Self {
        let mut filter = Self {
            config,
            stages: [FilterStage::default(); 2],
            coefficient_cache: Vec::new(),
            cached_resonance: None,
            cached_damping: 0,
            shelf_stages: [ShelfStage::default(); 4],
            cached_shelf_gain: None,
        };
        filter.prepare_filter();
        filter
    }

    /// Update filter configuration and recompute parameters.
    pub fn reload(&mut self, config: FilterConfig) {
        if core::mem::discriminant(&self.config.kind_of_filter)
            != core::mem::discriminant(&config.kind_of_filter)
            || matches!(
                (self.config.slope, config.slope),
                (FilterSlope::Db12, FilterSlope::Db24)
            )
        {
            self.shelf_stages = [ShelfStage::default(); 4];
        }
        self.config = config;
        self.prepare_filter();
    }

    /// Set the maximum number of cached cutoff/resonance pairs.
    ///
    /// The default is zero (disabled). Changing the size clears the cache but
    /// does not reset filter state. This allocates and must not be called from
    /// an audio callback. On allocation failure, the existing cache is retained.
    pub fn set_coefficient_cache_capacity(
        &mut self,
        capacity: usize,
    ) -> Result<(), TryReserveError> {
        if capacity == self.coefficient_cache.len() {
            return Ok(());
        }
        let mut entries = Vec::new();
        entries.try_reserve_exact(capacity)?;
        entries.resize(capacity, CacheEntry::default());
        self.coefficient_cache = entries;
        self.cached_resonance = None;
        Ok(())
    }

    /// Return the number of coefficient cache entries.
    pub fn coefficient_cache_capacity(&self) -> usize {
        self.coefficient_cache.len()
    }

    fn prepare_filter(&mut self) {
        if matches!(
            self.config.kind_of_filter,
            KindOfFilter::LowShelf | KindOfFilter::HighShelf
        ) {
            let gain_db = shelf_gain_db(self.config.resonance);
            let sections = match self.config.slope {
                FilterSlope::Db12 => 2,
                FilterSlope::Db24 => 4,
            };
            let stage_gain = match self.cached_shelf_gain {
                Some((cached_gain, cached_sections, gain))
                    if cached_gain == gain_db && cached_sections == sections =>
                {
                    gain
                }
                _ => {
                    let gain = u64::from(DB_GAIN_Q16[(gain_db + 12) as usize]);
                    let mut gain = (gain << 16).isqrt();
                    if sections == 4 {
                        gain = (gain << 16).isqrt();
                    }
                    self.cached_shelf_gain = Some((gain_db, sections, gain));
                    gain
                }
            };
            let coefficients = shelf_coefficients(self.config, stage_gain);
            for stage in &mut self.shelf_stages {
                stage.coefficients = coefficients;
            }
            return;
        }
        if self.coefficient_cache.is_empty() {
            let damping = Self::calculate_damping(self.config.resonance);
            let (a1, a2, a3) = Self::calculate_coefficients(self.config.cutoff_frequency, damping);
            self.apply_coefficients(a1, a2, a3, damping);
            return;
        }

        let key =
            (u32::from(self.config.resonance) << 16) | u32::from(self.config.cutoff_frequency);
        // Routed LFO cutoff values are spaced 100 apart.
        let index =
            (usize::from(self.config.cutoff_frequency) / 100) % self.coefficient_cache.len();
        let entry = self.coefficient_cache[index];
        if entry.valid && entry.key == key {
            self.apply_coefficients(
                i64::from(entry.a1),
                i64::from(entry.a2),
                i64::from(entry.a3),
                i64::from(entry.damping),
            );
            return;
        }

        let damping = if self.cached_resonance == Some(self.config.resonance) {
            self.cached_damping
        } else {
            let damping = Self::calculate_damping(self.config.resonance);
            self.cached_resonance = Some(self.config.resonance);
            self.cached_damping = damping;
            damping
        };
        let (a1, a2, a3) = Self::calculate_coefficients(self.config.cutoff_frequency, damping);
        // Q16 coefficients are nonnegative and damping is at most 2 * FIXED_ONE.
        self.coefficient_cache[index] = CacheEntry {
            key,
            a1: a1 as u32,
            a2: a2 as u32,
            a3: a3 as u32,
            damping: damping as u32,
            valid: true,
        };
        self.apply_coefficients(a1, a2, a3, damping);
    }

    fn calculate_damping(resonance: u16) -> i64 {
        let resonance = i64::from(resonance) * FIXED_ONE / i64::from(u16::MAX);
        // Map resonance quadratically to Q=0.5..10.
        let resonance_squared = fixed_mul(resonance, resonance);
        let q = FIXED_ONE / 2 + fixed_mul(FIXED_ONE * 19 / 2, resonance_squared);
        FIXED_ONE * FIXED_ONE / q
    }

    fn calculate_coefficients(cutoff: u16, damping: i64) -> (i64, i64, i64) {
        let g = i64::from(cutoff) * FIXED_ONE / i64::from(u16::MAX);
        let denominator = FIXED_ONE + fixed_mul(g, g + damping);
        let a1 = (FIXED_ONE * FIXED_ONE) / denominator;
        let a2 = fixed_mul(g, a1);
        let a3 = fixed_mul(g, a2);
        (a1, a2, a3)
    }

    fn apply_coefficients(&mut self, a1: i64, a2: i64, a3: i64, damping: i64) {
        for stage in &mut self.stages {
            stage.a1 = a1;
            stage.a2 = a2;
            stage.a3 = a3;
            stage.damping = damping;
        }
    }

    fn filter(&mut self, sample: i16) -> i16 {
        if matches!(
            self.config.kind_of_filter,
            KindOfFilter::LowShelf | KindOfFilter::HighShelf
        ) {
            let sections = match self.config.slope {
                FilterSlope::Db12 => 2,
                FilterSlope::Db24 => 4,
            };
            let mut output = i64::from(sample) << 16;
            for stage in self.shelf_stages.iter_mut().take(sections) {
                output = stage.process(output);
            }
            return (output >> 16).clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16;
        }
        let sections = match self.config.slope {
            FilterSlope::Db12 => 1,
            FilterSlope::Db24 => 2,
        };
        let mut output = sample as i64;
        for stage in self.stages.iter_mut().take(sections) {
            output = stage.process(output, self.config.kind_of_filter);
        }
        output.clamp(i16::MIN as i64, i16::MAX as i64) as i16
    }
}

#[derive(Copy, Clone, Default)]
struct FilterStage {
    ic1eq: i64,
    ic2eq: i64,
    a1: i64,
    a2: i64,
    a3: i64,
    damping: i64,
}

impl FilterStage {
    fn process(&mut self, input: i64, kind: KindOfFilter) -> i64 {
        let v3 = input.saturating_sub(self.ic2eq);
        let v1 = fixed_mul(self.a1, self.ic1eq).saturating_add(fixed_mul(self.a2, v3));
        let v2 = self
            .ic2eq
            .saturating_add(fixed_mul(self.a2, self.ic1eq))
            .saturating_add(fixed_mul(self.a3, v3));

        self.ic1eq = v1.saturating_mul(2).saturating_sub(self.ic1eq);
        self.ic2eq = v2.saturating_mul(2).saturating_sub(self.ic2eq);

        let high = input
            .saturating_sub(fixed_mul(self.damping, v1))
            .saturating_sub(v2);
        match kind {
            KindOfFilter::Low => v2,
            KindOfFilter::High => high,
            KindOfFilter::Band => v1,
            KindOfFilter::Notch => high.saturating_add(v2),
            KindOfFilter::LowShelf | KindOfFilter::HighShelf => {
                unreachable!("shelf filters use shelf stages")
            }
        }
    }
}

// Q30 coefficients and Q16 sample state retain precision at low cutoff.
const SHELF_ONE: i64 = 1 << 30;
const DB_GAIN_Q16: [u32; 25] = [
    16462, 18471, 20724, 23253, 26090, 29274, 32846, 36854, 41350, 46396, 52057, 58409,
    65536, 73533, 82505, 92572, 103868, 116541, 130762, 146717, 164619, 184706, 207243,
    232531, 260904,
];

fn shelf_coefficients(config: FilterConfig, stage_gain: u64) -> [i64; 3] {
    if config.cutoff_frequency == 0 {
        return [
            match config.kind_of_filter {
                KindOfFilter::LowShelf => SHELF_ONE,
                KindOfFilter::HighShelf => (stage_gain as i64) << 14,
                _ => unreachable!("only shelf filters have shelf coefficients"),
            },
            0,
            0,
        ];
    }
    let g = i64::from(config.cutoff_frequency) * SHELF_ONE / i64::from(u16::MAX);
    let scaled_g = (g * stage_gain as i64) >> 16;
    let gain = (stage_gain as i64) << 14;
    let denominator = SHELF_ONE + g;
    let (b0, b1) = match config.kind_of_filter {
        KindOfFilter::LowShelf => (SHELF_ONE + scaled_g, scaled_g - SHELF_ONE),
        KindOfFilter::HighShelf => (gain + g, g - gain),
        _ => unreachable!("only shelf filters have shelf coefficients"),
    };
    [
        b0 * SHELF_ONE / denominator,
        b1 * SHELF_ONE / denominator,
        (SHELF_ONE - g) * SHELF_ONE / denominator,
    ]
}

fn shelf_mul(coefficient: i64, value: i64) -> i64 {
    if let Some(product) = coefficient.checked_mul(value) {
        product >> 30
    } else {
        ((i128::from(coefficient) * i128::from(value)) >> 30)
            .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }
}

#[derive(Clone, Copy, Default)]
struct ShelfStage {
    coefficients: [i64; 3],
    previous_input: i64,
    previous_output: i64,
}

impl ShelfStage {
    fn process(&mut self, input: i64) -> i64 {
        let [b0, b1, a1] = self.coefficients;
        let output = shelf_mul(b0, input)
            .saturating_add(shelf_mul(b1, self.previous_input))
            .saturating_add(shelf_mul(a1, self.previous_output));
        self.previous_input = input;
        self.previous_output = output;
        output
    }
}

#[cfg(test)]
mod tests {
    use super::{Filter, FilterConfig, FilterSlope, KindOfFilter};
    use crate::effects::Effect;
    extern crate std;

    fn config(cutoff_frequency: u16, resonance: u16, slope: FilterSlope) -> FilterConfig {
        FilterConfig {
            cutoff_frequency,
            resonance,
            kind_of_filter: KindOfFilter::Low,
            enabled: true,
            slope,
        }
    }

    #[test]
    fn coefficient_cache_handles_hits_collisions_resizing_and_allocation_failure() {
        let mut filter = Filter::new(config(0, 0, FilterSlope::Db12));
        assert_eq!(filter.coefficient_cache_capacity(), 0);
        filter.set_coefficient_cache_capacity(3).unwrap();
        assert_eq!(filter.coefficient_cache_capacity(), 3);

        for (cutoff, resonance) in [
            (1000, 100),
            (1000, 100),
            (1300, 100),
            (1000, 100),
            (1000, 101),
            (u16::MAX, u16::MAX),
            (0, 0),
        ] {
            let config = config(cutoff, resonance, FilterSlope::Db12);
            let reference = Filter::new(config);
            filter.reload(config);
            let index = (usize::from(cutoff) / 100) % 3;
            let entry = filter.coefficient_cache[index];
            assert!(entry.valid);
            assert_eq!(entry.key, (u32::from(resonance) << 16) | u32::from(cutoff));
            for (actual, expected) in filter.stages.iter().zip(reference.stages.iter()) {
                assert_eq!(
                    (actual.a1, actual.a2, actual.a3, actual.damping),
                    (expected.a1, expected.a2, expected.a3, expected.damping)
                );
            }
        }

        assert!(filter.set_coefficient_cache_capacity(usize::MAX).is_err());
        assert_eq!(filter.coefficient_cache_capacity(), 3);
        filter.set_coefficient_cache_capacity(1).unwrap();
        assert_eq!(filter.coefficient_cache_capacity(), 1);
        assert!(!filter.coefficient_cache[0].valid);
        filter.set_coefficient_cache_capacity(0).unwrap();
        assert_eq!(filter.coefficient_cache_capacity(), 0);
    }

    #[test]
    fn cached_coefficients_match_uncached_across_parameter_ranges() {
        let mut cached = Filter::new(config(0, 0, FilterSlope::Db12));
        cached.set_coefficient_cache_capacity(128).unwrap();
        let mut check = |cutoff, resonance| {
            let config = config(cutoff, resonance, FilterSlope::Db12);
            let reference = Filter::new(config);
            for _ in 0..2 {
                cached.reload(config);
                let actual = cached.stages[0];
                let expected = reference.stages[0];
                assert_eq!(
                    (actual.a1, actual.a2, actual.a3, actual.damping),
                    (expected.a1, expected.a2, expected.a3, expected.damping),
                    "cutoff {cutoff}, resonance {resonance}"
                );
            }
        };
        for resonance in [0, 1, 16_384, 32_385, 49_152, u16::MAX] {
            for cutoff in 0..=u16::MAX {
                check(cutoff, resonance);
            }
        }
        for cutoff in [0, 1000, 8000, 32_768, u16::MAX] {
            for resonance in 0..=u16::MAX {
                check(cutoff, resonance);
            }
        }
    }

    #[test]
    fn cached_filter_preserves_audio_and_state_while_parameters_change() {
        for kind in [
            KindOfFilter::Low,
            KindOfFilter::High,
            KindOfFilter::Band,
            KindOfFilter::Notch,
        ] {
            for slope in [FilterSlope::Db12, FilterSlope::Db24] {
                let mut config = config(0, 0, slope);
                config.kind_of_filter = kind;
                let mut reference = Filter::new(config);
                let mut cached = Filter::new(config);
                cached.set_coefficient_cache_capacity(3).unwrap();
                for index in 0..4096 {
                    config.cutoff_frequency = [0, 1000, 1300, u16::MAX][index % 4];
                    config.resonance = [0, 32_385, u16::MAX][(index / 8) % 3];
                    reference.reload(config);
                    cached.reload(config);
                    if index == 1024 {
                        cached.set_coefficient_cache_capacity(128).unwrap();
                    } else if index == 2048 {
                        cached.set_coefficient_cache_capacity(0).unwrap();
                    } else if index == 3072 {
                        cached.set_coefficient_cache_capacity(1).unwrap();
                    }
                    let input = ((index as i32 * 127 % 20_001) - 10_000) as i16;
                    assert_eq!(
                        cached.clock(input),
                        reference.clock(input),
                        "sample {index}"
                    );
                }
            }
        }
    }

    fn sine_rms(filter: &mut Filter, frequency: f64) -> f64 {
        let mut sum_squares = 0.0;
        let sample_count = 16_384;
        for index in 0..sample_count {
            let input = (8_000.0 * (std::f64::consts::TAU * frequency * index as f64).sin()) as i16;
            let output = filter.clock(input) as f64;
            if index >= sample_count / 2 {
                sum_squares += output * output;
            }
        }
        (sum_squares / (sample_count / 2) as f64).sqrt()
    }

    #[test]
    fn disabled_filter_is_transparent() {
        let mut filter = Filter::new(FilterConfig {
            enabled: false,
            ..config(12_000, 40_000, FilterSlope::Db12)
        });
        assert_eq!(filter.clock(i16::MIN), i16::MIN);
        assert_eq!(filter.clock(12_345), 12_345);
        assert_eq!(filter.clock(i16::MAX), i16::MAX);
    }

    #[test]
    fn twenty_four_db_slope_attenuates_high_frequencies_more() {
        let mut twelve_db = Filter::new(config(8_000, 0, FilterSlope::Db12));
        let mut twenty_four_db = Filter::new(config(8_000, 0, FilterSlope::Db24));
        let frequency = 0.12;

        let twelve_db_rms = sine_rms(&mut twelve_db, frequency);
        let twenty_four_db_rms = sine_rms(&mut twenty_four_db, frequency);

        assert!(twenty_four_db_rms < twelve_db_rms * 0.75);
    }

    #[test]
    fn resonance_increases_output_near_cutoff() {
        let mut no_resonance = Filter::new(config(8_000, 0, FilterSlope::Db12));
        let mut resonant = Filter::new(config(8_000, u16::MAX, FilterSlope::Db12));
        let near_cutoff = 0.04;

        let unresonant_rms = sine_rms(&mut no_resonance, near_cutoff);
        let resonant_rms = sine_rms(&mut resonant, near_cutoff);

        assert!(resonant_rms > unresonant_rms * 1.5);
    }

    #[test]
    fn midi_reachable_resonance_produces_audible_peak_near_cutoff() {
        let mut no_resonance = Filter::new(config(8_000, 0, FilterSlope::Db12));
        let mut midi_max_resonance = Filter::new(config(8_000, 127 * 255, FilterSlope::Db12));
        let near_cutoff = 0.04;

        let unresonant_rms = sine_rms(&mut no_resonance, near_cutoff);
        let resonant_rms = sine_rms(&mut midi_max_resonance, near_cutoff);

        assert!(resonant_rms > unresonant_rms * 2.0);
    }

    #[test]
    fn extreme_resonance_and_cutoff_remain_bounded() {
        let mut filter = Filter::new(config(u16::MAX, u16::MAX, FilterSlope::Db24));
        for index in 0..32_768 {
            let sample = if index % 2 == 0 { i16::MAX } else { i16::MIN };
            let output = filter.clock(sample);
            assert!((i16::MIN..=i16::MAX).contains(&output));
        }
        assert!(filter.stages.iter().all(|stage| {
            stage.ic1eq.unsigned_abs() < 100_000_000 && stage.ic2eq.unsigned_abs() < 100_000_000
        }));
    }

    #[test]
    fn slope_is_independent_of_filter_kind() {
        let mut config = config(8_000, 0, FilterSlope::Db12);
        config.slope = FilterSlope::Db24;
        assert!(matches!(config.kind_of_filter, KindOfFilter::Low));
        assert!(matches!(config.slope, FilterSlope::Db24));
        config.slope = FilterSlope::Db12;
        assert!(matches!(config.kind_of_filter, KindOfFilter::Low));
    }
}
