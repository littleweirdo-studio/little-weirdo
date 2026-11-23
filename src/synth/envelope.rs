//! Envelope generator
//!
//! This module implements an ADSR (Attack, Decay, Sustain, Release) envelope generator
//! that produces control signals for audio synthesis. The envelope responds to gate
//! signals and follows the standard ADSR envelope shape.

use serde::{Deserialize, Serialize};

use super::Clockable;

const LEVEL_SCALE: u32 = 1 << 16;
const REVERSE_RAMP_MS: u32 = 5;

fn level_percentage(level: u32) -> u32 {
    (level as u64 * 100 / LEVEL_SCALE as u64) as u32
}

/// Represents the different states an envelope can be in
#[derive(Clone, Copy, PartialEq)]
pub enum EnvelopeState {
    /// No active signal, idle state
    Idle,
    /// Attack phase - rising from 0% to 100%
    Attack,
    /// Decay phase - falling from 100% to sustain level
    Decay,
    /// Sustain phase - maintaining the sustain level
    Sustain,
    /// Release phase - falling from current level to 0%
    Release,
}

/// Configuration parameters for the envelope generator
#[derive(Copy, Clone, Serialize, Deserialize)]
pub struct EnvelopConfiguration {
    /// Time for the attack phase in milliseconds
    pub attack_time: u16,
    /// Time for the decay phase in milliseconds  
    pub decay_time: u16,
    /// Time for the release phase in milliseconds
    pub release_time: u16,
    /// Sustain level percentage (0-100)
    pub sustain_level: i16,
}

/// Envelope generator implementation
#[derive(Clone, Copy)]
pub struct EnvelopeGenerator {
    // Configuration
    /// The envelope configuration settings
    pub configuration: EnvelopConfiguration,
    /// Invert the active ADSR output while keeping idle voices silent.
    pub reversed: bool,
    // Control
    /// Gate signal state (true = gate open, false = gate closed)
    gate: bool,
    // Runtime State
    /// Current state of the envelope
    state: EnvelopeState,
    /// Cumulative time ticks since last state transition
    cumulative_time_tick: u32,
    /// Sample rate used to convert phase durations to sample ticks
    sample_rate: u16,
    /// Current output level, where 0..LEVEL_SCALE represents 0..100%.
    current_output_level: u32,
    /// Last audible level and maximum per-sample step for reverse de-clicking.
    output_level: u32,
    reverse_ramp_step: u32,
    previous_reversed: bool,
    mode_ramping: bool,
    /// Level at which release phase starts
    release_level: u32,
    /// Total time ticks for current phase
    cumulative_time_ticks_for_one_phase: u32,
    /// Level to restart from when retriggering
    retrigger_level: u32,
}

impl Clockable for EnvelopeGenerator {
    // Clock the envelope, return the percentage (0..100%) of the envelope.
    fn clock(&mut self, _sample: Option<i16>) -> i16 {
        let level = self.clock_fixed();
        let percentage = level_percentage(level) as i16;
        if level > 0 {
            percentage.max(1)
        } else {
            percentage
        }
    }
}

impl EnvelopeGenerator {
    /// Advances the envelope and returns its normalized Q16 level (0..65,536).
    pub(crate) fn clock_fixed(&mut self) -> u32 {
        let mut output = 0;

        if self.state == EnvelopeState::Idle {
            return self.ramp_output(0);
        }
        match self.state {
            EnvelopeState::Attack => {
                if self.cumulative_time_tick >= self.cumulative_time_ticks_for_one_phase {
                    output = LEVEL_SCALE;
                    self.decay();
                } else {
                    let attack_range = LEVEL_SCALE - self.retrigger_level;
                    let progress = self.cumulative_time_tick as u64 * attack_range as u64
                        / self.cumulative_time_ticks_for_one_phase as u64;
                    output = self.retrigger_level + progress as u32;
                }
            }
            EnvelopeState::Decay => {
                if self.cumulative_time_tick >= self.cumulative_time_ticks_for_one_phase {
                    output = self.sustain_level_fixed();
                    self.transistion_state(EnvelopeState::Sustain);
                } else {
                    let sustain_level = self.sustain_level_fixed();
                    let drop_amount = LEVEL_SCALE - sustain_level;
                    let current_drop = (drop_amount as u64 * self.cumulative_time_tick as u64)
                        / self.cumulative_time_ticks_for_one_phase as u64;
                    output = LEVEL_SCALE - current_drop as u32;
                }
            }
            EnvelopeState::Sustain => {
                output = self.sustain_level_fixed();
            }

            EnvelopeState::Release => {
                if self.cumulative_time_tick >= self.cumulative_time_ticks_for_one_phase {
                    output = 0;
                    self.transistion_state(EnvelopeState::Idle);
                    self.cumulative_time_ticks_for_one_phase = 0;
                } else {
                    let remaining =
                        self.cumulative_time_ticks_for_one_phase - self.cumulative_time_tick;
                    let scaled_level = self.release_level as u64 * remaining as u64;
                    let duration = self.cumulative_time_ticks_for_one_phase as u64;
                    output = scaled_level.div_ceil(duration) as u32;
                }
            }
            EnvelopeState::Idle => {}
        }
        self.cumulative_time_tick += 1;

        self.current_output_level = output.min(LEVEL_SCALE);
        let target = if self.reversed && self.state != EnvelopeState::Idle {
            LEVEL_SCALE - self.current_output_level
        } else {
            self.current_output_level
        };
        self.ramp_output(target)
    }

