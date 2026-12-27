//! EN: I3 (D24) — Orbital palettes: light "Sage Field" and dark "Night Telemetry".
//! VI: I3 (D24) — bảng màu Orbital: Sáng "Sage Field" và Tối "Night Telemetry".
//!
//! EN: The palette is sampled from the reference X post; tokens are documented in docs/04 §5.1.
//! VI: Bảng màu lấy mẫu từ bài đăng X tham chiếu; token ghi tại docs/04 §5.1.

use cpui::{Color, Theme};

/// EN: Light theme — Sage Field: sage canvas, pale sage card, ink text, orange accent.
/// VI: Theme Sáng — Sage Field: nền sage, card xanh nhạt, chữ mực, accent cam.
pub fn light() -> Theme {
    Theme {
        background: Color::hex(0xc3_d8c5),
        foreground: Color::hex(0x1c_211d),
        surface: Color::hex(0xd6_e2d3),
        muted: Color::hex(0xb5_cab7),
        muted_foreground: Color::hex(0x4c_5f52),
        border: Color::hex(0x9a_ad9a),
        border_strong: Color::hex(0x7f_9582),
        accent: Color::hex(0xff_7247),
        accent_hover: Color::hex(0xff_8a63),
        accent_active: Color::hex(0xd0_5a34),
        accent_foreground: Color::hex(0x16_1616),
        switch_thumb_off: Color::hex(0xee_f4ea),
        secondary: Color::hex(0xb5_cab7),
        secondary_foreground: Color::hex(0x1c_211d),
        warning: Color::hex(0x84_301e),
        ring: Color::hex(0xff_7247).alpha(0.35),
        selection: Color::hex(0xff_7247).alpha(0.22),
        ..Theme::light()
    }
}

/// EN: Dark theme — Night Telemetry: near-black canvas, charcoal card, sage text, orange accent.
/// VI: Theme Tối — Night Telemetry: nền gần đen, card than, chữ sage, accent cam.
pub fn dark() -> Theme {
    Theme {
        background: Color::hex(0x1b_1e1b),
        foreground: Color::hex(0xc5_d3c6),
        surface: Color::hex(0x23_2724),
        muted: Color::hex(0x2a_302b),
        muted_foreground: Color::hex(0x9a_ad9a),
        border: Color::hex(0x37_4039),
        border_strong: Color::hex(0x46_5249),
        accent: Color::hex(0xff_7247),
        accent_hover: Color::hex(0xff_8a63),
        accent_active: Color::hex(0xd0_5a34),
        accent_foreground: Color::hex(0x16_1616),
        switch_thumb_off: Color::hex(0x9a_ad9a),
        secondary: Color::hex(0x2a_302b),
        secondary_foreground: Color::hex(0xc5_d3c6),
        warning: Color::hex(0xf0_a57f),
        ring: Color::hex(0xff_7247).alpha(0.40),
        selection: Color::hex(0xff_7247).alpha(0.30),
        ..Theme::dark()
    }
}

/// EN: D24 title-bar palette for the CPUI-drawn window chrome (Sage Field / Night Telemetry).
/// VI: Bảng màu thanh tiêu đề D24 cho khung cửa sổ CPUI tự vẽ (Sage Field / Night Telemetry).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TitleBarColors {
    pub bg: Color,
    pub fg: Color,
}

/// EN: Returns the title-bar colors for the current dark/light theme.
/// VI: Trả màu thanh tiêu đề theo theme tối/sáng hiện tại.
pub(crate) fn title_bar(dark: bool) -> TitleBarColors {
    if dark {
        TitleBarColors {
            bg: Color::hex(0x11_1312),
            fg: Color::hex(0x9a_ad9a),
        }
    } else {
        TitleBarColors {
            bg: Color::hex(0x28_2627),
            fg: Color::hex(0xc5_d3c6),
        }
    }
}

