extern crate alloc;
use alloc::{sync::Arc, vec::Vec};
use serde::{Deserialize, Serialize};

use crate::synth::{Clockable, data::frequencies::MIDI2FREQ};

const SAMPLE_POSITION_SCALE: u64 = 1 << 32;

/// Reasons a sample voice configuration cannot be played back.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SampleConfigError {
    /// The selected sample does not exist in the sample collection.
    MissingSample(u8),
    /// A sample must hold whole 16-bit frames and at least one of them.
    InvalidSampleLength(u8),
    /// The base key is outside the MIDI frequency table.
    InvalidBaseKey(u8),
    /// Looping samples need a loop end after the loop start, inside the sample.
    InvalidLoop,
    /// Drum mapping selects one-shot samples by note.
    DrumsMustBeOneShot,
}

/// Configuration for sample playback.
///
/// Samples are raw little-endian signed 16-bit mono PCM, played back as if
/// recorded at the synth's output sample rate.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct SampleVoiceConfig {
    /// Index of the sample in the sample collection.
    pub sample_id: u8,
    /// MIDI notes starting at [`DRUM_BASE_NOTE`] select samples instead of pitch.
    pub is_drums: bool,
    /// Frame where looping begins; the part before it plays once.
    pub loop_start: u32,
    /// Exclusive frame where looping ends.
    pub loop_end: u32,
    /// Play once instead of looping.
    pub one_shot: bool,
    /// MIDI note at which the sample plays at its original pitch.
    pub base_key: u8,
}

/// First MIDI note that selects a sample in drum mode.
pub const DRUM_BASE_NOTE: u8 = 36;

impl SampleVoiceConfig {
    /// Checks that the configuration can be played from `samples` without
    /// indexing outside the sample data.
    pub fn validate(&self, samples: &BoxedSamples) -> Result<(), SampleConfigError> {
        let sample = samples
            .get(self.sample_id)
            .ok_or(SampleConfigError::MissingSample(self.sample_id))?;
        if sample.data.len() < 2 || sample.data.len() % 2 != 0 {
            return Err(SampleConfigError::InvalidSampleLength(self.sample_id));
        }
        if MIDI2FREQ
            .get(self.base_key as usize)
            .is_none_or(|f| *f == 0)
        {
            return Err(SampleConfigError::InvalidBaseKey(self.base_key));
        }
        if self.one_shot {
            return Ok(());
        }
        if self.is_drums {
            return Err(SampleConfigError::DrumsMustBeOneShot);
        }
        let frames = (sample.data.len() / 2) as u64;
        let loop_end = if self.loop_end == 0 {
            self.loop_start
        } else {
            self.loop_end
        };
        if self.loop_start >= loop_end || u64::from(loop_end) > frames {
            return Err(SampleConfigError::InvalidLoop);
        }
        Ok(())
    }
}

// Holds multiple boxed audio samples.
#[derive(Clone)]
pub struct BoxedSamples {
    data: Vec<BoxedSample>,
}

impl Default for BoxedSamples {
    fn default() -> Self {
        Self::new()
    }
}

impl BoxedSamples {
    // Creates an empty sample collection with capacity for 10 samples.
    pub fn new() -> Self {
        Self {
            data: Vec::with_capacity(10),
        }
    }

    // Adds a sample to the collection.
    pub fn add(&mut self, sample: BoxedSample) {
        self.data.push(sample);
    }

    /// Inserts a sample at an explicit index, retaining empty slots.
    pub fn insert(&mut self, index: u8, sample: BoxedSample) -> bool {
        let index = usize::from(index);
        if sample.data.is_empty() {
            return false;
        }
        if index >= self.data.len() {
            self.data
                .resize_with(index + 1, || BoxedSample::new(Vec::new()));
        }
        if !self.data[index].data.is_empty() {
            return false;
        }
        self.data[index] = sample;
        true
    }

    /// Number of samples in the collection.
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Whether the collection holds no samples.
    pub fn is_empty(&self) -> bool {
        self.data.iter().all(|sample| sample.data.is_empty())
    }

    fn get(&self, index: u8) -> Option<&BoxedSample> {
        self.data
            .get(index as usize)
            .filter(|sample| !sample.data.is_empty())
    }
}

/// A boxed sample containing raw audio data as little-endian bytes.
#[derive(Clone)]
pub struct BoxedSample {
    /// The actual audio sample data.
    pub data: Vec<u8>,
}

impl BoxedSample {
    /// Creates a new `BoxedSample` from raw audio data.
    pub fn new(data: Vec<u8>) -> Self {
        Self { data }
    }
}

/// A voice that plays back an audio sample at variable speeds.
pub struct SampleVoice {
    /// Reference to the underlying audio sample data.
    sampler: Arc<BoxedSamples>,

    loop_is_started: bool,

    sample_id: u8,
    /// Current position in the audio sample data.
    counter: u64,
    /// Speed increment for advancing through the sample data.
    increment: u64,
    open: bool,
    length: u32,
    config: SampleVoiceConfig,
    /// Last rendered value, used to fade out a voice that is restarted.
    last_output: i16,
    /// Frozen value of the interrupted playback and the frames left to fade it out.
    tail_value: i16,
    tail_left: u16,
}