    fn ramp_output(&mut self, target: u32) -> u32 {
        if self.reversed || self.previous_reversed || self.mode_ramping {
            self.output_level = target.clamp(
                self.output_level.saturating_sub(self.reverse_ramp_step),
                self.output_level.saturating_add(self.reverse_ramp_step),
            );
            self.mode_ramping = !self.reversed && self.output_level != target;
        } else {
            self.output_level = target;
        }
        self.previous_reversed = self.reversed;
        self.output_level
    }

    fn sustain_level_fixed(&self) -> u32 {
        (self.configuration.sustain_level.clamp(0, 100) as u32 * LEVEL_SCALE) / 100
    }

    /// Creates a new envelope generator with the given configuration and sample rate
    pub fn new(envelop: EnvelopConfiguration, sample_rate: u16) -> Self {
        Self {
            configuration: envelop,
            reversed: false,
            gate: false,
            state: EnvelopeState::Idle,
            cumulative_time_tick: 0,
            sample_rate,
            current_output_level: 0,
            output_level: 0,
            reverse_ramp_step: LEVEL_SCALE
                .div_ceil((u32::from(sample_rate) * REVERSE_RAMP_MS / 1000).max(1)),
            previous_reversed: false,
            mode_ramping: false,
            release_level: 0,
            cumulative_time_ticks_for_one_phase: 0,
            retrigger_level: 0,
        }
    }

    /// Reloads the envelope configuration
    pub fn reload(&mut self, envelop: EnvelopConfiguration) {
        self.configuration = envelop;
        self.reset();
    }

    /// Updates the envelope configuration without interrupting its current phase.
    pub fn update_configuration(&mut self, envelop: EnvelopConfiguration) {
        let was_releasing = self.state == EnvelopeState::Release;
        self.configuration = envelop;
        if was_releasing {
            self.release_level = self.current_output_level;
            self.cumulative_time_tick = 0;
            self.cumulative_time_ticks_for_one_phase =
                self.duration_in_ticks(self.configuration.release_time as u32);
        }
    }

    fn duration_in_ticks(&self, duration_ms: u32) -> u32 {
        (duration_ms as u64 * self.sample_rate as u64 / 1000).min(u32::MAX as u64) as u32
    }

    /// Transitions the envelope to a new state and resets tick counter
    fn transistion_state(&mut self, state: EnvelopeState) {
        self.state = state;
        self.cumulative_time_tick = 0;
    }

    pub fn reset(&mut self) {
        self.gate = false;
        self.state = EnvelopeState::Idle;
        self.cumulative_time_tick = 0;
        self.current_output_level = 0;
        self.output_level = 0;
        self.previous_reversed = false;
        self.mode_ramping = false;
        self.release_level = 0;
        self.cumulative_time_ticks_for_one_phase = 0;
        self.retrigger_level = 0;
    }

    /// Closes the gate signal, initiating release phase if configured
    pub fn close_gate(&mut self) {
        if !self.gate {
            return;
        };

        self.cumulative_time_tick = 0;
        self.gate = false;
        if self.configuration.release_time > 0 {
            self.state = EnvelopeState::Release;
            self.release_level = self.current_output_level;
            self.cumulative_time_ticks_for_one_phase =
                self.duration_in_ticks(self.configuration.release_time as u32);
        } else {
            self.state = EnvelopeState::Idle;
            if self.reversed {
                self.current_output_level = 0;
            }
        }
    }

    /// Transition to decay phase from attack phase
    fn decay(&mut self) {
        self.transistion_state(EnvelopeState::Decay);
        self.cumulative_time_ticks_for_one_phase =
            self.duration_in_ticks(self.configuration.decay_time as u32);
    }

