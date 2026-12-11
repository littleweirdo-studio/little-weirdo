extern crate alloc;
use alloc::vec::Vec;

/// Number of samples in one waveform table.
pub const WAVEFORM_SAMPLES: usize = 600;

pub trait Waveforms {
    /// Returns the waveform at `index`, or `None` when it is not in the bank.
    fn get_waveform_reference(&self, index: u8) -> Option<&[i16]>;
}

// Struct that holds multiple boxed Waveforms
#[derive(Clone)]
pub struct BoxedWaveforms {
    data: Vec<BoxedWaveform>,
}

impl Default for BoxedWaveforms {
    fn default() -> Self {
        Self::new()
    }
}

impl BoxedWaveforms {
    // Creates a new empty BoxedWaveforms instance with capacity for 10 waveforms
    pub fn new() -> Self {
        Self {
            data: Vec::with_capacity(10),
        }
    }

    // Adds a new wavetable to the collection
    pub fn add(&mut self, wt: BoxedWaveform) {
        self.data.push(wt);
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

// Struct representing a single wavetable containing audio samples
#[derive(Clone)]
pub struct BoxedWaveform {
    data: Vec<i16>,
}

impl BoxedWaveform {
    /// Creates a waveform from little-endian raw 16-bit samples.
    ///
    /// Missing samples are padded with silence and extra samples are ignored,
    /// so malformed soundbank files cannot cause out-of-bounds reads.
    pub fn new(data: &[u8]) -> Self {
        let mut samples = Vec::with_capacity(WAVEFORM_SAMPLES);
        let (chunks, _) = data.as_chunks::<2>();
        for chunk in chunks.iter().take(WAVEFORM_SAMPLES) {
            samples.push(i16::from_le_bytes(*chunk));
        }
        samples.resize(WAVEFORM_SAMPLES, 0);
        Self { data: samples }
    }
}

// Implementation of the Waveforms trait for BoxedWaveforms
// Allows retrieving a specific waveform by its index
impl Waveforms for BoxedWaveforms {
    fn get_waveform_reference(&self, index: u8) -> Option<&[i16]> {
        self.data
            .get(index as usize)
            .map(|waveform| waveform.data.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::{BoxedWaveform, BoxedWaveforms, Waveforms, WAVEFORM_SAMPLES};

    #[test]
    fn waveforms_are_fixed_size_and_bounds_checked() {
        let mut waveforms = BoxedWaveforms::new();
        waveforms.add(BoxedWaveform::new(&[1, 0, 0, 0x80]));

        let waveform = waveforms.get_waveform_reference(0).unwrap();
        assert_eq!(waveform.len(), WAVEFORM_SAMPLES);
        assert_eq!(&waveform[..2], &[1, i16::MIN]);
        assert!(waveform[2..].iter().all(|sample| *sample == 0));
        assert!(waveforms.get_waveform_reference(1).is_none());
    }
}
