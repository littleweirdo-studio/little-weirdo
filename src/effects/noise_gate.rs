//! A linked-stereo gate for input and synthesizer signals.

use serde::{Deserialize, Serialize};

/// Patch settings for the independent input and synth gates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoiseGateConfiguration {
    /// Gate the software input before mixing.
    pub input_enabled: bool,
    /// Gate the synth voices before the shared effects.
    pub synth_enabled: bool,
    /// Opening threshold in negative dBFS, in steps of 3 dB.
    pub threshold_db: u8,
}

impl Default for NoiseGateConfiguration {
    fn default() -> Self {
        Self {
            input_enabled: false,
            synth_enabled: false,
            threshold_db: 48,
        }
    }
}

/// Stateful gate with a peak detector, hysteresis, hold and gain ramps.
pub struct NoiseGate {
    level: u32,
    gain: u32,
    hold: u32,
    hold_samples: u32,
    attack_step: u32,
    release_step: u32,
    open: bool,
}

impl NoiseGate {
    /// Construct a gate for the given sample rate.
    pub fn new(sample_rate: u16) -> Self {
        let rate = u32::from(sample_rate).max(1);
        Self {
            level: 0,
            gain: 32768,
            hold: 0,
            hold_samples: rate / 10,
            attack_step: 32768_u32.div_ceil((rate / 200).max(1)),
            release_step: 32768_u32.div_ceil((rate / 5).max(1)),
            open: false,
        }
    }

    /// Reset the detector after an input stream discontinuity.
    pub fn reset(&mut self) {
        self.level = 0;
        self.gain = 32768;
        self.hold = 0;
        self.open = false;
    }

    /// Process one stereo frame. Disabling ramps to bit-exact bypass.
    pub fn process(&mut self, frame: [i16; 2], enabled: bool, threshold_db: u8) -> [i16; 2] {
        if !enabled {
            self.level = 0;
            self.hold = 0;
            self.open = false;
            self.gain = self.gain.saturating_add(self.attack_step).min(32768);
            return if self.gain == 32768 {
                frame
            } else {
                self.apply_gain(frame)
            };
        }

        const THRESHOLDS: [u32; 31] = [
            32768, 23198, 16423, 11627, 8231, 5827, 4125, 2920, 2068, 1464, 1036, 734, 519, 368,
            260, 184, 130, 92, 65, 46, 33, 23, 16, 12, 8, 6, 4, 3, 2, 1, 1,
        ];
        let threshold = THRESHOLDS[usize::from(threshold_db.min(90) / 3)];
        let peak = frame
            .iter()
            .map(|sample| i32::from(*sample).unsigned_abs())
            .max()
            .unwrap_or(0);
        // A 1/1024 peak decay keeps zero crossings from closing the gate.
        self.level = peak.max(self.level.saturating_sub((self.level / 1024).max(1)));
        if self.level >= threshold {
            self.open = true;
            self.hold = self.hold_samples;
        } else if self.level < (threshold / 2).max(1) {
            if self.hold > 0 {
                self.hold -= 1;
            } else {
                self.open = false;
            }
        }
        self.gain = if self.open {
            self.gain.saturating_add(self.attack_step).min(32768)
        } else {
            self.gain.saturating_sub(self.release_step)
        };
        self.apply_gain(frame)
    }

    fn apply_gain(&self, frame: [i16; 2]) -> [i16; 2] {
        frame.map(|sample| ((i32::from(sample) * self.gain as i32) / 32768) as i16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_is_exact_and_handles_full_scale() {
        let mut gate = NoiseGate::new(44_100);
        assert_eq!(
            gate.process([i16::MIN, i16::MAX], false, 48),
            [i16::MIN, i16::MAX]
        );
    }

    #[test]
    fn quiet_signal_closes_and_loud_signal_reopens_both_channels() {
        let mut gate = NoiseGate::new(44_100);
        for _ in 0..20_000 {
            gate.process([20, -10], true, 48);
        }
        assert_eq!(gate.process([20, -10], true, 48), [0, 0]);
        let mut last = [0, 0];
        for _ in 0..500 {
            last = gate.process([1000, -500], true, 48);
        }
        assert_eq!(last, [1000, -500]);
    }

    #[test]
    fn hold_prevents_closing_during_short_silence() {
        let mut gate = NoiseGate::new(44_100);
        gate.process([1000, 0], true, 48);
        for _ in 0..4_000 {
            gate.process([0, 0], true, 48);
        }
        assert_eq!(gate.process([1000, 0], true, 48), [1000, 0]);
    }

    #[test]
    fn disabling_a_closed_gate_ramps_to_exact_bypass() {
        let mut gate = NoiseGate::new(44_100);
        for _ in 0..20_000 {
            gate.process([20, 20], true, 48);
        }
        let first = gate.process([1000, -500], false, 48);
        assert!(first[0] < 1000 && first[0] >= 0);
        for _ in 0..500 {
            gate.process([1000, -500], false, 48);
        }
        assert_eq!(gate.process([1000, -500], false, 48), [1000, -500]);
    }
}
