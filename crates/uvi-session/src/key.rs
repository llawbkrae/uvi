//! `on_key` — cua duy nhat vao policy (R6).

use smallvec::SmallVec;

use crate::effect::Effect;
use crate::event::{Context, Key, KeyEvent};
use crate::state::SessionState;

/// Xu ly mot phim. Ham thuan: khong `SendInput`, khong doc registry, khong ghi log —
/// moi tac dong ra ngoai nam trong [`Effect`] (R6).
///
/// Moi phim tra ve toi da mot `Effect` "hien thi" (`Eat` / `Pass` / `Replace`), rieng
/// `ModeChanged` khong bao gio do `on_key` sinh ra — no den tu [`SessionState::set_vn`].
pub fn on_key(st: &mut SessionState, ev: KeyEvent, ctx: &Context) -> SmallVec<[Effect; 2]> {
    let mut out: SmallVec<[Effect; 2]> = SmallVec::new();

    // Nha phim: de di qua. An su kien nha lam app mat trang thai phim.
    if !ev.is_down {
        out.push(Effect::Pass);
        return out;
    }

    // R8: E mode = tam thoi khong co bo go. Khong engine, khong buffer, khong modifier.
    if !st.is_vn() {
        out.push(Effect::Pass);
        return out;
    }

    match ev.key {
        Key::Char(c) if Key::is_word_char(c) => out.push(st.on_word_char(c, ctx.render)),

        // Space va dau cau: ket thuc tu, va app tu chen ky tu do — khong can SendInput.
        Key::Char(_) => {
            st.on_terminator();
            out.push(Effect::Pass);
        }

        Key::Backspace => out.push(st.backspace(ctx.render)),

        // EN: ArrowLeft walks back through tracked words, gaps and delimiters.
        // VI: ArrowLeft lùi qua các từ, gap và dấu kết thúc đã được theo dõi.
        Key::ArrowLeft => {
            let _ = st.arrow_left();
            out.push(Effect::Pass);
        }

        // EN: ArrowRight walks forward inside the tracked region; outside it history is dropped.
        // VI: ArrowRight tiến trong vùng đã theo dõi; ra ngoài thì lịch sử bị bỏ.
        Key::ArrowRight => {
            if !st.arrow_right() {
                st.commit_then_drop();
            }
            out.push(Effect::Pass);
        }

        // EN: Other cursor/mode keys leave the known word region -> drop history (docs/09 case #15).
        // VI: Các phím con trỏ/chế độ khác rời vùng từ đã biết -> bỏ lịch sử (docs/09 ca #15).
        Key::Enter
        | Key::Tab
        | Key::ArrowUp
        | Key::ArrowDown
        | Key::Home
        | Key::End
        | Key::Other => {
            st.commit_then_drop();
            out.push(Effect::Pass);
        }
    }

    out
}
