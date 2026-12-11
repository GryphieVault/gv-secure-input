//! Self-written pinyin → traditional-Chinese candidate engine.
//!
//! The dictionary is the existing license-audited `PYD1` blob, converted
//! to traditional words at development time (see
//! `tools/gen_pydict_tc.py`). It is embedded, so the IME never touches
//! the network, the OS IME, or any external font/dictionary service.

use std::collections::HashSet;
use std::sync::OnceLock;

/// Candidates shown per page.
pub const PAGE: usize = 9;

/// Upper bound on how many prefix matches are collected before ordering.
/// Short prefixes (`s`) match thousands of entries; the UI only ever pages
/// through a few dozen.
const MAX_SCAN: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub word: String,
    pub key: String,
    pub rank: u16,
}

/// The embedded, sorted pinyin dictionary.
pub struct Dictionary {
    data: &'static [u8],
    count: usize,
    data_off: usize,
}

impl Dictionary {
    /// The compiled-in traditional dictionary.
    pub fn embedded() -> &'static Dictionary {
        static DICT: OnceLock<Dictionary> = OnceLock::new();
        DICT.get_or_init(|| {
            Dictionary::new(include_bytes!("../assets/pydict_tc.bin")).expect("embedded pydict_tc.bin is valid")
        })
    }

    /// Parses and validates a `PYD1` blob. `None` means the blob is
    /// malformed; callers must not serve candidates from it.
    pub fn new(data: &'static [u8]) -> Option<Self> {
        if data.len() < 12 || &data[..4] != b"PYD1" {
            return None;
        }
        let count = u32::from_le_bytes(data[4..8].try_into().ok()?) as usize;
        let data_off = u32::from_le_bytes(data[8..12].try_into().ok()?) as usize;
        let table_end = 12usize.checked_add(count.checked_mul(4)?)?;
        if count == 0 || data_off < table_end || data_off > data.len() {
            return None;
        }
        let dict = Dictionary { data, count, data_off };
        let mut prev: Option<&str> = None;
        for i in 0..count {
            let (key, _word, _rank) = dict.record(i)?;
            if !key.is_ascii() || !key.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'') {
                return None;
            }
            if let Some(p) = prev
                && key < p
            {
                return None;
            }
            prev = Some(key);
        }
        Some(dict)
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn offset(&self, i: usize) -> Option<usize> {
        let at = 12usize.checked_add(i.checked_mul(4)?)?;
        let b = self.data.get(at..at + 4)?;
        Some(u32::from_le_bytes(b.try_into().ok()?) as usize)
    }

    fn record(&self, i: usize) -> Option<(&str, &str, u16)> {
        let off = self.offset(i)?;
        if off < self.data_off {
            return None;
        }
        let head = self.data.get(off..off + 4)?;
        let key_len = head[0] as usize;
        let word_len = head[1] as usize;
        let rank = u16::from_le_bytes([head[2], head[3]]);
        let end = off.checked_add(4 + key_len + word_len)?;
        let rec = self.data.get(off + 4..end)?;
        let (key, word) = rec.split_at(key_len);
        Some((std::str::from_utf8(key).ok()?, std::str::from_utf8(word).ok()?, rank))
    }

    /// Candidates whose pinyin key starts with `prefix`, best first.
    ///
    /// Ordering matches the board-side IME: exact key match, then shortest
    /// key, then frequency rank. Apostrophes are ignored, so `xi'an` and
    /// `xian` share the same candidate list (the documented, intentional
    /// behaviour).
    pub fn lookup(&self, prefix: &str, limit: usize) -> Vec<Candidate> {
        let Some(prefix) = normalize_prefix(prefix) else {
            return Vec::new();
        };

        // First key >= prefix (keys are sorted).
        let (mut lo, mut hi) = (0usize, self.count);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let key = self.record(mid).expect("validated record").0;
            if key < prefix.as_str() {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }

        let mut out = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        let mut scanned = 0usize;
        for i in lo..self.count {
            let (key, word, rank) = self.record(i).expect("validated record");
            if !key.starts_with(prefix.as_str()) {
                break;
            }
            scanned += 1;
            if scanned > MAX_SCAN {
                break;
            }
            if seen.insert(word) {
                out.push(Candidate { word: word.to_owned(), key: key.to_owned(), rank });
            }
        }

        out.sort_by(|a, b| {
            let a_exact = a.key.as_str() == prefix.as_str();
            let b_exact = b.key.as_str() == prefix.as_str();
            b_exact
                .cmp(&a_exact)
                .then_with(|| a.key.len().cmp(&b.key.len()))
                .then_with(|| a.rank.cmp(&b.rank))
                .then_with(|| a.key.cmp(&b.key))
                .then_with(|| a.word.cmp(&b.word))
        });
        out.truncate(limit);
        out
    }
}

