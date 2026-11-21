#[path = "support/filter_coefficients.rs"]
mod filter_coefficients;

use criterion::{criterion_group, criterion_main, Criterion};
use filter_coefficients::{
    fixed, floating, lookup, CoefficientCache, Coefficients, ResonanceCache,
};
use little_weirdo::effects::filter::{Filter, FilterConfig, FilterSlope, KindOfFilter};
use std::hint::black_box;

fn calculate_coefficients(
    group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
    name: &str,
    mut calculate: impl FnMut(u16, u16) -> Coefficients,
) {
    group.bench_function(name, |b| {
        let mut cutoff = 1000_u16;
        b.iter(|| {
            cutoff = if cutoff >= 10_900 { 1000 } else { cutoff + 100 };
            let result = calculate(black_box(cutoff), black_box(32_385));
            black_box((result.a1, result.a2, result.a3, result.damping))
        })
    });
}

fn changing_resonance(
    group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
    name: &str,
    mut calculate: impl FnMut(u16, u16) -> Coefficients,
) {
    group.bench_function(name, |b| {
        let mut cutoff = 1000_u16;
        let mut resonance = 0_u16;
        b.iter(|| {
            cutoff = if cutoff >= 10_900 { 1000 } else { cutoff + 100 };
            resonance = resonance.wrapping_add(1);
            let result = calculate(black_box(cutoff), black_box(resonance));
            black_box((result.a1, result.a2, result.a3, result.damping))
        })
    });
}

fn benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("filter coefficients");
    calculate_coefficients(&mut group, "fixed", fixed);
    calculate_coefficients(&mut group, "lookup", lookup);
    calculate_coefficients(&mut group, "floating", floating);
    let mut resonance_cache = ResonanceCache::default();
    calculate_coefficients(&mut group, "resonance cache", |cutoff, resonance| {
        resonance_cache.coefficients(cutoff, resonance)
    });
    let mut coefficient_cache = CoefficientCache::default();
    calculate_coefficients(&mut group, "coefficient cache", |cutoff, resonance| {
        coefficient_cache.coefficients(cutoff, resonance)
    });
    changing_resonance(&mut group, "fixed changing resonance", fixed);
    let mut resonance_cache = ResonanceCache::default();
    changing_resonance(
        &mut group,
        "resonance cache changing resonance",
        |cutoff, resonance| resonance_cache.coefficients(cutoff, resonance),
    );
    let mut coefficient_cache = CoefficientCache::default();
    changing_resonance(
        &mut group,
        "coefficient cache changing resonance",
        |cutoff, resonance| coefficient_cache.coefficients(cutoff, resonance),
    );
    let mut config = FilterConfig {
        cutoff_frequency: 1000,
        resonance: 32_385,
        kind_of_filter: KindOfFilter::Low,
        enabled: true,
        slope: FilterSlope::Db12,
    };
    let mut filter = Filter::new(config);
    group.bench_function("production reload", |b| {
        b.iter(|| {
            config.cutoff_frequency = if config.cutoff_frequency >= 10_900 {
                1000
            } else {
                config.cutoff_frequency + 100
            };
            filter.reload(black_box(config));
            black_box(&filter);
        })
    });
    filter.set_coefficient_cache_capacity(128).unwrap();
    group.bench_function("production reload with 128-entry cache", |b| {
        b.iter(|| {
            config.cutoff_frequency = if config.cutoff_frequency >= 10_900 {
                1000
            } else {
                config.cutoff_frequency + 100
            };
            filter.reload(black_box(config));
            black_box(&filter);
        })
    });
    group.finish();
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
