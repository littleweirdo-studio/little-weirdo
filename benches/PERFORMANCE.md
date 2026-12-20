### 9,75% extra CPU needed for full-effects and non-effects.

```
Little Weirdo Synth Clock and Output Patch - Clean
time:   [45.245 ns 45.459 ns 45.651 ns]
Little Weirdo Synth Clock and Output Patch - Clean - Full Effects
time:   [50.808 ns 51.084 ns 51.357 ns]
Little Weirdo Synth Clock and Output Patch - Clean - Full Effects - No Filter
time:   [48.783 ns 48.953 ns 49.161 ns]
 ```

Oscillators/LFO/Env + Mixing = 89% per sample
 Full effects = +/- 11% per sample
 Filter = +/- 4,88 % per sample

## Envelope progress ramp

The logarithmic envelope phases no longer divide by the phase length on every
sample. A Q16 Bresenham progress ramp is prepared when a phase starts and then
advanced with one add and a rarely-taken carry branch per sample. The linear
phases keep their existing formulas.

The eight-voice benchmark resets all envelopes and clocks 256 samples inside
the measured phase, so it does not settle into sustain:

```sh
cargo bench --bench synth_benchmark -- --sample-size 20 --warm-up-time 0.5 --measurement-time 1 "8 envelopes"
```

Example host result (macOS arm64, Rust 1.100, optimized build; 2,048 envelope
ticks per iteration):

| Benchmark | Time per iteration | Time per envelope tick |
| --- | ---: | ---: |
| 8 envelopes attack, linear | 32.2 µs | 15.7 ns |
| 8 envelopes attack, logarithmic | 18.2 µs | 8.9 ns |
| 8 envelopes release, linear | 36.5 µs | 17.8 ns |
| 8 envelopes release, logarithmic | 19.4 µs | 9.5 ns |

The logarithmic path is faster than the linear path on this host because the
linear path still uses the original per-sample division. These are host
throughput measurements including the public percentage conversion. Measure on
the target to compare against the 22.7 µs budget of one 44.1 kHz sample.

## Filter coefficient experiments

The experiments in `filter_coefficient_benchmark.rs` compare the existing Q16
calculation against a linearly interpolated reciprocal lookup table and an
`f32` calculation, both converted to Q16 coefficients. The table contains 769
`u32` entries (3,076 bytes) and replaces the final denominator division; the
resonance-dependent division remains. The lookup and floating-point
implementations are experimental and are not used by the production filter.

Run the benchmark and accuracy tests with:

```sh
cargo bench --bench filter_coefficient_benchmark -- --sample-size 40 --warm-up-time 1 --measurement-time 2
cargo test --test filter_coefficient_experiments -- --nocapture
```

Example results on an Apple M3 Pro, macOS arm64, Rust 1.99.0, optimized build:

| Calculation | Criterion estimate per update |
| --- | ---: |
| Fixed-point reference | 2.45 ns |
| Reciprocal lookup | 3.29 ns |
| Floating point | 2.69 ns |
| Production `Filter::reload` | 3.47 ns |

The coefficient-only measurements use cutoff values 1,000 through 10,900 in
steps of 100 and resonance 32,385. `Filter::reload` additionally updates filter
state, so it is context, not a directly comparable coefficient-only baseline.
These are host throughput measurements, not embedded timings or whole-synth
performance. Measure on the target device before choosing an implementation;
integer division, floating-point support, and memory access costs differ.

The tests sweep the complete cutoff range for six resonance values and the
complete resonance range for five cutoff values. Maximum observed Q16 errors
for `(a1, a2, a3, damping)` were `(1, 1, 1, 0)` for the table and
`(4, 3, 3, 40)` for floating point. A separate two-tone, modulated-cutoff test
across all filter kinds, slopes, and three resonance values checked the fixed
reference against the production output. Compared with that output, maximum
sample errors were 282 and 518, and overall RMS errors were 18.59 and 33.29
i16 units for lookup and floating point respectively. These measurements do
not establish perceptual transparency or bound errors for all inputs.

Neither alternative improved this host benchmark.

### Caching experiments

The same benchmark also compares two exact fixed-point caches:

- A one-entry resonance cache stores the damping value and recalculates the
  cutoff-dependent coefficients.
