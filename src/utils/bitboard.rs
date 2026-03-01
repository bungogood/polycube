#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bitboard(pub u64);

impl Bitboard {
    pub fn empty() -> Self {
        Bitboard(0)
    }

    pub fn set(&mut self, index: usize) {
        self.0 |= 1 << index;
    }

    pub fn get(&self, index: usize) -> bool {
        self.0 & (1 << index) != 0
    }

    pub fn intersects(&self, other: u64) -> bool {
        self.0 & other != 0
    }

    pub fn union(&self, other: u64) -> u64 {
        self.0 | other
    }

    pub fn bits(&self) -> u64 {
        self.0
    }

    pub fn count(&self) -> u32 {
        self.0.count_ones()
    }
}

impl From<u64> for Bitboard {
    fn from(bits: u64) -> Self {
        Bitboard(bits)
    }
}
