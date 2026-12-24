pub mod control;
pub mod data;
pub mod envelope;
pub mod mixer;
pub mod noise;
pub mod patch;
pub mod router;
pub mod sample_voice;
pub mod waveform_oscillator;
use data::waveforms::BoxedWaveforms;
use effects::Effect;
use patch::{FmConfiguration, PatchError, SoundSource, SynthMode};
use router::Router;
use sample_voice::{BoxedSamples, SampleVoice};
extern crate alloc;
use alloc::sync::Arc;

use crate::{
    effects::{self, bitcrunch::Bitcrunch, delay::Delay, flanger::Flanger, overdrive::Overdrive},
    math,
    synth::data::patches::BoxedPatches,
};

use self::{
    data::frequencies::MIDI2FREQ,
    effects::filter::{Filter, FilterConfig},
    mixer::Mixer,
    patch::Patch,
};

/// Trait for clockable components that can process samples
pub trait Clockable {
    /// Process a sample, returning either the provided sample or a default value
    fn clock(&mut self, sample: Option<i16>) -> i16 {
        sample.unwrap_or_default()
    }
}

/// Number of voices available in the synthesizer
pub const AMOUNT_OF_VOICES: usize = 8;
/// Number of output channels (stereo)
pub const AMOUNT_OF_OUTPUT_CHANNELS: usize = 2;

/// Maximum cutoff deviation each side of the patch cutoff at 100% filter LFO amount.
const FILTER_LFO_FULL_DEPTH: i16 = 10_000;

/// Main synthesizer struct that handles audio generation
pub struct Synth {
    sample_rate: u16,
    noise_gate_config: crate::effects::noise_gate::NoiseGateConfiguration,
    input_gate: crate::effects::noise_gate::NoiseGate,
    synth_gate: crate::effects::noise_gate::NoiseGate,
    /// Array of waveform oscillators for generating sounds
    voices: [waveform_oscillator::WaveformOscillator; AMOUNT_OF_VOICES],
    /// Sample players; `Some` only while the active patch uses a sample source.
    sample_voices: Option<[SampleVoice; AMOUNT_OF_VOICES]>,
    samples: Arc<BoxedSamples>,
    source: SoundSource,
    /// Oscillator settings retained while odd voices act as FM modulators.
    non_fm_voices: [waveform_oscillator::WaveformOscillatorConfig; AMOUNT_OF_VOICES],
    /// Per-voice velocity tracking to prevent release cutoffs
    voice_velocities: [u8; AMOUNT_OF_VOICES],
    voice_pitch_valid: [bool; AMOUNT_OF_VOICES],
    /// Cutoff computed from the routed LFO, if any, for the latest sample.
    pub(crate) lfo_filter_cutoff: Option<u16>,
    /// Selects which filter the controls edit; both filters can remain enabled.
    pub(crate) external_filter: bool,
    pub(crate) internal_filter_config: FilterConfig,
    pub(crate) external_filter_config: FilterConfig,

    fm_config: FmConfiguration,
    /// Array of envelope generators for shaping sound
    envelops: [envelope::EnvelopeGenerator; AMOUNT_OF_VOICES],
    /// Array of Low-Frequency Oscillators for modulation
    lfo: [waveform_oscillator::WaveformOscillator; AMOUNT_OF_VOICES / 2],

    /// Audio routing system
    router: Router,
    /// Filter effect for sound shaping
    filter: Filter,
    /// Overdrive effect for distortion
    overdrive: Overdrive,
    /// Bitcrunch effect for digital degradation
    bitcrunch: Bitcrunch,

    /// Delay effect
    delay: Delay,
    /// Flanger effect
    flanger: Flanger,
    /// Mixer for combining audio signals
    mixer: Mixer,
    digital_gain: u16,
    /// Array tracking active notes
    active_note: [u8; AMOUNT_OF_VOICES],
    /// Current operating mode of the synthesizer
    mode: SynthMode,
    /// Reference to all the patches on the heap
    patches: Arc<BoxedPatches>,
    waveform_count: usize,
    waveforms: Arc<BoxedWaveforms>,
    non_fm_waveform_banks: [u8; AMOUNT_OF_VOICES],
    fm_carrier_waveform_bank: u8,
    fm_modulator_waveform_bank: u8,
    patch_name: alloc::string::String,
}

fn lfo_route(value: i8) -> Option<usize> {
    usize::try_from(value)
        .ok()
        .filter(|index| *index < AMOUNT_OF_VOICES / 2)
}