/// EN: Scoped theme for title-bar ghost buttons: title-bar ink with a pale hover wash.
/// VI: Theme phạm vi cho nút ghost trên titlebar: mực theo titlebar, hover pha màu nhạt.
pub(crate) fn title_bar_theme(dark: bool) -> Theme {
    let c = title_bar(dark);
    let base = if dark { self::dark() } else { light() };
    Theme {
        foreground: c.fg,
        muted: c.bg.mix(c.fg, 0.16),
        muted_foreground: c.fg,
        ..base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EN: D24 light theme uses the Sage Field tokens.
    /// VI: Theme sáng D24 dùng token Sage Field.
    #[test]
    fn i3_light_theme_uses_sage_field_palette() {
        let light = light();
        assert!(!light.is_dark());
        assert_eq!(light.background, Color::hex(0xc3_d8c5));
        assert_eq!(light.surface, Color::hex(0xd6_e2d3));
        assert_eq!(light.foreground, Color::hex(0x1c_211d));
        assert_eq!(light.muted_foreground, Color::hex(0x4c_5f52));
        assert_eq!(light.border, Color::hex(0x9a_ad9a));
        assert_eq!(light.accent, Color::hex(0xff_7247));
        assert_eq!(light.accent_foreground, Color::hex(0x16_1616));
        assert_eq!(light.warning, Color::hex(0x84_301e));
    }

    /// EN: D24 dark theme uses the Night Telemetry tokens.
    /// VI: Theme tối D24 dùng token Night Telemetry.
    #[test]
    fn i3_dark_theme_uses_night_telemetry_palette() {
        let dark = dark();
        assert!(dark.is_dark());
        assert_eq!(dark.background, Color::hex(0x1b_1e1b));
        assert_eq!(dark.surface, Color::hex(0x23_2724));
        assert_eq!(dark.foreground, Color::hex(0xc5_d3c6));
        assert_eq!(dark.muted_foreground, Color::hex(0x9a_ad9a));
        assert_eq!(dark.border, Color::hex(0x37_4039));
        assert_eq!(dark.accent, Color::hex(0xff_7247));
        assert_eq!(dark.warning, Color::hex(0xf0_a57f));
    }

    /// EN: Both themes are distinct light/dark as CPUI expects.
    /// VI: Hai theme tách biệt sáng/tối đúng như CPUI yêu cầu.
    #[test]
    fn i3_light_and_dark_themes_are_distinct() {
        let light = light();
        let dark = dark();
        assert_ne!(light.background, dark.background);
        assert_eq!(light.accent, dark.accent);
        assert_ne!(light.surface, dark.surface);
        assert_ne!(light.foreground, dark.foreground);
    }

    /// EN: D24 title-bar palette matches the Orbital mockup (bg, text) for both themes.
    /// VI: Bảng màu thanh tiêu đề D24 khớp mockup Orbital (nền, chữ) cho cả hai theme.
    #[test]
    fn d24_title_bar_palette_matches_mockup() {
        let light = title_bar(false);
        assert_eq!(light.bg, Color::hex(0x28_2627));
        assert_eq!(light.fg, Color::hex(0xc5_d3c6));
        let dark = title_bar(true);
        assert_eq!(dark.bg, Color::hex(0x11_1312));
        assert_eq!(dark.fg, Color::hex(0x9a_ad9a));
    }

    /// EN: D24 title-bar buttons use the bar's pale ink, not the light body ink, with a distinct hover.
    /// VI: Nút titlebar D24 dùng mực nhạt của thanh tiêu đề, không dùng mực thân sáng, và có hover riêng.
    #[test]
    fn d24_title_bar_button_theme_has_visible_ink_on_both_themes() {
        let light_bar = title_bar_theme(false);
        assert_eq!(light_bar.foreground, Color::hex(0xc5_d3c6));
        assert_ne!(light_bar.foreground, light().foreground);
        assert_ne!(light_bar.muted, Color::hex(0x28_2627));
        let dark_bar = title_bar_theme(true);
        assert_eq!(dark_bar.foreground, Color::hex(0x9a_ad9a));
        assert_ne!(dark_bar.muted, Color::hex(0x11_1312));
    }
}
