//! `uvi-lang` — toan bo logic ngon ngu cua bo go, KHONG co I/O, KHONG co unsafe.
//!
//! Crate nay thuan de test duoc trong 1 giay, khong can Windows, khong can app dich (R4).
//! Moi thu ve thoi gian / file / config deu di vao qua tham so.

#![forbid(unsafe_code)]

pub mod case;
pub mod parse;
pub mod render;
pub mod telex;
pub mod tone;
pub mod typed;

pub use case::CaseMask;
pub use parse::Syllable;
pub use render::{RenderCfg, render};
pub use telex::words_from_keys;
pub use tone::{Style, Tone};
pub use typed::{MAX_KEYS, TypedKey, TypedWord};
