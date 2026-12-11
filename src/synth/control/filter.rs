//! Internal and external filter controls.

use super::SynthControl;
use crate::effects::filter::{
    shelf_gain_control, shelf_gain_db, FilterConfig, FilterSlope, KindOfFilter,
};

impl SynthControl<'_> {
    pub fn filter_settings(&self) -> (bool, u16, u16, u8) {
        let config = self.filter_config(self.synth.external_filter);
        let kind = match config.kind_of_filter {
            KindOfFilter::Low => 0,
            KindOfFilter::High => 1,
            KindOfFilter::Band => 2,
            KindOfFilter::Notch => 3,
            KindOfFilter::LowShelf => 4,
            KindOfFilter::HighShelf => 5,
        };
        (
            config.enabled,
            config.cutoff_frequency,
            config.resonance,
            kind,
        )
    }

    /// Return the independent internal or external filter configuration.
    pub fn filter_config(&self, external: bool) -> FilterConfig {
        if external {
            self.synth.external_filter_config
        } else {
            self.synth.internal_filter_config
        }
    }

    fn update_selected_filter(&mut self, config: FilterConfig) {
        if self.synth.external_filter {
            self.synth.external_filter_config = config;
        } else {
            self.synth.internal_filter_config = config;
            let mut effective = config;
            if config.enabled {
                if let Some(cutoff) = self.synth.lfo_filter_cutoff {
                    effective.cutoff_frequency = cutoff;
                }
            }
            self.synth.filter.reload(effective);
        }
    }

    /// Select which filter the controls edit without changing either enable state.
    pub fn set_external_filter(&mut self, external: bool) {
        self.synth.external_filter = external;
    }

    pub fn filter_slope(&self) -> FilterSlope {
        self.filter_config(self.synth.external_filter).slope
    }

    pub fn toggle_filter(&mut self) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.enabled = !config.enabled;
        self.update_selected_filter(config);
    }

    pub fn adjust_filter_cutoff(&mut self, clockwise: bool) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.cutoff_frequency = if clockwise {
            config.cutoff_frequency.saturating_add(500)
        } else {
            config.cutoff_frequency.saturating_sub(500)
        };
        self.update_selected_filter(config);
    }

    pub fn adjust_filter_resonance(&mut self, clockwise: bool) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.resonance = if matches!(
            config.kind_of_filter,
            KindOfFilter::LowShelf | KindOfFilter::HighShelf
        ) {
            let gain = shelf_gain_db(config.resonance);
            shelf_gain_control(if clockwise { gain + 1 } else { gain - 1 })
        } else if clockwise {
            config.resonance.saturating_add(500)
        } else {
            config.resonance.saturating_sub(500)
        };
        self.update_selected_filter(config);
    }

    pub fn cycle_filter_kind(&mut self, clockwise: bool) {
        let mut config = self.filter_config(self.synth.external_filter);
        let kind = match (config.kind_of_filter, clockwise) {
            (KindOfFilter::Low, true) => KindOfFilter::High,
            (KindOfFilter::Low, false) => KindOfFilter::HighShelf,
            (KindOfFilter::High, true) => KindOfFilter::Band,
            (KindOfFilter::High, false) => KindOfFilter::Low,
            (KindOfFilter::Band, true) => KindOfFilter::Notch,
            (KindOfFilter::Band, false) => KindOfFilter::High,
            (KindOfFilter::Notch, true) => KindOfFilter::LowShelf,
            (KindOfFilter::Notch, false) => KindOfFilter::Band,
            (KindOfFilter::LowShelf, true) => KindOfFilter::HighShelf,
            (KindOfFilter::LowShelf, false) => KindOfFilter::Notch,
            (KindOfFilter::HighShelf, true) => KindOfFilter::Low,
            (KindOfFilter::HighShelf, false) => KindOfFilter::LowShelf,
        };
        config.kind_of_filter = kind;
        self.update_selected_filter(config);
    }

    pub fn cycle_filter_slope(&mut self) {
        let mut config = self.filter_config(self.synth.external_filter);
        let slope = match config.slope {
            FilterSlope::Db12 => FilterSlope::Db24,
            FilterSlope::Db24 => FilterSlope::Db12,
        };
        config.slope = slope;
        self.update_selected_filter(config);
    }

    /// Change the filter cutoff frequency
    pub fn change_cutoff(&mut self, velocity: u8) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.cutoff_frequency = velocity as u16 * 255;
        self.update_selected_filter(config);
    }

    /// Change the filter resonance
    pub fn change_resonance(&mut self, velocity: u8) {
        let mut config = self.filter_config(self.synth.external_filter);
        config.resonance = velocity as u16 * 255;
        self.update_selected_filter(config);
    }
}
