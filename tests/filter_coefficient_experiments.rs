#[path = "../benches/support/filter_coefficients.rs"]
mod filter_coefficients;

use filter_coefficients::{
    fixed, floating, lookup, CoefficientCache, Coefficients, ResonanceCache,
};
use little_weirdo::{
    effects::{
        filter::{Filter, FilterConfig, FilterSlope, KindOfFilter},
        Effect,
    },
    math::fixed_mul,
};

#[derive(Clone, Copy, Default)]
struct Stage {
    ic1eq: i64,
    ic2eq: i64,
}

impl Stage {
    fn process(&mut self, input: i64, coeff: Coefficients, kind: KindOfFilter) -> i64 {
        let v3 = input.saturating_sub(self.ic2eq);
        let v1 = fixed_mul(coeff.a1, self.ic1eq).saturating_add(fixed_mul(coeff.a2, v3));
        let v2 = self
            .ic2eq
            .saturating_add(fixed_mul(coeff.a2, self.ic1eq))
            .saturating_add(fixed_mul(coeff.a3, v3));
        self.ic1eq = v1.saturating_mul(2).saturating_sub(self.ic1eq);
        self.ic2eq = v2.saturating_mul(2).saturating_sub(self.ic2eq);
        let high = input
            .saturating_sub(fixed_mul(coeff.damping, v1))
            .saturating_sub(v2);
        match kind {
            KindOfFilter::Low => v2,
            KindOfFilter::High => high,
            KindOfFilter::Band => v1,
            KindOfFilter::Notch => high.saturating_add(v2),
            KindOfFilter::LowShelf | KindOfFilter::HighShelf => {
                unreachable!("experiment covers the state-variable filters")
            }
        }
    }
}

fn process(stages: &mut [Stage; 2], coeff: Coefficients, config: FilterConfig, input: i16) -> i16 {
    let sections = match config.slope {
        FilterSlope::Db12 => 1,
        FilterSlope::Db24 => 2,
    };
    let mut output = i64::from(input);
    for stage in stages.iter_mut().take(sections) {
        output = stage.process(output, coeff, config.kind_of_filter);
    }
    output.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
}

#[test]
fn coefficient_errors_across_cutoff_range() {
    let mut lookup_max = [0; 4];
    let mut float_max = [0; 4];
    let mut check = |cutoff, resonance| {
        let reference = fixed(cutoff, resonance);
        for (candidate, maximum) in [
            (lookup(cutoff, resonance), &mut lookup_max),
            (floating(cutoff, resonance), &mut float_max),
        ] {
            for (index, error) in [
                (reference.a1 - candidate.a1).abs(),
                (reference.a2 - candidate.a2).abs(),
                (reference.a3 - candidate.a3).abs(),
                (reference.damping - candidate.damping).abs(),
            ]
            .into_iter()
            .enumerate()
            {
                maximum[index] = maximum[index].max(error);
            }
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
    println!("maximum Q16 coefficient errors: lookup={lookup_max:?}, float={float_max:?}");
    assert!(lookup_max
        .iter()
        .zip([1, 1, 1, 0])
        .all(|(&v, limit)| v <= limit));
    assert!(float_max
        .iter()
        .zip([5, 4, 4, 48])
        .all(|(&v, limit)| v <= limit));
}

#[test]
fn cached_coefficients_are_exact_across_inputs_and_collisions() {
    let mut resonance_cache = ResonanceCache::default();
    let mut coefficient_cache = CoefficientCache::default();
    let mut check = |cutoff, resonance| {
        let expected = fixed(cutoff, resonance);
        assert_eq!(resonance_cache.coefficients(cutoff, resonance), expected);
        assert_eq!(coefficient_cache.coefficients(cutoff, resonance), expected);
        assert_eq!(coefficient_cache.coefficients(cutoff, resonance), expected);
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
    for (cutoff, resonance) in [
        (1000, 100),
        (1001, 100),
        (1000, 100),
        (13_800, 100),
        (1000, 100),
        (1000, 101),
        (1000, 100),
        (u16::MAX, u16::MAX),
    ] {
        check(cutoff, resonance);
    }
    println!(
        "cache sizes in bytes: resonance={}, coefficients={}",
        std::mem::size_of::<ResonanceCache>(),
        std::mem::size_of::<CoefficientCache>()
    );
}

#[test]
fn experimental_audio_compared_with_production_filter() {
    let kinds = [
        KindOfFilter::Low,
        KindOfFilter::High,
        KindOfFilter::Band,
        KindOfFilter::Notch,
    ];
    let mut max_error = [0_i32; 2];
    let mut sum_squared = [0_f64; 2];
    let mut samples = 0;
    for kind in kinds {
        for slope in [FilterSlope::Db12, FilterSlope::Db24] {
            for resonance in [0, 32_385, u16::MAX] {
                let mut config = FilterConfig {
                    cutoff_frequency: 1000,
                    resonance,
                    kind_of_filter: kind,
                    enabled: true,
                    slope,
                };
                let mut production = Filter::new(config);
                let mut production_cached = Filter::new(config);
                production_cached
                    .set_coefficient_cache_capacity(128)
                    .unwrap();
                let mut states = [[Stage::default(); 2]; 5];
                let mut resonance_cache = ResonanceCache::default();
                let mut coefficient_cache = CoefficientCache::default();
                for index in 0..8192 {
                    // Cover the LFO cutoff range in both directions while preserving state.
                    let phase = index % 1980;
                    let position = if phase <= 990 { phase } else { 1980 - phase };
                    config.cutoff_frequency = 1000 + (position / 10) as u16 * 100;
                    production.reload(config);
                    production_cached.reload(config);
                    let input = (8000.0 * (std::f64::consts::TAU * 0.04 * index as f64).sin()
                        + 4000.0 * (std::f64::consts::TAU * 0.13 * index as f64).sin())
                        as i16;
                    let expected = production.clock(input);
                    assert_eq!(production_cached.clock(input), expected, "sample {index}");
                    let baseline = process(
                        &mut states[0],
                        fixed(config.cutoff_frequency, resonance),
                        config,
                        input,
                    );
                    assert_eq!(
                        baseline, expected,
                        "fixed reference diverged at sample {index}"
                    );
                    for (state, coeff) in states[3..].iter_mut().zip([
                        resonance_cache.coefficients(config.cutoff_frequency, resonance),
                        coefficient_cache.coefficients(config.cutoff_frequency, resonance),
                    ]) {
                        assert_eq!(
                            process(state, coeff, config, input),
                            expected,
                            "cached output diverged at sample {index}"
                        );
                    }
                    for (candidate_index, coeff) in [
                        lookup(config.cutoff_frequency, resonance),
                        floating(config.cutoff_frequency, resonance),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let actual =
                            process(&mut states[candidate_index + 1], coeff, config, input);
                        let error = (i32::from(actual) - i32::from(expected)).abs();
                        max_error[candidate_index] = max_error[candidate_index].max(error);
                        sum_squared[candidate_index] += f64::from(error).powi(2);
                    }
                    samples += 1;
                }
            }
        }
    }
    let rms = sum_squared.map(|sum| (sum / f64::from(samples)).sqrt());
    println!("sample error (i16 units): max={max_error:?}, RMS={rms:?}");
    assert!(max_error[0] <= 512 && max_error[1] <= 768);
    assert!(rms.iter().all(|&error| error <= 40.0));
}