fn normalize_prefix(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c == '\'' {
            continue;
        }
        let c = c.to_ascii_lowercase();
        if !c.is_ascii_alphabetic() {
            return None;
        }
        out.push(c);
    }
    if out.is_empty() { None } else { Some(out) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    English,
    Pinyin,
}

/// The composing state of the secure input.
pub struct Engine {
    dict: &'static Dictionary,
    mode: Mode,
    buffer: String,
    candidates: Vec<Candidate>,
    page: usize,
}

impl Engine {
    pub fn new(dict: &'static Dictionary) -> Self {
        Self { dict, mode: Mode::Pinyin, buffer: String::new(), candidates: Vec::new(), page: 0 }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode != mode {
            self.clear();
            self.mode = mode;
        }
    }

    pub fn buffer(&self) -> &str {
        &self.buffer
    }

    pub fn is_composing(&self) -> bool {
        !self.buffer.is_empty()
    }

    /// Candidates on the current page (at most [`PAGE`]).
    pub fn candidates(&self) -> &[Candidate] {
        let start = self.page * PAGE;
        let end = (start + PAGE).min(self.candidates.len());
        if start >= end { &[] } else { &self.candidates[start..end] }
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn page_count(&self) -> usize {
        self.candidates.len().div_ceil(PAGE)
    }

    pub fn next_page(&mut self) -> bool {
        if (self.page + 1) * PAGE < self.candidates.len() {
            self.page += 1;
            true
        } else {
            false
        }
    }

    pub fn prev_page(&mut self) -> bool {
        if self.page > 0 {
            self.page -= 1;
            true
        } else {
            false
        }
    }

    fn refresh(&mut self) {
        self.candidates = self.dict.lookup(&self.buffer, PAGE * 10);
        self.page = 0;
    }

    /// Feeds one typed character. Returns text to insert, or `None` when
    /// the keystroke only changed the composing buffer/candidates.
    pub fn type_char(&mut self, c: char) -> Option<String> {
        if c.is_control() {
            return None;
        }
        match self.mode {
            Mode::English => Some(c.to_string()),
            Mode::Pinyin => {
                if c.is_ascii_alphabetic() || c == '\'' {
                    self.buffer.push(c.to_ascii_lowercase());
                    self.refresh();
                    None
                } else if let Some(d) = c.to_digit(10) {
                    if (1..=9).contains(&d) { self.select(d as usize - 1) } else { None }
                } else if c == ' ' {
                    if let Some(word) = self.select(0) {
                        Some(word)
                    } else {
                        self.clear();
                        Some(" ".to_owned())
                    }
                } else {
                    let mut out = String::new();
                    if self.is_composing() {
                        let committed = self.select(0).unwrap_or_else(|| {
                            let raw = self.buffer.clone();
                            self.clear();
                            raw
                        });
                        out.push_str(&committed);
                    }
                    out.push(c);
                    Some(out)
                }
            }
        }
    }

    /// Commits the candidate at `page_index` on the current page.
    pub fn select(&mut self, page_index: usize) -> Option<String> {
        let start = self.page * PAGE;
        let word = self.candidates.get(start + page_index)?.word.clone();
        self.clear();
        Some(word)
    }

    /// Edits the pinyin buffer. `false` means the caller should delete a
    /// character from the already-committed text instead.
    pub fn backspace(&mut self) -> bool {
        if self.buffer.pop().is_some() {
            self.refresh();
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.buffer.clear();
        self.candidates.clear();
        self.page = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        Engine::new(Dictionary::embedded())
    }

    #[test]
    fn dictionary_is_valid_and_complete() {
        let d = Dictionary::embedded();
        // 20,000 phrases + the single characters from tools/add_single_chars.py.
        assert_eq!(d.len(), 30_873);
    }

    #[test]
    fn single_characters_are_offered_first_for_their_syllable() {
        // Regression: the phrase-only dictionary could never produce 太 / 了.
        let d = Dictionary::embedded();
        let tai = d.lookup("tai", 9);
        assert_eq!(tai[0].word, "太");
        assert_eq!(tai[0].key, "tai");
        let le = d.lookup("le", 9);
        assert_eq!(le[0].word, "了");
        assert_eq!(le[0].key, "le");
    }

    #[test]
    fn single_characters_are_traditional_only() {
        let d = Dictionary::embedded();
        let words: Vec<String> = d.lookup("le", 90).into_iter().map(|c| c.word).collect();
        assert!(words.contains(&"樂".to_string()));
        assert!(!words.contains(&"乐".to_string()), "simplified form leaked: {words:?}");
        let shi: Vec<String> = d.lookup("shi", 90).into_iter().map(|c| c.word).collect();
        assert!(shi.contains(&"時".to_string()));
        assert!(!shi.contains(&"时".to_string()));
    }

    #[test]
    fn engine_commits_a_single_character() {
        let mut e = engine();
        for c in "tai".chars() {
            e.type_char(c);
        }
        assert_eq!(e.candidates()[0].word, "太");
        assert_eq!(e.select(0).as_deref(), Some("太"));
    }

    #[test]
    fn mima_is_traditional_and_exact_first() {
        let c = Dictionary::embedded().lookup("mima", 9);
        assert_eq!(c[0].word, "密碼");
        assert_eq!(c[0].key, "mima");
    }

    #[test]
    fn beifen_is_traditional() {
        let c = Dictionary::embedded().lookup("beifen", 9);
        assert_eq!(c[0].word, "備份");
    }

    #[test]
    fn apostrophes_are_ignored() {
        let a = Dictionary::embedded().lookup("xian", 9);
        let b = Dictionary::embedded().lookup("xi'an", 9);
        assert_eq!(a, b);
    }

    #[test]
    fn english_passthrough() {
        let mut e = engine();
        e.set_mode(Mode::English);
        assert_eq!(e.type_char('A'), Some("A".to_owned()));
        assert_eq!(e.type_char('1'), Some("1".to_owned()));
        assert!(!e.is_composing());
    }

    #[test]
    fn pinyin_composition_and_commit() {
        let mut e = engine();
        for c in "mima".chars() {
            assert_eq!(e.type_char(c), None);
        }
        assert_eq!(e.buffer(), "mima");
        assert_eq!(e.candidates()[0].word, "密碼");
        assert_eq!(e.type_char(' '), Some("密碼".to_owned()));
        assert!(!e.is_composing());
        assert!(e.candidates().is_empty());
    }

    #[test]
    fn backspace_edits_the_composition_first() {
        let mut e = engine();
        for c in "mim".chars() {
            e.type_char(c);
        }
        assert_eq!(e.buffer(), "mim");
        assert!(e.backspace());
        assert_eq!(e.buffer(), "mi");
        assert!(e.backspace());
        assert!(e.backspace());
        assert!(!e.backspace());
    }

    #[test]
    fn pages_exist_for_short_prefixes() {
        let mut e = engine();
        for c in "shi".chars() {
            e.type_char(c);
        }
        assert_eq!(e.candidates().len(), PAGE);
        assert!(e.page_count() > 1);
        let first = e.candidates()[0].word.clone();
        assert!(e.next_page());
        assert_ne!(e.candidates()[0].word, first);
        assert!(e.prev_page());
        assert_eq!(e.candidates()[0].word, first);
    }

    #[test]
    fn digits_select_candidates() {
        let mut e = engine();
        for c in "mima".chars() {
            e.type_char(c);
        }
        let want = e.candidates()[1].word.clone();
        assert_eq!(e.type_char('2'), Some(want));
    }

    #[test]
    fn punctuation_commits_the_raw_buffer_when_nothing_matches() {
        let mut e = engine();
        for c in "zzzzzz".chars() {
            e.type_char(c);
        }
        assert!(e.is_composing());
        assert_eq!(e.type_char('!'), Some("zzzzzz!".to_owned()));
    }
}
