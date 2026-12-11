//! Numeric keypad for entering a PIN, with the digits shuffled for every
//! showing.
//!
//! Three rows of three digits, then a bottom row with the tenth digit in the
//! middle between Clear and Backspace. Only the digits move; Clear and
//! Backspace never do. A new layout per showing means a screen recorder or
//! a watcher who sees where the pointer clicked learns nothing about the
//! digits.

use getrandom::fill;

use crate::keyboard::SplitMix64;

pub const ROWS: usize = 4;
pub const COLS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKey {
    Digit(char),
    Clear,
    Backspace,
}

#[derive(Clone, Debug)]
pub struct PinPad {
    digits: [char; 10],
}

impl Default for PinPad {
    fn default() -> Self {
        Self::new()
    }
}

impl PinPad {
    /// Digits in order `0..=9`; call [`randomize`](Self::randomize) to shuffle.
    pub fn new() -> Self {
        Self { digits: ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'] }
    }

    /// A fresh permutation from the OS CSPRNG.
    pub fn randomize(&mut self) -> Result<(), getrandom::Error> {
        let mut seed = [0u8; 8];
        fill(&mut seed)?;
        self.randomize_with_seed(u64::from_le_bytes(seed));
        Ok(())
    }

    /// Deterministic variant for tests.
    pub fn randomize_with_seed(&mut self, seed: u64) {
        let mut rng = SplitMix64(seed);
        for i in (1..self.digits.len()).rev() {
            let j = rng.below(i + 1);
            self.digits.swap(i, j);
        }
    }

    pub fn key(&self, row: usize, col: usize) -> PadKey {
        match (row, col) {
            (0..=2, 0..=2) => PadKey::Digit(self.digits[row * COLS + col]),
            (3, 0) => PadKey::Clear,
            (3, 1) => PadKey::Digit(self.digits[9]),
            (3, 2) => PadKey::Backspace,
            _ => panic!("pin pad cell out of range"),
        }
    }

    /// The digits in cell order, left to right and top to bottom.
    pub fn digits_in_order(&self) -> Vec<char> {
        let mut out = Vec::with_capacity(10);
        for row in 0..ROWS {
            for col in 0..COLS {
                if let PadKey::Digit(c) = self.key(row, col) {
                    out.push(c);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_every_digit_once() {
        let mut p = PinPad::new();
        p.randomize_with_seed(11);
        let mut d = p.digits_in_order();
        d.sort_unstable();
        assert_eq!(d, ('0'..='9').collect::<Vec<_>>());
    }

    #[test]
    fn clear_and_backspace_never_move() {
        let mut p = PinPad::new();
        p.randomize_with_seed(3);
        assert_eq!(p.key(3, 0), PadKey::Clear);
        assert_eq!(p.key(3, 2), PadKey::Backspace);
    }

    #[test]
    fn different_seeds_give_different_layouts() {
        let mut a = PinPad::new();
        let mut b = PinPad::new();
        a.randomize_with_seed(1);
        b.randomize_with_seed(2);
        assert_ne!(a.digits_in_order(), b.digits_in_order());
    }

    #[test]
    fn random_shuffle_changes_the_order() {
        // 10! orders: the chance the OS shuffle returns the identity ten
        // times in a row is negligible.
        let identity = PinPad::new().digits_in_order();
        let moved = (0..10).any(|_| {
            let mut p = PinPad::new();
            p.randomize().unwrap();
            p.digits_in_order() != identity
        });
        assert!(moved);
    }
}
