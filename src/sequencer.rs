//! Sample-rate driven step sequencer.

pub const AMOUNT_OF_STEPS: usize = 16;
pub const AMOUNT_OF_LANES: usize = 10;

const DEFAULT_SAMPLE_RATE: u32 = 44_100;
const DEFAULT_BPM: u16 = 120;

/// A step sequencer with one note per lane.
pub struct Sequencer {
    lanes: [SequencerLane; AMOUNT_OF_LANES],
    playing: bool,
    counter: u8,
    samples_per_step: u32,
    samples_until_step: u32,
}

/// A single lane with an optional note and sixteen step triggers.
#[derive(Copy, Clone)]
pub struct SequencerLane {
    note: u8,
    pub steps: [bool; AMOUNT_OF_STEPS],
}

impl Default for Sequencer {
    fn default() -> Self {
        Self::new()
    }
}

impl Sequencer {
    pub fn new() -> Self {
        Self::with_tempo(DEFAULT_SAMPLE_RATE, DEFAULT_BPM)
    }

    pub fn with_tempo(sample_rate: u32, bpm: u16) -> Self {
        Self {
            lanes: [SequencerLane {
                note: 0,
                steps: [false; AMOUNT_OF_STEPS],
            }; AMOUNT_OF_LANES],
            playing: false,
            counter: 0,
            samples_per_step: samples_per_step(sample_rate, bpm),
            samples_until_step: 0,
        }
    }

    /// Update the clock so sixteenth notes follow the given tempo.
    pub fn set_tempo(&mut self, sample_rate: u32, bpm: u16) {
        self.samples_per_step = samples_per_step(sample_rate, bpm);
        self.samples_until_step = self.samples_until_step.min(self.samples_per_step);
    }

    /// Set the MIDI note for a lane.
    pub fn set_lane_note(&mut self, lane: usize, note: u8) {
        if let Some(lane) = self.lanes.get_mut(lane) {
            lane.note = note;
        }
    }

    /// Activate a step in a lane.
    pub fn set_step(&mut self, lane: usize, step: usize) {
        if let Some(step) = self.step_mut(lane, step) {
            *step = true;
        }
    }

    /// Toggle a step and return its new state.
    pub fn flip_step(&mut self, lane: usize, step: usize) -> bool {
        match self.step_mut(lane, step) {
            Some(step) => {
                *step = !*step;
                *step
            }
            None => false,
        }
    }

    /// Deactivate a step in a lane.
    pub fn clear_step(&mut self, lane: usize, step: usize) {
        if let Some(step) = self.step_mut(lane, step) {
            *step = false;
        }
    }

    pub fn get_lane(&self, lane: usize) -> Option<SequencerLane> {
        self.lanes.get(lane).copied()
    }

    pub fn start(&mut self) {
        self.playing = true;
    }

    pub fn stop(&mut self) {
        self.playing = false;
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// The next step that will be triggered.
    pub fn get_position(&self) -> u8 {
        self.counter
    }

    /// Called once per audio sample.
    ///
    /// Returns `(trigger, note)` for every lane; only one call per step returns triggers.
    pub fn clock(&mut self) -> [(bool, u8); AMOUNT_OF_LANES] {
        let mut hits = [(false, 0); AMOUNT_OF_LANES];
        if !self.playing {
            return hits;
        }

        if self.samples_until_step > 0 {
            self.samples_until_step -= 1;
            return hits;
        }

        self.samples_until_step = self.samples_per_step.saturating_sub(1);
        let step = usize::from(self.counter);
        self.counter = ((step + 1) % AMOUNT_OF_STEPS) as u8;

        for (hit, lane) in hits.iter_mut().zip(&self.lanes) {
            *hit = (lane.steps[step], lane.note);
        }
        hits
    }

    fn step_mut(&mut self, lane: usize, step: usize) -> Option<&mut bool> {
        self.lanes.get_mut(lane)?.steps.get_mut(step)
    }
}

fn samples_per_step(sample_rate: u32, bpm: u16) -> u32 {
    let beats_per_second = u32::from(bpm.max(1));
    (sample_rate.saturating_mul(60) / beats_per_second.saturating_mul(4)).max(1)
}

#[cfg(test)]
mod tests {
    use super::{Sequencer, AMOUNT_OF_LANES, AMOUNT_OF_STEPS};

    #[test]
    fn steps_advance_at_the_configured_tempo() {
        let mut sequencer = Sequencer::with_tempo(100, 60);
        sequencer.start();
        sequencer.set_step(0, 0);
        sequencer.set_step(0, 1);
        sequencer.set_lane_note(0, 60);

        assert!(sequencer.clock()[0].0);

        for _ in 0..24 {
            assert_eq!(sequencer.clock()[0], (false, 0));
        }
        assert_eq!(sequencer.clock()[0], (true, 60));
    }

    #[test]
    fn invalid_step_access_is_ignored() {
        let mut sequencer = Sequencer::new();
        sequencer.set_step(AMOUNT_OF_LANES, 0);
        assert!(!sequencer.flip_step(0, AMOUNT_OF_STEPS));
        assert!(sequencer.get_lane(AMOUNT_OF_LANES).is_none());
    }
}
