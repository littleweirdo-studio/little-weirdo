extern crate alloc;
use crate::synth::patch::Patch;
use alloc::boxed::Box;
use alloc::vec::Vec;

pub trait Patches {
    /// Returns the patch at `index`, or `None` when it is not in the bank.
    fn get_patches_reference(&self, index: u8) -> Option<&Patch>;
    fn size(&self) -> u8;
}

#[derive(Clone)]
pub struct BoxedPatches {
    pub data: Vec<BoxedPatch>,
}

impl Default for BoxedPatches {
    fn default() -> Self {
        Self::new()
    }
}

impl BoxedPatches {
    pub fn new() -> Self {
        Self {
            data: Vec::with_capacity(10),
        }
    }

    // Adds a new patch to the collection
    pub fn add(&mut self, wt: BoxedPatch) {
        self.data.push(wt);
    }

    pub fn size(&mut self) -> usize {
        self.data.len()
    }
}

// Struct representing a single patch containing audio samples
#[derive(Clone)]
pub struct BoxedPatch {
    pub data: Box<Patch>,
}

impl BoxedPatch {
    // Creates a new patch from raw byte data
    // Each sample is assumed to be 2 bytes (16-bit) in big-endian format
    pub fn new(patch: Patch) -> Self {
        Self {
            data: Box::new(patch),
        }
    }
}

// Implementation of the patchs trait for Boxedpatchs
// Allows retrieving a specific patch by its index
impl Patches for BoxedPatches {
    fn get_patches_reference(&self, index: u8) -> Option<&Patch> {
        self.data
            .get(index as usize)
            .map(|patch| patch.data.as_ref())
    }

    fn size(&self) -> u8 {
        self.data.len() as u8
    }
}
