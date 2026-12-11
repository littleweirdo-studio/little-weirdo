//! Main volume and digital output gain controls.

use super::SynthControl;

impl SynthControl<'_> {
    /// Change the main volume of the synthesizer
    pub fn change_main_volume(&mut self, velocity: u8) {
        self.synth.mixer.config.gain_main = velocity;
    }

    /// Set digital output gain as a percentage (100 is unity).
    pub fn set_digital_gain(&mut self, gain: u16) {
        self.synth.digital_gain = gain;
    }
}
