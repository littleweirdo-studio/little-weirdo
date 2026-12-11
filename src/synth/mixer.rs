//! Mixer to mix all generated signals

use serde::{Deserialize, Serialize};

use super::AMOUNT_OF_VOICES;
#[derive(Copy, Clone, Serialize, Deserialize)]
pub struct MixerConfiguration {
    pub gain_voices: [u8; AMOUNT_OF_VOICES],
    pub gain_main: u8,
    #[serde(default = "default_balance")]
    pub balance: i8,
}

// -100 = left, 0 = middle, 100 = right
fn default_balance() -> i8 {
    0
}

pub struct Mixer {
    pub config: MixerConfiguration,
}

impl Mixer {
    pub fn new(config: MixerConfiguration) -> Self {
        Self { config }
    }

    pub fn reload(&mut self, config: MixerConfiguration) {
        self.config = config;
    }

    pub fn apply_voice_gain(&self, sample: i16, voice_gain: u8) -> i16 {
        Self::apply_output_gain(sample, u16::from(voice_gain))
    }

    pub fn apply_output_gain(sample: i16, gain: u16) -> i16 {
        (sample as i32 * gain as i32 / 100).clamp(i16::MIN as i32, i16::MAX as i32) as i16
    }
}

#[cfg(test)]
mod tests {
    use super::{Mixer, MixerConfiguration};

    fn mixer() -> Mixer {
        Mixer::new(MixerConfiguration {
            gain_voices: [100; super::AMOUNT_OF_VOICES],
            gain_main: 100,
            balance: 0,
        })
    }

    #[test]
    fn voice_gain_scales_and_saturates_signed_samples() {
        let mixer = mixer();
        assert_eq!(mixer.apply_voice_gain(10_000, 100), 10_000);
        assert_eq!(mixer.apply_voice_gain(-10_000, 0), 0);
        assert_eq!(mixer.apply_voice_gain(20_000, 255), i16::MAX);
        assert_eq!(mixer.apply_voice_gain(-20_000, 255), i16::MIN);
    }

    #[test]
    fn output_gain_scales_and_saturates_signed_samples() {
        for sample in [i16::MIN, -10_000, 0, 10_000, i16::MAX] {
            assert_eq!(Mixer::apply_output_gain(sample, 100), sample);
            assert_eq!(Mixer::apply_output_gain(sample, 0), 0);
        }
        assert_eq!(Mixer::apply_output_gain(10_000, 200), 20_000);
        assert_eq!(Mixer::apply_output_gain(-10_000, 200), -20_000);
        assert_eq!(Mixer::apply_output_gain(20_000, 255), i16::MAX);
        assert_eq!(Mixer::apply_output_gain(10_000, u16::MAX), i16::MAX);
        assert_eq!(Mixer::apply_output_gain(-10_000, u16::MAX), i16::MIN);
        assert_eq!(Mixer::apply_output_gain(i16::MIN, u16::MAX), i16::MIN);
    }
}
