//! Shared, offline secure-input building blocks.
//!
//! - [`ime`]: a self-written pinyin→candidate engine using the embedded,
//!   license-audited `PYD1` dictionary (traditional Chinese). No OS IME,
//!   no network, no runtime data download.
//! - [`keyboard`]: the model for an on-screen keyboard whose character
//!   keys are freshly shuffled for each showing; special keys keep fixed
//!   positions.
//! - [`pinpad`]: a numeric keypad for PINs, digits shuffled for every showing.
//!
//! The UI lives in the consuming client (`q100-pc` today). This crate is
//! deliberately free of any GUI dependency so the same engine can later
//! back the standalone `gv-secure-input` window.

pub mod ime;
pub mod keyboard;
pub mod pinpad;