///
/// Implementation of the LttL Weirdo Wavetable Synthesizer
///
impl Synth {
    /// Returns a control interface for changing live synthesizer parameters.
    ///
    /// This keeps note triggering and audio rendering separate from live
    /// parameter control at call sites.
    pub fn control(&mut self) -> control::SynthControl<'_> {
        control::SynthControl::new(self)
    }

    /// Set the number of internal filter coefficient cache entries.
    ///
    /// The default is zero (disabled). This may allocate and must not be
    /// called from an audio callback. An allocation failure leaves the
    /// existing cache unchanged.
    pub fn set_filter_cache_capacity(
        &mut self,
        capacity: usize,
    ) -> Result<(), alloc::collections::TryReserveError> {
        self.filter.set_coefficient_cache_capacity(capacity)
    }

    /// Return the number of internal filter coefficient cache entries.
    pub fn filter_cache_capacity(&self) -> usize {
        self.filter.coefficient_cache_capacity()
    }

    /// Creates a synthesizer for oscillator patches.
    ///
    /// # Panics
    /// Panics if the patch cannot be played without samples; use
    /// [`Synth::with_samples`] for sample patches or to handle errors.
    pub fn new(
        sample_rate: u16,
        patch_selected: u8,
        patches: alloc::sync::Arc<BoxedPatches>,
        waveforms: alloc::sync::Arc<BoxedWaveforms>,
    ) -> Self {
        Self::with_samples(
            sample_rate,
            patch_selected,
            patches,
            waveforms,
            Arc::new(BoxedSamples::new()),
        )
        .expect("patch needs samples; use Synth::with_samples")
    }

    /// Creates a synthesizer that can play oscillator and sample patches.
    ///
    /// # Arguments
    /// * `sample_rate` - The sample rate of the synthesizer, in Hz.
    /// * `patch_selected` - Index of the patch to start with.
    /// * `patches` - Shared patch bank, which may mix both source kinds.
    /// * `waveforms` - Shared waveforms for oscillators and LFOs.
    /// * `samples` - Shared PCM samples for sample patches.
    ///
    /// # Errors
    /// Returns an error if the patch does not exist or cannot be played.
    pub fn with_samples(
        sample_rate: u16,
        patch_selected: u8,
        patches: alloc::sync::Arc<BoxedPatches>,
        waveforms: alloc::sync::Arc<BoxedWaveforms>,
        samples: alloc::sync::Arc<BoxedSamples>,
    ) -> Result<Self, PatchError> {
        let patch = patches
            .data
            .get(patch_selected as usize)
            .ok_or(PatchError::UnknownPatch(patch_selected))?
            .data
            .as_ref();
        patch.validate(&samples, &waveforms)?;
        let sample_voices = Self::init_sample_voices(patch.source, &samples)?;
        let (internal_filter, external_filter_config) = patch.filter_configs();
        let mut synth = Self {
            patch_name: patch.name.clone(),
            sample_rate,
            noise_gate_config: patch.noise_gate,
            input_gate: crate::effects::noise_gate::NoiseGate::new(sample_rate),
            synth_gate: crate::effects::noise_gate::NoiseGate::new(sample_rate),
            voices: Synth::init_voices(sample_rate, patch, Arc::clone(&waveforms)),
            sample_voices,
            samples,
            source: patch.source,
            non_fm_voices: patch.voices,
            fm_config: patch.fm_config,
            envelops: Synth::init_envs(sample_rate, patch),
            lfo: Synth::init_lfos(sample_rate, patch, Arc::clone(&waveforms)),
            filter: Filter::new(internal_filter),
            mixer: Mixer::new(patch.mixer_config),
            digital_gain: patch.digital_gain,
            overdrive: Overdrive::new(patch.overdrive_config),
            bitcrunch: Bitcrunch::new(patch.bitcrunch_config),
            delay: Delay::new(patch.delay_config, sample_rate),
            flanger: Flanger::new(patch.flanger_config, sample_rate),
            router: Router::new(patch.routering_config, patch.lfo_to_filter_amount),
            active_note: [0; AMOUNT_OF_VOICES],
            voice_velocities: [0; AMOUNT_OF_VOICES],
            voice_pitch_valid: [true; AMOUNT_OF_VOICES],
            lfo_filter_cutoff: None,
            external_filter: patch.external_filter,
            internal_filter_config: internal_filter,
            external_filter_config,
            mode: if patch.fm_config.enabled {
                SynthMode::QuadPoly
            } else {
                patch.synth_config.mode
            },
            non_fm_waveform_banks: patch.waveform_banks.voices,
            fm_carrier_waveform_bank: patch.waveform_banks.fm_carrier,
            fm_modulator_waveform_bank: patch.waveform_banks.fm_modulator,
            patches,
            waveform_count: waveforms.len(),
            waveforms,
        };
        if !synth.fm_config.enabled {
            synth.control().split_envelope_routes();
        }
        Ok(synth)
    }

    /// Builds sample players for a sample source; oscillator sources have none.
    fn init_sample_voices(
        source: SoundSource,
        samples: &Arc<BoxedSamples>,
    ) -> Result<Option<[SampleVoice; AMOUNT_OF_VOICES]>, PatchError> {
        match source {
            SoundSource::Oscillators => Ok(None),
            SoundSource::Samples(config) => {
                array_init::try_array_init(|_| SampleVoice::new(config, Arc::clone(samples)))
                    .map(Some)
                    .map_err(PatchError::from)
            }
        }
    }

    /// Initialize envelope generators with given parameters
    fn init_envs(
        sample_rate: u16,
        patch: &Patch,
    ) -> [envelope::EnvelopeGenerator; AMOUNT_OF_VOICES] {
        let envelops: [envelope::EnvelopeGenerator; AMOUNT_OF_VOICES] =
            array_init::array_init(|i: usize| {
                let mut envelope = envelope::EnvelopeGenerator::new(patch.envelops[i], sample_rate);
                envelope.reversed = patch.reversed_envelopes & (1 << i) != 0;
                if patch.logarithmic_envelopes & (1 << i) != 0 {
                    envelope.set_curve(envelope::EnvelopeCurve::Logarithmic);
                }
                envelope
            });
        envelops
    }

    /// Initialize waveform oscillators with given parameters
    fn init_voices(
        sample_rate: u16,
        patch: &Patch,
        waveforms: Arc<BoxedWaveforms>,
    ) -> [waveform_oscillator::WaveformOscillator; AMOUNT_OF_VOICES] {
        let voices: [waveform_oscillator::WaveformOscillator; AMOUNT_OF_VOICES] =
            array_init::array_init(|i: usize| {
                let config = if patch.fm_config.enabled {
                    if i % 2 == 1 {
                        Self::fm_modulator_config(patch.fm_config)
                    } else {
                        Self::fm_carrier_config(patch.fm_config, patch.voices[i])
                    }
                } else {
                    patch.voices[i]
                };
                let mut voice = waveform_oscillator::WaveformOscillator::new_with_seed(
                    config,
                    sample_rate,
                    Arc::clone(&waveforms),
                    23702372039u64.wrapping_add(i as u64),
                );
                let bank = if patch.fm_config.enabled {
                    if i % 2 == 1 {
                        patch.waveform_banks.fm_modulator
                    } else {
                        patch.waveform_banks.fm_carrier
                    }
                } else {
                    patch.waveform_banks.voices[i]
                };
                voice.set_waveform_bank(bank);
                voice
            });
        voices
    }

    fn fm_carrier_config(
        config: FmConfiguration,
        mut carrier: waveform_oscillator::WaveformOscillatorConfig,
    ) -> waveform_oscillator::WaveformOscillatorConfig {
        carrier.soundbank_index = config.carrier_waveform;
        carrier
    }

    fn fm_modulator_config(
        config: FmConfiguration,
    ) -> waveform_oscillator::WaveformOscillatorConfig {
        waveform_oscillator::WaveformOscillatorConfig {
            soundbank_index: config.modulator_waveform,
            glide: false,
            glide_rate: 0,
            detune: 0,
            freq_detune: 0,
            grains: false,
            grains_seq: [0; 8],
            noise: noise::NoiseKind::None,
        }
    }

    fn voices_per_note(&self) -> usize {
        if self.fm_config.enabled {
            2
        } else {
            self.mode.voices_per_note()
        }
    }

    fn max_active_notes(&self) -> usize {
        if self.fm_config.enabled {
            self.mode.max_active_notes().min(AMOUNT_OF_VOICES / 2)
        } else {
            self.mode.max_active_notes()
        }
    }

    /// Initialize Low-Frequency Oscillators with given parameters
    fn init_lfos(
        sample_rate: u16,
        patch: &Patch,
        wavetables: Arc<BoxedWaveforms>,
    ) -> [waveform_oscillator::WaveformOscillator; AMOUNT_OF_VOICES / 2] {
        let voices: [waveform_oscillator::WaveformOscillator; AMOUNT_OF_VOICES / 2] =
            array_init::array_init(|i: usize| {
                let mut lfo = waveform_oscillator::WaveformOscillator::new_lfo(
                    patch.lfos[i],
                    sample_rate,
                    Arc::clone(&wavetables),
                );
                lfo.set_waveform_bank(patch.waveform_banks.lfos[i]);
                lfo
            });
        voices
    }

    /// Replaces the shared sample set, for loading samples on demand.
    ///
    /// Active sample players keep playing their previous samples until
    /// [`Synth::load_patch`] rebuilds them from the new set.
    pub fn set_samples(&mut self, samples: Arc<BoxedSamples>) {
        self.samples = samples;
    }

    ///
    /// Loads a synth patch into the LttL Weirdo Wavetable Synthesizer engine, configuring all necessary components.
    ///
    /// # Arguments
    /// * `patch_selected` - Index of the patch in the patch bank.
    ///
    /// Switching to or from a sample patch stops all active notes. A patch
    /// that does not exist or cannot be played leaves the synth unchanged.
    pub fn load_patch(&mut self, patch_selected: u8) -> Result<(), PatchError> {
        let patches = Arc::clone(&self.patches);
        let patch = patches
            .data
            .get(patch_selected as usize)
            .ok_or(PatchError::UnknownPatch(patch_selected))?
            .data
            .as_ref();
        patch.validate(&self.samples, &self.waveforms)?;
        let sample_voices = Self::init_sample_voices(patch.source, &self.samples)?;
        if self.sample_voices.is_some() || sample_voices.is_some() {
            self.all_note_off();
        }
        self.sample_voices = sample_voices;
        self.source = patch.source;
        self.patch_name = patch.name.clone();
        self.mode = if patch.fm_config.enabled {
            SynthMode::QuadPoly
        } else {
            patch.synth_config.mode
        };
        self.fm_config = patch.fm_config;
        self.non_fm_voices = patch.voices;
        self.non_fm_waveform_banks = patch.waveform_banks.voices;
        self.fm_carrier_waveform_bank = patch.waveform_banks.fm_carrier;
        self.fm_modulator_waveform_bank = patch.waveform_banks.fm_modulator;
        self.external_filter = patch.external_filter;
        self.digital_gain = patch.digital_gain;
        self.noise_gate_config = patch.noise_gate;
        self.input_gate.reset();
        self.synth_gate.reset();
        self.lfo_filter_cutoff = None;
        let (internal_filter, external_filter) = patch.filter_configs();
        self.internal_filter_config = internal_filter;
        self.external_filter_config = external_filter;

        for i in 0..self.voices.len() {
            let config = if patch.fm_config.enabled {
                if i % 2 == 1 {
                    Self::fm_modulator_config(patch.fm_config)
                } else {
                    Self::fm_carrier_config(patch.fm_config, patch.voices[i])
                }
            } else {
                patch.voices[i]
            };
            self.voices[i].reload(config);
            self.voices[i].set_waveform_bank(if patch.fm_config.enabled {
                if i % 2 == 1 {
                    patch.waveform_banks.fm_modulator
                } else {
                    patch.waveform_banks.fm_carrier
                }
            } else {
                patch.waveform_banks.voices[i]
            });
            self.envelops[i].reload(patch.envelops[i]);
            self.envelops[i].reversed = patch.reversed_envelopes & (1 << i) != 0;
            self.envelops[i].set_curve(if patch.logarithmic_envelopes & (1 << i) != 0 {
                envelope::EnvelopeCurve::Logarithmic
            } else {
                envelope::EnvelopeCurve::Linear
            });
        }
        for i in 0..self.lfo.len() {
            self.lfo[i].reload_lfo(patch.lfos[i]);
            self.lfo[i].set_waveform_bank(patch.waveform_banks.lfos[i]);
        }

        self.router.reload(patch.routering_config);
        self.router.lfo_filter_amount = patch.lfo_to_filter_amount;

        //effects
        self.filter.reload(internal_filter);
        self.overdrive.reload(patch.overdrive_config);
        self.delay.reload(patch.delay_config, self.sample_rate);
        self.flanger.reload(patch.flanger_config, self.sample_rate);
        self.bitcrunch.reload(patch.bitcrunch_config);

        //mix
        self.mixer.reload(patch.mixer_config);
        if !self.fm_config.enabled {
            self.control().split_envelope_routes();
        }
        self.voice_pitch_valid.fill(true);
        self.retune_active_voices(control::VoiceGroup::All);
        Ok(())
    }

    pub fn all_note_off(&mut self) {
        self.active_note = [0; AMOUNT_OF_VOICES];
        self.voice_velocities = [0; AMOUNT_OF_VOICES];
        for envelope in &mut self.envelops {
            envelope.reset();
        }
        if let Some(voices) = self.sample_voices.as_mut() {
            voices.iter_mut().for_each(SampleVoice::stop);
        }
    }

    /// Generates a stereo audio sample by processing all voices and applying effects.
    ///
    /// This function should be called every time an audio device requests a new
    /// sample.
    ///
    /// # Returns
    /// An array containing the left and right channel samples.
    fn clock(&mut self) -> [i16; 2] {
        self.clock_with_input(0)
    }

    fn clock_with_input(&mut self, input: i16) -> [i16; 2] {
        let mut voice_outputs = [0; AMOUNT_OF_VOICES];
        let mut envelope_outputs = [0; AMOUNT_OF_VOICES];
        let mut lfo_outputs = [0; AMOUNT_OF_VOICES / 2];

        self.render_voices(&mut voice_outputs);
        self.render_envelopes(&mut envelope_outputs);
        self.render_lfos(&mut lfo_outputs);
        self.apply_voice_lfo(&mut voice_outputs, &lfo_outputs);

        let voice = self.mix_voices(&voice_outputs, &envelope_outputs);
        let voice = self.synth_gate.process(
            [voice, voice],
            self.noise_gate_config.synth_enabled,
            self.noise_gate_config.threshold_db,
        )[0];
        let mono_sound = voice.saturating_add(input);
        self.apply_filter_lfo(&lfo_outputs);
        let mono_sound = self.apply_effects(mono_sound);
        self.pan(mono_sound, &lfo_outputs)
    }

    /// Renders one sample from each oscillator or sample voice.
    fn render_voices(&mut self, output: &mut [i16; AMOUNT_OF_VOICES]) {
        if let Some(sample_voices) = self.sample_voices.as_mut() {
            for (slot, voice) in output.iter_mut().zip(sample_voices.iter_mut()) {
                *slot = voice.clock(None);
            }
        } else if self.fm_config.enabled {
            // FM uses adjacent oscillator slots as carrier/modulator pairs.
            for carrier_index in (0..AMOUNT_OF_VOICES).step_by(2) {
                let modulator = self.voices[carrier_index + 1].clock(None) as i64;
                let offset = (modulator * self.fm_config.modulation_depth_hz as i64 * 5
                    / i16::MAX as i64) as i32;
                output[carrier_index] =
                    self.voices[carrier_index].clock_with_frequency_offset(offset);
                output[carrier_index + 1] = 0;
            }
        } else {
            for (slot, voice) in output.iter_mut().zip(self.voices.iter_mut()) {
                *slot = voice.clock(None);
            }
        }
    }

    /// Advances all envelope generators for one sample.
    fn render_envelopes(&mut self, output: &mut [u32; AMOUNT_OF_VOICES]) {
        for (envelope, slot) in self.envelops.iter_mut().zip(output.iter_mut()) {
            *slot = envelope.clock_fixed();
        }
    }

    /// Advances all LFOs and converts their bipolar output to 0..=100.
    fn render_lfos(&mut self, output: &mut [i16; AMOUNT_OF_VOICES / 2]) {
        for (lfo, slot) in self.lfo.iter_mut().zip(output.iter_mut()) {
            let lfo_output = lfo.clock(None) as i32;
            let lfo_percentage = ((lfo_output + i16::MAX as i32) as u32 * 100) / u16::MAX as u32;
            *slot = lfo_percentage as i16;
        }
    }

    /// Applies routed voice LFOs before envelopes and mixer gain.
    fn apply_voice_lfo(
        &self,
        voices: &mut [i16; AMOUNT_OF_VOICES],
        lfos: &[i16; AMOUNT_OF_VOICES / 2],
    ) {
        for (i, voice_output) in voices.iter_mut().enumerate() {
            if self.fm_config.enabled && i % 2 == 1 {
                continue;
            }
            if let Some(lfo_index) = lfo_route(self.router.config.lfo_to_voice[i]) {
                *voice_output = math::percentage(*voice_output, lfos[lfo_index]);
            }
        }
    }

    /// Applies envelopes, velocity, pitch validity and mixer gain to each voice.
    fn mix_voices(
        &self,
        voices: &[i16; AMOUNT_OF_VOICES],
        envelopes: &[u32; AMOUNT_OF_VOICES],
    ) -> i16 {
        let mut voice_mix = 0_i32;
        for (i, &voice_output) in voices.iter().enumerate() {
            if self.fm_config.enabled && i % 2 == 1 {
                continue;
            }
            let envelope_index = if self.fm_config.enabled {
                i
            } else {
                usize::from(self.router.config.voices_to_envelop[i])
            };
            let mut output = math::envelope_level(voice_output, envelopes[envelope_index]);
            output = math::percentage(output, self.voice_velocities[i] as i16);
            if !self.voice_pitch_valid[i] {
                output = 0;
            }
            output = self.mixer.apply_voice_gain(
                output,
                self.mixer.config.gain_voices[if self.fm_config.enabled { 0 } else { i }],
            );
            voice_mix += output as i32;
        }
        voice_mix.clamp(i16::MIN as i32, i16::MAX as i32) as i16
    }

    /// Routes the LFO cutoff to the internal filter for the current sample.
    fn apply_filter_lfo(&mut self, lfos: &[i16; AMOUNT_OF_VOICES / 2]) {
        if self.sample_voices.is_none() {
            if let Some(lfo_index) = lfo_route(self.router.config.lfo_to_freq) {
                self.voices[0]
                    .manipulate_freq(lfos[lfo_index] as u8, self.router.config.lfo_to_freq_amount);
            }
        }
        self.lfo_filter_cutoff = None;
        let filter_lfo =
            if self.internal_filter_config.enabled || self.external_filter_config.enabled {
                lfo_route(self.router.config.lfo_to_filter)
            } else {
                None
            };
        if let Some(lfo_index) = filter_lfo {
            let base = if self.internal_filter_config.enabled {
                self.internal_filter_config.cutoff_frequency
            } else {
                self.external_filter_config.cutoff_frequency
            };
            let depth = math::percentage(
                FILTER_LFO_FULL_DEPTH,
                i16::from(self.router.lfo_filter_amount),
            );
            // LFO output is 0..=100; map it to -100..=100 so the cutoff sweeps
            // symmetrically around the configured cutoff.
            let offset = lfos[lfo_index] * 2 - 100;
            let lfo_filter = (i32::from(base) + i32::from(math::percentage(depth, offset)))
                .clamp(0, i32::from(u16::MAX)) as u16;
            self.lfo_filter_cutoff = Some(lfo_filter);
            if self.internal_filter_config.enabled {
                self.filter.set_cutoff(lfo_filter);
            }
        } else {
            self.filter
                .set_cutoff(self.internal_filter_config.cutoff_frequency);
        }
    }

    /// Runs the mono signal through the effect chain and output gain.
    fn apply_effects(&mut self, mono_sound: i16) -> i16 {
        let mut output = self.overdrive.clock(mono_sound);
        output = self.bitcrunch.clock(output);
        output = self.delay.clock(output);
        output = self.flanger.clock(output);
        output = self.filter.clock(output);
        output = Mixer::apply_output_gain(output, self.mixer.config.gain_main as u16);
        Mixer::apply_output_gain(output, self.digital_gain)
    }

    /// Converts the mono signal to stereo and applies panning modulation.
    fn pan(&self, mono_sound: i16, lfos: &[i16; AMOUNT_OF_VOICES / 2]) -> [i16; 2] {
        let mut pan_percentage = self.mixer.config.balance;
        if let Some(lfo_index) = lfo_route(self.router.config.lfo_to_balance) {
            pan_percentage = (lfos[lfo_index] * 2 - 100) as i8;
        }
        let left_percentage = (100 - pan_percentage.max(0)).min(100);
        let right_percentage = (100 + pan_percentage.min(0)).max(0);

        [
            math::percentage(mono_sound, left_percentage as i16),
            math::percentage(mono_sound, right_percentage as i16),
        ]
    }

    /// Play a specific note on the synthesizer
    ///
    /// # Arguments
    /// * `note` - The MIDI note number (0-108)
    /// * `velocity` - The velocity of the note (0-127)
    pub fn note_on(&mut self, note: u8, velocity: u8) {
        // Cap note range between C0 and C8
        if self.range_safeguard(note) {
            return;
        };

        let voices_per_note = self.voices_per_note();
        let Some(id) = self.add_note(note) else {
            return;
        };
        // Calculate normalized velocity once (0-100%)
        let norm_velocity = (velocity as u32 * 1_000 / 1_270) as u8;

        if self.fm_config.enabled {
            for i in (0..voices_per_note).step_by(2) {
                let carrier_index = id * voices_per_note + i;
                let modulator_index = carrier_index + 1;

                self.voice_velocities[carrier_index] = norm_velocity;
                self.voice_velocities[modulator_index] = 0; // Modulators don't carry amplitude

                self.tune_voice(carrier_index, note, false);

                self.envelops[carrier_index].open_gate();
            }
        } else {
            for i in 0..voices_per_note {
                let voice_index = id * voices_per_note + i;
                let env_index = self.router.config.voices_to_envelop[voice_index] as usize;

                self.voice_velocities[voice_index] = norm_velocity;

                if self.sample_voices.is_some() {
                    self.start_sample_voice(voice_index, note);
                } else {
                    self.tune_voice(voice_index, note, false);
                }
                self.envelops[env_index].open_gate();
            }
        }
    }

    /// Restarts one sample player on `note`; notes it cannot play stay silent.
    fn start_sample_voice(&mut self, voice_index: usize, note: u8) {
        let (SoundSource::Samples(config), Some(voices)) =
            (self.source, self.sample_voices.as_mut())
        else {
            return;
        };
        let voice = &mut voices[voice_index];
        let playable = voice.reload(config).is_ok() && voice.set_note(note);
        if playable {
            voice.open_gate();
        }
        self.voice_pitch_valid[voice_index] = playable;
    }

    fn tuned_frequency(&self, voice_index: usize, note: u8) -> Option<u16> {
        let config = self.voices[voice_index].config;
        let index = i16::from(note) + i16::from(config.detune);
        let index = usize::try_from(index).ok()?;
        let base = i32::from(*MIDI2FREQ.get(index)?);
        let frequency =
            base + i32::from(config.freq_detune) * i32::from(waveform_oscillator::FREQUENCY_SCALE);
        u16::try_from(frequency)
            .ok()
            .filter(|frequency| *frequency != 0)
    }

    fn tune_voice(&mut self, voice_index: usize, note: u8, immediate: bool) {
        let Some(frequency) = self.tuned_frequency(voice_index, note) else {
            self.voice_pitch_valid[voice_index] = false;
            return;
        };
        self.voice_pitch_valid[voice_index] = true;
        if immediate {
            self.voices[voice_index].set_frequency_immediate(frequency);
        } else {
            self.voices[voice_index].change_freq(frequency);
        }
        if self.fm_config.enabled {
            let modulator_frequency = (u32::from(frequency)
                * u32::from(self.fm_config.modulator_ratio.max(1)))
            .min(u32::from(u16::MAX)) as u16;
            if immediate {
                self.voices[voice_index + 1].set_frequency_immediate(modulator_frequency);
            } else {
                self.voices[voice_index + 1].change_freq(modulator_frequency);
            }
        }
    }

    fn retune_active_voices(&mut self, group: control::VoiceGroup) {
        if self.sample_voices.is_some() {
            return;
        }
        let voices_per_note = self.voices_per_note();
        let stride = if self.fm_config.enabled { 2 } else { 1 };
        for note_index in 0..self.max_active_notes() {
            let note = self.active_note[note_index];
            if note != 0 {
                for offset in (0..voices_per_note).step_by(stride) {
                    let index = note_index * voices_per_note + offset;
                    if group.contains(index) {
                        self.tune_voice(index, note, true);
                    }
                }
            }
        }
    }

    pub fn note_off(&mut self, note: u8) {
        let voices_per_note = self.voices_per_note();
        let Some(id) = self.remove_note(note) else {
            return;
        };
        if self.fm_config.enabled {
            for i in (0..voices_per_note).step_by(2) {
                let carrier_index = id * voices_per_note + i;
                self.envelops[carrier_index].close_gate();
            }
        } else {
            for i in 0..voices_per_note {
                let voice_index = id * voices_per_note + i;
                let env_index = self.router.config.voices_to_envelop[voice_index] as usize;
                self.envelops[env_index].close_gate();
            }
        }
    }

    /// Add a note to the active notes list.
    ///
    /// Returns its slot, or `None` when all slots are in use.
    fn add_note(&mut self, note: u8) -> Option<usize> {
        let amount_of_notes = self.max_active_notes();
        if let Some(position) = self.active_note.iter().position(|n| n == &note) {
            return Some(position);
        }
        match self.active_note.iter().position(|n| n == &0) {
            Some(position) if position < amount_of_notes => {
                self.active_note[position] = note;
                Some(position)
            }
            _ => None,
        }
    }

    /// Remove a note from the active notes list.
    ///
    /// Returns the slot it occupied, or `None` when it was not playing.
    fn remove_note(&mut self, note: u8) -> Option<usize> {
        let position = self.active_note.iter().position(|n| n == &note)?;
        self.active_note[position] = 0;
        Some(position)
    }

    ///
    /// Returns a 16-bit sample value representing the synthesized audio signal.
    /// This function should be called every time an audio device requests a new sample, and it will compute the correct sample at the current time based on the internal state of the synthesizer and the desired sample rate.
    /// You need to compensate the delta time yourself.
    ///
    pub fn clock_and_output(&mut self) -> [i16; 2] {
        self.clock()
    }

    /// Gate the stereo input before either dry mixing or shared effects.
    pub fn gate_input(&mut self, input: [i16; 2]) -> [i16; 2] {
        self.input_gate.process(
            input,
            self.noise_gate_config.input_enabled,
            self.noise_gate_config.threshold_db,
        )
    }

    /// Reset input detector state after the input stream changes.
    pub fn reset_input_gate(&mut self) {
        self.input_gate.reset();
    }

    /// Generates one stereo sample, mixing a mono input before the synth effects.
    ///
    /// The input shares the synth's effects, output gain and panning. The sum of
    /// the input and voices saturates to the 16-bit sample range before effects.
    pub fn clock_and_output_with_input(&mut self, input: i16) -> [i16; 2] {
        self.clock_with_input(input)
    }

    /// Check if the note is within the valid range (C0 to C8)
    /// Returns true if the note is outside the valid range
    fn range_safeguard(&mut self, note: u8) -> bool {
        !(24..=108).contains(&note)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        data::{
            patches::{BoxedPatch, BoxedPatches},
            waveforms::{BoxedWaveform, BoxedWaveforms},
        },
        patch::{Patch, SynthMode},
        Arc, Synth,
    };

    fn lfo_cutoff_range(synth: &mut Synth, samples: usize) -> (u16, u16) {
        let mut min = u16::MAX;
        let mut max = 0;
        for _ in 0..samples {
            synth.clock();
            let cutoff = synth.lfo_filter_cutoff.unwrap();
            min = min.min(cutoff);
            max = max.max(cutoff);
        }
        (min, max)
    }

    fn tuning_synth(fm: bool) -> Synth {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.synth_config.mode = SynthMode::QuadPoly;
        patch.fm_config.enabled = fm;
        patch.fm_config.modulator_ratio = 2;
        patch.filter_config.enabled = false;
        patch.overdrive_config.enabled = false;
        patch.bitcrunch_config.enabled = false;
        patch.delay_config.enabled = false;
        patch.flanger_config.enabled = false;
        patch.routering_config.lfo_to_voice = [-1; 8];
        patch.routering_config.lfo_to_freq = -1;
        patch.routering_config.lfo_to_balance = -1;
        patch.mixer_config.gain_main = 100;
        patch.mixer_config.gain_voices = [100, 0, 100, 0, 100, 0, 100, 0];
        for voice in &mut patch.voices {
            voice.soundbank_index = 0;
            voice.glide = false;
            voice.detune = 0;
            voice.freq_detune = 0;
            voice.grains = false;
            voice.noise = super::noise::NoiseKind::None;
        }
        for lfo in &mut patch.lfos {
            lfo.soundbank_index = 0;
            lfo.time = 0;
        }
        for envelope in &mut patch.envelops {
            envelope.attack_time = 0;
            envelope.decay_time = 0;
            envelope.sustain_level = 100;
        }
        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        waveforms.add(BoxedWaveform::new(include_bytes!(
            "../examples/soundbank/synth/waveforms/src/000_sample.raw"
        )));
        Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms))
    }

    #[test]
    fn external_input_runs_through_overdrive_and_delay() {
        let mut dry = tuning_synth(false);
        let mut wet = tuning_synth(false);
        wet.control().toggle_overdrive();
        let mut delay = wet.delay.config;
        delay.enabled = true;
        delay.delay_time = 1;
        delay.mix_percentage = 100;
        delay.feedback = false;
        wet.delay.reload(delay, wet.sample_rate);

        let dry_sample = dry.clock_and_output_with_input(10_000);
        let wet_sample = wet.clock_and_output_with_input(10_000);
        assert_ne!(dry_sample, [0, 0]);
        assert!(wet_sample[0].abs() < dry_sample[0].abs());
        let mut heard_echo = false;
        for _ in 0..50 {
            assert_eq!(dry.clock_and_output_with_input(0), [0, 0]);
            heard_echo |= wet.clock_and_output_with_input(0) != [0, 0];
        }
        assert!(heard_echo);
    }

    #[test]
    fn zero_input_preserves_original_synth_output() {
        let mut original = tuning_synth(false);
        let mut with_input = tuning_synth(false);
        original.note_on(60, 127);
        with_input.note_on(60, 127);
        for _ in 0..1000 {
            assert_eq!(
                original.clock_and_output(),
                with_input.clock_and_output_with_input(0)
            );
        }
    }

    #[test]
    fn filter_cache_capacity_is_configurable_and_survives_patch_reload() {
        let mut synth = tuning_synth(false);
        assert_eq!(synth.filter_cache_capacity(), 0);
        synth.set_filter_cache_capacity(128).unwrap();
        synth.load_patch(0).unwrap();
        assert_eq!(synth.filter_cache_capacity(), 128);
        assert!(synth.set_filter_cache_capacity(usize::MAX).is_err());
        assert_eq!(synth.filter_cache_capacity(), 128);
        synth.set_filter_cache_capacity(0).unwrap();
        assert_eq!(synth.filter_cache_capacity(), 0);
    }

    #[test]
    fn digital_gain_boosts_filtered_output_and_is_saved_and_reloaded() {
        let mut reference = tuning_synth(false);
        let mut boosted = tuning_synth(false);
        for synth in [&mut reference, &mut boosted] {
            synth.control().toggle_filter();
            synth.control().change_main_volume(50);
            synth.note_on(60, 127);
        }
        boosted.control().set_digital_gain(300);
        let mut audible = false;
        let mut louder = false;
        for _ in 0..4000 {
            let original = reference.clock_and_output();
            let amplified = boosted.clock_and_output();
            for channel in 0..2 {
                let expected =
                    (original[channel] as i32 * 3).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                assert_eq!(amplified[channel], expected);
                audible |= original[channel] != 0;
                louder |= amplified[channel].unsigned_abs() > original[channel].unsigned_abs();
            }
        }
        assert!(audible && louder);

        let saved = boosted.control().get_current_patch();
        assert_eq!(saved.digital_gain, 300);
        assert!(boosted.control().replace_stored_patch(0, saved));
        boosted.control().set_digital_gain(0);
        assert_eq!(boosted.clock_and_output(), [0, 0]);
        boosted.load_patch(0).unwrap();
        assert_eq!(boosted.control().get_current_patch().digital_gain, 300);
    }

    #[test]
    fn cached_filter_matches_synth_audio_with_lfo_and_resonance_changes() {
        let mut reference = tuning_synth(false);
        let mut cached = tuning_synth(false);
        cached.set_filter_cache_capacity(128).unwrap();
        for synth in [&mut reference, &mut cached] {
            synth.control().toggle_filter();
            synth.control().change_lfo(0, 0, 1);
            synth.control().change_lfo_routing(0, -1, 0);
            synth.note_on(60, 127);
        }
        let mut previous_cutoff = None;
        let mut cutoff_changed = false;
        let mut audible = false;
        for index in 0..4000 {
            if index == 2000 {
                reference.control().adjust_filter_resonance(true);
                cached.control().adjust_filter_resonance(true);
            }
            let expected = reference.clock_and_output();
            let actual = cached.clock_and_output();
            assert_eq!(actual, expected, "sample {index}");
            audible |= expected != [0, 0];
            let cutoff = reference.control().lfo_filter_cutoff();
            cutoff_changed |= previous_cutoff.is_some() && cutoff != previous_cutoff;
            previous_cutoff = cutoff;
        }
        assert!(audible && cutoff_changed);
    }

    #[test]
    fn filter_lfo_amount_sweeps_symmetrically_around_patch_cutoff_and_is_saved() {
        // Arrange
        let mut synth = tuning_synth(false);
        synth.control().toggle_filter();
        synth.control().change_lfo(0, 0, 1);
        synth.control().set_lfo_routing(0, -1, 0, -1);
        synth.note_on(60, 127);
        assert_eq!(synth.control().lfo_filter_amount(), 100);
        let base_cutoff = synth.control().filter_config(false).cutoff_frequency;
        assert_eq!(base_cutoff, 5_000);

        // Act: full depth sweeps 10_000 each side of the patch cutoff.
        let (full_min, full_max) = lfo_cutoff_range(&mut synth, 4_000);

        // Assert
        assert!(full_min < base_cutoff, "full sweep minimum was {full_min}");
        assert!(full_max > base_cutoff, "full sweep maximum was {full_max}");
        assert!(full_min < 1_000, "full sweep minimum was {full_min}");
        assert!(full_max > 9_000, "full sweep maximum was {full_max}");

        // A lower amount narrows the symmetric sweep without moving its centre.
        synth.control().set_lfo_filter_amount(50);
        let (half_min, half_max) = lfo_cutoff_range(&mut synth, 4_000);
        assert!(half_min >= full_min, "half sweep minimum was {half_min}");
        assert!(half_max <= full_max, "half sweep maximum was {half_max}");
        assert!(
            half_max - half_min < full_max - full_min,
            "half sweep {} should be narrower than full sweep {}",
            half_max - half_min,
            full_max - full_min
        );

        // Zero depth holds the cutoff configured in the patch.
        synth.control().set_lfo_filter_amount(0);
        for _ in 0..4_000 {
            synth.clock();
            assert_eq!(synth.lfo_filter_cutoff, Some(base_cutoff));
        }

        // The centre follows later cutoff changes.
        synth.control().change_cutoff(10);
        synth.clock();
        assert_eq!(synth.lfo_filter_cutoff, Some(2_550));

        // Amounts above 100 clamp, and the amount is saved and reloaded.
        synth.control().set_lfo_filter_amount(u8::MAX);
        assert_eq!(synth.control().lfo_filter_amount(), 100);
        synth.control().set_lfo_filter_amount(42);
        assert_eq!(synth.control().lfo_filter_amount(), 42);
        let saved = synth.control().get_current_patch();
        assert_eq!(saved.lfo_to_filter_amount, 42);
        assert!(synth.control().replace_stored_patch(0, saved));
        synth.control().set_lfo_filter_amount(7);
        synth.load_patch(0).unwrap();
        assert_eq!(synth.control().lfo_filter_amount(), 42);
    }

    #[test]
    fn filter_lfo_amount_uses_the_external_cutoff_when_internal_filter_is_disabled() {
        // Arrange
        let mut synth = tuning_synth(false);
        synth.control().set_external_filter(true);
        synth.control().toggle_filter();
        synth.control().change_cutoff(10);
        synth.control().change_lfo(0, 0, 1);
        synth.control().set_lfo_filter_amount(0);
        synth.control().set_lfo_routing(0, -1, 0, -1);

        // Act
        synth.clock();
        let held = synth.control().lfo_filter_cutoff();
        synth.control().set_lfo_filter_amount(100);
        let (min, max) = lfo_cutoff_range(&mut synth, 4_000);

        // Assert
        assert_eq!(held, Some(2_550));
        assert!(min < 2_550, "sweep minimum was {min}");
        assert!(max > 2_550, "sweep maximum was {max}");
        assert!(max <= 12_550, "sweep maximum was {max}");
    }

    #[test]
    fn tuning_held_notes_is_grouped_silent_when_invalid_and_persisted() {
        use super::control::VoiceGroup;
        let mut synth = tuning_synth(false);
        synth.note_on(24, 127);
        assert!(synth.voice_pitch_valid[0]);
        synth
            .control()
            .set_voices_freq_detune(VoiceGroup::First, -128);
        assert!(!synth.voice_pitch_valid[0]);
        assert!(synth.voice_pitch_valid[1]);
        assert!((0..100).all(|_| synth.clock_and_output() == [0, 0]));
        synth.control().set_voices_freq_detune(VoiceGroup::First, 1);
        assert!(synth.voice_pitch_valid[0]);
        assert_eq!(synth.voices[0].test_target_frequency(), 169);
        assert!((0..1000).any(|_| synth.clock_and_output() != [0, 0]));
        synth
            .control()
            .set_voices_detune(VoiceGroup::First, i8::MIN);
        assert!(!synth.voice_pitch_valid[0]);
        synth.control().set_voices_detune(VoiceGroup::First, 12);
        assert!(synth.voice_pitch_valid[0]);
        assert_eq!(synth.voices[0].test_target_frequency(), 327 + 5);
        let saved = synth.control().get_current_patch();
        for (index, voice) in saved.voices.iter().enumerate() {
            assert_eq!(voice.detune, if index % 2 == 0 { 12 } else { 0 });
            assert_eq!(voice.freq_detune, if index % 2 == 0 { 1 } else { 0 });
        }
        let mut buffer = [0; 512];
        let bytes = postcard::to_slice(&saved, &mut buffer).unwrap();
        let restored: Patch = postcard::from_bytes(bytes).unwrap();
        assert!(synth.control().replace_stored_patch(0, restored));
        synth.note_off(24);
        synth.load_patch(0).unwrap();
        let loaded = synth.control().get_current_patch();
        assert_eq!(loaded.voices[0].detune, 12);
        assert_eq!(loaded.voices[0].freq_detune, 1);
        assert_eq!(loaded.voices[1].detune, 0);
    }

    #[test]
    fn tuning_boundaries_and_patch_load_handle_held_notes() {
        use super::control::VoiceGroup;
        let mut synth = tuning_synth(false);
        synth.note_on(24, 127);
        synth.control().set_voices_detune(VoiceGroup::First, -24);
        assert!(synth.voice_pitch_valid[0]);
        synth.control().set_voices_detune(VoiceGroup::First, -25);
        assert!(!synth.voice_pitch_valid[0]);
        synth.control().set_voices_detune(VoiceGroup::First, 102);
        assert_eq!(
            synth.voices[0].test_target_frequency(),
            super::MIDI2FREQ[126]
        );
        synth.control().set_voices_detune(VoiceGroup::First, 103);
        assert!(!synth.voice_pitch_valid[0]);
        synth.control().set_voices_detune(VoiceGroup::First, 0);
        synth
            .control()
            .set_voices_freq_detune(VoiceGroup::First, -32);
        assert_eq!(synth.voices[0].test_target_frequency(), 4);
        synth
            .control()
            .set_voices_freq_detune(VoiceGroup::First, -33);
        assert!(!synth.voice_pitch_valid[0]);

        let mut patch = synth.control().get_current_patch();
        patch.voices[0].detune = 12;
        patch.voices[0].freq_detune = 0;
        assert!(synth.control().replace_stored_patch(0, patch));
        synth.load_patch(0).unwrap();
        assert!(synth.voice_pitch_valid[0]);
        assert_eq!(
            synth.voices[0].test_target_frequency(),
            super::MIDI2FREQ[36]
        );
        synth.note_off(24);
    }

    #[test]
    fn tuning_extremes_and_fm_held_notes_are_safe() {
        use super::control::VoiceGroup;
        let mut synth = tuning_synth(true);
        synth.note_on(108, 127);
        synth.control().set_voices_detune(VoiceGroup::All, i8::MAX);
        assert!(!synth.voice_pitch_valid[0]);
        synth.control().adjust_fm_modulator_ratio(true);
        synth.control().set_voices_detune(VoiceGroup::All, 0);
        assert!(synth.voice_pitch_valid[0]);
        synth.control().set_voices_freq_detune(VoiceGroup::All, -1);
        let carrier = super::MIDI2FREQ[108] - 5;
        assert_eq!(synth.voices[0].test_target_frequency(), carrier);
        assert_eq!(
            synth.voices[1].test_target_frequency(),
            (u32::from(carrier) * 3).min(u32::from(u16::MAX)) as u16
        );
        assert_eq!(synth.voices[1].config.freq_detune, 0);
        synth.note_off(108);
        synth.control().set_voices_detune(VoiceGroup::All, i8::MIN);
        synth.note_on(24, 127);
        assert!(!synth.voice_pitch_valid[0]);
        synth.note_off(24);
    }

    #[test]
    fn disabled_filter_preserves_cutoff_without_disabling_frequency_modulation() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.synth_config.mode = SynthMode::OctoPoly;
        patch.fm_config.enabled = false;
        patch.filter_config.enabled = false;
        patch.filter_config.cutoff_frequency = 1234;
        patch.overdrive_config.enabled = false;
        patch.bitcrunch_config.enabled = false;
        patch.delay_config.enabled = false;
        patch.flanger_config.enabled = false;
        patch.mixer_config.gain_main = 100;
        patch.mixer_config.gain_voices = [100; 8];
        patch.routering_config.lfo_to_voice = [-1; 8];
        patch.routering_config.lfo_to_filter = 0;
        patch.routering_config.lfo_to_freq = 0;
        patch.routering_config.lfo_to_freq_amount = 300;
        patch.routering_config.lfo_to_balance = -1;
        for voice in &mut patch.voices {
            voice.soundbank_index = 0;
            voice.grains = false;
            voice.noise = super::noise::NoiseKind::None;
        }
        for lfo in &mut patch.lfos {
            lfo.soundbank_index = 0;
            lfo.time = 0;
        }
        patch.lfos[0].time = 1;
        for envelope in &mut patch.envelops {
            envelope.attack_time = 0;
            envelope.decay_time = 0;
            envelope.sustain_level = 100;
        }
        let mut waveforms = BoxedWaveforms::new();
        waveforms.add(BoxedWaveform::new(include_bytes!(
            "../examples/soundbank/synth/waveforms/src/000_sample.raw"
        )));
        let waveforms = Arc::new(waveforms);
        let make_synth = |patch| {
            let mut patches = BoxedPatches::new();
            patches.add(BoxedPatch::new(patch));
            Synth::new(44_100, 0, Arc::new(patches), Arc::clone(&waveforms))
        };
        let mut with_frequency_lfo = make_synth(patch.clone());
        patch.routering_config.lfo_to_freq = -1;
        let mut without_frequency_lfo = make_synth(patch);
        with_frequency_lfo.note_on(60, 127);
        without_frequency_lfo.note_on(60, 127);
        let mut frequency_modulated = false;
        for _ in 0..2000 {
            frequency_modulated |= with_frequency_lfo.clock() != without_frequency_lfo.clock();
        }
        assert!(frequency_modulated);
        assert_eq!(with_frequency_lfo.filter.config.cutoff_frequency, 1234);
        assert_eq!(with_frequency_lfo.router.config.lfo_to_filter, 0);

        with_frequency_lfo.control().toggle_filter();
        with_frequency_lfo.clock();
        let enabled_cutoff = with_frequency_lfo.filter.config.cutoff_frequency;
        assert_ne!(enabled_cutoff, 1234);
        with_frequency_lfo.control().toggle_filter();
        with_frequency_lfo.control().change_lfo(0, 0, 0);
        for _ in 0..100 {
            with_frequency_lfo.clock();
        }
        assert_eq!(with_frequency_lfo.filter.config.cutoff_frequency, 1234);
    }

    #[test]
    fn shared_filter_lfo_preserves_independent_base_settings() {
        let mut synth = tuning_synth(false);
        synth.control().set_external_filter(false);
        synth.control().toggle_filter();
        synth.control().change_cutoff(10);
        synth.control().set_external_filter(true);
        synth.control().toggle_filter();
        synth.control().change_cutoff(30);
        synth.control().set_lfo_routing(0, -1, 0, -1);
        synth.clock();
        let modulated = synth.control().lfo_filter_cutoff().unwrap();
        assert_eq!(synth.filter.config.cutoff_frequency, modulated);
        assert_eq!(synth.control().filter_config(false).cutoff_frequency, 2550);
        assert_eq!(synth.control().filter_config(true).cutoff_frequency, 7650);

        synth.control().toggle_filter();
        synth.clock();
        assert!(synth.control().lfo_filter_cutoff().is_some());
        synth.control().set_external_filter(false);
        synth.control().toggle_filter();
        synth.clock();
        assert!(synth.control().lfo_filter_cutoff().is_none());
        assert_eq!(synth.filter.config.cutoff_frequency, 2550);

        synth.control().set_external_filter(true);
        synth.control().toggle_filter();
        synth.clock();
        assert!(synth.control().lfo_filter_cutoff().is_some());
        assert_eq!(synth.filter.config.cutoff_frequency, 2550);
        synth.control().set_lfo_routing(-1, -1, 0, -1);
        synth.clock();
        assert!(synth.control().lfo_filter_cutoff().is_none());
        assert_eq!(synth.control().filter_config(true).cutoff_frequency, 7650);
    }

    #[test]
    fn fm_note_off_closes_the_released_notes_carrier_envelope() {
        let mut patch: Patch = serde_json::from_slice(include_bytes!(
            "../examples/soundbank/synth/patches/original/bass.json"
        ))
        .unwrap();
        patch.fm_config.enabled = true;
        patch.synth_config.mode = SynthMode::QuadPoly;
        patch.routering_config.voices_to_envelop = [0, 0, 0, 3, 4, 5, 6, 7];
        for envelope in &mut patch.envelops {
            envelope.attack_time = 0;
            envelope.decay_time = 0;
            envelope.release_time = 5;
            envelope.sustain_level = 100;
        }

        let mut patches = BoxedPatches::new();
        patches.add(BoxedPatch::new(patch));
        let mut waveforms = BoxedWaveforms::new();
        for _ in 0..55 {
            waveforms.add(BoxedWaveform::new(include_bytes!(
                "../examples/soundbank/synth/waveforms/src/000_sample.raw"
            )));
        }
        let mut synth = Synth::new(44_100, 0, Arc::new(patches), Arc::new(waveforms));

        synth.note_on(60, 127);
        synth.note_on(64, 127);
        for _ in 0..2 {
            for envelope in &mut synth.envelops {
                envelope.clock_fixed();
            }
        }

        synth.note_off(64);
        let mut released_level = 0;
        for _ in 0..=220 {
            released_level = synth.envelops[2].clock_fixed();
        }

        assert_eq!(released_level, 0);
        assert!(synth.envelops[0].clock_fixed() > 0);
    }
}
