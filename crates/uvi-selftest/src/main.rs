//! EN: P3.5 `uvi-selftest` — runs the typing scenario through 5 representative controls and reports
//! EN: which part of the Windows output layer works for each. It does not hook the keyboard.
//! VI: P3.5 `uvi-selftest` — chạy kịch bản gõ qua 5 control đại diện và báo cáo
//! VI: transport nào work với control nào. Harness không cài hook bàn phím.

use uvi_session::{Context, Effect, KeyEvent, SessionState, on_key};
use uvi_win::selftest::Step;

/// EN: The fixed typing scenario from docs/07 §5.3.
/// VI: Kịch bản gõ cố định trong docs/07 §5.3.
const SCENARIO: &str = "nguwowif ";
const EXPECTED: &str = "người ";

fn main() {
    let (steps, model) = build_scenario();
    println!("uvi-selftest — P3.5 transport harness");
    println!("scenario keys={SCENARIO:?} engine_model={model:?} expected={EXPECTED:?}");
    if model != EXPECTED {
        eprintln!(
            "LỖI: engine model {model:?} khác kỳ vọng {EXPECTED:?}; dừng trước khi chạy transport"
        );
        std::process::exit(1);
    }
    match uvi_win::selftest::run(&steps, EXPECTED) {
        Ok(rows) => {
            let passed = rows.iter().filter(|r| r.pass).count();
            println!(
                "\ncontrol / class / transport / result (read-back via WM_GETTEXT):\n{}",
                "─".repeat(100)
            );
            for row in &rows {
                println!("{}", row.report_line());
            }
            println!("{}", "─".repeat(100));
            println!(
                "summary: {passed}/{} PASS; controls=5 (Edit, RichEdit, Console stub, Scintilla stub, Custom stub)",
                rows.len()
            );
            if rows.iter().any(|row| row.got == "<no focus>") {
                println!(
                    "note: co o <no focus> — copy uvi-selftest.exe ra NGOAI workspace (target/ chay LOW) roi chay lai."
                );
            }
            println!(
                "note: Console/Scintilla/Custom la control dai dien trong process (stub), khong phai conhost/SciLexer that."
            );
        }
        Err(e) => {
            eprintln!("LỖI harness: {e}");
            std::process::exit(1);
        }
    }
}

/// EN: Builds per-key `Effect` steps plus the resulting model text by applying Replace effects.
/// VI: Dựng các bước `Effect` theo từng phím và text model sau khi áp các hiệu ứng Replace.
fn build_scenario() -> (Vec<Step>, String) {
    let mut state = SessionState::new();
    let ctx = Context::default();
    let mut steps = Vec::new();
    let mut model = String::new();
    for ch in SCENARIO.chars() {
        let effects: Vec<Effect> = on_key(&mut state, KeyEvent::char(ch), &ctx)
            .iter()
            .copied()
            .collect();
        let pass = effects
            .iter()
            .any(|effect| matches!(effect, Effect::Pass))
            .then_some(ch);
        for effect in &effects {
            if let Effect::Replace { backspaces, text } = effect {
                let keep = model
                    .chars()
                    .count()
                    .saturating_sub(usize::from(*backspaces));
                model = model.chars().take(keep).collect();
                model.push_str(text.as_str());
            }
        }
        if let Some(raw) = pass {
            model.push(raw);
        }
        steps.push(Step { effects, pass });
    }
    (steps, model)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EN: The fixed scenario produces the committed model text used by the matrix.
    /// VI: Kịch bản cố định cho ra text model dùng cho ma trận transport.
    #[test]
    fn p35_scenario_model_is_nguoi_space() {
        let (steps, model) = build_scenario();
        assert_eq!(model, EXPECTED);
        assert_eq!(steps.len(), SCENARIO.chars().count());
        assert!(steps.iter().any(|step| step.pass == Some(' ')));
        assert!(steps.iter().any(|step| {
            step.effects
                .iter()
                .any(|effect| matches!(effect, Effect::Replace { .. }))
        }));
    }
}
