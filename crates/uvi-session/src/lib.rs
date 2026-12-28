//! `uvi-session` — policy cua phien go: V/E, bien tu, commit, shadow.
//!
//! Khong I/O, khong unsafe, khong `windows` crate (R4). Moi thu bien doi theo thoi gian
//! hoac theo may deu di vao qua tham so ([`Context`]), nen toan bo hanh vi go test duoc
//! ma khong can ban phim that — do chinh la cong vao cua P2.
//!
//! Mot cua duy nhat (R6): moi phim di qua [`on_key`], moi tac dong ra ngoai di qua [`Effect`].

#![forbid(unsafe_code)]

pub mod effect;
pub mod event;
pub mod key;
pub mod state;

pub use effect::Effect;
pub use event::{Context, Key, KeyEvent};
pub use key::on_key;
pub use state::{MAX_GAP, MAX_HISTORY_WORDS, SessionState};
