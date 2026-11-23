use little_weirdo::effects::{
    filter::{shelf_gain_control, shelf_gain_db, Filter, FilterConfig, FilterSlope, KindOfFilter},
    Effect,
};

fn expected_response(kind: KindOfFilter, slope: FilterSlope, gain_db: i8, frequency: f64) -> f64 {
    let sections = if matches!(slope, FilterSlope::Db12) {
        2
    } else {
        4
    };
    let gain = 10.0_f64.powf(f64::from(gain_db) / (20.0 * f64::from(sections)));
    let g = 8_000.0 / 65_535.0;
    let frequency = (std::f64::consts::PI * frequency).tan();
    let magnitude = match kind {
        KindOfFilter::LowShelf => (gain * g).hypot(frequency),
        KindOfFilter::HighShelf => g.hypot(gain * frequency),
        _ => unreachable!(),
    } / g.hypot(frequency);
    magnitude.powi(sections)
}

#[test]
fn shelf_gain_control_roundtrips_all_steps() {
    for gain in -12..=12 {
        assert_eq!(shelf_gain_db(shelf_gain_control(gain)), gain);
    }
    assert_eq!(shelf_gain_db(0), -12);
    assert_eq!(shelf_gain_db(u16::MAX), 12);
}

#[test]
fn shelves_match_the_expected_response_for_all_gain_steps() {
    const FRAMES: usize = 8192;
    for kind in [KindOfFilter::LowShelf, KindOfFilter::HighShelf] {
        for slope in [FilterSlope::Db12, FilterSlope::Db24] {
            for gain in -12..=12 {
                for cycles in [8, 250, 1800] {
                    let frequency = cycles as f64 / FRAMES as f64;
                    let mut filter = Filter::new(FilterConfig {
                        cutoff_frequency: 8_000,
                        resonance: shelf_gain_control(gain),
                        kind_of_filter: kind,
                        enabled: true,
                        slope,
                    });
                    let mut input_energy = 0.0;
                    let mut output_energy = 0.0;
                    for index in 0..FRAMES * 2 {
                        let input = (1_500.0
                            * (std::f64::consts::TAU * frequency * index as f64).sin())
                            as i16;
                        let output = filter.clock(input);
                        if index >= FRAMES {
                            input_energy += f64::from(input).powi(2);
                            output_energy += f64::from(output).powi(2);
                        }
                    }
                    let actual = (output_energy / input_energy).sqrt();
                    let expected = expected_response(kind, slope, gain, frequency);
                    assert!(
                        (actual - expected).abs() < 0.01 * expected + 0.002,
                        "gain {gain} dB at {frequency}: expected {expected}, got {actual}"
                    );
                }
            }
        }
    }
}

#[test]
fn zero_gain_is_transparent_and_extreme_modulation_recovers() {
    for kind in [KindOfFilter::LowShelf, KindOfFilter::HighShelf] {
        let mut config = FilterConfig {
            cutoff_frequency: 8_000,
            resonance: shelf_gain_control(0),
            kind_of_filter: kind,
            enabled: true,
            slope: FilterSlope::Db24,
        };
        let mut filter = Filter::new(config);
        for index in 0..20_000 {
            let input = if index % 20 < 10 { 10_000 } else { -10_000 };
            assert!((i32::from(filter.clock(input)) - i32::from(input)).abs() <= 2);
        }

        for index in 0..20_000 {
            config.cutoff_frequency = if index % 2 == 0 { 0 } else { u16::MAX };
            config.resonance = shelf_gain_control(if index % 2 == 0 { -12 } else { 12 });
            filter.reload(config);
            filter.clock(if index % 2 == 0 { i16::MIN } else { i16::MAX });
        }
        config.cutoff_frequency = 8_000;
        config.resonance = shelf_gain_control(0);
        filter.reload(config);
        for index in 0..10_000 {
            let input = if index % 20 < 10 { 10_000 } else { -10_000 };
            let output = filter.clock(input);
            if index > 5_000 {
                assert!((i32::from(output) - i32::from(input)).abs() <= 2);
            }
        }
    }
}

#[test]
fn zero_cutoff_has_no_stale_state_after_a_parameter_change() {
    for kind in [KindOfFilter::LowShelf, KindOfFilter::HighShelf] {
        let mut config = FilterConfig {
            cutoff_frequency: 8_000,
            resonance: shelf_gain_control(12),
            kind_of_filter: kind,
            enabled: true,
            slope: FilterSlope::Db24,
        };
        let mut filter = Filter::new(config);
        for index in 0..1024 {
            filter.clock(if index % 20 < 10 { 2_000 } else { -2_000 });
        }
        config.cutoff_frequency = 0;
        filter.reload(config);
        let mut fresh = Filter::new(config);
        for input in [1_000, -1_000, 0, 500] {
            assert_eq!(filter.clock(input), fresh.clock(input));
        }
    }
}
