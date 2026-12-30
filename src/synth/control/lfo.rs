//! LFO waveform, timing and routing controls.

use super::SynthControl;

impl SynthControl<'_> {
    pub fn change_lfo(&mut self, id: u8, waveform: u8, timing: u16) {
        let lfo = &mut self.synth.lfo[id as usize];
        let mut config = lfo.get_lfo_config();
        config.soundbank_index = waveform;
        config.time = timing;
        lfo.reload_lfo(config);
    }

    /// Change an LFO waveform using a bank and slot.
    pub fn change_lfo_banked(&mut self, id: u8, bank: u8, slot: u8, timing: u16) -> bool {
        if usize::from(id) >= self.synth.lfo.len()
            || bank >= 5
            || slot >= 100
            || self
                .synth
                .waveforms
                .get(u16::from(bank) * 100 + u16::from(slot))
                .is_none()
        {
            return false;
        }
        self.change_lfo(id, slot, timing);
        self.synth.lfo[usize::from(id)].set_waveform_bank(bank);
        true
    }

    pub fn change_lfo_routing(&mut self, lfo_filter: i8, lfo_freq: i8, lfo_freq_amount: u16) {
        let mut routing = self.synth.router.config;
        routing.lfo_to_filter = lfo_filter;
        routing.lfo_to_freq = lfo_freq;
        if routing.lfo_to_freq != -1 {
            routing.lfo_to_freq_amount = lfo_freq_amount;
        } else {
            routing.lfo_to_freq_amount = 0;
        }

        self.synth.router.reload(routing);
    }

    /// Set LFO destinations (-1 for off, 0..=3 for LFOs) and frequency depth in Hz.
    /// The depth is retained even while frequency routing is off.
    pub fn set_lfo_routing(
        &mut self,
        lfo_filter: i8,
        lfo_freq: i8,
        lfo_freq_amount: u16,
        lfo_balance: i8,
    ) {
        let mut routing = self.synth.router.config;
        routing.lfo_to_filter = lfo_filter;
        routing.lfo_to_freq = lfo_freq;
        routing.lfo_to_freq_amount = lfo_freq_amount;
        routing.lfo_to_balance = lfo_balance;
        self.synth.router.reload(routing);
    }

    /// Cutoff currently driven by the routed LFO, if any.
    pub fn lfo_filter_cutoff(&self) -> Option<u16> {
        self.synth.lfo_filter_cutoff
    }

    /// Set the routed filter LFO depth as a percentage of the full sweep.
    ///
    /// The cutoff sweeps symmetrically around the filter's configured cutoff,
    /// clamped to the valid cutoff range. The value is clamped to 0..=100. The
    /// depth is retained even while filter routing is off.
    pub fn set_lfo_filter_amount(&mut self, amount: u8) {
        self.synth.router.lfo_filter_amount = amount.min(100);
    }

    /// Filter LFO depth as a percentage of the full sweep.
    pub fn lfo_filter_amount(&self) -> u8 {
        self.synth.router.lfo_filter_amount
    }
}
