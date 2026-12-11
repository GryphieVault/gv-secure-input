//! On-screen keyboard whose character keys are shuffled for every showing.
//!
//! The grid is fixed (4 rows of 10 character cells, then a special row).
//! Randomization permutes only the character keys; the special keys —
//! Shuffle, language, Space, Backspace, Enter, Hide — never move. That is
//! the requirement: a new mapping each time, stable special keys.

use getrandom::fill;

pub const ROWS: usize = 5;
pub const COLS: usize = 10;

/// Positions of the fixed special keys in the last row.
pub const SPECIALS: [(usize, SpecialKey); 6] = [
    (0, SpecialKey::Shuffle),
    (1, SpecialKey::Language),
    (3, SpecialKey::Space),
    (5, SpecialKey::Backspace),
    (6, SpecialKey::Enter),
    (7, SpecialKey::Hide),
    // 2, 4, 8 and 9 are empty spacers.
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialKey {
    Shuffle,
    Language,
    Space,
    Backspace,
    Enter,
    Hide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Special(SpecialKey),
    Empty,
}

#[derive(Clone, Debug)]
pub struct Layout {
    rows: [[Key; COLS]; ROWS],
    chars: Vec<char>,
}

impl Layout {
    /// English: a-z, 0-9, and `. , ? !` — exactly 40 character keys.
    pub fn english() -> Self {
        let mut chars: Vec<char> = ('a'..='z').collect();
        chars.extend('0'..='9');
        chars.extend(['.', ',', '?', '!']);
        Self::new(chars)
    }

    /// Pinyin letters only; digits are candidate selectors, not text.
    pub fn pinyin() -> Self {
        Self::new(('a'..='z').collect())
    }

    fn new(chars: Vec<char>) -> Self {
        assert!(chars.len() <= (ROWS - 1) * COLS, "too many character keys");
        let mut rows = [[Key::Empty; COLS]; ROWS];
        for (i, &c) in chars.iter().enumerate() {
            rows[i / COLS][i % COLS] = Key::Char(c);
        }
        for &(col, key) in &SPECIALS {
            rows[ROWS - 1][col] = Key::Special(key);
        }
        Self { rows, chars }
    }

    pub fn rows(&self) -> &[[Key; COLS]; ROWS] {
        &self.rows
    }

    /// The character keys in their current cell order (left-to-right,
    /// top-to-bottom), for tests and the UI.
    pub fn char_keys(&self) -> impl Iterator<Item = char> + '_ {
        self.rows[..ROWS - 1].iter().flat_map(|row| row.iter()).filter_map(|k| match k {
            Key::Char(c) => Some(*c),
            _ => None,
        })
    }

    /// A fresh permutation from the OS CSPRNG.
    pub fn randomize(&mut self) -> Result<(), getrandom::Error> {
        let mut seed = [0u8; 8];
        fill(&mut seed)?;
        self.randomize_with_seed(u64::from_le_bytes(seed));
        Ok(())
    }

    /// Deterministic variant for tests and reproducible demos.
    pub fn randomize_with_seed(&mut self, seed: u64) {
        let mut rng = SplitMix64(seed);
        for i in (1..self.chars.len()).rev() {
            let j = rng.below(i + 1);
            self.chars.swap(i, j);
        }
        let mut idx = 0;
        for row in 0..ROWS - 1 {
            for col in 0..COLS {
                self.rows[row][col] = if idx < self.chars.len() {
                    let k = Key::Char(self.chars[idx]);
                    idx += 1;
                    k
                } else {
                    Key::Empty
                };
            }
        }
    }
}

pub(crate) struct SplitMix64(pub(crate) u64);

impl SplitMix64 {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform value in `0..n` (rejection sampling; no modulo bias).
    pub(crate) fn below(&mut self, n: usize) -> usize {
        let n = n as u64;
        let zone = u64::MAX - (u64::MAX % n);
        loop {
            let r = self.next();
            if r < zone {
                return (r % n) as usize;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn key_set(layout: &Layout) -> BTreeSet<char> {
        layout.char_keys().collect()
    }

    fn char_cells(layout: &Layout) -> Vec<Key> {
        layout.rows[..ROWS - 1].iter().flat_map(|r| r.iter().copied()).collect()
    }

    #[test]
    fn english_has_every_key_once() {
        let l = Layout::english();
        let set = key_set(&l);
        assert_eq!(set.len(), 40);
        for c in ('a'..='z').chain('0'..='9').chain(['.', ',', '?', '!']) {
            assert!(set.contains(&c), "missing {c}");
        }
    }

    #[test]
    fn pinyin_has_only_letters() {
        let l = Layout::pinyin();
        let set = key_set(&l);
        assert_eq!(set.len(), 26);
        assert!(set.iter().all(|c| c.is_ascii_lowercase()));
    }

    #[test]
    fn specials_never_move() {
        let mut l = Layout::english();
        let before: Vec<Key> = l.rows[ROWS - 1].to_vec();
        l.randomize_with_seed(42);
        assert_eq!(l.rows[ROWS - 1].to_vec(), before);
        for &(col, key) in &SPECIALS {
            assert_eq!(l.rows[ROWS - 1][col], Key::Special(key));
        }
    }

    #[test]
    fn shuffle_preserves_the_multiset() {
        let mut l = Layout::english();
        let before = key_set(&l);
        l.randomize_with_seed(7);
        assert_eq!(key_set(&l), before);
        assert_eq!(l.char_keys().count(), 40);
    }

    #[test]
    fn different_seeds_give_different_layouts() {
        let mut a = Layout::english();
        let mut b = Layout::english();
        a.randomize_with_seed(1);
        b.randomize_with_seed(2);
        assert_ne!(char_cells(&a), char_cells(&b));
    }

    #[test]
    fn empty_cells_stay_empty_in_pinyin_layout() {
        let mut l = Layout::pinyin();
        l.randomize_with_seed(9);
        assert_eq!(l.char_keys().count(), 26);
    }
}
