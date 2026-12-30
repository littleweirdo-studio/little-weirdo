use criterion::{criterion_group, criterion_main, Criterion};
use little_weirdo::effects::{
    filter::{Filter, FilterConfig, FilterSlope, KindOfFilter},
    Effect,
};
use std::hint::black_box;

const KINDS: [(KindOfFilter, &str); 6] = [
    (KindOfFilter::Low, "Low"),
    (KindOfFilter::High, "High"),
    (KindOfFilter::Band, "Band"),
    (KindOfFilter::Notch, "Notch"),
    (KindOfFilter::LowShelf, "LowShelf"),
    (KindOfFilter::HighShelf, "HighShelf"),
];

const SLOPES: [(FilterSlope, &str); 2] = [(FilterSlope::Db12, "Db12"), (FilterSlope::Db24, "Db24")];

fn config(kind: KindOfFilter, slope: FilterSlope) -> FilterConfig {
    let resonance = match kind {
        KindOfFilter::LowShelf | KindOfFilter::HighShelf => 32_768,
        _ => 32_385,
    };
    FilterConfig {
        cutoff_frequency: 8_000,
        resonance,
        kind_of_filter: kind,
        enabled: true,
        slope,
    }
}

fn synthetic_input(index: u32) -> i16 {
    // Deterministic mixed signal that keeps both the oscillating and DC paths active.
    let phase = (index.wrapping_mul(2_654_435_761) >> 16) as i16;
    let sine = ((index % 256) as i32 * 256 - 32_768) as i16;
    phase.saturating_add(sine / 2)
}

fn benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("filter clock");

    for (kind, kind_name) in KINDS {
        for (slope, slope_name) in SLOPES {
            let mut filter = Filter::new(config(kind, slope));
            let mut index = 0_u32;
            group.bench_function(format!("{kind_name} {slope_name}"), |b| {
                b.iter(|| {
                    index = index.wrapping_add(1);
                    filter.clock(black_box(synthetic_input(index)))
                })
            });
        }
    }

    let mut disabled = Filter::new(FilterConfig {
        enabled: false,
        ..config(KindOfFilter::Low, FilterSlope::Db24)
    });
    let mut index = 0_u32;
    group.bench_function("disabled", |b| {
        b.iter(|| {
            index = index.wrapping_add(1);
            disabled.clock(black_box(synthetic_input(index)))
        })
    });
    group.finish();

    let mut group = c.benchmark_group("filter reload");
    let mut reload_config = config(KindOfFilter::Low, FilterSlope::Db24);
    let mut filter = Filter::new(reload_config);
    let mut cutoff = 1_000_u16;
    group.bench_function("cutoff sweep without cache", |b| {
        b.iter(|| {
            cutoff = if cutoff >= 10_900 {
                1_000
            } else {
                cutoff + 200
            };
            reload_config.cutoff_frequency = cutoff;
            filter.reload(black_box(reload_config));
            black_box(filter.clock(1_234))
        })
    });
    filter.set_coefficient_cache_capacity(128).unwrap();
    let mut cutoff = 1_000_u16;
    group.bench_function("cutoff sweep with 128-entry cache", |b| {
        b.iter(|| {
            cutoff = if cutoff >= 10_900 {
                1_000
            } else {
                cutoff + 200
            };
            reload_config.cutoff_frequency = cutoff;
            filter.reload(black_box(reload_config));
            black_box(filter.clock(1_234))
        })
    });
    let mut shelf_config = config(KindOfFilter::LowShelf, FilterSlope::Db24);
    let mut shelf = Filter::new(shelf_config);
    let mut cutoff = 1_000_u16;
    group.bench_function("shelf cutoff sweep", |b| {
        b.iter(|| {
            cutoff = if cutoff >= 10_900 {
                1_000
            } else {
                cutoff + 200
            };
            shelf_config.cutoff_frequency = cutoff;
            shelf.reload(black_box(shelf_config));
            black_box(shelf.clock(1_234))
        })
    });
    group.finish();
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