/// Frames used to fade out playback interrupted by a retrigger, avoiding a click.
const RETRIGGER_FADE_FRAMES: u16 = 64;

impl Clockable for SampleVoice {
    /// Processes one clock cycle of the sample voice.
    ///
    /// Advances the playback position based on the configured speed and increment,
    /// and returns the current sample value.
    fn clock(&mut self, _sample: Option<i16>) -> i16 {
        let mut output = i32::from(self.render());
        if self.tail_left > 0 {
            let fade = i32::from(RETRIGGER_FADE_FRAMES);
            let left = i32::from(self.tail_left);
            output = (output * (fade - left) + i32::from(self.tail_value) * left) / fade;
            self.tail_left -= 1;
        }
        // Remember the sample that was actually heard, so another retrigger
        // during a fade starts from the blended level instead of jumping.
        self.last_output = output.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        self.last_output
    }
}

impl SampleVoice {
    fn render(&mut self) -> i16 {
        if !self.open {
            return 0;
        }
        self.counter += self.increment;
        if (self.counter / SAMPLE_POSITION_SCALE) as u32 >= self.length {
            if self.config.one_shot {
                self.open = false;
                self.counter = 0;
                return 0;
            }
            // Keep the fractional overshoot so the loop stays in tune.
            let overshoot = self.counter - self.length as u64 * SAMPLE_POSITION_SCALE;
            if !self.loop_is_started {
                self.loop_is_started = true;
                self.length = self.config.loop_end - self.config.loop_start;
            }
            self.counter = overshoot % (self.length as u64 * SAMPLE_POSITION_SCALE);
        }
        // Calculate initial pointer position (samples are 16-bit, so multiply by 2)
        let mut pointer = (self.counter / SAMPLE_POSITION_SCALE) as usize * 2;

        if self.loop_is_started {
            // Add loop start offset
            pointer += self.config.loop_start as usize * 2;

            // Check if we've reached the loop end
            let loop_end_pos = (self.config.loop_end * 2) as usize;
            if pointer >= loop_end_pos {
                pointer = loop_end_pos - 2; // Position before loop end
            }
        } else {
            // Check if we've reached the end of the sample
            let sample_len = self.sampler.data[self.sample_id as usize].data.len();
            if pointer >= sample_len - 1 {
                pointer = sample_len - 2; // Position before end
            }
        }

        // Ensure pointer is even (for 16-bit samples)
        if !pointer.is_multiple_of(2) && pointer > 0 {
            pointer -= 1;
        }

        let b1 = (self.sampler.data[self.sample_id as usize].data[pointer + 1] as i16) << 8;
        let b2 = self.sampler.data[self.sample_id as usize].data[pointer] as i16;
        b1 | b2
    }

    /// Creates a new, closed `SampleVoice` with the given sample configuration.
    ///
    /// The configuration is validated against `sampler`, so later playback
    /// cannot index outside the sample data.
    pub fn new(
        config: SampleVoiceConfig,
        sampler: Arc<BoxedSamples>,
    ) -> Result<Self, SampleConfigError> {
        config.validate(&sampler)?;
        let mut voice = SampleVoice {
            config,
            sampler,
            sample_id: config.sample_id,
            counter: 0,
            increment: SAMPLE_POSITION_SCALE,
            length: 0,
            loop_is_started: false,
            open: false,
            last_output: 0,
            tail_value: 0,
            tail_left: 0,
        };
        voice.configure(config);
        Ok(voice)
    }

    /// Applies an already validated configuration and closes the voice.
    fn configure(&mut self, config: SampleVoiceConfig) {
        if self.open {
            self.tail_value = self.last_output;
            self.tail_left = RETRIGGER_FADE_FRAMES;
        }
        self.open = false;
        self.counter = 0;
        self.config = config;
        self.sample_id = config.sample_id;
        self.increment = SAMPLE_POSITION_SCALE;
        self.loop_is_started = false;
        self.length = self.initial_length();
        if self.config.loop_end == 0 {
            self.config.loop_end = self.length;
        }
    }

    /// Frames played before looping starts, or the whole one-shot sample.
    fn initial_length(&self) -> u32 {
        if self.config.one_shot {
            (self.sampler.data[self.sample_id as usize].data.len() / 2) as u32
        } else {
            self.config.loop_start
        }
    }

    /// Whether the voice is producing audio.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Selects a note for playback and returns whether it can be played.
    ///
    /// In drum mode, the note selects a slot in the configured sample's bank;
    /// notes without a sample are rejected. Otherwise, the note's frequency updates
    /// the playback increment relative to `base_key` and the playback position
    /// is reset.
    pub fn set_note(&mut self, note: u8) -> bool {
        if self.config.is_drums {
            let Some(id) = note
                .checked_sub(DRUM_BASE_NOTE)
                .and_then(|slot| (self.config.sample_id / 100 * 100).checked_add(slot))
                .filter(|id| *id / 100 == self.config.sample_id / 100)
                .filter(|id| (*id as usize) < self.sampler.data.len())
            else {
                return false;
            };
            let length = self.sampler.data[id as usize].data.len();
            if length < 2 || !length.is_multiple_of(2) {
                return false;
            }
            self.sample_id = id;
            true
        } else {
            match MIDI2FREQ.get(note as usize) {
                Some(freq) if *freq != 0 => {
                    self.change_freq(*freq);
                    true
                }
                _ => false,
            }
        }
    }

