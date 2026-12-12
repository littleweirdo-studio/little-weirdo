use std::{fs, sync::Arc};

use criterion::{criterion_group, criterion_main, Criterion};
use little_weirdo::synth::{
    self,
    control::VoiceGroup,
    data::waveforms::{BoxedWaveform, BoxedWaveforms},
    envelope::{EnvelopConfiguration, EnvelopeCurve, EnvelopeGenerator},
    Clockable,
};

const SAMPLE_RATE: u16 = 44_100; // Audio sample rate in Hz

pub fn criterion_benchmark(c: &mut Criterion) {
    // Initialize wavetables storage on heap
    let mut wt_on_heap = BoxedWaveforms::new();

    // Load 10 wavetables from files
    for id in 0..55 {
        let filename = format!(
            "examples/soundbank/synth/waveforms/src/{:03}_sample.raw",
            id
        );
        let contents = fs::read(filename).unwrap(); // Read file contents
        let bytes: &[u8] = &contents; // Convert to byte slice
        wt_on_heap.add(BoxedWaveform::new(bytes)); // Add to wavetables collection
    }

    // Create an Arc (thread-safe reference) to the wavetables
    let wt = Arc::new(wt_on_heap);

    // Load a synth patch from a JSON file.
    let mut patches = little_weirdo::synth::data::patches::BoxedPatches::new();

    let patch_data = fs::read("benches/patches/clean_mono_1_osc_1_env_no_effects.json").unwrap();
    let patch = serde_json::from_slice(&patch_data).unwrap();
    patches.add(little_weirdo::synth::data::patches::BoxedPatch::new(patch));

    let patch_data = fs::read("benches/patches/clean_mono_1_osc_1_env_full_effects.json").unwrap();
    let patch = serde_json::from_slice(&patch_data).unwrap();
    patches.add(little_weirdo::synth::data::patches::BoxedPatch::new(patch));

    let patch_data =
        fs::read("benches/patches/clean_mono_1_osc_1_env_full_effects_no_filter.json").unwrap();
    let patch = serde_json::from_slice(&patch_data).unwrap();
    patches.add(little_weirdo::synth::data::patches::BoxedPatch::new(patch));

    // Create a new synthesizer instance with specified parameters.
    let patches = Arc::new(patches);
    let mut synth: synth::Synth = synth::Synth::new(SAMPLE_RATE, 0, patches, Arc::clone(&wt));
    synth.note_on(60, 100);
    c.bench_function("Little Weirdo Synth Clock and Output Patch - Clean", |b| {
        b.iter(|| synth.clock_and_output())
    });
    synth.load_patch(1).unwrap();
    c.bench_function(
        "Little Weirdo Synth Clock and Output Patch - Clean - Full Effects",
        |b| b.iter(|| synth.clock_and_output()),
    );
    synth.load_patch(2).unwrap();
    c.bench_function(
        "Little Weirdo Synth Clock and Output Patch - Clean - Full Effects - No Filter",
        |b| b.iter(|| synth.clock_and_output()),
    );

    let config = EnvelopConfiguration {
        attack_time: u16::MAX,
        decay_time: 0,
        sustain_level: 100,
        release_time: 0,
    };
    for (name, curve) in [
        ("Linear", EnvelopeCurve::Linear),
        ("Logarithmic", EnvelopeCurve::Logarithmic),
    ] {
        let mut envelope = EnvelopeGenerator::new(config, SAMPLE_RATE);
        envelope.set_curve(curve);
        envelope.open_gate();
        c.bench_function(&format!("Envelope attack {name}"), |b| {
            b.iter(|| std::hint::black_box(envelope.clock(None)))
        });
        synth.load_patch(0).unwrap();
        synth.all_note_off();
        synth
            .control()
            .change_all_envelopes(Some(u16::MAX), None, None, None);
        synth
            .control()
            .set_group_envelope_curve(VoiceGroup::All, curve);
        synth.note_on(60, 100);
        c.bench_function(&format!("Synth attack {name}"), |b| {
            b.iter(|| std::hint::black_box(synth.clock_and_output()))
        });
    }

    // Worst-case envelope load: all eight voices in a timed phase at once.
    // The envelopes are reset before every batch so the samples stay inside
    // the requested phase instead of settling into sustain.
    const BATCH_SAMPLES: usize = 256;
    let attack_config = EnvelopConfiguration {
        attack_time: 60_000,
        decay_time: 0,
        sustain_level: 100,
        release_time: 0,
    };
    let release_config = EnvelopConfiguration {
        attack_time: 0,
        decay_time: 0,
        sustain_level: 100,
        release_time: 60_000,
    };
    for (name, curve) in [
        ("Linear", EnvelopeCurve::Linear),
        ("Logarithmic", EnvelopeCurve::Logarithmic),
    ] {
        let mut attack_envelopes = [EnvelopeGenerator::new(attack_config, SAMPLE_RATE); 8];
        for envelope in &mut attack_envelopes {
            envelope.set_curve(curve);
        }
        c.bench_function(&format!("8 envelopes attack {name}"), |b| {
            b.iter(|| {
                let mut level = 0_i32;
                for envelope in &mut attack_envelopes {
                    envelope.reset();
                    envelope.open_gate();
                }
                for _ in 0..BATCH_SAMPLES {
                    for envelope in &mut attack_envelopes {
                        level += i32::from(envelope.clock(None));
                    }
                }
                std::hint::black_box(level)
            })
        });

        let mut release_envelopes = [EnvelopeGenerator::new(release_config, SAMPLE_RATE); 8];
        for envelope in &mut release_envelopes {
            envelope.set_curve(curve);
        }
        c.bench_function(&format!("8 envelopes release {name}"), |b| {
            b.iter(|| {
                let mut level = 0_i32;
                for envelope in &mut release_envelopes {
                    envelope.reset();
                    envelope.open_gate();
                    envelope.clock(None);
                    envelope.clock(None);
                    envelope.close_gate();
                }
                for _ in 0..BATCH_SAMPLES {
                    for envelope in &mut release_envelopes {
                        level += i32::from(envelope.clock(None));
                    }
                }
                std::hint::black_box(level)
            })
        });
    }
}

criterion_group!(benches, criterion_benchmark);
criterion_main!(benches);
