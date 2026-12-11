//! Experimental coefficient calculations; the production filter remains unchanged.

const ONE: i64 = 1 << 16;
const TABLE_STEP: i64 = 256;
const TABLE_LEN: usize = 769;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coefficients {
    pub a1: i64,
    pub a2: i64,
    pub a3: i64,
    pub damping: i64,
}

fn fixed_mul(a: i64, b: i64) -> i64 {
    ((a as i128 * b as i128) >> 16).clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

fn inputs(cutoff: u16, resonance: u16) -> (i64, i64) {
    let g = i64::from(cutoff) * ONE / i64::from(u16::MAX);
    (g, damping(resonance))
}

fn damping(resonance: u16) -> i64 {
    let resonance = i64::from(resonance) * ONE / i64::from(u16::MAX);
    let q = ONE / 2 + fixed_mul(ONE * 19 / 2, fixed_mul(resonance, resonance));
    ONE * ONE / q
}

fn finish(g: i64, damping: i64, a1: i64) -> Coefficients {
    let a2 = fixed_mul(g, a1);
    Coefficients {
        a1,
        a2,
        a3: fixed_mul(g, a2),
        damping,
    }
}

pub fn fixed(cutoff: u16, resonance: u16) -> Coefficients {
    let (g, damping) = inputs(cutoff, resonance);
    calculate(g, damping)
}

fn calculate(g: i64, damping: i64) -> Coefficients {
    let denominator = ONE + fixed_mul(g, g + damping);
    finish(g, damping, ONE * ONE / denominator)
}

#[derive(Default)]
pub struct ResonanceCache {
    resonance: Option<u16>,
    damping: i64,
}

impl ResonanceCache {
    fn damping(&mut self, resonance: u16) -> i64 {
        if self.resonance != Some(resonance) {
            self.damping = damping(resonance);
            self.resonance = Some(resonance);
        }
        self.damping
    }

    pub fn coefficients(&mut self, cutoff: u16, resonance: u16) -> Coefficients {
        let g = i64::from(cutoff) * ONE / i64::from(u16::MAX);
        calculate(g, self.damping(resonance))
    }
}

const CACHE_LEN: usize = 128;

#[derive(Clone, Copy, Default)]
struct CacheEntry {
    key: u32,
    a1: u32,
    a2: u32,
    a3: u32,
    damping: u32,
    valid: bool,
}

pub struct CoefficientCache {
    entries: [CacheEntry; CACHE_LEN],
    resonance: ResonanceCache,
}

impl Default for CoefficientCache {
    fn default() -> Self {
        Self {
            entries: [CacheEntry::default(); CACHE_LEN],
            resonance: ResonanceCache::default(),
        }
    }
}

impl CoefficientCache {
    pub fn coefficients(&mut self, cutoff: u16, resonance: u16) -> Coefficients {
        let key = (u32::from(resonance) << 16) | u32::from(cutoff);
        let entry = &mut self.entries[(usize::from(cutoff) / 100) % CACHE_LEN];
        if entry.valid && entry.key == key {
            return Coefficients {
                a1: i64::from(entry.a1),
                a2: i64::from(entry.a2),
                a3: i64::from(entry.a3),
                damping: i64::from(entry.damping),
            };
        }
        let result = self.resonance.coefficients(cutoff, resonance);
        *entry = CacheEntry {
            key,
            a1: result.a1 as u32,
            a2: result.a2 as u32,
            a3: result.a3 as u32,
            damping: result.damping as u32,
            valid: true,
        };
        result
    }
}

const fn reciprocal_table() -> [u32; TABLE_LEN] {
    let mut table = [0; TABLE_LEN];
    let mut index = 0;
    while index < TABLE_LEN {
        table[index] = (ONE * ONE / (ONE + index as i64 * TABLE_STEP)) as u32;
        index += 1;
    }
    table
}

static RECIPROCAL_TABLE: [u32; TABLE_LEN] = reciprocal_table();

pub fn lookup(cutoff: u16, resonance: u16) -> Coefficients {
    let (g, damping) = inputs(cutoff, resonance);
    let denominator = ONE + fixed_mul(g, g + damping);
    let offset = denominator - ONE;
    let index = (offset / TABLE_STEP) as usize;
    let fraction = offset % TABLE_STEP;
    let a1 = if index == TABLE_LEN - 1 {
        i64::from(RECIPROCAL_TABLE[index])
    } else {
        let lower = i64::from(RECIPROCAL_TABLE[index]);
        let upper = i64::from(RECIPROCAL_TABLE[index + 1]);
        lower + (((upper - lower) * fraction) >> 8)
    };
    finish(g, damping, a1)
}

pub fn floating(cutoff: u16, resonance: u16) -> Coefficients {
    let g = f32::from(cutoff) / f32::from(u16::MAX);
    let resonance = f32::from(resonance) / f32::from(u16::MAX);
    let q = 0.5 + 9.5 * resonance * resonance;
    let damping = 1.0 / q;
    let a1 = 1.0 / (1.0 + g * (g + damping));
    let a2 = g * a1;
    Coefficients {
        a1: (a1 * ONE as f32) as i64,
        a2: (a2 * ONE as f32) as i64,
        a3: (g * a2 * ONE as f32) as i64,
        damping: (damping * ONE as f32) as i64,
    }
}
