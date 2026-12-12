//! Envelope generator
//!
//! This module implements an ADSR (Attack, Decay, Sustain, Release) envelope generator
//! that produces control signals for audio synthesis. The envelope responds to gate
//! signals and follows the standard ADSR envelope shape.

use serde::{Deserialize, Serialize};

use super::Clockable;

const LEVEL_SCALE: u32 = 1 << 16;
const REVERSE_RAMP_MS: u32 = 5;

/// Shape of the timed attack, decay and release phases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EnvelopeCurve {
    /// A constant rate of change in amplitude.
    #[default]
    Linear,
    /// A fast initial change that slows towards the phase endpoint.
    ///
    /// The normalized phase shape approximates `log2(1 + 15t) / 4` for
    /// `0 <= t <= 1`; falling phases interpolate down using the same progress.
    Logarithmic,
}

// log2(1 + 15t) / 4, generated with integer binary logarithms in Q31.
const fn logarithmic_table() -> [u32; 257] {
    let mut table = [0; 257];
    let mut index = 0;
    while index <= 256 {
        let mut value = ((256 + 15 * index) as u64) << 23;
        let mut whole = 0u32;
        while value >= (2u64 << 31) {
            value >>= 1;
            whole += 1;
        }
        let mut fraction = 0u32;
        let mut bit = 16;
        while bit > 0 {
            value = (value * value) >> 31;
            bit -= 1;
            if value >= (2u64 << 31) {
                value >>= 1;
                fraction |= 1 << bit;
            }
        }
        table[index] = ((whole << 16) | fraction) / 4;
        index += 1;
    }
    table
}

const LOGARITHMIC_TABLE: [u32; 257] = logarithmic_table();

impl EnvelopeCurve {
    /// Maps normalized Q16 progress to normalized Q16 phase progress.
    ///
    /// Inputs above 65,536 are clamped to the endpoint. The logarithmic
    /// approximation uses a 257-entry integer lookup table and interpolation.
    pub fn shape_q16(self, progress: u32) -> u32 {
        let progress = progress.min(LEVEL_SCALE);
        match self {
            Self::Linear => progress,
            Self::Logarithmic => {
                let index = (progress >> 8) as usize;
                if index == 256 {
                    return LEVEL_SCALE;
                }
                let start = LOGARITHMIC_TABLE[index];
                let delta = LOGARITHMIC_TABLE[index + 1] - start;
                start + delta * (progress & 255) / 256
            }
        }
    }
}

fn interpolate_level(start: u32, end: u32, progress: u32) -> u32 {
    let distance = start.abs_diff(end);
    let change = (u64::from(distance) * u64::from(progress) / u64::from(LEVEL_SCALE)) as u32;
    if start <= end {
        start + change
    } else {
        start - change
    }
}

fn level_percentage(level: u32) -> u32 {
    (level as u64 * 100 / LEVEL_SCALE as u64) as u32
}

/// Exact Q16 phase progress generated without division in the audio path.
///
/// `value` equals `floor(sample * LEVEL_SCALE / ticks)` for every sample. The
/// step and remainder are computed once when a phase starts.
#[derive(Clone, Copy, Default)]
struct PhaseProgress {
    step: u32,
    remainder: u32,
    carry: u32,
    value: u32,
}

impl PhaseProgress {
    /// Prepares the progress ramp for a phase lasting `ticks` samples.
    fn rebuild(&mut self, ticks: u32) {
        if ticks == 0 {
            *self = Self::default();
            return;
        }
        self.step = LEVEL_SCALE / ticks;
        self.remainder = LEVEL_SCALE % ticks;
        self.carry = 0;
        self.value = 0;
    }

    /// Advances the Q16 progress by one sample.
    ///
    /// The carry and value stay below `2 * ticks` and `2 * LEVEL_SCALE`
    /// respectively, so the additions cannot overflow `u32`.
    #[inline]
    fn advance(&mut self, ticks: u32) {
        if ticks == 0 {
            return;
        }
        self.value += self.step;
        self.carry += self.remainder;
        if self.carry >= ticks {
            self.carry -= ticks;
            self.value += 1;
        }
    }
}

