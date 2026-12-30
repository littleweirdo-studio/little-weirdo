#![no_std]
//! # `The Little Weirdo Digital Audio Synthesizer Library`
//!
//! ```text
//! ⡇ ⡇⢹⠁⢹⠁⡇ ⣏⡉ ⡇⢸⣏⡉⡇⣏⡱⡏⢱⡎⢱
//! ⠧⠤⠇⠸ ⠸ ⠧⠤⠧⠤ ⠟⠻⠧⠤⠇⠇⠱⠧⠜⠣⠜
//! #no-std optimized additive/subtractive/granular/sample based synthesizer and sequencer.
//! ```
//!
//! The Little Weirdo synthesizer library is a high-level Rust library for creating digital audio synthesizers. It provides a flexible and modular architecture for building synthesizers, allowing (squeaky sound) developers/designers to create a wide range of sounds and effects.
//!
//! **[Hi Squeaky Things](https://www.hi-squeaky-things.nl)** can happen at any time™. _Little Weirdo_ is ready to squeak, squuuueak, squeeeeeaak, squeaaaaaaaaak!
//!
//!  See the Little Weirdo in embedded context action, checkout **[Little Squeaky Machine Hardware!](https://github.com/hi-squeaky-things/little-squeaky-machine-hardware)** or
//!  buy the embedded reference hardware @ **[Hi Squeaky Things](https://www.hi-squeaky-things.nl)** to support the development of this library.
//!
//!
//! ## Features
//! - `no_std` library optimized for embedded devices
//! - Lightweight integer-only DSP (no floating-point calculations)
//! - Wavetable oscillators with additive/subtractive and granular-style waveforms and banked slots
//! - Sample playback, including loops, one-shot drum patches and samples loaded on demand
//! - Two-operator FM synthesis
//! - Customizable JSON and Postcard patches
//! - Real-time effects (overdrive, bitcrunch, delay, flanger), input/synth noise gates and low/high/band/notch/shelf filters
//! - External mono input mixed through the effects chain
//! - LFO routing, reversed and logarithmic envelopes, mixer and live parameter control
//! - Modular architecture for easy extension
//!
//! The library is designed to be highly customizable, allowing developers to create their own synthesizers and effects using the provided components.
//!
//! ## Performance
//!
//! The performance tests on real embedded hardware can be found here [Little Weirdo performance tests on a ESP32/ESP32S3](https://github.com/hi-squeaky-things/little-weirdo-esp32)
//!
//! ## Examples
//!
//! Example usage of the additive/subtractive/granular based synthesizer components:
//! ```rust
//! use little_weirdo::synth::{
//!     self,
//!     data::{
//!         patches::{BoxedPatch, BoxedPatches, Patches},
//!         waveforms::{BoxedWaveform, BoxedWaveforms},
//!     },
//!     patch::Patch,
//! };
//!
//! use std::{fs, sync::Arc};
//!
//! const SAMPLE_RATE: u16 = 44_100;
//!
//! fn main() {
//!     // Create a collection of waveforms and load them from files.
//!     let mut oscillator_waveforms = BoxedWaveforms::new();
//!     for id in 0..10 {
//!         let filename = format!("examples/soundbank/synth/waveforms/src/{:03}_sample.raw", id);
//!         let contents = fs::read(filename).unwrap();
//!         oscillator_waveforms.add(BoxedWaveform::new(&contents));
//!     }
//!     let oscillator_waveforms_on_heap = Arc::new(oscillator_waveforms);
//!
//!     // Load a synth patch into the boxed patch collection used by the library.
//!     let mut patches = BoxedPatches::new();
//!     let patch_data = fs::read("examples/soundbank/synth/patches/original/bass.json").unwrap();
//!     let patch: Patch = serde_json::from_slice(&patch_data).unwrap();
//!     patches.add(BoxedPatch::new(patch));
//!     let patches = Arc::new(patches);
//!
//!     // Create a new synthesizer instance with the patch index and wavetable set.
//!     let mut synth: synth::Synth = synth::Synth::new(SAMPLE_RATE, 0, patches, Arc::clone(&oscillator_waveforms_on_heap));
//!
//!     // Trigger a note.
//!     synth.note_on(60, 100);
//!
//!     // Get the samples
//!     for _ in 0..4 {
//!         let _sample: [i16; 2] = synth.clock_and_output();
//!     }
//!     println!("___Hi Squeaky Things! can happen at any time ™___");
//! }
//! ```
//!
//! The same synth also plays sample (sound-font-a-like) patches. A patch picks its
//! source with `source`: oscillators (default) or samples. Pass the sample set with
//! `Synth::with_samples`; patches of both kinds can live in one bank:
//! ```rust
//! use little_weirdo::synth::{
//!     data::{
//!         patches::{BoxedPatch, BoxedPatches},
//!         waveforms::BoxedWaveforms,
//!     },
//!     patch::Patch,
//!     sample_voice::{BoxedSample, BoxedSamples},
//!     Synth,
//! };
//!
//! use std::{fs, sync::Arc};
//!
//! const SAMPLE_RATE: u16 = 44_100;
//!
//! fn main() {
//!     // Create a collection of samples and load them from files.
//!     let mut samples = BoxedSamples::new();
//!     for id in 0..16 {
//!         let filename = format!("examples/soundbank/wavetable/samples/src/{:03}_sample.raw", id);
//!         samples.add(BoxedSample::new(fs::read(filename).unwrap()));
//!     }
//!
//!     // Load a sample patch (`"source": {"Samples": {...}}`) into the patch collection.
//!     let mut patches = BoxedPatches::new();
//!     let patch_data = fs::read("examples/soundbank/synth/patches/original/sampler_piano.json").unwrap();
//!     let patch: Patch = serde_json::from_slice(&patch_data).unwrap();
//!     patches.add(BoxedPatch::new(patch));
//!
//!     let mut synth = Synth::with_samples(
//!         SAMPLE_RATE,
//!         0,
//!         Arc::new(patches),
//!         Arc::new(BoxedWaveforms::new()),
//!         Arc::new(samples),
//!     )
//!     .unwrap();
//!
//!     // Trigger a note.
//!     synth.note_on(60, 100);
//!
//!     // Get the samples
//!     for _ in 0..4 {
//!         let _sample: [i16; 2] = synth.clock_and_output();
//!     }
//!     println!("___Hi Squeaky Things! can happen at any time ™___");
//! }
//! ```
//!
//! External mono input can be mixed before the synth effects, output gain and panning.
//! Independent input and synth gates are configured per patch or through `SynthControl`:
//! ```rust
//! use little_weirdo::effects::noise_gate::NoiseGateConfiguration;
//! use little_weirdo::synth::{
//!     data::{
//!         patches::{BoxedPatch, BoxedPatches},
//!         waveforms::{BoxedWaveform, BoxedWaveforms},
//!     },
//!     patch::Patch,
//!     Synth,
//! };
//!
//! use std::{fs, sync::Arc};
//!
//! const SAMPLE_RATE: u16 = 44_100;
//!
//! fn main() {
//!     let mut waveforms = BoxedWaveforms::new();
//!     for id in 0..10 {
//!         let filename = format!("examples/soundbank/synth/waveforms/src/{id:03}_sample.raw");
//!         waveforms.add(BoxedWaveform::new(&fs::read(filename).unwrap()));
//!     }
//!
//!     let mut patches = BoxedPatches::new();
//!     let patch_data = fs::read("examples/soundbank/synth/patches/original/bass.json").unwrap();
//!     let patch: Patch = serde_json::from_slice(&patch_data).unwrap();
//!     patches.add(BoxedPatch::new(patch));
//!
//!     let mut synth = Synth::new(SAMPLE_RATE, 0, Arc::new(patches), Arc::new(waveforms));
//!     synth.control().set_noise_gate_settings(NoiseGateConfiguration {
//!         input_enabled: true,
//!         synth_enabled: false,
//!         threshold_db: 48,
//!     });
//!
//!     let gated = synth.gate_input([1_000, -1_000]);
//!     let mono_input = gated[0] / 2 + gated[1] / 2;
//!     let _sample: [i16; 2] = synth.clock_and_output_with_input(mono_input);
//! }
//! ```

/// The Little Weirdo additive/subtractive and granular (sort-of) synthesizer.
pub mod synth;

/// The Little Weirdo step sequencer.
pub mod sequencer;

/// The Little Weirdo effects (delay/echo, filters, overdrive/distortion, bit-crunch).
pub mod effects;

/// Math helpers optimized for embedded devices (no floating point operations).
pub mod math;