    /// Opens the voice gate and restarts playback from the beginning.
    ///
    /// This resets the sample position and loop state. The active length is
    /// recalculated so a one-shot uses the full sample and a looping voice
    /// plays its pre-loop section before entering the loop.
    pub fn open_gate(&mut self) {
        self.counter = 0;
        self.open = true;
        self.loop_is_started = false;
        self.length = self.initial_length();
    }

    /// Stops playback immediately.
    pub fn stop(&mut self) {
        self.open = false;
        self.counter = 0;
        self.tail_left = 0;
        self.last_output = 0;
    }

    /// Changes the playback frequency by adjusting speed and increment values.
    ///
    /// The increment is calculated as `freq / base_frequency`, where both
    /// frequencies use the MIDI table's fifths-of-a-hertz units. The playback
    /// position is reset before the new frequency takes effect.
    ///
    /// # Arguments
    ///
    /// * `freq` - The target frequency in fifths of a hertz.
    pub fn change_freq(&mut self, freq: u16) {
        self.counter = 0;
        let base_frequency = MIDI2FREQ[self.config.base_key as usize] as u64;
        self.increment =
            (freq as u64 * SAMPLE_POSITION_SCALE + base_frequency / 2) / base_frequency;
    }

    /// Stops playback and replaces the voice's sample configuration.
    ///
    /// The voice remains closed until [`SampleVoice::open_gate`] is called.
    /// Playback speed, loop state, selected sample, drum mode and pitch
    /// settings are reset. The sample collection is shared and not modified.
    /// An invalid configuration leaves the voice unchanged.
    pub fn reload(&mut self, config: SampleVoiceConfig) -> Result<(), SampleConfigError> {
        config.validate(&self.sampler)?;
        self.configure(config);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn drum_notes_select_slots_in_the_configured_bank() {
        let mut samples = BoxedSamples::new();
        assert!(samples.insert(0, BoxedSample::new(vec![1, 0, 1, 0])));
        assert!(samples.insert(100, BoxedSample::new(vec![2, 0, 2, 0])));
        assert!(samples.insert(101, BoxedSample::new(vec![3, 0, 3, 0])));
        let config = SampleVoiceConfig {
            sample_id: 100,
            is_drums: true,
            loop_start: 0,
            loop_end: 0,
            one_shot: true,
            base_key: 60,
        };
        let mut voice = SampleVoice::new(config, Arc::new(samples)).unwrap();
        assert!(voice.set_note(DRUM_BASE_NOTE));
        assert_eq!(voice.sample_id, 100);
        assert!(voice.set_note(DRUM_BASE_NOTE + 1));
        assert_eq!(voice.sample_id, 101);
        assert!(!voice.set_note(DRUM_BASE_NOTE + 2));
    }

    #[test]
    fn sample_voice_plays_at_the_pitch_ratio_from_midi_frequencies() {
        let mut samples = BoxedSamples::new();
        samples.add(BoxedSample::new(vec![1, 0, 2, 0, 3, 0, 4, 0]));
        let config = SampleVoiceConfig {
            sample_id: 0,
            is_drums: false,
            loop_start: 4,
            loop_end: 0,
            one_shot: true,
            base_key: 69,
        };
        let mut voice = SampleVoice::new(config, Arc::new(samples)).unwrap();

        assert!(voice.set_note(81));

        assert_eq!(voice.increment, 2 * SAMPLE_POSITION_SCALE);
        voice.open_gate();
        assert_eq!(voice.clock(None), 3);
    }

    #[test]
    fn retrigger_fades_from_the_previous_sample_instead_of_jumping() {
        let mut samples = BoxedSamples::new();
        samples.add(BoxedSample::new(
            core::iter::repeat_n(10_000i16.to_le_bytes(), 128)
                .flatten()
                .collect(),
        ));
        samples.add(BoxedSample::new(
            core::iter::repeat_n((-10_000i16).to_le_bytes(), 128)
                .flatten()
                .collect(),
        ));
        let mut config = SampleVoiceConfig {
            sample_id: 0,
            is_drums: false,
            loop_start: 1,
            loop_end: 0,
            one_shot: true,
            base_key: 69,
        };
        let mut voice = SampleVoice::new(config, Arc::new(samples)).unwrap();
        voice.open_gate();
        assert_eq!(voice.clock(None), 10_000);

        config.sample_id = 1;
        voice.reload(config).unwrap();
        voice.open_gate();
        let first = voice.clock(None);
        assert!(
            (9_000..=10_000).contains(&first),
            "first retrigger sample was {first}"
        );

        for _ in 1..RETRIGGER_FADE_FRAMES {
            voice.clock(None);
        }
        assert_eq!(voice.clock(None), -10_000);
    }
}
