//! Routing the signals

use serde::{Deserialize, Serialize};

use super::AMOUNT_OF_VOICES;

#[derive(Copy, Clone, Serialize, Deserialize)]
pub struct RoutingConfiguration {
    pub voices_to_envelop: [u8; AMOUNT_OF_VOICES],
    pub lfo_to_voice: [i8; AMOUNT_OF_VOICES],
    pub lfo_to_filter: i8,
    pub lfo_to_freq: i8,
    #[serde(default = "default_lfo_to_balance")]
    pub lfo_to_balance: i8,
    pub lfo_to_freq_amount: u16,
}

fn default_lfo_to_balance() -> i8 {
    -1
}

pub struct Router {
    pub config: RoutingConfiguration,
    /// Filter cutoff modulation depth as a percentage of the full LFO sweep.
    pub lfo_filter_amount: u8,
}

impl Router {
    pub fn new(config: RoutingConfiguration, lfo_filter_amount: u8) -> Self {
        Self {
            config,
            lfo_filter_amount,
        }
    }

    pub fn reload(&mut self, config: RoutingConfiguration) {
        self.config = config;
    }
}