- A 128-entry direct-mapped cache stores all coefficients keyed by both cutoff
  and resonance. Collisions and changed resonance values produce a miss and
  recomputation; misses also reuse the resonance cache.

On the same host, another run produced:

| Workload | Fixed | Resonance cache | Coefficient cache |
| --- | ---: | ---: | ---: |
| Repeated LFO sweep, fixed resonance (warm cache) | 2.39 ns | 2.72 ns | 2.72 ns |
| Cutoff and resonance change on every update | 3.07 ns | 4.92 ns | 6.15 ns |

These are coefficient-only throughput measurements of experimental cache
implementations, not the production filter. The first workload
repeats the 100 LFO cutoff values until the coefficient cache is warm; its
initial misses are not included in the estimates. The second forces cache
misses and is not a typical LFO-only workload. Actual synth cost also depends
on how often the LFO value changes, since unchanged cutoff values are already
skipped. On this host the resonance cache occupies 16 bytes, and the complete
coefficient cache occupies 3,088 bytes; sizes may vary by target.

Both experimental caches matched the uncached Q16 coefficients across the cutoff and
resonance sweeps above, including repeated hits and collisions, and matched
production audio sample-for-sample in the modulated-cutoff test. Neither cache
improved this host benchmark; test on the embedded target before deciding
whether the memory cost and hit rate are worthwhile. The production filter now
has an optional adjustable coefficient cache, disabled by default; the
benchmark also measures production reload with and without a 128-entry cache.

On the same host, production reload measured 3.48 ns without caching and
3.35 ns with a warmed 128-entry cache for the repeated LFO sweep. This does not
include cache initialization or represent whole-synth or embedded performance.

## Filter hot-path optimization

The internal filter now stores the active processing mode at reload time, uses
a bounded multiply-shift helper inside the state-variable stage, and computes
the high-pass subtraction only for high-pass and notch outputs. Debug assertions
check the coefficient and state ranges, and tests verify the helper against
`fixed_mul`. The resonance damping calculation is cached outside the optional
coefficient cache, Q16 control scaling uses exact comparison and addition
instead of integer division, and unchanged coefficient inputs skip
recomputation. The LFO cutoff path updates only the cutoff instead of reloading
the full configuration.

The coefficient cache uses a bitmask for power-of-two capacities, drops the
duplicated damping field from each entry, and now occupies 2,560 bytes for 128
entries instead of 3,072 bytes. Shelf multiplication keeps the checked path for
its wider Q30 range, with the `i128` fallback moved out of line.

The new benchmark runs each filter kind and slope per sample, then measures a
cutoff sweep with and without the cache and a shelf cutoff sweep. The table
comes from baseline and updated bench binaries built from the same source tree
and run alternately three times:

```sh
cargo bench --bench filter_benchmark -- --sample-size 30 --warm-up-time 0.3 --measurement-time 0.8 'filter reload|Low Db12|Low Db24|High Db12|High Db24|LowShelf Db24'
```

Host measurements on this machine were noisy, so the table reports the median
of three alternating baseline and updated runs with identical settings. This is
host throughput only, not an embedded measurement. The changes remove branchy
checked multiplies from the per-sample path and integer divisions from the
reload path, which matters more on targets without hardware 64-bit division or
wide-multiply support.

| Benchmark | Baseline median | Updated median |
| --- | ---: | ---: |
| Filter clock, Low 12 dB | 27.31 ns | 22.95 ns |
| Filter clock, Low 24 dB | 53.04 ns | 33.11 ns |
| Filter clock, High 12 dB | 52.50 ns | 25.59 ns |
| Filter clock, High 24 dB | 50.44 ns | 33.36 ns |
| Filter clock, LowShelf 24 dB | 51.55 ns | 40.62 ns |
| Cutoff sweep without cache | 129.15 ns | 76.47 ns |
| Cutoff sweep with 128-entry cache | 89.50 ns | 49.53 ns |
| Shelf cutoff sweep | 121.09 ns | 108.70 ns |

The benchmark includes one filter sample after each reload, so the sweep rows
cover both coefficient update and processing. Measure on the embedded target
before choosing cache capacity or relying on these ratios.