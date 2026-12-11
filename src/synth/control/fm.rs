//! Frequency-modulation controls.

use super::SynthControl;
use crate::synth::{patch::SynthMode, Synth};

impl SynthControl<'_> {
    pub fn fm_settings(&self) -> (bool, u8, u8, u16) {
        (
            self.synth.fm_config.enabled,
            self.synth.fm_config.modulator_waveform,
            self.synth.fm_config.modulator_ratio,
            self.synth.fm_config.modulation_depth_hz,
        )
    }

    /// Enable or disable FM, stopping active notes and retaining non-FM oscillator settings.
    /// Enabling FM selects QuadPoly; disabling it leaves QuadPoly selected.
    ///
    /// Returns `false` without changes while a sample patch is active.
    pub fn set_fm_enabled(&mut self, enabled: bool) -> bool {
        if self.synth.sample_voices.is_some() {
            return false;
        }
        if self.synth.fm_config.enabled == enabled {
            return true;
        }
        let voices = self.get_current_patch().voices;
        self.synth.all_note_off();
        self.synth.non_fm_voices = voices;
        self.synth.fm_config.enabled = enabled;
        if enabled {
            self.synth.mode = SynthMode::QuadPoly;
        }
        for (index, voice) in self.synth.voices.iter_mut().enumerate() {
            let config = if enabled && index % 2 == 1 {
                Synth::fm_modulator_config(self.synth.fm_config)
            } else if enabled {
                Synth::fm_carrier_config(self.synth.fm_config, voices[index])
            } else {
                voices[index]
            };
            voice.reload(config);
        }
        if !enabled {
            self.split_envelope_routes();
        }
        true
    }

    pub fn adjust_fm_modulator_waveform(&mut self, clockwise: bool) {
        if !self.synth.fm_config.enabled || self.synth.waveform_count == 0 {
            return;
        }

        let waveform_count = self.synth.waveform_count.min(u8::MAX as usize + 1);
        let current = self.synth.fm_config.modulator_waveform as usize % waveform_count;
        self.synth.fm_config.modulator_waveform = if clockwise {
            ((current + 1) % waveform_count) as u8
        } else {
            ((current + waveform_count - 1) % waveform_count) as u8
        };

        for index in (1..self.synth.voices.len()).step_by(2) {
            self.synth.voices[index].change_waveform(self.synth.fm_config.modulator_waveform);
        }
    }

    pub fn fm_carrier_waveform(&self) -> u8 {
        self.synth.fm_config.carrier_waveform
    }

    pub fn adjust_fm_carrier_waveform(&mut self, clockwise: bool) {
        if !self.synth.fm_config.enabled || self.synth.waveform_count == 0 {
            return;
        }

        let waveform_count = self.synth.waveform_count.min(u8::MAX as usize + 1);
        let current = self.synth.fm_config.carrier_waveform as usize % waveform_count;
        self.synth.fm_config.carrier_waveform = if clockwise {
            ((current + 1) % waveform_count) as u8
        } else {
            ((current + waveform_count - 1) % waveform_count) as u8
        };

        for index in (0..self.synth.voices.len()).step_by(2) {
            self.synth.voices[index].change_waveform(self.synth.fm_config.carrier_waveform);
        }
    }

    pub fn adjust_fm_modulator_ratio(&mut self, clockwise: bool) {
        if !self.synth.fm_config.enabled {
            return;
        }

        self.synth.fm_config.modulator_ratio = if clockwise {
            self.synth
                .fm_config
                .modulator_ratio
                .max(1)
                .saturating_add(1)
        } else {
            self.synth
                .fm_config
                .modulator_ratio
                .max(1)
                .saturating_sub(1)
                .max(1)
        };

        let voices_per_note = self.synth.voices_per_note();
        for note_index in 0..self.synth.max_active_notes() {
            let note = self.synth.active_note[note_index];
            if note == 0 {
                continue;
            }
            for offset in (0..voices_per_note).step_by(2) {
                let carrier = note_index * voices_per_note + offset;
                if let Some(frequency) = self.synth.tuned_frequency(carrier, note) {
                    let modulator_frequency = (u32::from(frequency)
                        * u32::from(self.synth.fm_config.modulator_ratio.max(1)))
                    .min(u32::from(u16::MAX)) as u16;
                    self.synth.voices[carrier + 1].change_freq(modulator_frequency);
                }
            }
        }
    }

    pub fn adjust_fm_modulation_depth(&mut self, clockwise: bool) {
        if !self.synth.fm_config.enabled {
            return;
        }

        self.synth.fm_config.modulation_depth_hz = if clockwise {
            self.synth.fm_config.modulation_depth_hz.saturating_add(10)
        } else {
            self.synth.fm_config.modulation_depth_hz.saturating_sub(10)
        };
    }
}
