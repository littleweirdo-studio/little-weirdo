//! Overdrive, bitcrunch, delay and flanger controls.

use super::SynthControl;
use crate::effects::overdrive::{KindOfOverdrive, OverdriveConfiguration};

impl SynthControl<'_> {
    /// Return the current patch's independent noise-gate settings.
    pub fn noise_gate_settings(&self) -> crate::effects::noise_gate::NoiseGateConfiguration {
        self.synth.noise_gate_config
    }

    /// Update the input and synth gates without resetting their signal history.
    pub fn set_noise_gate_settings(
        &mut self,
        mut config: crate::effects::noise_gate::NoiseGateConfiguration,
    ) {
        config.threshold_db = (config.threshold_db.min(90) / 3) * 3;
        self.synth.noise_gate_config = config;
    }

    pub fn overdrive_settings(&self) -> (bool, u8, u16) {
        let kind = match self.synth.overdrive.config.kind {
            KindOfOverdrive::Hard => 0,
            KindOfOverdrive::Soft => 1,
            KindOfOverdrive::Softer => 2,
        };
        (
            self.synth.overdrive.config.enabled,
            kind,
            self.synth.overdrive.config.threshold,
        )
    }

    pub fn toggle_overdrive(&mut self) {
        let mut config = self.synth.overdrive.config;
        config.enabled = !config.enabled;
        self.synth.overdrive.reload(config);
    }

    pub fn cycle_overdrive_kind(&mut self, clockwise: bool) {
        let mut config = self.synth.overdrive.config;
        config.kind = match (config.kind, clockwise) {
            (KindOfOverdrive::Hard, true) | (KindOfOverdrive::Softer, false) => {
                KindOfOverdrive::Soft
            }
            (KindOfOverdrive::Soft, true) => KindOfOverdrive::Softer,
            (KindOfOverdrive::Soft, false) => KindOfOverdrive::Hard,
            (KindOfOverdrive::Softer, true) => KindOfOverdrive::Hard,
            (KindOfOverdrive::Hard, false) => KindOfOverdrive::Softer,
        };
        self.synth.overdrive.reload(config);
    }

    pub fn adjust_overdrive_threshold(&mut self, clockwise: bool) {
        const THRESHOLD_STEP: u16 = 250;
        let mut config: OverdriveConfiguration = self.synth.overdrive.config;
        config.threshold = if clockwise {
            config
                .threshold
                .saturating_add(THRESHOLD_STEP)
                .min(i16::MAX as u16)
        } else {
            config.threshold.saturating_sub(THRESHOLD_STEP)
        };
        self.synth.overdrive.reload(config);
    }

    pub fn delay_settings(&self) -> (bool, u16, u8, u8) {
        (
            self.synth.delay.config.enabled,
            self.synth.delay.config.delay_time,
            self.synth.delay.config.mix_percentage,
            if self.synth.delay.config.feedback {
                self.synth.delay.config.feedback_percentage
            } else {
                0
            },
        )
    }

    pub fn bitcrunch_enabled(&self) -> bool {
        self.synth.bitcrunch.config.enabled
    }

    pub fn bitcrunch_settings(&self) -> (bool, u16, u8) {
        (
            self.synth.bitcrunch.config.enabled,
            self.synth.bitcrunch.config.quantize_step,
            self.synth.bitcrunch.config.sample_hold_interval,
        )
    }

    pub fn toggle_bitcrunch(&mut self) {
        let mut config = self.synth.bitcrunch.config;
        config.enabled = !config.enabled;
        self.synth.bitcrunch.reload(config);
    }

    pub fn set_bitcrunch_quantize_step(&mut self, quantize_step: u16) {
        let mut config = self.synth.bitcrunch.config;
        config.quantize_step = quantize_step.max(1);
        self.synth.bitcrunch.reload(config);
    }

    pub fn set_bitcrunch_sample_hold_interval(&mut self, sample_hold_interval: u8) {
        let mut config = self.synth.bitcrunch.config;
        config.sample_hold_interval = sample_hold_interval.max(1);
        self.synth.bitcrunch.reload(config);
    }

    pub fn flanger_settings(&self) -> (bool, u16, u16, u16, u8) {
        (
            self.synth.flanger.config.enabled,
            self.synth.flanger.config.base_delay_time_ms,
            self.synth.flanger.config.depth_ms,
            self.synth.flanger.config.rate_hz,
            self.synth.flanger.config.mix_percentage,
        )
    }

    pub fn toggle_flanger(&mut self) {
        let mut config = self.synth.flanger.config;
        config.enabled = !config.enabled;
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_flanger_base_delay(&mut self, clockwise: bool) {
        let mut config = self.synth.flanger.config;
        config.base_delay_time_ms = if clockwise {
            config.base_delay_time_ms.saturating_add(1).min(2000)
        } else {
            config.base_delay_time_ms.saturating_sub(1)
        };
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_flanger_depth(&mut self, clockwise: bool) {
        let mut config = self.synth.flanger.config;
        config.depth_ms = if clockwise {
            config.depth_ms.saturating_add(1).min(2000)
        } else {
            config.depth_ms.saturating_sub(1)
        };
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_flanger_rate(&mut self, clockwise: bool) {
        let mut config = self.synth.flanger.config;
        config.rate_hz = if clockwise {
            config.rate_hz.saturating_add(1).min(100)
        } else {
            config.rate_hz.saturating_sub(1)
        };
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_flanger_mix(&mut self, clockwise: bool) {
        let mut config = self.synth.flanger.config;
        config.mix_percentage = if clockwise {
            config.mix_percentage.saturating_add(1).min(100)
        } else {
            config.mix_percentage.saturating_sub(1)
        };
        self.synth.flanger.reload(config, self.synth.sample_rate);
    }

    pub fn toggle_delay(&mut self) {
        let mut config = self.synth.delay.config;
        config.enabled = !config.enabled;
        self.synth.delay.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_delay_time(&mut self, clockwise: bool) {
        const DELAY_TIME_STEP_MS: u16 = 10;
        let mut config = self.synth.delay.config;
        config.delay_time = if clockwise {
            config
                .delay_time
                .saturating_add(DELAY_TIME_STEP_MS)
                .min(5000)
        } else {
            config
                .delay_time
                .saturating_sub(DELAY_TIME_STEP_MS)
                .max(DELAY_TIME_STEP_MS)
        };
        self.synth.delay.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_delay_mix(&mut self, clockwise: bool) {
        let mut config = self.synth.delay.config;
        config.mix_percentage = if clockwise {
            config.mix_percentage.saturating_add(1).min(100)
        } else {
            config.mix_percentage.saturating_sub(1)
        };
        self.synth.delay.reload(config, self.synth.sample_rate);
    }

    pub fn adjust_delay_feedback(&mut self, clockwise: bool) {
        let mut config = self.synth.delay.config;
        let current_feedback = if config.feedback {
            config.feedback_percentage
        } else {
            0
        };
        config.feedback_percentage = if clockwise {
            current_feedback.saturating_add(1).min(100)
        } else {
            current_feedback.saturating_sub(1)
        };
        config.feedback = config.feedback_percentage != 0;
        self.synth.delay.reload(config, self.synth.sample_rate);
    }
}