/// Represents the different states an envelope can be in
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
    curve: EnvelopeCurve,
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
    decay_start_level: u32,
    phase_rebased: bool,
    /// Precomputed Q16 progress for the current timed phase.
    progress: PhaseProgress,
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
                    let progress = if self.curve == EnvelopeCurve::Linear {
                        self.cumulative_time_tick as u64 * attack_range as u64
                            / self.cumulative_time_ticks_for_one_phase as u64
                    } else {
                        u64::from(attack_range) * u64::from(self.shaped_progress())
                            / u64::from(LEVEL_SCALE)
                    };
                    output = self.retrigger_level + progress as u32;
                }
            }
            EnvelopeState::Decay => {
                if self.cumulative_time_tick >= self.cumulative_time_ticks_for_one_phase {
                    output = self.sustain_level_fixed();
                    self.transistion_state(EnvelopeState::Sustain);
                } else {
                    let sustain_level = self.sustain_level_fixed();
                    if self.curve == EnvelopeCurve::Linear && !self.phase_rebased {
                        let drop_amount = LEVEL_SCALE - sustain_level;
                        let current_drop = (drop_amount as u64 * self.cumulative_time_tick as u64)
                            / self.cumulative_time_ticks_for_one_phase as u64;
                        output = LEVEL_SCALE - current_drop as u32;
                    } else {
                        output = interpolate_level(
                            self.decay_start_level,
                            sustain_level,
                            self.shaped_progress(),
                        );
                    }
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
                    if self.curve == EnvelopeCurve::Linear {
                        let remaining =
                            self.cumulative_time_ticks_for_one_phase - self.cumulative_time_tick;
                        let scaled_level = self.release_level as u64 * remaining as u64;
                        let duration = self.cumulative_time_ticks_for_one_phase as u64;
                        output = scaled_level.div_ceil(duration) as u32;
                    } else {
                        output = interpolate_level(self.release_level, 0, self.shaped_progress());
                    }
                }
            }
            EnvelopeState::Idle => {}
        }
        self.cumulative_time_tick = self.cumulative_time_tick.saturating_add(1);
        if matches!(
            self.state,
            EnvelopeState::Attack | EnvelopeState::Decay | EnvelopeState::Release
        ) {
            self.progress
                .advance(self.cumulative_time_ticks_for_one_phase);
        }

        self.current_output_level = output.min(LEVEL_SCALE);
        let target = if self.reversed && self.state != EnvelopeState::Idle {
            LEVEL_SCALE - self.current_output_level
        } else {
            self.current_output_level
        };
        self.ramp_output(target)
    }

    fn shaped_progress(&self) -> u32 {
        self.curve.shape_q16(self.progress.value)
    }

    /// Returns the selected shape for the timed envelope phases.
    pub fn curve(&self) -> EnvelopeCurve {
        self.curve
    }

    /// Changes the phase shape without a level jump or restarting its duration.
    pub fn set_curve(&mut self, curve: EnvelopeCurve) {
        if self.curve == curve {
            return;
        }
        if self.cumulative_time_tick > 0
            && matches!(
                self.state,
                EnvelopeState::Attack | EnvelopeState::Decay | EnvelopeState::Release
            )
        {
            self.cumulative_time_ticks_for_one_phase = self
                .cumulative_time_ticks_for_one_phase
                .saturating_sub(self.cumulative_time_tick)
                .max(1);
            self.cumulative_time_tick = 0;
            match self.state {
                EnvelopeState::Attack => self.retrigger_level = self.current_output_level,
                EnvelopeState::Decay => {
                    self.decay_start_level = self.current_output_level;
                    self.phase_rebased = true;
                }
                EnvelopeState::Release => self.release_level = self.current_output_level,
                EnvelopeState::Idle | EnvelopeState::Sustain => {}
            }
        }
        self.curve = curve;
        if matches!(
            self.state,
            EnvelopeState::Attack | EnvelopeState::Decay | EnvelopeState::Release
        ) {
            self.progress
                .rebuild(self.cumulative_time_ticks_for_one_phase);
        }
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
            curve: EnvelopeCurve::Linear,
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
            decay_start_level: LEVEL_SCALE,
            phase_rebased: false,
            progress: PhaseProgress::default(),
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
            self.progress
                .rebuild(self.cumulative_time_ticks_for_one_phase);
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
        self.decay_start_level = LEVEL_SCALE;
        self.phase_rebased = false;
        self.progress = PhaseProgress::default();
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
            self.progress
                .rebuild(self.cumulative_time_ticks_for_one_phase);
        } else {
            self.state = EnvelopeState::Idle;
            self.progress = PhaseProgress::default();
            if self.reversed {
                self.current_output_level = 0;
            }
        }
    }

    /// Transition to decay phase from attack phase
    fn decay(&mut self) {
        self.decay_start_level = LEVEL_SCALE;
        self.phase_rebased = false;
        self.transistion_state(EnvelopeState::Decay);
        self.cumulative_time_ticks_for_one_phase =
            self.duration_in_ticks(self.configuration.decay_time as u32);
        self.progress
            .rebuild(self.cumulative_time_ticks_for_one_phase);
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
        self.progress
            .rebuild(self.cumulative_time_ticks_for_one_phase);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        interpolate_level, EnvelopConfiguration, EnvelopeCurve, EnvelopeGenerator, EnvelopeState,
        PhaseProgress, LEVEL_SCALE,
    };
    use crate::synth::Clockable;

    fn assert_progress_matches_tick(envelope: &EnvelopeGenerator) {
        if !matches!(
            envelope.state,
            EnvelopeState::Attack | EnvelopeState::Decay | EnvelopeState::Release
        ) || envelope.cumulative_time_ticks_for_one_phase == 0
        {
            return;
        }
        let expected = (u64::from(envelope.cumulative_time_tick) * u64::from(LEVEL_SCALE)
            / u64::from(envelope.cumulative_time_ticks_for_one_phase))
            as u32;
        assert_eq!(
            envelope.progress.value,
            expected,
            "tick={}, ticks={}, state={:?}",
            envelope.cumulative_time_tick,
            envelope.cumulative_time_ticks_for_one_phase,
            envelope.state
        );
    }

    #[test]
    fn phase_progress_matches_exact_q16_division() {
        for ticks in [
            1, 2, 3, 7, 255, 256, 257, 1_000, 65_535, 65_536, 65_537, 1_000_003,
        ] {
            let mut progress = PhaseProgress::default();
            progress.rebuild(ticks);
            for sample in 0..=ticks {
                let expected =
                    (u64::from(sample) * u64::from(LEVEL_SCALE) / u64::from(ticks)) as u32;
                assert_eq!(progress.value, expected, "ticks={ticks}, sample={sample}");
                progress.advance(ticks);
            }
        }
    }

    #[test]
    fn phase_progress_handles_zero_and_maximum_ticks() {
        let mut progress = PhaseProgress::default();
        progress.rebuild(0);
        progress.advance(0);
        assert_eq!(progress.value, 0);

        let ticks = 4_294_836;
        progress.rebuild(ticks);
        for _ in 0..ticks {
            progress.advance(ticks);
        }
        assert_eq!(progress.value, LEVEL_SCALE);
    }

    #[test]
    fn progress_tracks_the_active_phase_across_transitions() {
        let curves = [EnvelopeCurve::Linear, EnvelopeCurve::Logarithmic];
        for start_curve in curves {
            for (attack, decay, sustain, release) in [
                (1_u16, 1_u16, 50_i16, 1_u16),
                (100, 20, 25, 80),
                (5_000, 10, 100, 5_000),
            ] {
                let mut envelope = EnvelopeGenerator::new(
                    EnvelopConfiguration {
                        attack_time: attack,
                        decay_time: decay,
                        sustain_level: sustain,
                        release_time: release,
                    },
                    1_000,
                );
                envelope.set_curve(start_curve);
                envelope.open_gate();
                for sample in 0..2_000 {
                    assert_progress_matches_tick(&envelope);
                    if sample == 300 {
                        envelope.set_curve(match start_curve {
                            EnvelopeCurve::Linear => EnvelopeCurve::Logarithmic,
                            EnvelopeCurve::Logarithmic => EnvelopeCurve::Linear,
                        });
                    }
                    if sample == 700 {
                        envelope.open_gate();
                    }
                    if sample == 1_200 {
                        envelope.close_gate();
                    }
                    envelope.clock_fixed();
                }
            }
        }
    }

    #[test]
    fn logarithmic_levels_match_the_division_reference() {
        let config = EnvelopConfiguration {
            attack_time: 100,
            decay_time: 80,
            sustain_level: 25,
            release_time: 120,
        };
        let mut envelope = EnvelopeGenerator::new(config, 1_000);
        envelope.set_curve(EnvelopeCurve::Logarithmic);
        envelope.open_gate();

        let curve = EnvelopeCurve::Logarithmic;
        let shape = |sample: u32, ticks: u32| {
            let progress = (u64::from(sample) * u64::from(LEVEL_SCALE) / u64::from(ticks)) as u32;
            curve.shape_q16(progress)
        };

        for sample in 0..100 {
            let expected = interpolate_level(0, LEVEL_SCALE, shape(sample, 100));
            assert_eq!(envelope.clock_fixed(), expected, "attack sample {sample}");
        }
        assert_eq!(envelope.clock_fixed(), LEVEL_SCALE);

        let sustain = 25 * LEVEL_SCALE / 100;
        for sample in 1..80 {
            let expected = interpolate_level(LEVEL_SCALE, sustain, shape(sample, 80));
            assert_eq!(envelope.clock_fixed(), expected, "decay sample {sample}");
        }
        assert_eq!(envelope.clock_fixed(), sustain);
        assert_eq!(envelope.clock_fixed(), sustain);

        envelope.close_gate();
        for sample in 0..120 {
            let expected = interpolate_level(sustain, 0, shape(sample, 120));
            assert_eq!(envelope.clock_fixed(), expected, "release sample {sample}");
        }
        assert_eq!(envelope.clock_fixed(), 0);
    }

    #[test]
    fn logarithmic_curve_has_expected_endpoints_and_is_monotonic() {
        let curve = EnvelopeCurve::Logarithmic;
        assert_eq!(curve.shape_q16(0), 0);
        assert_eq!(curve.shape_q16(LEVEL_SCALE), LEVEL_SCALE);
        assert_eq!(curve.shape_q16(u32::MAX), LEVEL_SCALE);
        for (progress, expected) in [(16_384, 36_830u32), (32_768, 50_585), (49_152, 59_223)] {
            assert!(curve.shape_q16(progress).abs_diff(expected) <= 2);
        }
        let mut previous = 0;
        for progress in 0..=LEVEL_SCALE {
            let value = curve.shape_q16(progress);
            assert!(value >= previous && value <= LEVEL_SCALE);
            previous = value;
        }
    }

    #[test]
    fn logarithmic_phases_reach_targets_and_reverse_still_silences_idle() {
        let config = EnvelopConfiguration {
            attack_time: 100,
            decay_time: 100,
            sustain_level: 25,
            release_time: 100,
        };
        let mut envelope = EnvelopeGenerator::new(config, 1_000);
        envelope.set_curve(EnvelopeCurve::Logarithmic);
        envelope.open_gate();
        let mut last = 0;
        for _ in 0..=100 {
            let level = envelope.clock_fixed();
            assert!(level >= last);
            last = level;
        }
        assert_eq!(last, LEVEL_SCALE);
        for _ in 0..100 {
            envelope.clock_fixed();
        }
        assert_eq!(envelope.clock_fixed(), LEVEL_SCALE / 4);
        envelope.close_gate();
        last = LEVEL_SCALE;
        for _ in 0..=100 {
            let level = envelope.clock_fixed();
            assert!(level <= last);
            last = level;
        }
        assert_eq!(last, 0);
        envelope.reversed = true;
        envelope.open_gate();
        for _ in 0..100 {
            envelope.clock_fixed();
        }
        envelope.close_gate();
        for _ in 0..110 {
            envelope.clock_fixed();
        }
        assert_eq!(envelope.clock_fixed(), 0);
    }

    #[test]
    fn logarithmic_retrigger_and_zero_length_phases_are_safe() {
        let mut env = EnvelopeGenerator::new(
            EnvelopConfiguration {
                attack_time: 100,
                decay_time: 10,
                sustain_level: 50,
                release_time: 100,
            },
            1_000,
        );
        env.set_curve(EnvelopeCurve::Logarithmic);
        env.open_gate();
        for _ in 0..30 {
            env.clock_fixed();
        }
        env.close_gate();
        for _ in 0..20 {
            env.clock_fixed();
        }
        let before = env.current_output_level;
        env.open_gate();
        assert_eq!(env.clock_fixed(), before);
        for _ in 0..101 {
            env.clock_fixed();
        }
        assert!(env.current_output_level <= LEVEL_SCALE);

        let mut instant = EnvelopeGenerator::new(
            EnvelopConfiguration {
                attack_time: 0,
                decay_time: 0,
                sustain_level: 30,
                release_time: 0,
            },
            u16::MAX,
        );
        instant.set_curve(EnvelopeCurve::Logarithmic);
        instant.open_gate();
        assert_eq!(instant.clock_fixed(), LEVEL_SCALE);
        assert_eq!(instant.clock_fixed(), LEVEL_SCALE * 30 / 100);
        instant.close_gate();
        assert_eq!(instant.clock_fixed(), 0);
    }

    #[test]
    fn changing_curve_during_each_phase_keeps_level_and_remaining_duration() {
        let config = EnvelopConfiguration {
            attack_time: 100,
            decay_time: 100,
            sustain_level: 25,
            release_time: 100,
        };
        for (start, end) in [
            (EnvelopeCurve::Linear, EnvelopeCurve::Logarithmic),
            (EnvelopeCurve::Logarithmic, EnvelopeCurve::Linear),
        ] {
            for phase in [
                EnvelopeState::Attack,
                EnvelopeState::Decay,
                EnvelopeState::Release,
            ] {
                let mut env = EnvelopeGenerator::new(config, 1_000);
                env.set_curve(start);
                env.open_gate();
                if phase != EnvelopeState::Attack {
                    for _ in 0..120 {
                        env.clock_fixed();
                    }
                }
                if phase == EnvelopeState::Release {
                    env.close_gate();
                }
                for _ in 0..20 {
                    env.clock_fixed();
                }
                assert!(env.state == phase);
                let before = env.current_output_level;
                let remaining = env.cumulative_time_ticks_for_one_phase - env.cumulative_time_tick;
                env.set_curve(end);
                assert_eq!(env.clock_fixed(), before);
                for _ in 0..remaining {
                    env.clock_fixed();
                }
                assert!(env.state != phase);
            }
        }
    }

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