    /// Opens the gate signal, initiating attack phase
    pub fn open_gate(&mut self) {
        self.gate = true;
        self.transistion_state(EnvelopeState::Attack);
        self.retrigger_level = self.current_output_level.min(LEVEL_SCALE);
        if self.retrigger_level == LEVEL_SCALE {
            self.decay();
            return;
        }

        let current_level_percentage = level_percentage(self.retrigger_level);
        let attack_range_percentage = 100 - current_level_percentage;
        let full_attack_ticks = self.duration_in_ticks(self.configuration.attack_time as u32);
        let adjusted_attack_ticks =
            (full_attack_ticks as u64 * attack_range_percentage as u64 / 100) as u32;
        self.cumulative_time_ticks_for_one_phase = if full_attack_ticks == 0 {
            0
        } else {
            adjusted_attack_ticks.max(1)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{EnvelopConfiguration, EnvelopeGenerator, LEVEL_SCALE};
    use crate::synth::Clockable;

    #[test]
    fn reversed_envelope_inverts_active_phases_but_silences_idle() {
        let config = EnvelopConfiguration {
            attack_time: 100,
            decay_time: 20,
            release_time: 20,
            sustain_level: 25,
        };
        let mut normal = EnvelopeGenerator::new(config, 1_000);
        let mut reverse = EnvelopeGenerator::new(config, 1_000);
        reverse.reversed = true;
        assert_eq!(reverse.clock_fixed(), 0);
        normal.open_gate();
        reverse.open_gate();
        for _ in 0..6 {
            normal.clock_fixed();
            reverse.clock_fixed();
        }
        for _ in 6..140 {
            assert_eq!(normal.clock_fixed() + reverse.clock_fixed(), LEVEL_SCALE);
        }
        normal.close_gate();
        reverse.close_gate();
        for _ in 0..20 {
            assert_eq!(normal.clock_fixed() + reverse.clock_fixed(), LEVEL_SCALE);
        }
        assert_eq!(normal.clock_fixed(), 0);
        for _ in 0..5 {
            let before = reverse.output_level;
            let level = reverse.clock_fixed();
            assert!(level <= before);
            assert!(before - level <= reverse.reverse_ramp_step);
        }
        assert_eq!(reverse.clock_fixed(), 0);
    }

    #[test]
    fn reversed_envelope_retriggers_without_a_level_jump() {
        let mut envelope = EnvelopeGenerator::new(
            EnvelopConfiguration {
                attack_time: 10,
                decay_time: 0,
                release_time: 10,
                sustain_level: 50,
            },
            1_000,
        );
        envelope.reversed = true;
        envelope.open_gate();
        for _ in 0..4 {
            envelope.clock_fixed();
        }
        envelope.close_gate();
        for _ in 0..4 {
            envelope.clock_fixed();
        }
        let before = envelope.output_level;
        envelope.open_gate();
        assert!(envelope.clock_fixed().abs_diff(before) <= envelope.reverse_ramp_step);
    }

    #[test]
    fn mode_switch_and_zero_release_are_smoothed() {
        let config = EnvelopConfiguration {
            attack_time: 0,
            decay_time: 0,
            release_time: 0,
            sustain_level: 25,
        };
        let mut envelope = EnvelopeGenerator::new(config, 1_000);
        envelope.open_gate();
        envelope.clock_fixed();
        envelope.clock_fixed();
        let normal = envelope.clock_fixed();
        envelope.reversed = true;
        let first = envelope.clock_fixed();
        assert!(first.abs_diff(normal) <= envelope.reverse_ramp_step);
        for _ in 0..5 {
            envelope.clock_fixed();
        }
        assert_eq!(normal + envelope.output_level, LEVEL_SCALE);
        envelope.close_gate();
        for _ in 0..5 {
            let before = envelope.output_level;
            assert!(envelope.clock_fixed().abs_diff(before) <= envelope.reverse_ramp_step);
        }
        assert_eq!(envelope.clock_fixed(), 0);
    }

    #[test]
    fn reverse_note_edges_ramp_with_the_sample_rate() {
        for sample_rate in [1_000, 44_100, 48_000] {
            let mut envelope = EnvelopeGenerator::new(
                EnvelopConfiguration {
                    attack_time: 1_000,
                    decay_time: 0,
                    release_time: 0,
                    sustain_level: 0,
                },
                sample_rate,
            );
            envelope.reversed = true;
            envelope.open_gate();
            let ramp_ticks = u32::from(sample_rate) * 5 / 1000;
            for _ in 0..ramp_ticks {
                let before = envelope.output_level;
                let level = envelope.clock_fixed();
                assert!(level.abs_diff(before) <= envelope.reverse_ramp_step);
            }
            assert!(envelope.output_level > LEVEL_SCALE * 99 / 100);
            envelope.close_gate();
            for _ in 0..ramp_ticks {
                let before = envelope.output_level;
                let level = envelope.clock_fixed();
                assert!(level <= before);
                assert!(before - level <= envelope.reverse_ramp_step);
            }
            assert_eq!(envelope.clock_fixed(), 0);
        }
    }

    #[test]
    fn switching_back_to_normal_smooths_the_mode_change() {
        let mut envelope = EnvelopeGenerator::new(
            EnvelopConfiguration {
                attack_time: 0,
                decay_time: 0,
                release_time: 0,
                sustain_level: 0,
            },
            1_000,
        );
        envelope.reversed = true;
        envelope.open_gate();
        for _ in 0..8 {
            envelope.clock_fixed();
        }
        assert_eq!(envelope.output_level, LEVEL_SCALE);
        envelope.reversed = false;
        for _ in 0..5 {
            let before = envelope.output_level;
            assert!(envelope.clock_fixed().abs_diff(before) <= envelope.reverse_ramp_step);
        }
        assert_eq!(envelope.clock_fixed(), 0);
    }

    #[test]
    fn retrigger_during_reverse_tail_remains_continuous() {
        let mut envelope = EnvelopeGenerator::new(
            EnvelopConfiguration {
                attack_time: 1_000,
                decay_time: 0,
                release_time: 0,
                sustain_level: 0,
            },
            1_000,
        );
        envelope.reversed = true;
        envelope.open_gate();
        for _ in 0..8 {
            envelope.clock_fixed();
        }
        envelope.close_gate();
        envelope.clock_fixed();
        envelope.clock_fixed();
        let before = envelope.output_level;
        assert!(before > 0);
        envelope.open_gate();
        assert!(envelope.clock_fixed().abs_diff(before) <= envelope.reverse_ramp_step);
    }

    #[test]
    fn normal_envelope_is_not_ramped_after_loading_a_patch() {
        let config = EnvelopConfiguration {
            attack_time: 0,
            decay_time: 0,
            release_time: 0,
            sustain_level: 100,
        };
        let mut envelope = EnvelopeGenerator::new(config, 1_000);
        envelope.reversed = true;
        envelope.open_gate();
        envelope.clock_fixed();
        envelope.reload(config);
        envelope.reversed = false;
        envelope.open_gate();
        assert_eq!(envelope.clock_fixed(), LEVEL_SCALE);
    }

    #[test]
    fn long_release_advances_smoothly_until_its_exact_endpoint() {
        let mut envelope = EnvelopeGenerator::new(
            EnvelopConfiguration {
                attack_time: 0,
                decay_time: 0,
                release_time: 60_000,
                sustain_level: 100,
            },
            1_000,
        );
        envelope.open_gate();
        envelope.clock_fixed();
        envelope.clock_fixed();
        envelope.close_gate();

        let mut previous_level = envelope.clock_fixed();
        let mut changed_samples = 0;
        for _ in 1..60_000 {
            let level = envelope.clock_fixed();
            assert!(level <= previous_level);
            assert!(previous_level - level <= 2);
            assert!(level > 0);
            changed_samples += usize::from(level != previous_level);
            previous_level = level;
        }

        assert!(changed_samples > 50_000);
        assert_eq!(envelope.clock_fixed(), 0);
    }

    #[test]
    fn public_clock_keeps_integer_release_projection() {
        let mut envelope = EnvelopeGenerator::new(
            EnvelopConfiguration {
                attack_time: 0,
                decay_time: 0,
                release_time: 10,
                sustain_level: 100,
            },
            1_000,
        );
        envelope.open_gate();
        envelope.clock(None);
        envelope.clock(None);
        envelope.close_gate();

        for expected in (1..=10).rev().map(|step| step * 10) {
            assert_eq!(envelope.clock(None), expected);
        }
        assert_eq!(envelope.clock(None), 0);
    }

    #[test]
    fn fractional_level_survives_release_update_and_retrigger() {
        let mut envelope = EnvelopeGenerator::new(
            EnvelopConfiguration {
                attack_time: 0,
                decay_time: 0,
                release_time: 60_000,
                sustain_level: 100,
            },
            1_000,
        );
        envelope.open_gate();
        envelope.clock_fixed();
        envelope.clock_fixed();
        envelope.close_gate();
        envelope.clock_fixed();
        let fractional_level = envelope.clock_fixed();
        assert!(fractional_level < LEVEL_SCALE);

        envelope.update_configuration(EnvelopConfiguration {
            attack_time: 100,
            decay_time: 0,
            release_time: 50_000,
            sustain_level: 100,
        });
        assert_eq!(envelope.release_level, fractional_level);
        assert_eq!(envelope.clock_fixed(), fractional_level);

        envelope.open_gate();
        assert_eq!(envelope.retrigger_level, fractional_level);
        assert_eq!(envelope.clock_fixed(), fractional_level);
    }
}
