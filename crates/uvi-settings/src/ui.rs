//! EN: I1 + I3 + About — Settings controls, mode row/default mode/theme, resets, About line.
//! VI: I1 + I3 + About — các control Settings, hàng Chế độ gõ/chế độ mặc định/giao diện, reset, dòng About.

use cpui::{
    App, AppControl, Appearance, Bitmap, IconName, Options, Style, TextScale, Theme, Ui, Window,
};
use std::io;
use uvi_config::{CodeTable, Config, DefaultMode, Hotkey, Language, ThemeMode};

use crate::{
    AdminModeOutcome, Request, SettingsHost, UpdateView, load_config, publish_waker, take_requests,
    theme,
};

/// EN: Hotkey key choices: blank row (modifier-only, vk=0), Space, A–Z, F1–F12.
/// VI: Lựa chọn phím tắt: dòng trống (chỉ modifier, vk=0), Space, A–Z, F1–F12.
const KEY_OPTIONS: &[(u32, &str)] = &[
    (0, ""),
    (0x20, "Space"),
    (0x41, "A"),
    (0x42, "B"),
    (0x43, "C"),
    (0x44, "D"),
    (0x45, "E"),
    (0x46, "F"),
    (0x47, "G"),
    (0x48, "H"),
    (0x49, "I"),
    (0x4A, "J"),
    (0x4B, "K"),
    (0x4C, "L"),
    (0x4D, "M"),
    (0x4E, "N"),
    (0x4F, "O"),
    (0x50, "P"),
    (0x51, "Q"),
    (0x52, "R"),
    (0x53, "S"),
    (0x54, "T"),
    (0x55, "U"),
    (0x56, "V"),
    (0x57, "W"),
    (0x58, "X"),
    (0x59, "Y"),
    (0x5A, "Z"),
    (0x70, "F1"),
    (0x71, "F2"),
    (0x72, "F3"),
    (0x73, "F4"),
    (0x74, "F5"),
    (0x75, "F6"),
    (0x76, "F7"),
    (0x77, "F8"),
    (0x78, "F9"),
    (0x79, "F10"),
    (0x7A, "F11"),
    (0x7B, "F12"),
];

/// EN: Interface language choices shown in their own language.
/// VI: Lựa chọn ngôn ngữ giao diện hiện bằng chính ngôn ngữ đó.
const LANGUAGE_OPTIONS: &[(Language, &str)] =
    &[(Language::Vi, "Tiếng Việt"), (Language::En, "English")];

/// EN: D24/D30 compact title-bar mark; it shares the flat lowercase `uvi` app icon.
/// VI: Mark titlebar gọn D24/D30; dùng chung icon ứng dụng `uvi` thường, màu phẳng.
const TITLE_ICON_PX: f32 = 20.0;
/// EN: D28/D32 fixed window size; 7 px taller so the debug warning row keeps the footer off the bottom.
/// VI: Kích thước cửa sổ cố định D28/D32; cao thêm 7 px để dòng cảnh báo debug không ép footer sát đáy.
const WINDOW_WIDTH: f32 = 600.0;
const WINDOW_HEIGHT: f32 = 499.0;
/// EN: D32 bottom padding — 6 px from D28 plus the 7 px debug warning row.
/// VI: Padding đáy D32 — 6 px từ D28 cộng 7 px cho dòng cảnh báo debug.
const CONTENT_BOTTOM_PADDING: f32 = 13.0;

/// EN: Gap between a row label and its reset button, which sits directly after the word.
/// VI: Khoảng cách giữa nhãn hàng và nút reset, nằm ngay sau từ của nhãn.
const LABEL_RESET_GAP: f32 = 8.0;

/// EN: All fixed UI strings for one interface language (Settings only, separate from V/E mode).
/// VI: Toàn bộ chuỗi giao diện cố định cho một ngôn ngữ (chỉ Settings, tách biệt chế độ V/E).
#[derive(Clone, Copy)]
struct Strings {
    window_title: &'static str,
    mode_label: &'static str,
    mode_vi: &'static str,
    mode_en: &'static str,
    default_row_label: &'static str,
    default_hint: &'static str,
    default_v: &'static str,
    default_e: &'static str,
    theme_tip_system: &'static str,
    theme_tip_light: &'static str,
    theme_tip_dark: &'static str,
    code_table: &'static str,
    unicode: &'static str,
    unicode_compound: &'static str,
    tone: &'static str,
    tone_new: &'static str,
    tone_old: &'static str,
    tone_new_tip: &'static str,
    tone_old_tip: &'static str,
    hotkey: &'static str,
    beep: &'static str,
    debug_log: &'static str,
    autostart: &'static str,
    autostart_error: &'static str,
    run_as_admin: &'static str,
    admin_mode_error: &'static str,
    admin_mode_restart: &'static str,
    log_dir: &'static str,
    open: &'static str,
    delete_logs: &'static str,
    delete_logs_tip: &'static str,
    logs_deleted: &'static str,
    logs_delete_failed: &'static str,
    warning: &'static str,
    minimize: &'static str,
    close: &'static str,
    reset_row_tip: &'static str,
    language_label: &'static str,
    reset_all: &'static str,
    about_prefix: &'static str,
    update: &'static str,
    update_checking: &'static str,
    update_download: &'static str,
    update_downloading: &'static str,
    update_restart: &'static str,
}

/// EN: Returns the Vietnamese or English label set.
/// VI: Trả bộ nhãn tiếng Việt hoặc tiếng Anh.
fn strings(lang: Language) -> Strings {
    match lang {
        Language::Vi => Strings {
            window_title: "uvi — Cài đặt",
            mode_label: "Chế độ gõ",
            mode_vi: "Tiếng Việt",
            mode_en: "Tiếng Anh",
            default_row_label: "Chế độ mặc định khi khởi động",
            default_hint: "Áp dụng cho lần mở tới",
            default_v: "Tiếng Việt (V)",
            default_e: "Tiếng Anh (E)",
            theme_tip_system: "Giao diện: Hệ thống (bấm để đổi)",
            theme_tip_light: "Giao diện: Sáng (bấm để đổi)",
            theme_tip_dark: "Giao diện: Tối (bấm để đổi)",
            code_table: "Bảng mã",
            unicode: "Unicode",
            unicode_compound: "Unicode Compound",
            tone: "Đặt dấu",
            tone_new: "Kiểu mới",
            tone_old: "Kiểu cũ",
            tone_new_tip: "Kiểu mới: hoà thuý",
            tone_old_tip: "Kiểu cũ: hòa thúy",
            hotkey: "Tổ hợp chuyển V/E",
            beep: "Bíp khi chuyển V/E",
            debug_log: "Ghi log gỡ lỗi",
            autostart: "Khởi động cùng Windows",
            autostart_error: "Không đổi được khởi động cùng Windows — xem log",
            run_as_admin: "Chạy dưới quyền Quản trị viên",
            admin_mode_error: "Không đổi được chế độ Quản trị viên — xem log",
            admin_mode_restart: "Đã tắt chế độ Quản trị viên — hãy thoát và mở lại uvi",
            log_dir: "Thư mục log",
            open: "Mở",
            delete_logs: "Xoá log",
            delete_logs_tip: "Xoá tất cả file log của uvi (không thể hoàn tác)",
            logs_deleted: "Đã xoá log",
            logs_delete_failed: "Không xoá được log",
            warning: "Chỉ ghi phím trong ô nhập Win32 an toàn",
            minimize: "Thu nhỏ",
            close: "Đóng",
            reset_row_tip: "Về mặc định",
            language_label: "Ngôn ngữ giao diện",
            reset_all: "Khôi phục mặc định",
            about_prefix: "Phiên bản",
            update: "Kiểm tra cập nhật",
            update_checking: "Đang kiểm tra…",
            update_download: "Cập nhật",
            update_downloading: "Đang tải…",
            update_restart: "Khởi động lại",
        },
        Language::En => Strings {
            window_title: "uvi — Settings",
            mode_label: "Input mode",
            mode_vi: "Vietnamese",
            mode_en: "English",
            default_row_label: "Default startup mode",
            default_hint: "Applies on next launch",
            default_v: "Vietnamese (V)",
            default_e: "English (E)",
            theme_tip_system: "Appearance: System (click to change)",
            theme_tip_light: "Appearance: Light (click to change)",
            theme_tip_dark: "Appearance: Dark (click to change)",
            code_table: "Encoding",
            unicode: "Unicode",
            unicode_compound: "Unicode Compound",
            tone: "Tone marks",
            tone_new: "New style",
            tone_old: "Old style",
            tone_new_tip: "New style: hoà thuý",
            tone_old_tip: "Old style: hòa thúy",
            hotkey: "Mode switch hotkey",
            beep: "Beep on switch",
            debug_log: "Debug log",
            autostart: "Start with Windows",
            autostart_error: "Could not change Start with Windows — see log",
            run_as_admin: "Run as administrator",
            admin_mode_error: "Could not change administrator mode — see log",
            admin_mode_restart: "Administrator mode is off — quit and reopen uvi",
            log_dir: "Log folder",
            open: "Open",
            delete_logs: "Delete logs",
            delete_logs_tip: "Delete all uvi log files (cannot be undone)",
            logs_deleted: "Logs deleted",
            logs_delete_failed: "Could not delete logs",
            warning: "Recording keys — safe Win32 text fields only",
            minimize: "Minimize",
            close: "Close",
            reset_row_tip: "Reset to default",
            language_label: "Interface language",
            reset_all: "Reset to defaults",
            about_prefix: "Version",
            update: "Check for updates",
            update_checking: "Checking…",
            update_download: "Update",
            update_downloading: "Downloading…",
            update_restart: "Restart",
        },
    }
}

/// EN: What clicking the update button does in the current manual-update state.
/// VI: Hành động khi bấm nút cập nhật ở trạng thái cập nhật thủ công hiện tại.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UpdateAction {
    Check,
    Download,
    Apply,
}

/// EN: Label, enabled state, and action for the update button.
/// VI: Nhãn, trạng thái bật/tắt và hành động của nút cập nhật.
#[derive(Debug, PartialEq, Eq)]
struct UpdateControls {
    label: &'static str,
    action: Option<UpdateAction>,
    disabled: bool,
}

fn update_controls(view: &UpdateView, s: &Strings) -> UpdateControls {
    let (label, action, disabled) = match view {
        UpdateView::Idle | UpdateView::UpToDate | UpdateView::Error(_) => {
            (s.update, Some(UpdateAction::Check), false)
        }
        UpdateView::Checking => (s.update_checking, None, true),
        UpdateView::Available { .. } => (s.update_download, Some(UpdateAction::Download), false),
        UpdateView::Downloading { .. } => (s.update_downloading, None, true),
        UpdateView::Ready { .. } => (s.update_restart, Some(UpdateAction::Apply), false),
    };
    UpdateControls {
        label,
        action,
        disabled,
    }
}

fn update_status_text(view: &UpdateView, lang: Language) -> Option<String> {
    match view {
        UpdateView::Idle => None,
        UpdateView::Checking => Some(match lang {
            Language::Vi => "Đang kiểm tra cập nhật…".to_owned(),
            Language::En => "Checking for updates…".to_owned(),
        }),
        UpdateView::UpToDate => Some(match lang {
            Language::Vi => "Bạn đang dùng phiên bản mới nhất".to_owned(),
            Language::En => "You are on the latest version".to_owned(),
        }),
        UpdateView::Available { version } => Some(match lang {
            Language::Vi => format!("Có phiên bản {version} — bấm Cập nhật"),
            Language::En => format!("Version {version} is available — click Update"),
        }),
        UpdateView::Downloading { version } => Some(match lang {
            Language::Vi => format!("Đang tải bản {version}…"),
            Language::En => format!("Downloading version {version}…"),
        }),
        UpdateView::Ready { version } => Some(match lang {
            Language::Vi => format!("Đã tải bản {version} — bấm Khởi động lại để cập nhật"),
            Language::En => format!("Version {version} is ready — click Restart to update"),
        }),
        UpdateView::Error(error) => Some(match lang {
            Language::Vi => format!("Cập nhật thất bại: {error}"),
            Language::En => format!("Update failed: {error}"),
        }),
    }
}

/// EN: Version line shown in Settings (I16 part inside CPUI); no build date.
/// VI: Dòng phiên bản hiện trong Settings (phần I16 trong CPUI); không còn ngày build.
fn about_line(lang: Language, version: &str) -> String {
    format!("{} {version}", strings(lang).about_prefix)
}

/// EN: Keeps the selected key inside the offered options; unknown values fall back to Space.
/// VI: Giữ phím đã chọn trong danh sách cho phép; giá trị lạ dự phòng Space.
fn normalize_key_vk(vk: u32) -> u32 {
    if KEY_OPTIONS.iter().any(|(code, _)| *code == vk) {
        vk
    } else {
        0x20
    }
}

/// EN: Maps `ui.theme` to CPUI appearance for this frame.
/// VI: Ánh xạ `ui.theme` sang appearance CPUI cho frame này.
fn appearance_of(theme: ThemeMode) -> Appearance {
    match theme {
        ThemeMode::System => Appearance::System,
        ThemeMode::Light => Appearance::Light,
        ThemeMode::Dark => Appearance::Dark,
    }
}

/// EN: Cycles System → Light → Dark → System.
/// VI: Xoay vòng Hệ thống → Sáng → Tối → Hệ thống.
fn next_theme(theme: ThemeMode) -> ThemeMode {
    match theme {
        ThemeMode::System => ThemeMode::Light,
        ThemeMode::Light => ThemeMode::Dark,
        ThemeMode::Dark => ThemeMode::System,
    }
}

/// EN: Language combo: globe icon outside the small select; the menu is as wide as the select,
/// EN: puts the current-row check at the right and switches language on choice.
/// VI: Combo ngôn ngữ: icon quả địa cầu nằm ngoài select cỡ nhỏ; menu rộng bằng select, dấu
/// VI: tích hàng đang chọn ở bên phải và chọn xong đổi ngôn ngữ.
fn language_combo(ui: &mut Ui<'_>, value: &mut Language, label: &str) -> bool {
    let quiet = quiet_select_theme(&ui.theme());
    ui.row().items_center().gap(4).children(|ui| {
        ui.icon(IconName::Globe).size(14);
        ui.with_theme(quiet, |ui| {
            ui.select(value, LANGUAGE_OPTIONS)
                .small()
                // EN: Extra width leaves room for the selected-row check mark at the popup's right edge.
                // VI: Nới rộng để dấu tích của hàng đang chọn không bị cắt ở mép phải popup.
                .w(120)
                .aria_label(label)
                .changed()
        })
    })
}

/// EN: D28 — palette for the hotkey/default Selects: an open border uses `border_strong` like the
/// EN: outline language button, while the separate `ring` stays orange for keyboard focus.
/// VI: D28 — bảng màu cho Select hotkey/mặc định: viền lúc mở dùng `border_strong` như nút ngôn
/// VI: ngữ outline, còn `ring` riêng vẫn màu cam cho focus bàn phím.
fn quiet_select_theme(theme: &Theme) -> Theme {
    let mut quiet = *theme;
    quiet.accent = theme.border_strong;
    quiet
}

/// EN: Options shared by `run_in_background` and every opened Settings window.
/// VI: Options dùng chung cho `run_in_background` và mỗi lần mở cửa sổ Settings.
pub(crate) fn window_options() -> Options {
    // EN: Leave Options::icon unset so Windows uses the executable's multi-size icon resource
    // EN: for the window; CPUI/winit would set only a single 64x64 HICON as ICON_SMALL, which
    // EN: Task Manager renders garbled on the window row.
    // VI: Không đặt Options::icon để Windows dùng icon resource đa kích thước của file thực thi
    // VI: cho cửa sổ; CPUI/winit nếu đặt sẽ chỉ ghi một HICON 64x64 vào ICON_SMALL, khiến Task
    // VI: Manager vẽ nhầm icon ở dòng cửa sổ.
    Options::new("uvi — Cài đặt")
        .size(WINDOW_WIDTH, WINDOW_HEIGHT)
        // EN: D28 shares the status row; D32 adds 7 px so the debug warning keeps real bottom padding.
        // VI: D28 dùng chung hàng trạng thái; D32 thêm 7 px để cảnh báo debug vẫn có padding đáy thật sự.
        .text_scale(TextScale::Fixed(1.0))
        .appearance(Appearance::System)
        .themes(theme::light(), theme::dark())
        .centered()
        .decorations(false)
        // EN: D31 — keep the sizing frame so DWM rounds the outer corners on Windows 11; min=max locks the size.
        // VI: D31 — giữ khung resize để DWM bo góc ngoài trên Windows 11; min=max khoá kích thước.
        .resizable(true)
        .min_size(WINDOW_WIDTH, WINDOW_HEIGHT)
        .max_size(WINDOW_WIDTH, WINDOW_HEIGHT)
}

/// EN: Result of a settings row with a reset button.
/// VI: Kết quả một dòng cấu hình có nút reset.
struct RowOut {
    changed: bool,
    reset: bool,
}

/// EN: Optional second line under a row label: plain hint or warning with icon.
/// VI: Dòng phụ tuỳ chọn dưới nhãn hàng: gợi ý thường hoặc cảnh báo kèm icon.
enum RowHint<'a> {
    Plain(&'a str),
    Warning(&'a str),
}

/// EN: One card row: label with its reset button right after the word, and a right-aligned control; hint sits under the label.
/// VI: Một hàng card: nhãn kèm nút reset ngay sau từ của nhãn, điều khiển căn phải; hint nằm dưới nhãn.
fn card_row(
    ui: &mut Ui<'_>,
    label: &str,
    hint: Option<RowHint<'_>>,
    reset: Option<(&str, bool)>,
    control: impl FnOnce(&mut Ui<'_>) -> bool,
) -> RowOut {
    let t = ui.theme();
    let mut changed = false;
    let mut reset_clicked = false;
    ui.row()
        .w_fill()
        .min_h(33)
        .px(12)
        .py(if hint.is_some() { 1.0 } else { 4.0 })
        .gap(6)
        .items_center()
        .children(|ui| {
            ui.column().gap(1).children(|ui| {
                ui.row()
                    .h(24.0)
                    .items_center()
                    .gap(LABEL_RESET_GAP)
                    .children(|ui| {
                        ui.text(label)
                            .text_size(13.0)
                            .line_height(if hint.is_some() { 17.0 } else { 18.0 })
                            .font_semibold();
                        if let Some((reset_tip, true)) = reset {
                            // EN: Link variant has no background at rest or on hover; recolor its accent pair to muted text -> foreground on hover.
                            // VI: Link không có nền lúc thường hay hover; đổi cặp accent thành chữ dịu -> chữ đậm khi hover.
                            let mut reset_theme = t;
                            reset_theme.accent = t.muted_foreground;
                            reset_theme.accent_hover = t.foreground;
                            if ui.with_theme(reset_theme, |ui| {
                                ui.button("Reset")
                                    .small()
                                    .link()
                                    .tooltip(reset_tip)
                                    .clicked()
                            }) {
                                reset_clicked = true;
                            }
                        }
                    });
                if let Some(kind) = hint {
                    match kind {
                        RowHint::Plain(text) => {
                            ui.text(text)
                                .text_size(10.5)
                                .line_height(13.0)
                                .text_color(t.muted_foreground);
                        }
                        RowHint::Warning(text) => {
                            ui.row().items_center().gap(4).children(|ui| {
                                ui.icon(IconName::Warning).size(11).text_color(t.warning);
                                ui.text(text)
                                    .text_size(10.5)
                                    .line_height(13.0)
                                    .text_color(t.warning);
                            });
                        }
                    }
                }
            });
            ui.row()
                .w_fill()
                .items_center()
                .justify_end()
                .children(|ui| {
                    changed = control(ui);
                });
        });
    RowOut {
        changed,
        reset: reset_clicked,
    }
}

/// EN: One card row with a reset word; `hint` adds a compact second line when present.
/// VI: Một dòng card kèm chữ reset; `hint` thêm dòng phụ gọn khi có.
fn setting_row_with_hint(
    ui: &mut Ui<'_>,
    label: &str,
    hint: Option<RowHint<'_>>,
    reset_tip: &str,
    changed_from_default: bool,
    control: impl FnOnce(&mut Ui<'_>) -> bool,
) -> RowOut {
    card_row(
        ui,
        label,
        hint,
        Some((reset_tip, changed_from_default)),
        control,
    )
}

/// EN: One card row: label, control and per-row reset word; returns change/reset flags.
/// VI: Một dòng card: nhãn, control và chữ reset; trả cờ đổi/reset.
fn setting_row(
    ui: &mut Ui<'_>,
    label: &str,
    reset_tip: &str,
    changed_from_default: bool,
    control: impl FnOnce(&mut Ui<'_>) -> bool,
) -> RowOut {
    setting_row_with_hint(ui, label, None, reset_tip, changed_from_default, control)
}

/// EN: One card row without reset (action row such as "Open log folder").
/// VI: Một dòng card không có reset (dòng hành động như "Mở thư mục log").
fn action_row(ui: &mut Ui<'_>, label: &str, control: impl FnOnce(&mut Ui<'_>) -> bool) -> bool {
    card_row(ui, label, None, None, control).changed
}

/// EN: Thin row divider using the current theme border, lighter than `ui.separator()`.
/// VI: Đường kẻ mảnh giữa các hàng theo viền theme hiện tại, nhạt hơn `ui.separator()`.
fn row_rule(ui: &mut Ui<'_>) {
    let border = ui.theme().border;
    ui.container(Style::default().w_fill().h(1).bg(border.alpha(0.55)));
}

/// EN: Modifier chip: primary when active, outline when inactive.
/// VI: Chip modifier: primary khi bật, outline khi tắt.
fn chip(ui: &mut Ui<'_>, on: &mut bool, label: &str, changed: &mut bool) {
    let response = if *on {
        ui.button(label).small().primary()
    } else {
        ui.button(label).small().outline()
    };
    if response.clicked() {
        *on = !*on;
        *changed = true;
    }
}

/// EN: Two-option segmented pills matching the mockup: muted track, orange primary choice.
/// VI: Hai lựa chọn dạng pill như mockup: track dịu, lựa chọn đang chọn màu cam primary.
fn choice_pills<T: PartialEq + Copy>(
    ui: &mut Ui<'_>,
    value: &mut T,
    options: &[(T, &str, Option<&str>)],
) -> bool {
    let t = ui.theme();
    let mut changed = false;
    ui.row()
        .items_center()
        .gap(2)
        .p(2)
        .rounded(8)
        .bg(t.muted)
        .children(|ui| {
            for &(choice, label, tip) in options {
                let selected = *value == choice;
                let button = if selected {
                    ui.button(label).small().primary()
                } else {
                    ui.button(label).small().ghost()
                };
                let response = match tip {
                    Some(tip) => button.tooltip(tip),
                    None => button,
                };
                if response.clicked() && !selected {
                    *value = choice;
                    changed = true;
                }
            }
        });
    changed
}

/// EN: D24/D30 CPUI-drawn title bar: draggable empty space, flat lowercase `uvi` app icon, Minimize and Close only.
/// VI: Thanh tiêu đề CPUI tự vẽ D24/D30: vùng trống kéo được, icon ứng dụng `uvi` thường màu phẳng, chỉ nút Thu nhỏ và Đóng.
fn title_bar(ui: &mut Ui<'_>, s: &Strings, icon: Option<&Bitmap>) {
    let t = ui.theme();
    let c = theme::title_bar(t.is_dark());
    let button_theme = theme::title_bar_theme(t.is_dark());
    let ((minimize, close), bar) = ui
        .row()
        .w_fill()
        .h(32)
        .px(10)
        .items_center()
        .justify_between()
        .bg(c.bg)
        .children_with_response(|ui| {
            ui.row().items_center().gap(8).children(|ui| {
                if let Some(bitmap) = icon {
                    ui.image(bitmap).size(TITLE_ICON_PX, TITLE_ICON_PX);
                }
            });
            ui.with_theme(button_theme, |ui| {
                ui.row().items_center().gap(2).children(|ui| {
                    let minimize = ui
                        .button("")
                        .icon(IconName::Minus)
                        .small()
                        .icon_only()
                        .ghost()
                        .tooltip(s.minimize)
                        .aria_label(s.minimize)
                        .response();
                    if minimize.clicked() {
                        ui.minimize_window();
                    }
                    let close = ui
                        .button("")
                        .icon(IconName::Close)
                        .small()
                        .icon_only()
                        .ghost()
                        .tooltip(s.close)
                        .aria_label(s.close)
                        .response();
                    if close.clicked() {
                        ui.request_close();
                    }
                    (minimize, close)
                })
            })
        });
    // EN: Drag only from empty title-bar space, using Ui::drag_window, so double-click does not maximize.
    // VI: Chỉ kéo từ vùng trống titlebar bằng Ui::drag_window, nên nhấp đúp không làm cửa sổ phóng to.
    let pointer_on_button = ui.pointer().is_some_and(|(x, y)| {
        [minimize.rect(), close.rect()]
            .iter()
            .any(|rect| rect.contains(x, y))
    });
    if bar.pressed() && !minimize.pressed() && !close.pressed() {
        ui.drag_window();
    }
    if bar.secondary_clicked()
        && !pointer_on_button
        && let Some((x, y)) = ui.pointer()
    {
        ui.show_window_menu(x, y);
    }
}

/// EN: The Settings application: draft Config loaded from disk, saved atomically on change.
/// VI: Ứng dụng Settings: bản nháp Config đọc từ đĩa, ghi atomic mỗi khi đổi.
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct SettingsApp {
    host: SettingsHost,
    cfg: Config,
    /// EN: Config last loaded from or written to disk; the base for the three-way merge.
    /// VI: Config lần cuối đọc từ hoặc ghi xuống đĩa; nền cho merge ba chiều.
    baseline: Config,
    /// EN: Exact file bytes seen at the last load/reload/save, used to detect external edits.
    /// VI: Đúng bytes file thấy ở lần đọc/reload/lưu cuối, dùng để phát hiện sửa đổi bên ngoài.
    config_snapshot: Option<Vec<u8>>,
    /// EN: Avoids repeating the same unreadable-file log on every update tick.
    /// VI: Tránh lặp lại cùng một dòng log lỗi đọc file ở mỗi nhịp update.
    disk_unreadable: bool,
    key_vk: u32,
    save_error: Option<String>,
    autostart_error: bool,
    admin_error: bool,
    admin_notice: bool,
    log_error: Option<String>,
    log_deleted: Option<usize>,
    title_lang: Option<Language>,
    loop_started: bool,
    title_icon: Option<Bitmap>,
}

fn settings_window() -> Window {
    Window::named("settings")
}

impl SettingsApp {
    /// EN: Builds the app from the current `config.toml` (defaults if missing/invalid).
    /// VI: Dựng app từ `config.toml` hiện tại (mặc định nếu thiếu/hỏng).
    pub(crate) fn new(host: SettingsHost) -> Self {
        let (cfg, config_snapshot) = load_config(&host.config_path);
        let baseline = cfg.clone();
        let key_vk = normalize_key_vk(cfg.hotkey.vk);
        let title_icon = Bitmap::from_png(include_bytes!("../assets/uvi-icon-sage-64.png")).ok();
        Self {
            host,
            cfg,
            baseline,
            config_snapshot,
            disk_unreadable: false,
            key_vk,
            save_error: None,
            autostart_error: false,
            admin_error: false,
            admin_notice: false,
            log_error: None,
            log_deleted: None,
            title_lang: None,
            loop_started: false,
            title_icon,
        }
    }

    /// EN: Restores every config key to defaults (global "Reset to defaults").
    /// VI: Đưa toàn bộ key cấu hình về default (nút "Khôi phục mặc định").
    fn reset_to_defaults(&mut self) {
        self.cfg = Config::default();
        self.key_vk = normalize_key_vk(self.cfg.hotkey.vk);
        self.title_lang = None;
    }

    /// EN: Three-way merges the draft with the file, writes atomically and logs the outcome.
    /// VI: Merge ba chiều bản nháp với file, ghi atomic và ghi log kết quả.
    fn save(&mut self) {
        let path = self.host.config_path.clone();
        match self.cfg.save_merged_atomic(&self.baseline, &path) {
            Ok(effective) => {
                self.cfg = effective.clone();
                self.baseline = effective;
                self.key_vk = normalize_key_vk(self.cfg.hotkey.vk);
                self.config_snapshot = std::fs::read(&path).ok();
                self.disk_unreadable = false;
                self.save_error = None;
                (self.host.log)(&format!(
                    "settings: config saved (code_table={:?} modern_ortho={} beep={} debug_log={} run_as_admin={} hotkey={}/{}/{}/{}/0x{:02X} lang={:?} theme={:?} default_mode={:?})",
                    self.cfg.input.code_table,
                    self.cfg.input.modern_ortho,
                    self.cfg.features.beep_on_switch,
                    self.cfg.features.debug_log,
                    self.cfg.features.run_as_admin,
                    self.cfg.hotkey.ctrl,
                    self.cfg.hotkey.shift,
                    self.cfg.hotkey.alt,
                    self.cfg.hotkey.win,
                    self.cfg.hotkey.vk,
                    self.cfg.ui.language,
                    self.cfg.ui.theme,
                    self.cfg.ui.default_mode,
                ));
            }
            Err(e) => {
                let message = format!("settings: khong ghi duoc config: {e}");
                self.save_error = Some(message.clone());
                (self.host.log)(&format!("settings: cannot save config: {e}"));
            }
        }
    }

    /// EN: Reloads the draft and its baseline/snapshot from disk when the window opens from Phase 2.
    /// VI: Đọc lại bản nháp cùng baseline/snapshot từ đĩa khi cửa sổ mở ở Phase 2.
    fn reload(&mut self) {
        let (cfg, config_snapshot) = load_config(&self.host.config_path);
        self.cfg = cfg.clone();
        self.baseline = cfg;
        self.config_snapshot = config_snapshot;
        self.disk_unreadable = false;
        self.key_vk = normalize_key_vk(self.cfg.hotkey.vk);
        self.save_error = None;
        self.autostart_error = false;
        self.admin_error = false;
        self.admin_notice = false;
        self.log_error = None;
        self.log_deleted = None;
        self.title_lang = None;
    }

    /// EN: B1 — reloads the draft when the file bytes changed, unless a save error is pending.
    /// EN: Invalid external content keeps the draft, logs once per change, and never writes.
    /// VI: B1 — đọc lại bản nháp khi bytes file đổi, trừ khi đang có lỗi lưu.
    /// VI: Nội dung ngoài hỏng giữ bản nháp, log một lần mỗi thay đổi và không bao giờ ghi đè.
    fn reload_if_changed(&mut self) -> bool {
        if self.save_error.is_some() {
            return false;
        }
        let path = self.host.config_path.clone();
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => {
                self.disk_unreadable = false;
                Some(bytes)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.disk_unreadable = false;
                None
            }
            Err(error) => {
                if !self.disk_unreadable {
                    self.disk_unreadable = true;
                    (self.host.log)(&format!("settings: cannot read config for reload: {error}"));
                }
                return false;
            }
        };
        if bytes == self.config_snapshot {
            return false;
        }
        let parsed = match &bytes {
            Some(raw) => std::str::from_utf8(raw)
                .map_err(|error| error.to_string())
                .and_then(|text| {
                    Config::from_toml_str_checked(text).map_err(|error| error.to_string())
                }),
            None => Ok(Config::default()),
        };
        let new_cfg = match parsed {
            Ok(cfg) => Some(cfg),
            Err(error) => {
                (self.host.log)(&format!(
                    "settings: external config invalid, keeping draft: {error}"
                ));
                None
            }
        };
        // EN: Remember corrupt bytes too, so one external bad edit logs only once.
        // VI: Ghi nhớ cả bytes hỏng để một lần sửa hỏng bên ngoài chỉ log một lần.
        self.config_snapshot = bytes;
        if let Some(cfg) = new_cfg {
            self.cfg = cfg.clone();
            self.baseline = cfg;
            self.key_vk = normalize_key_vk(self.cfg.hotkey.vk);
            return true;
        }
        false
    }
}

impl App for SettingsApp {
    #[allow(clippy::too_many_lines)]
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.set_appearance(appearance_of(self.cfg.ui.theme));
        let lang = self.cfg.ui.language;
        let s = strings(lang);
        if self.title_lang != Some(lang) {
            self.title_lang = Some(lang);
            ui.set_title(s.window_title);
        }
        let t: Theme = ui.theme();
        let title_icon = self.title_icon.clone();
        let about = about_line(lang, self.host.version);
        let defaults = Config::default();
        let mut vn = (self.host.mode_is_vn)();
        let mut changed = false;
        let mut toggle_mode = false;
        let mut open_logs = false;
        let mut clear_logs = false;
        let mut autostart_on = (self.host.autostart_is_enabled)();
        let autostart_error = self.autostart_error;
        let mut set_autostart_to: Option<bool> = None;
        let admin_error = self.admin_error;
        let admin_notice = self.admin_notice;
        let log_error = self.log_error.clone();
        let log_deleted = self.log_deleted;
        let log_ok_message = log_deleted.map(|count| format!("{} ({count})", s.logs_deleted));
        let mut set_admin_to: Option<bool> = None;
        let mut reset_all = false;
        let update_view = (self.host.update_state)();
        let update_controls = update_controls(&update_view, &s);
        let update_status = update_status_text(&update_view, lang);
        let update_error = matches!(&update_view, UpdateView::Error(_));
        let mut update_action: Option<UpdateAction> = None;
        {
            let cfg = &mut self.cfg;
            let key_vk = &mut self.key_vk;
            let save_error = self.save_error.as_deref();
            ui.column().fill().children(|ui| {
                title_bar(ui, &s, title_icon.as_ref());
                ui.column()
                    .fill()
                    .px(20)
                    .pt(12)
                    .pb(CONTENT_BOTTOM_PADDING)
                    .gap(4)
                    .children(|ui| {
                        ui.row()
                            .w_fill()
                            .h(26)
                            .items_center()
                            .justify_end()
                            .children(|ui| {
                                let (theme_icon, theme_tip) = match cfg.ui.theme {
                                    ThemeMode::System => (IconName::Contrast, s.theme_tip_system),
                                    ThemeMode::Light => (IconName::Sun, s.theme_tip_light),
                                    ThemeMode::Dark => (IconName::Moon, s.theme_tip_dark),
                                };
                                if ui
                                    .button("")
                                    .small()
                                    .icon(theme_icon)
                                    .icon_only()
                                    .outline()
                                    .tooltip(theme_tip)
                                    .aria_label(theme_tip)
                                    .clicked()
                                {
                                    cfg.ui.theme = next_theme(cfg.ui.theme);
                                    changed = true;
                                }
                            });
                        ui.container(
                            Style::column()
                                .w_fill()
                                .bg(t.surface)
                                .border(1, t.border)
                                .rounded(t.radius_lg)
                                .shadow(12, 2, t.shadow),
                        )
                        .children(|ui| {
                            let mut mode_is_vn = vn;
                            let mode_changed = action_row(ui, s.mode_label, |ui| {
                                choice_pills(
                                    ui,
                                    &mut mode_is_vn,
                                    &[(true, s.mode_vi, None), (false, s.mode_en, None)],
                                )
                            });
                            if mode_changed {
                                toggle_mode = true;
                                vn = mode_is_vn;
                            }
                            row_rule(ui);
                            let row = setting_row(
                                ui,
                                s.code_table,
                                s.reset_row_tip,
                                cfg.input.code_table != defaults.input.code_table,
                                |ui| {
                                    choice_pills(
                                        ui,
                                        &mut cfg.input.code_table,
                                        &[
                                            (CodeTable::Unicode, s.unicode, None),
                                            (CodeTable::UnicodeCompound, s.unicode_compound, None),
                                        ],
                                    )
                                },
                            );
                            changed |= row.changed;
                            if row.reset {
                                cfg.input.code_table = defaults.input.code_table;
                                changed = true;
                            }
                            row_rule(ui);
                            let row = setting_row(
                                ui,
                                s.tone,
                                s.reset_row_tip,
                                cfg.input.modern_ortho != defaults.input.modern_ortho,
                                |ui| {
                                    choice_pills(
                                        ui,
                                        &mut cfg.input.modern_ortho,
                                        &[
                                            (true, s.tone_new, Some(s.tone_new_tip)),
                                            (false, s.tone_old, Some(s.tone_old_tip)),
                                        ],
                                    )
                                },
                            );
                            changed |= row.changed;
                            if row.reset {
                                cfg.input.modern_ortho = defaults.input.modern_ortho;
                                changed = true;
                            }
                            row_rule(ui);
                            let row = setting_row(
                                ui,
                                s.hotkey,
                                s.reset_row_tip,
                                cfg.hotkey != defaults.hotkey,
                                |ui| {
                                    let mut chip_changed = false;
                                    ui.row().items_center().gap(4).children(|ui| {
                                        chip(ui, &mut cfg.hotkey.ctrl, "Ctrl", &mut chip_changed);
                                        chip(ui, &mut cfg.hotkey.shift, "Shift", &mut chip_changed);
                                        chip(ui, &mut cfg.hotkey.alt, "Alt", &mut chip_changed);
                                        chip(ui, &mut cfg.hotkey.win, "Win", &mut chip_changed);
                                        ui.container(
                                            Style::default().w(1).h(18).bg(t.border_strong),
                                        );
                                        let quiet = quiet_select_theme(&t);
                                        if ui.with_theme(quiet, |ui| {
                                            ui.select(key_vk, KEY_OPTIONS)
                                                .small()
                                                .aria_label(s.hotkey)
                                                .changed()
                                        }) {
                                            cfg.hotkey.vk = *key_vk;
                                            chip_changed = true;
                                        }
                                    });
                                    chip_changed
                                },
                            );
                            changed |= row.changed;
                            if row.reset {
                                cfg.hotkey = Hotkey::default();
                                *key_vk = 0;
                                changed = true;
                            }
                            row_rule(ui);
                            let row = setting_row_with_hint(
                                ui,
                                s.default_row_label,
                                Some(RowHint::Plain(s.default_hint)),
                                s.reset_row_tip,
                                cfg.ui.default_mode != defaults.ui.default_mode,
                                |ui| {
                                    let options = [
                                        (DefaultMode::V, s.default_v),
                                        (DefaultMode::E, s.default_e),
                                    ];
                                    let quiet = quiet_select_theme(&t);
                                    ui.with_theme(quiet, |ui| {
                                        ui.select(&mut cfg.ui.default_mode, &options)
                                            .small()
                                            // EN: Extra width leaves room for the selected-row check mark at the popup's right edge.
                                            // VI: Nới rộng để dấu tích của hàng đang chọn không bị cắt ở mép phải popup.
                                            .w(140)
                                            .aria_label(s.default_row_label)
                                            .changed()
                                    })
                                },
                            );
                            changed |= row.changed;
                            if row.reset {
                                cfg.ui.default_mode = defaults.ui.default_mode;
                                changed = true;
                            }
                            row_rule(ui);
                            let row = setting_row(
                                ui,
                                s.beep,
                                s.reset_row_tip,
                                cfg.features.beep_on_switch != defaults.features.beep_on_switch,
                                |ui| {
                                    ui.switch(&mut cfg.features.beep_on_switch, "")
                                        .aria_label(s.beep)
                                        .changed()
                                },
                            );
                            changed |= row.changed;
                            if row.reset {
                                cfg.features.beep_on_switch = defaults.features.beep_on_switch;
                                changed = true;
                            }
                            row_rule(ui);
                            let row =
                                setting_row(ui, s.autostart, s.reset_row_tip, autostart_on, |ui| {
                                    ui.switch(&mut autostart_on, "")
                                        .aria_label(s.autostart)
                                        .changed()
                                });
                            if row.changed {
                                set_autostart_to = Some(autostart_on);
                            }
                            if row.reset {
                                set_autostart_to = Some(false);
                            }
                            row_rule(ui);
                            let row = setting_row(
                                ui,
                                s.run_as_admin,
                                s.reset_row_tip,
                                cfg.features.run_as_admin,
                                |ui| {
                                    ui.switch(&mut cfg.features.run_as_admin, "")
                                        .aria_label(s.run_as_admin)
                                        .changed()
                                },
                            );
                            changed |= row.changed;
                            if row.changed {
                                set_admin_to = Some(cfg.features.run_as_admin);
                            }
                            if row.reset {
                                cfg.features.run_as_admin = defaults.features.run_as_admin;
                                changed = true;
                                set_admin_to = Some(false);
                            }
                            row_rule(ui);
                            let debug_hint = cfg
                                .features
                                .debug_log
                                .then_some(RowHint::Warning(s.warning));
                            let row = setting_row_with_hint(
                                ui,
                                s.debug_log,
                                debug_hint,
                                s.reset_row_tip,
                                cfg.features.debug_log != defaults.features.debug_log,
                                |ui| {
                                    ui.switch(&mut cfg.features.debug_log, "")
                                        .aria_label(s.debug_log)
                                        .changed()
                                },
                            );
                            changed |= row.changed;
                            if row.reset {
                                cfg.features.debug_log = defaults.features.debug_log;
                                changed = true;
                            }
                            row_rule(ui);
                            let log_row = action_row(ui, s.log_dir, |ui| {
                                ui.row().items_center().gap(6).children(|ui| {
                                    if ui
                                        .button("")
                                        .small()
                                        .danger()
                                        .icon(IconName::Trash)
                                        .icon_only()
                                        .tooltip(s.delete_logs_tip)
                                        .aria_label(s.delete_logs)
                                        .clicked()
                                    {
                                        clear_logs = true;
                                    }
                                    if ui
                                        .button(s.open)
                                        .small()
                                        .icon(IconName::FolderOpen)
                                        .clicked()
                                    {
                                        open_logs = true;
                                    }
                                });
                                false
                            });
                            changed |= log_row;
                        });
                        let status = if let Some(error) = save_error {
                            Some((error, t.danger))
                        } else if let Some(error) = log_error.as_deref() {
                            Some((error, t.danger))
                        } else if let Some(message) = update_status.as_deref() {
                            Some((message, if update_error { t.danger } else { t.foreground }))
                        } else if admin_error {
                            Some((s.admin_mode_error, t.danger))
                        } else if autostart_error {
                            Some((s.autostart_error, t.danger))
                        } else if admin_notice {
                            Some((s.admin_mode_restart, t.warning))
                        } else {
                            log_ok_message
                                .as_deref()
                                .map(|message| (message, t.foreground))
                        };
                        changed |= ui.row().w_fill().items_center().gap(8).children(|ui| {
                            // EN: One status slot, left of the language combo; every status input shares it to keep the footer two rows tall.
                            // VI: Một ô trạng thái bên trái combo ngôn ngữ; mọi nguồn trạng thái dùng chung để footer luôn cao hai hàng.
                            if let Some((message, color)) = status {
                                ui.text(message)
                                    .text_sm()
                                    .text_color(color)
                                    .truncate()
                                    .tooltip(message)
                                    .aria_label(message);
                            }
                            ui.spacer();
                            language_combo(ui, &mut cfg.ui.language, s.language_label)
                        });
                        ui.row()
                            .w_fill()
                            .items_center()
                            .justify_between()
                            .children(|ui| {
                                if ui
                                    .button(s.reset_all)
                                    .small()
                                    .icon(IconName::Undo)
                                    .clicked()
                                {
                                    reset_all = true;
                                }
                                ui.row().items_center().gap(8).children(|ui| {
                                    ui.text(&about).text_sm().muted();
                                    if ui
                                        .button(update_controls.label)
                                        .small()
                                        .icon(IconName::Refresh)
                                        .disabled(update_controls.disabled)
                                        .aria_label(update_controls.label)
                                        .clicked()
                                    {
                                        update_action = update_controls.action;
                                    }
                                });
                            });
                    });
            });
        }
        if toggle_mode {
            let _ = (self.host.toggle_mode)();
            ui.request_repaint();
        }
        if open_logs {
            (self.host.open_logs)();
        }
        if let Some(action) = update_action {
            match action {
                UpdateAction::Check => (self.host.start_update_check)(),
                UpdateAction::Download => (self.host.start_update_download)(),
                UpdateAction::Apply => {
                    let _ = (self.host.apply_update)();
                }
            }
            ui.request_repaint();
        }
        if clear_logs {
            match (self.host.clear_logs)() {
                Ok(count) => {
                    self.log_error = None;
                    self.log_deleted = Some(count);
                }
                Err(error) => {
                    self.log_error = Some(format!("{}: {error}", s.logs_delete_failed));
                    self.log_deleted = None;
                }
            }
            ui.request_repaint();
        }
        if reset_all {
            // EN: Reload the real disk state first so "Reset" also overrides fields changed outside,
            // EN: even after an earlier save error; reset then writes known fields and keeps unknown keys.
            // VI: Đọc lại đúng trạng thái đĩa trước để "Khôi phục mặc định" thắng cả field đổi bên ngoài,
            // VI: kể cả sau lỗi lưu trước đó; reset ghi các field đã biết và giữ key lạ.
            self.reload();
            self.reset_to_defaults();
            self.save();
            // EN: B4 — only change autostart/admin mode after the reset config was actually saved.
            // VI: B4 — chỉ đổi autostart/chế độ admin sau khi config reset đã thực sự được lưu.
            if self.save_error.is_none() {
                self.autostart_error = !(self.host.set_autostart)(false);
                self.admin_notice = false;
                match (self.host.apply_run_as_admin)(false) {
                    AdminModeOutcome::Applied => self.admin_error = false,
                    AdminModeOutcome::Rejected => self.admin_error = true,
                    AdminModeOutcome::RestartRequired => {
                        self.admin_error = false;
                        self.admin_notice = true;
                    }
                }
            }
            ui.request_repaint();
        } else {
            if changed {
                self.save();
                ui.request_repaint();
            }
            if let Some(enabled) = set_autostart_to {
                if self.save_error.is_some() {
                    self.autostart_error = true;
                } else {
                    self.autostart_error = !(self.host.set_autostart)(enabled);
                }
                ui.request_repaint();
            }
            if let Some(enabled) = set_admin_to {
                if self.save_error.is_some() {
                    self.cfg.features.run_as_admin = !enabled;
                    self.admin_error = true;
                    self.admin_notice = false;
                } else {
                    match (self.host.apply_run_as_admin)(enabled) {
                        AdminModeOutcome::Applied => {
                            self.admin_error = false;
                            self.admin_notice = false;
                        }
                        AdminModeOutcome::Rejected => {
                            self.cfg.features.run_as_admin = !enabled;
                            self.save();
                            self.admin_error = true;
                            self.admin_notice = false;
                        }
                        AdminModeOutcome::RestartRequired => {
                            self.admin_error = false;
                            self.admin_notice = true;
                        }
                    }
                }
                ui.request_repaint();
            }
        }
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        publish_waker(app.waker());
        if !self.loop_started {
            self.loop_started = true;
            (self.host.on_loop_started)();
        }
        let mut opening = false;
        let mut reloaded = false;
        for request in take_requests() {
            match request {
                Request::Open => {
                    if app.windows().contains(&settings_window()) {
                        app.focus_window(settings_window());
                        if self.reload_if_changed() {
                            reloaded = true;
                        }
                        (self.host.log)("settings: window opened - focused");
                    } else if !opening {
                        self.reload();
                        app.open_window(settings_window(), window_options());
                        opening = true;
                        (self.host.log)("settings: opening window (CPUI Phase 2)");
                    }
                }
                Request::Quit => {
                    (self.host.log)("settings: quit requested -> AppControl::quit()");
                    app.quit();
                }
            }
        }
        if !opening && app.windows().contains(&settings_window()) && self.reload_if_changed() {
            reloaded = true;
        }
        if reloaded {
            app.waker().wake();
        }
    }

    fn close_requested(&mut self, _window: Window) -> bool {
        (self.host.log)("settings: closing window (close_requested)");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpui::accesskit;
    use std::path::{Path, PathBuf};

    fn test_host(path: PathBuf) -> SettingsHost {
        SettingsHost {
            config_path: path,
            version: "0.0.0",
            mode_is_vn: Box::new(|| true),
            toggle_mode: Box::new(|| true),
            on_loop_started: Box::new(|| {}),
            open_logs: Box::new(|| {}),
            clear_logs: Box::new(|| Ok(0)),
            autostart_is_enabled: Box::new(|| false),
            set_autostart: Box::new(|_| true),
            apply_run_as_admin: Box::new(|_| AdminModeOutcome::Applied),
            update_state: Box::new(|| UpdateView::Idle),
            start_update_check: Box::new(|| {}),
            start_update_download: Box::new(|| {}),
            apply_update: Box::new(|| true),
            log: Box::new(|_| {}),
        }
    }

    /// EN: Language switch changes the visible labels and About prefix (separate from V/E mode).
    /// VI: Đổi ngôn ngữ làm đổi nhãn hiển thị và tiền tố About (tách biệt chế độ V/E).
    #[test]
    fn i1_labels_switch_with_language() {
        let vi = strings(Language::Vi);
        let en = strings(Language::En);
        assert_eq!(vi.window_title, "uvi — Cài đặt");
        assert_eq!(en.window_title, "uvi — Settings");
        assert_ne!(vi.code_table, en.code_table);
        assert_eq!(vi.mode_label, "Chế độ gõ");
        assert_eq!((vi.mode_vi, vi.mode_en), ("Tiếng Việt", "Tiếng Anh"));
        assert_ne!(vi.mode_vi, en.mode_vi);
        assert_ne!(vi.mode_en, en.mode_en);
        assert_ne!(vi.hotkey, en.hotkey);
        assert_ne!(vi.language_label, en.language_label);
        assert_ne!(vi.default_row_label, en.default_row_label);
        assert_ne!(vi.default_hint, en.default_hint);
        assert_ne!(vi.default_v, en.default_v);
        assert_ne!(vi.default_e, en.default_e);
        assert_ne!(vi.theme_tip_system, en.theme_tip_system);
        assert_ne!(vi.reset_all, en.reset_all);
        assert_ne!(vi.update, en.update);
        assert_ne!(vi.update_download, en.update_download);
        assert_ne!(vi.update_restart, en.update_restart);
        assert_ne!(vi.update_downloading, en.update_downloading);
        assert_eq!((vi.minimize, vi.close), ("Thu nhỏ", "Đóng"));
        assert_eq!((en.minimize, en.close), ("Minimize", "Close"));
        assert_eq!(vi.autostart, "Khởi động cùng Windows");
        assert_eq!(en.autostart, "Start with Windows");
        assert_eq!(vi.delete_logs, "Xoá log");
        assert_eq!(en.delete_logs, "Delete logs");
        assert_ne!(vi.logs_delete_failed, en.logs_delete_failed);
        assert_ne!(vi.autostart_error, en.autostart_error);
        assert_eq!(vi.run_as_admin, "Chạy dưới quyền Quản trị viên");
        assert_eq!(en.run_as_admin, "Run as administrator");
        assert_ne!(vi.admin_mode_error, en.admin_mode_error);
        assert_ne!(vi.admin_mode_restart, en.admin_mode_restart);
    }

    /// EN: Manual update states map to the right button/action/status without blocking the UI.
    /// VI: Trạng thái cập nhật thủ công ánh xạ đúng nút/hành động/thông báo mà không chặn UI.
    #[test]
    fn u1_update_controls_cover_manual_states_and_languages() {
        let vi = strings(Language::Vi);
        let en = strings(Language::En);
        assert_eq!(
            (
                update_controls(&UpdateView::Idle, &vi).label,
                update_controls(&UpdateView::Idle, &vi).action,
                update_controls(&UpdateView::Idle, &vi).disabled
            ),
            ("Kiểm tra cập nhật", Some(UpdateAction::Check), false)
        );
        assert_eq!(
            update_controls(&UpdateView::Checking, &en),
            UpdateControls {
                label: "Checking…",
                action: None,
                disabled: true
            }
        );
        assert_eq!(
            update_controls(
                &UpdateView::Available {
                    version: "0.2.0".to_owned()
                },
                &vi
            )
            .action,
            Some(UpdateAction::Download)
        );
        assert!(
            update_controls(
                &UpdateView::Downloading {
                    version: "0.2.0".to_owned()
                },
                &en
            )
            .disabled
        );
        assert_eq!(
            update_controls(
                &UpdateView::Ready {
                    version: "0.2.0".to_owned()
                },
                &en
            )
            .action,
            Some(UpdateAction::Apply)
        );
        assert_eq!(
            update_controls(&UpdateView::Error("loi".to_owned()), &vi).action,
            Some(UpdateAction::Check)
        );
        assert_eq!(update_status_text(&UpdateView::Idle, Language::Vi), None);
        assert_eq!(
            update_status_text(
                &UpdateView::Available {
                    version: "0.2.0".to_owned()
                },
                Language::En
            )
            .as_deref(),
            Some("Version 0.2.0 is available — click Update")
        );
        assert_eq!(
            update_status_text(&UpdateView::UpToDate, Language::Vi).as_deref(),
            Some("Bạn đang dùng phiên bản mới nhất")
        );
        assert_eq!(
            update_status_text(&UpdateView::Error("loi".to_owned()), Language::Vi).as_deref(),
            Some("Cập nhật thất bại: loi")
        );
    }

    /// EN: Clicking the update button calls the host action matching the current manual state.
    /// VI: Bấm nút cập nhật gọi đúng hành động host ứng với trạng thái thủ công hiện tại.
    #[test]
    fn u1_update_button_click_calls_host_check_download_apply() {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-update-click-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let state = Rc::new(RefCell::new(UpdateView::Idle));
        let check_calls = Rc::new(Cell::new(0usize));
        let download_calls = Rc::new(Cell::new(0usize));
        let apply_calls = Rc::new(Cell::new(0usize));
        let mut host = test_host(dir.join("config.toml"));
        host.update_state = {
            let state = Rc::clone(&state);
            Box::new(move || state.borrow().clone())
        };
        host.start_update_check = {
            let calls = Rc::clone(&check_calls);
            Box::new(move || calls.set(calls.get() + 1))
        };
        host.start_update_download = {
            let calls = Rc::clone(&download_calls);
            Box::new(move || calls.set(calls.get() + 1))
        };
        host.apply_update = {
            let calls = Rc::clone(&apply_calls);
            Box::new(move || {
                calls.set(calls.get() + 1);
                true
            })
        };
        let mut app = SettingsApp::new(host);
        app.cfg.ui.language = Language::En;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());

        let click = |ctx: &mut cpui::Context,
                     app: &mut SettingsApp,
                     target: &mut cpui::Offscreen,
                     label: &str| {
            ctx.frame(target, app);
            let button = ctx
                .accessibility()
                .nodes
                .iter()
                .find_map(|(id, node)| {
                    (node.role() == accesskit::Role::Button && node.label() == Some(label))
                        .then_some(*id)
                })
                .unwrap_or_else(|| panic!("khong thay nut {label}"));
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node: button,
                data: None,
            };
            assert!(ctx.accessibility_action(request));
            ctx.frame(target, app);
        };

        click(&mut ctx, &mut app, &mut target, "Check for updates");
        assert_eq!(check_calls.get(), 1);
        *state.borrow_mut() = UpdateView::Available {
            version: "0.2.0".to_owned(),
        };
        click(&mut ctx, &mut app, &mut target, "Update");
        assert_eq!(download_calls.get(), 1);
        *state.borrow_mut() = UpdateView::Ready {
            version: "0.2.0".to_owned(),
        };
        click(&mut ctx, &mut app, &mut target, "Restart");
        assert_eq!(apply_calls.get(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: Delete logs calls the host on the same click with no confirmation step and stores the count.
    /// VI: Xoá log gọi host ngay trong cú bấm đầu tiên, không có bước xác nhận, và lưu số file đã xoá.
    #[test]
    fn d33_delete_logs_button_acts_immediately_without_confirmation() {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-delete-logs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let calls = Rc::new(Cell::new(0usize));
        let recorded = Rc::clone(&calls);
        let log_messages = Rc::new(RefCell::new(Vec::<String>::new()));
        let target_logs = Rc::clone(&log_messages);
        let mut host = test_host(path);
        host.clear_logs = Box::new(move || {
            recorded.set(recorded.get() + 1);
            Ok(3)
        });
        host.log = Box::new(move |message| target_logs.borrow_mut().push(message.to_owned()));
        let mut app = SettingsApp::new(host);
        app.cfg.ui.language = Language::En;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let delete_button = ctx
            .accessibility()
            .nodes
            .iter()
            .find_map(|(id, node)| {
                (node.role() == accesskit::Role::Button && node.label() == Some("Delete logs"))
                    .then_some(*id)
            })
            .expect("co nut Delete logs");
        let request = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: delete_button,
            data: None,
        };
        assert!(ctx.accessibility_action(request));
        ctx.frame(&mut target, &mut app);
        assert_eq!(calls.get(), 1, "mot lan bam phai xoa ngay");
        assert_eq!(app.log_deleted, Some(3));
        assert!(app.log_error.is_none());
        assert!(
            log_messages.borrow().is_empty(),
            "kiem tra xoa log khong duoc ghi them dong log: {:?}",
            log_messages.borrow()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: The Settings switch reads and writes autostart through the host callback.
    /// VI: Công tắc Settings đọc/ghi autostart qua callback của host.
    #[test]
    fn d23_autostart_switch_reads_and_writes_host_state() {
        use std::cell::Cell;
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-autostart-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let enabled = Rc::new(Cell::new(false));
        let read_state = Rc::clone(&enabled);
        let write_state = Rc::clone(&enabled);
        let mut host = test_host(path);
        host.autostart_is_enabled = Box::new(move || read_state.get());
        host.set_autostart = Box::new(move |value| {
            write_state.set(value);
            true
        });
        let mut app = SettingsApp::new(host);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let tree = ctx.accessibility();
        let switch = tree
            .nodes
            .iter()
            .find(|(_, node)| {
                node.role() == accesskit::Role::Switch
                    && node.label() == Some("Khởi động cùng Windows")
            })
            .and_then(|(_, node)| node.bounds())
            .expect("cong tac co bounds");
        assert!(
            switch.y0 >= 0.0 && switch.y1 <= f64::from(WINDOW_HEIGHT),
            "{switch:?}"
        );
        let find_switch = |ctx: &cpui::Context| {
            ctx.accessibility()
                .nodes
                .iter()
                .find(|(_, node)| {
                    node.role() == accesskit::Role::Switch
                        && node.label() == Some("Khởi động cùng Windows")
                })
                .map(|(id, _)| *id)
                .expect("co cong tac Khoi dong cung Windows")
        };
        let request = |target_node| accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node,
            data: None,
        };

        assert!(ctx.accessibility_action(request(find_switch(&ctx))));
        ctx.frame(&mut target, &mut app);
        assert!(enabled.get());

        assert!(ctx.accessibility_action(request(find_switch(&ctx))));
        ctx.frame(&mut target, &mut app);
        assert!(!enabled.get());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: Autostart's row reset and global Reset to defaults both turn Windows startup off.
    /// VI: Reset hàng autostart và Khôi phục mặc định toàn cục đều tắt khởi động cùng Windows.
    #[test]
    fn d24_autostart_reset_row_and_reset_all_turn_startup_off() {
        use std::cell::Cell;
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-autostart-reset-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let enabled = Rc::new(Cell::new(true));
        let read_state = Rc::clone(&enabled);
        let write_state = Rc::clone(&enabled);
        let mut host = test_host(path);
        host.autostart_is_enabled = Box::new(move || read_state.get());
        host.set_autostart = Box::new(move |value| {
            write_state.set(value);
            true
        });
        let mut app = SettingsApp::new(host);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let find = |ctx: &cpui::Context, role: accesskit::Role, label: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(id, node)| {
                    (node.label() == Some(label) && node.role() == role).then_some(*id)
                })
                .unwrap_or_else(|| panic!("khong thay node {label:?}"))
        };
        let click = |ctx: &mut cpui::Context, target_node| {
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node,
                data: None,
            };
            assert!(ctx.accessibility_action(request));
        };
        let row_reset = ctx
            .accessibility()
            .nodes
            .iter()
            .find_map(|(id, node)| {
                (node.role() == accesskit::Role::Button && node.label() == Some("Reset"))
                    .then_some(*id)
            })
            .expect("hang autostart khac mac dinh phai hien chu Reset");
        click(&mut ctx, row_reset);
        ctx.frame(&mut target, &mut app);
        assert!(!enabled.get(), "reset hang phai tat autostart");
        assert!(
            ctx.accessibility()
                .nodes
                .iter()
                .all(|(_, node)| node.label() != Some("Reset")),
            "ve mac dinh thi chu Reset phai an"
        );

        let switch = find(&ctx, accesskit::Role::Switch, "Khởi động cùng Windows");
        click(&mut ctx, switch);
        ctx.frame(&mut target, &mut app);
        assert!(enabled.get(), "bat lai autostart de kiem reset all");
        let reset_all = find(&ctx, accesskit::Role::Button, "Khôi phục mặc định");
        click(&mut ctx, reset_all);
        ctx.frame(&mut target, &mut app);
        assert!(!enabled.get(), "khoi phuc mac dinh phai tat autostart");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 card puts the mode row first, then Encoding; default mode stays above Beep, Start with Windows, Debug log, and Log folder last.
    /// VI: Card D24 đặt hàng chế độ đầu rồi Bảng mã; chế độ mặc định vẫn trên Bíp, Khởi động cùng Windows, Ghi log và Thư mục log cuối.
    #[test]
    fn d24_card_row_order_places_default_mode_and_autostart_above_logs() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-row-order-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);
        let tree = ctx.accessibility();
        let top = |label: &str| {
            tree.nodes
                .iter()
                .filter_map(|(_, node)| {
                    (node.label() == Some(label))
                        .then_some(node.bounds())
                        .flatten()
                        .map(|bounds| bounds.y0)
                })
                .fold(f64::INFINITY, f64::min)
        };
        let top_button = |label: &str| {
            tree.nodes
                .iter()
                .filter_map(|(_, node)| {
                    (node.role() == accesskit::Role::Button && node.label() == Some(label))
                        .then_some(node.bounds())
                        .flatten()
                        .map(|bounds| bounds.y0)
                })
                .fold(f64::INFINITY, f64::min)
        };
        let mode = top_button("Tiếng Anh");
        let encoding = top_button("Unicode");
        let tone = top_button("Kiểu mới");
        let hotkey = top("Tổ hợp chuyển V/E");
        let default_mode = top("Chế độ mặc định khi khởi động");
        let beep = top("Bíp khi chuyển V/E");
        let autostart = top("Khởi động cùng Windows");
        let run_as_admin = top("Chạy dưới quyền Quản trị viên");
        let debug_log = top("Ghi log gỡ lỗi");
        let log_folder = top_button("Mở");
        assert!(
            mode < encoding
                && encoding < tone
                && tone < hotkey
                && hotkey < default_mode
                && default_mode < beep
                && beep < autostart
                && autostart < run_as_admin
                && run_as_admin < debug_log
                && debug_log < log_folder,
            "thu tu hang sai: mode={mode} encoding={encoding} tone={tone} hotkey={hotkey} default={default_mode} beep={beep} autostart={autostart} admin={run_as_admin} debug={debug_log} log_folder={log_folder}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D25 — the admin switch calls the host with the new value; a rejected change reverts visibly.
    /// VI: D25 — công tắc Quản trị viên gọi host với giá trị mới; thay đổi bị từ chối được trả lại rõ ràng.
    #[test]
    fn d25_admin_switch_calls_host_and_reverts_on_reject() {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-admin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let outcome = Rc::new(Cell::new(AdminModeOutcome::Applied));
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut host = test_host(path.clone());
        let outcome_for_host = Rc::clone(&outcome);
        let calls_for_host = Rc::clone(&calls);
        host.apply_run_as_admin = Box::new(move |enabled| {
            calls_for_host.borrow_mut().push(enabled);
            outcome_for_host.get()
        });
        let mut app = SettingsApp::new(host);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let find_switch = |ctx: &cpui::Context| {
            ctx.accessibility()
                .nodes
                .iter()
                .find(|(_, node)| {
                    node.role() == accesskit::Role::Switch
                        && node.label() == Some("Chạy dưới quyền Quản trị viên")
                })
                .map(|(id, _)| *id)
                .expect("co cong tac Quan tri vien")
        };
        let request = |target_node| accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node,
            data: None,
        };

        assert!(ctx.accessibility_action(request(find_switch(&ctx))));
        ctx.frame(&mut target, &mut app);
        assert_eq!(&*calls.borrow(), &[true]);
        assert!(app.cfg.features.run_as_admin);
        assert!(Config::load(&path).features.run_as_admin);

        outcome.set(AdminModeOutcome::Rejected);
        assert!(ctx.accessibility_action(request(find_switch(&ctx))));
        ctx.frame(&mut target, &mut app);
        ctx.frame(&mut target, &mut app);
        assert_eq!(&*calls.borrow(), &[true, false]);
        assert!(app.cfg.features.run_as_admin);
        assert!(Config::load(&path).features.run_as_admin);
        assert!(app.admin_error);
        assert!(!app.admin_notice);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D25 — a saved admin preference that could not relaunch shows the restart-required notice.
    /// VI: D25 — tùy chọn admin đã lưu nhưng không khởi động lại được sẽ hiện thông báo cần mở lại uvi.
    #[test]
    fn d25_admin_restart_required_shows_notice() {
        use std::cell::Cell;
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-admin-restart-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let outcome = Rc::new(Cell::new(AdminModeOutcome::RestartRequired));
        let mut host = test_host(path.clone());
        let outcome_for_host = Rc::clone(&outcome);
        host.apply_run_as_admin = Box::new(move |_| outcome_for_host.get());
        let mut app = SettingsApp::new(host);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);
        let switch = ctx
            .accessibility()
            .nodes
            .iter()
            .find(|(_, node)| {
                node.role() == accesskit::Role::Switch
                    && node.label() == Some("Chạy dưới quyền Quản trị viên")
            })
            .map(|(id, _)| *id)
            .expect("co cong tac Quan tri vien");
        assert!(ctx.accessibility_action(accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: switch,
            data: None,
        }));
        ctx.frame(&mut target, &mut app);
        ctx.frame(&mut target, &mut app);
        assert!(app.cfg.features.run_as_admin);
        assert!(app.admin_notice);
        assert!(!app.admin_error);
        outcome.set(AdminModeOutcome::Applied);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D25 — the admin error line must not push footer controls outside the fixed window.
    /// VI: D25 — dòng lỗi Quản trị viên không được đẩy các nút footer ra ngoài cửa sổ cố định.
    #[test]
    fn d25_admin_error_line_keeps_footer_inside_window() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!(
                "settings-admin-error-layout-{}",
                std::process::id()
            ));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let mut app = SettingsApp::new(test_host(dir.join("config.toml")));
        app.admin_error = true;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);
        let tree = ctx.accessibility();
        let bounds = tree
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.label() == Some("Khôi phục mặc định"))
                    .then_some(node.bounds())
                    .flatten()
            })
            .expect("co nut Khoi phuc mac dinh");
        assert!(
            bounds.y1 <= f64::from(WINDOW_HEIGHT),
            "footer bi day ra ngoai 600x499 khi hien dong loi: {bounds:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D25 — the admin row has its own Reset word; global Reset to defaults turns admin mode off.
    /// VI: D25 — hàng Quản trị viên có chữ Reset riêng; Khôi phục mặc định toàn cục tắt luôn chế độ admin.
    #[test]
    fn d25_admin_reset_and_global_reset_turn_admin_mode_off() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-admin-reset-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut initial = Config::default();
        initial.features.run_as_admin = true;
        initial.save_atomic(&path).expect("ghi config tam");
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut host = test_host(path.clone());
        let calls_for_host = Rc::clone(&calls);
        host.apply_run_as_admin = Box::new(move |enabled| {
            calls_for_host.borrow_mut().push(enabled);
            AdminModeOutcome::Applied
        });
        host.autostart_is_enabled = Box::new(|| false);
        let mut app = SettingsApp::new(host);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let click = |ctx: &mut cpui::Context, target_node| {
            assert!(ctx.accessibility_action(accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node,
                data: None,
            }));
        };

        let resets: Vec<_> = ctx
            .accessibility()
            .nodes
            .iter()
            .filter(|(_, node)| {
                node.role() == accesskit::Role::Button && node.label() == Some("Reset")
            })
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(
            resets.len(),
            1,
            "chi hang admin khac mac dinh phai co mot chu Reset"
        );
        click(&mut ctx, resets[0]);
        ctx.frame(&mut target, &mut app);
        assert_eq!(&*calls.borrow(), &[false]);
        assert!(!app.cfg.features.run_as_admin);
        assert!(!Config::load(&path).features.run_as_admin);
        assert_eq!(
            app.cfg.features.run_as_admin,
            Config::default().features.run_as_admin
        );

        let switch = ctx
            .accessibility()
            .nodes
            .iter()
            .find(|(_, node)| {
                node.role() == accesskit::Role::Switch
                    && node.label() == Some("Chạy dưới quyền Quản trị viên")
            })
            .map(|(id, _)| *id)
            .expect("co cong tac Quan tri vien");
        click(&mut ctx, switch);
        ctx.frame(&mut target, &mut app);
        assert!(app.cfg.features.run_as_admin);
        assert_eq!(&*calls.borrow(), &[false, true]);
        let reset_all = ctx
            .accessibility()
            .nodes
            .iter()
            .find(|(_, node)| {
                node.role() == accesskit::Role::Button && node.label() == Some("Khôi phục mặc định")
            })
            .map(|(id, _)| *id)
            .expect("co nut Khoi phuc mac dinh");
        click(&mut ctx, reset_all);
        ctx.frame(&mut target, &mut app);
        assert_eq!(&*calls.borrow(), &[false, true, false]);
        assert!(!app.cfg.features.run_as_admin);
        assert!(!Config::load(&path).features.run_as_admin);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: About line shows the package version without a build date.
    /// VI: Dòng About chỉ hiện phiên bản package, không còn ngày build.
    #[test]
    fn i1_about_line_shows_version_without_build_date() {
        let line = about_line(Language::Vi, "0.0.0");
        assert_eq!(line, "Phiên bản 0.0.0");
        assert!(!line.contains("build"));
        assert_eq!(about_line(Language::En, "0.0.0"), "Version 0.0.0");
    }

    /// EN: Hotkey key choice keeps blank (0), known keys, and maps unknown keys to Space.
    /// VI: Lựa chọn phím tắt giữ trống (0), phím hợp lệ, và ánh xạ phím lạ thành Space.
    #[test]
    fn i1_hotkey_key_choice_keeps_blank_and_normalizes_unknown() {
        assert_eq!(normalize_key_vk(0), 0);
        assert_eq!(normalize_key_vk(0x56), 0x56);
        assert_eq!(normalize_key_vk(0x7B), 0x7B);
        assert_eq!(normalize_key_vk(0x09), 0x20);
        assert_eq!(KEY_OPTIONS[0], (0, ""));
    }

    /// EN: D15 theme button cycles in the approved order and maps to CPUI appearance.
    /// VI: Nút giao diện D15 xoay vòng đúng thứ tự và ánh xạ sang appearance CPUI.
    #[test]
    fn d15_theme_cycles_in_order() {
        assert_eq!(next_theme(ThemeMode::System), ThemeMode::Light);
        assert_eq!(next_theme(ThemeMode::Light), ThemeMode::Dark);
        assert_eq!(next_theme(ThemeMode::Dark), ThemeMode::System);
        assert_eq!(appearance_of(ThemeMode::System), Appearance::System);
        assert_eq!(appearance_of(ThemeMode::Light), Appearance::Light);
        assert_eq!(appearance_of(ThemeMode::Dark), Appearance::Dark);
    }

    /// EN: Saving from Settings writes every control (including 14-key fields) and reloads identically.
    /// VI: Lưu từ Settings ghi mọi control (gồm các key 14-key) và đọc lại khớp hoàn toàn.
    #[test]
    fn i1_settings_save_roundtrips_all_controls() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path.clone()));
        app.cfg.input.code_table = CodeTable::UnicodeCompound;
        app.cfg.input.modern_ortho = false;
        app.cfg.features.beep_on_switch = true;
        app.cfg.features.debug_log = true;
        app.cfg.hotkey.ctrl = true;
        app.cfg.hotkey.shift = false;
        app.cfg.hotkey.alt = true;
        app.cfg.hotkey.win = false;
        app.cfg.hotkey.vk = 0x56;
        app.cfg.ui.language = Language::En;
        app.cfg.ui.theme = ThemeMode::Dark;
        app.cfg.ui.default_mode = DefaultMode::E;
        app.save();
        assert!(app.save_error.is_none());
        assert_eq!(Config::load(&path), app.cfg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: Global reset restores every key to defaults (blank hotkey, system theme, V default).
    /// VI: Khôi phục mặc định đưa mọi key về default (hotkey trống, theme system, mặc định V).
    #[test]
    fn i1_reset_all_restores_defaults_and_blank_hotkey() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-reset-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path.clone()));
        app.cfg.hotkey.vk = 0x56;
        app.cfg.ui.theme = ThemeMode::Dark;
        app.cfg.ui.default_mode = DefaultMode::E;
        app.cfg.ui.language = Language::En;
        app.key_vk = 0x56;
        app.reset_to_defaults();
        app.save();
        assert_eq!(app.cfg, Config::default());
        assert_eq!(app.key_vk, 0);
        assert_eq!(Config::load(&path), Config::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24/D25/D28/D32 window is undecorated, 600×499; `Options::icon` stays unset so Windows
    /// EN: uses the executable's multi-size icon resource.
    /// VI: Cửa sổ D24/D25/D28/D32 bỏ thanh tiêu đề Windows, 600×499; `Options::icon` để trống để
    /// VI: Windows dùng icon resource đa kích thước của file thực thi.
    #[test]
    fn d24_window_options_are_square_compact_and_use_uvi_icon() {
        let options = window_options();
        assert!(!options.decorations);
        assert_eq!(options.size, (WINDOW_WIDTH, WINDOW_HEIGHT));
        assert!(
            options.icon.is_none(),
            "khong dat Options::icon de cua so dung icon resource da kich thuoc cua uvi.exe"
        );
    }

    /// EN: D31 — the sizing frame enables DWM rounded outer corners while min=max keeps the window fixed.
    /// VI: D31 — khung resize bật góc bo ngoài của DWM, còn min=max giữ cửa sổ cố định kích thước.
    #[test]
    fn d31_window_options_use_fixed_size_system_rounded_corners() {
        let options = window_options();
        assert!(!options.decorations);
        assert!(
            options.resizable,
            "CPUI/DWM chỉ bo góc ngoài khi cửa sổ resizable"
        );
        assert_eq!(options.size, (WINDOW_WIDTH, WINDOW_HEIGHT));
        assert_eq!(options.min_size, Some((WINDOW_WIDTH, WINDOW_HEIGHT)));
        assert_eq!(options.max_size, Some((WINDOW_WIDTH, WINDOW_HEIGHT)));
        assert_eq!(options.min_size, options.max_size);
    }

    /// EN: D24 offscreen frame exposes labeled Minimize/Close buttons and triggers their CPUI actions.
    /// VI: Frame offscreen D24 có nút Thu nhỏ/Đóng mang nhãn và kích hoạt đúng hành động CPUI.
    #[test]
    fn d24_title_bar_buttons_minimize_and_request_close() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-d16-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        assert!(app.title_icon.is_some(), "asset icon Sage phai decode duoc");
        app.cfg.ui.theme = ThemeMode::Light;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let tree = ctx.accessibility();
        let node = |label: &str| {
            tree.nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .map(|(id, _)| *id)
        };
        let minimize = node("Thu nhỏ").expect("co nut Thu nho");
        let close = node("Đóng").expect("co nut Dong");
        assert!(node("Phóng to").is_none());

        let request = |target_node| accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node,
            data: None,
        };
        assert!(ctx.accessibility_action(request(minimize)));
        let out = ctx.frame(&mut target, &mut app);
        assert!(out.minimize_window);
        assert!(!out.request_close);

        assert!(ctx.accessibility_action(request(close)));
        let out = ctx.frame(&mut target, &mut app);
        assert!(out.request_close);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 light title-bar buttons draw pale sage icons on the charcoal bar, not the dark body ink.
    /// VI: Nút titlebar D24 ở nền sáng vẽ icon sage nhạt trên thanh than, không dùng mực tối của thân.
    #[test]
    fn d24_light_title_bar_buttons_draw_pale_icons() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-titlebar-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        app.cfg.ui.theme = ThemeMode::Light;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);
        let snapshot = target.snapshot();
        // EN: The right-hand title-bar region contains only the Minimize/Close buttons.
        // VI: Vùng bên phải của titlebar chỉ chứa hai nút Thu nhỏ/Đóng.
        let mut pale_pixels = 0_u32;
        for y in 0..32_usize {
            for x in 535..600_usize {
                let pixel = snapshot.pixels[y * snapshot.width as usize + x];
                let (r, g, b) = ((pixel >> 16) & 0xff, (pixel >> 8) & 0xff, pixel & 0xff);
                if r >= 160 && g >= 170 && b >= 160 {
                    pale_pixels += 1;
                }
            }
        }
        assert!(
            pale_pixels >= 8,
            "hai nut titlebar phai co net icon sang tren thanh tieu de, chi thay {pale_pixels} pixel"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 title-bar icon is compact (20×20), not the old 24×24 mark.
    /// VI: Icon titlebar D24 gọn (20×20), không còn là mark 24×24 cũ.
    #[test]
    fn d24_title_bar_icon_is_compact_20_px() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-title-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        app.cfg.ui.theme = ThemeMode::Light;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);
        let snapshot = target.snapshot();
        let (bg, mut min_x, mut max_x, mut min_y, mut max_y) =
            (0x28_26_27_u32, usize::MAX, 0_usize, usize::MAX, 0_usize);
        for y in 0..32_usize {
            for x in 0..36_usize {
                if snapshot.pixels[y * snapshot.width as usize + x] & 0x00ff_ffff != bg {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        assert_eq!((max_x - min_x + 1, max_y - min_y + 1), (20, 20));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 titlebar shows only the icon and no "uvi" text on the Settings screen.
    /// VI: Titlebar D24 chỉ hiện icon, không vẽ chữ "uvi" trên màn hình Settings.
    #[test]
    fn d24_title_bar_hides_name_when_icon_is_present() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-title-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        app.cfg.ui.theme = ThemeMode::Light;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);
        assert!(
            !ctx.accessibility()
                .nodes
                .iter()
                .any(|(_, node)| node.label() == Some("uvi"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 Sage icon background has no orange bottom-right glow or bright top-left glow.
    /// VI: Nền icon Sage D24 không còn glow cam góc dưới phải hay glow sáng góc trên trái.
    #[test]
    fn d24_sage_icon_background_has_no_glow() {
        let icon = Bitmap::from_png(include_bytes!("../assets/uvi-icon-sage-64.png"))
            .expect("asset icon Sage phai decode duoc");
        let pixels = icon.rgba();
        let rgb = |x: usize, y: usize| {
            let i = (y * 64 + x) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let top_left = rgb(8, 8);
        assert!(
            top_left[0] < 220,
            "goc tren trai con glow sang: {top_left:?}"
        );
        let bottom_right = rgb(56, 58);
        assert!(
            bottom_right[1] > bottom_right[0],
            "goc duoi phai con glow cam: {bottom_right:?}"
        );
    }

    /// EN: D30 — the titlebar uses the flat lowercase uvi asset with a separate orange i dot;
    /// EN: `Options::icon` stays unset so Windows uses the executable's multi-size icon.
    /// VI: D30 — titlebar dùng asset uvi thường màu phẳng, có chấm chữ i cam tách rời;
    /// VI: `Options::icon` để trống để Windows dùng icon đa kích thước của file thực thi.
    #[test]
    fn d30_app_icon_asset_is_flat_lowercase_uvi_everywhere() {
        let asset = Bitmap::from_png(include_bytes!("../assets/uvi-icon-sage-64.png"))
            .expect("asset icon ung dung phai decode duoc");
        let pixels = asset.rgba();
        assert_eq!(asset.size(), (64, 64));
        let rgb = |x: usize, y: usize| {
            let index = (y * 64 + x) * 4;
            [pixels[index], pixels[index + 1], pixels[index + 2]]
        };
        for (x, y) in [(12, 24), (12, 40), (52, 24), (52, 40), (32, 8), (32, 56)] {
            assert_eq!(
                rgb(x, y),
                [195, 216, 197],
                "nền 64px tại ({x},{y}) phải là Sage phẳng #c3d8c5"
            );
        }
        let mut orange_groups = 0_u32;
        let mut previous_orange_row = None;
        for y in 0..64_usize {
            let orange = (0..64_usize).any(|x| {
                let [r, g, b] = rgb(x, y);
                r > 180 && r.saturating_sub(g) > 45 && b < 150
            });
            if orange && previous_orange_row != Some(y.wrapping_sub(1)) {
                orange_groups += 1;
            }
            if orange {
                previous_orange_row = Some(y);
            }
        }
        assert_eq!(
            orange_groups, 2,
            "chữ i thường phải có chấm cam tách khỏi thân ở 64 px"
        );

        let options = window_options();
        assert!(
            options.icon.is_none(),
            "Options::icon phai de trong de icon cua so lay tu resource cua uvi.exe"
        );
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-icon-d30-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let app = SettingsApp::new(test_host(dir.join("config.toml")));
        assert_eq!(
            app.title_icon.as_ref(),
            Some(&asset),
            "icon titlebar phải dùng cùng asset mới"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 header removes the Settings gear icon while keeping the appearance button.
    /// VI: Header D24 bỏ icon bánh răng Cài đặt nhưng vẫn giữ nút giao diện.
    #[test]
    fn d24_header_removes_settings_gear_and_keeps_theme_button() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-no-gear-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        app.cfg.ui.theme = ThemeMode::Light;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);
        let snapshot = target.snapshot();
        let mut non_background = 0_u32;
        for y in 40..66_usize {
            for x in 10..70_usize {
                if snapshot.pixels[y * snapshot.width as usize + x] & 0x00ff_ffff != 0x00c3_d8c5 {
                    non_background += 1;
                }
            }
        }
        assert_eq!(
            non_background, 0,
            "vung icon banh rang o goc tren trai phai trong; con {non_background} pixel khac nen"
        );
        let theme_tip = "Giao diện: Sáng (bấm để đổi)";
        assert!(
            ctx.accessibility()
                .nodes
                .iter()
                .any(|(_, node)| node.label() == Some(theme_tip)),
            "nut giao dien phai con o header"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 mode row is a Vietnamese/English segmented choice above Encoding; each click toggles through the host.
    /// VI: Hàng chế độ D24 là lựa chọn phân đoạn Tiếng Việt/Tiếng Anh trên Bảng mã; mỗi lần bấm đổi qua host.
    #[test]
    fn d24_mode_row_is_segmented_choice_above_encoding_and_toggles() {
        use std::cell::Cell;
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-mode-row-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let vn = Rc::new(Cell::new(true));
        let toggles = Rc::new(Cell::new(0_u32));
        let mut host = test_host(path);
        let vn_read = Rc::clone(&vn);
        host.mode_is_vn = Box::new(move || vn_read.get());
        let vn_write = Rc::clone(&vn);
        let toggles_write = Rc::clone(&toggles);
        host.toggle_mode = Box::new(move || {
            vn_write.set(!vn_write.get());
            toggles_write.set(toggles_write.get() + 1);
            vn_write.get()
        });
        let mut app = SettingsApp::new(host);
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.ui.language = Language::Vi;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let top_button = |ctx: &cpui::Context, label: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .filter_map(|(_, node)| {
                    (node.role() == accesskit::Role::Button && node.label() == Some(label))
                        .then_some(node.bounds())
                        .flatten()
                        .map(|bounds| bounds.y0)
                })
                .fold(f64::INFINITY, f64::min)
        };
        let mode_top = top_button(&ctx, "Tiếng Anh");
        let encoding_top = top_button(&ctx, "Unicode");
        assert!(
            mode_top < encoding_top,
            "hang che do phai nam tren Bang ma: mode={mode_top} encoding={encoding_top}"
        );
        assert!(
            !ctx.accessibility().nodes.iter().any(|(_, node)| {
                node.role() == accesskit::Role::Switch && node.label() == Some("Chế độ gõ")
            }),
            "che do go khong con la cong tac gat V/E"
        );
        let find_mode_button = |ctx: &cpui::Context, label: &str| {
            let encoding_top = top_button(ctx, "Unicode");
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(id, node)| {
                    let in_mode_row = node.bounds().is_some_and(|bounds| bounds.y0 < encoding_top);
                    (node.role() == accesskit::Role::Button
                        && node.label() == Some(label)
                        && in_mode_row)
                        .then_some(*id)
                })
                .unwrap_or_else(|| panic!("khong thay nut lua chon {label:?}"))
        };
        let click = |ctx: &mut cpui::Context, target_node| {
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node,
                data: None,
            };
            assert!(ctx.accessibility_action(request));
        };

        let english = find_mode_button(&ctx, "Tiếng Anh");
        let bounds = ctx
            .accessibility()
            .nodes
            .iter()
            .find(|(id, _)| *id == english)
            .and_then(|(_, node)| node.bounds())
            .expect("nut Tieng Anh co bounds");
        assert!(
            bounds.x0 >= 0.0
                && bounds.x1 <= f64::from(WINDOW_WIDTH)
                && bounds.y0 >= 0.0
                && bounds.y1 <= f64::from(WINDOW_HEIGHT),
            "nut Tieng Anh phai nam trong cua so: {bounds:?}"
        );
        click(&mut ctx, english);
        ctx.frame(&mut target, &mut app);
        assert!(!vn.get(), "chon Tieng Anh phai chuyen sang E");
        assert_eq!(toggles.get(), 1);

        let vietnamese = find_mode_button(&ctx, "Tiếng Việt");
        click(&mut ctx, vietnamese);
        ctx.frame(&mut target, &mut app);
        assert!(vn.get(), "chon Tieng Viet phai chuyen sang V");
        assert_eq!(toggles.get(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: The two "Tone marks" pills carry a tooltip showing the old/new style example; the
    /// EN: descriptions follow the interface language and clicking still changes the choice.
    /// VI: Hai nút "Đặt dấu" có tooltip ví dụ kiểu mới/cũ; mô tả theo ngôn ngữ giao diện và
    /// VI: bấm vẫn đổi lựa chọn bình thường.
    #[test]
    fn i1_tone_choice_pills_have_tooltips_in_both_languages() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-tone-tips-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.ui.language = Language::Vi;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());

        let description = |ctx: &cpui::Context, label: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(_, node)| {
                    (node.role() == accesskit::Role::Button && node.label() == Some(label))
                        .then_some(node.description())
                        .flatten()
                })
                .unwrap_or_else(|| panic!("khong thay nut {label:?}"))
                .to_owned()
        };

        ctx.frame(&mut target, &mut app);
        assert_eq!(description(&ctx, "Kiểu mới"), "Kiểu mới: hoà thuý");
        assert_eq!(description(&ctx, "Kiểu cũ"), "Kiểu cũ: hòa thúy");

        app.cfg.ui.language = Language::En;
        ctx.frame(&mut target, &mut app);
        assert_eq!(description(&ctx, "New style"), "New style: hoà thuý");
        assert_eq!(description(&ctx, "Old style"), "Old style: hòa thúy");

        let old_style = ctx
            .accessibility()
            .nodes
            .iter()
            .find_map(|(id, node)| {
                (node.role() == accesskit::Role::Button && node.label() == Some("Old style"))
                    .then_some(*id)
            })
            .expect("nut Old style");
        let request = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: old_style,
            data: None,
        };
        assert!(ctx.accessibility_action(request));
        ctx.frame(&mut target, &mut app);
        assert!(
            !app.cfg.input.modern_ortho,
            "bam Old style phai chon kieu cu"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: Reset is plain "Reset" text only after a row differs from default; it sits right after that row's label word, controls stay right-aligned.
    /// VI: Reset là chữ "Reset" trơn chỉ hiện khi hàng khác mặc định; nó nằm ngay sau từ của nhãn hàng đó, điều khiển vẫn căn phải.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn d24_reset_words_show_only_after_default_changes_and_follow_labels() {
        use cpui::{Font, FontWeight};
        use std::cell::Cell;
        use std::rc::Rc;

        struct LabelProbe {
            label: &'static str,
            width: f32,
        }
        impl App for LabelProbe {
            fn ui(&mut self, ui: &mut Ui<'_>) {
                self.width = ui
                    .font_system()
                    .measure(Font::ui(13.0).weight(FontWeight::SEMIBOLD), self.label);
            }
        }
        let label_width = |label: &'static str| {
            let mut probe = LabelProbe { label, width: 0.0 };
            let mut target = cpui::Offscreen::new(520.0, 60.0, 1.0).expect("tao offscreen");
            let mut ctx = cpui::Context::new(theme::light());
            ctx.frame(&mut target, &mut probe);
            ctx.frame(&mut target, &mut probe);
            probe.width
        };

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-reset-after-label-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let autostart = Rc::new(Cell::new(false));
        let mut host = test_host(path);
        let autostart_read = Rc::clone(&autostart);
        host.autostart_is_enabled = Box::new(move || autostart_read.get());
        let autostart_write = Rc::clone(&autostart);
        host.set_autostart = Box::new(move |value| {
            autostart_write.set(value);
            true
        });
        let mut app = SettingsApp::new(host);
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.ui.language = Language::Vi;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);
        assert!(
            ctx.accessibility().nodes.iter().all(|(_, node)| {
                !(node.role() == accesskit::Role::Button && node.label() == Some("Reset"))
            }),
            "mac dinh khong duoc hien chu Reset"
        );

        autostart.set(true);
        app.cfg.input.code_table = CodeTable::UnicodeCompound;
        app.cfg.input.modern_ortho = false;
        app.cfg.hotkey.alt = true;
        app.cfg.ui.default_mode = DefaultMode::E;
        app.cfg.features.beep_on_switch = true;
        app.cfg.features.debug_log = true;
        ctx.frame(&mut target, &mut app);

        let tree = ctx.accessibility();
        let mut resets: Vec<_> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| {
                (node.role() == accesskit::Role::Button && node.label() == Some("Reset"))
                    .then_some(node.bounds())
                    .flatten()
            })
            .collect();
        resets.sort_by(|a, b| a.y0.total_cmp(&b.y0));
        assert_eq!(
            resets.len(),
            7,
            "ca 7 hang khac mac dinh phai hien chu Reset"
        );
        let labels = [
            "Bảng mã",
            "Đặt dấu",
            "Tổ hợp chuyển V/E",
            "Chế độ mặc định khi khởi động",
            "Bíp khi chuyển V/E",
            "Khởi động cùng Windows",
            "Ghi log gỡ lỗi",
        ];
        let row_left = 33.0_f64;
        for (bounds, label) in resets.iter().zip(labels) {
            let width = label_width(label);
            let expected = row_left + f64::from(width) + f64::from(LABEL_RESET_GAP);
            assert!(
                (bounds.x0 - expected).abs() < 1.0,
                "nut reset cua {label:?} phai nam ngay sau tu nhan: x0={} expected={expected} label_width={width}",
                bounds.x0
            );
            assert!(bounds.x1 > bounds.x0, "nut Reset co bounds: {bounds:?}");
        }
        let min_x0 = resets
            .iter()
            .map(|bounds| bounds.x0)
            .fold(f64::INFINITY, f64::min);
        let max_x0 = resets
            .iter()
            .map(|bounds| bounds.x0)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            max_x0 - min_x0 > 80.0,
            "nut reset phai chay theo do dai tung nhan, khong cung mot cot: {min_x0}..{max_x0}"
        );
        let reset_right = resets
            .iter()
            .map(|bounds| bounds.x1)
            .fold(0.0_f64, f64::max);
        let controls = [
            (accesskit::Role::Button, "Tiếng Anh"),
            (accesskit::Role::Button, "Unicode"),
            (accesskit::Role::Button, "Kiểu mới"),
            (accesskit::Role::ComboBox, "Tổ hợp chuyển V/E"),
            (accesskit::Role::ComboBox, "Chế độ mặc định khi khởi động"),
            (accesskit::Role::Switch, "Bíp khi chuyển V/E"),
            (accesskit::Role::Switch, "Khởi động cùng Windows"),
            (accesskit::Role::Switch, "Ghi log gỡ lỗi"),
            (accesskit::Role::Button, "Mở"),
        ];
        for (role, label) in controls {
            let bounds = tree
                .nodes
                .iter()
                .find_map(|(_, node)| {
                    (node.role() == role && node.label() == Some(label))
                        .then_some(node.bounds())
                        .flatten()
                })
                .unwrap_or_else(|| panic!("khong thay control {label:?}"));
            assert!(
                bounds.x0 > reset_right,
                "control {label:?} phai nam ben phai nut reset (x1={reset_right}): {bounds:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: Hovering the Reset word changes its text color while the area behind it stays the surface color (no button background).
    /// VI: Hover chữ Reset đổi màu chữ nhưng vùng sau chữ vẫn là màu surface (không có nền nút).
    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn d24_reset_text_hover_changes_color_without_button_background() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-reset-hover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.features.debug_log = true;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut palette = theme::light();
        palette.motion = 0.0;
        let mut ctx = cpui::Context::new(palette);
        ctx.frame(&mut target, &mut app);

        let reset = ctx
            .accessibility()
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.role() == accesskit::Role::Button && node.label() == Some("Reset"))
                    .then_some(node.bounds())
                    .flatten()
            })
            .expect("hang debug khac mac dinh phai co chu Reset");
        let (x0, x1) = (reset.x0.floor() as usize, reset.x1.ceil() as usize);
        let (y0, y1) = (reset.y0.floor() as usize, reset.y1.ceil() as usize);
        let width = 600_usize;
        let surface = 0x00d6_e2d3_u32;
        let mid_y = usize::midpoint(y0, y1);
        let pixel = |pixels: &[u32], x: usize, y: usize| pixels[y * width + x] & 0x00ff_ffff;
        let ink = |pixels: &[u32]| -> f64 {
            (y0..y1)
                .flat_map(|y| (x0..x1).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let p = pixel(pixels, x, y);
                    let r = (p >> 16) & 0xff;
                    f64::from(214_u32.saturating_sub(r))
                })
                .sum()
        };
        let rest_ink = ink(&target.snapshot().pixels);
        assert_eq!(pixel(&target.snapshot().pixels, x0 + 1, mid_y), surface);

        let (cx, cy) = (
            f64::midpoint(reset.x0, reset.x1),
            f64::midpoint(reset.y0, reset.y1),
        );
        ctx.input.pointer = Some((cx as f32, cy as f32));
        ctx.frame(&mut target, &mut app);
        ctx.frame(&mut target, &mut app);
        let snap = target.snapshot();
        let hover_ink = ink(&snap.pixels);
        assert_eq!(
            pixel(&snap.pixels, x0 + 1, mid_y),
            surface,
            "hover khong duoc ve nen nut phia sau chu Reset"
        );
        assert_eq!(pixel(&snap.pixels, x1 - 2, mid_y), surface);
        assert!(
            hover_ink > rest_ink * 1.15,
            "hover phai doi mau chu Reset dam/khac hon: rest_ink={rest_ink} hover_ink={hover_ink}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: Double-clicking empty title-bar space must not maximize; dragging empty space still moves the window, but pressing Close must not.
    /// VI: Nhấp đúp vùng trống titlebar không được phóng to; kéo vùng trống vẫn di chuyển cửa sổ, còn bấm nút Đóng thì không được kéo cửa sổ.
    #[test]
    #[allow(clippy::cast_possible_truncation)]
    fn d24_title_bar_double_click_does_not_maximize_and_drag_still_moves_window() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-title-drag-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        app.cfg.ui.theme = ThemeMode::Light;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let mut double_click_requested = false;
        let mut maximize_requested = false;
        for _ in 0..2 {
            ctx.input.pointer = Some((300.0, 16.0));
            ctx.input.pressed = true;
            ctx.input.down = true;
            let out = ctx.frame(&mut target, &mut app);
            double_click_requested |= out.title_bar_double_click;
            maximize_requested |= out.window_maximized.is_some();
            ctx.input.pressed = false;
            ctx.input.released = true;
            ctx.input.down = false;
            let out = ctx.frame(&mut target, &mut app);
            double_click_requested |= out.title_bar_double_click;
            maximize_requested |= out.window_maximized.is_some();
            ctx.input.released = false;
        }
        assert!(
            !double_click_requested,
            "nhap dup vung trong titlebar khong duoc yeu cau maximize"
        );
        assert!(!maximize_requested, "khong duoc doi trang thai maximize");

        ctx.input.pointer = Some((300.0, 16.0));
        ctx.input.pressed = true;
        ctx.input.down = true;
        let press = ctx.frame(&mut target, &mut app);
        assert!(
            !press.drag_window,
            "moi nhan chu chua keo thi chua di chuyen"
        );
        ctx.input.pressed = false;
        ctx.input.pointer = Some((320.0, 16.0));
        let dragged = ctx.frame(&mut target, &mut app);
        assert!(
            dragged.drag_window,
            "keo vung trong titlebar phai yeu cau di chuyen cua so"
        );
        ctx.input.pointer = Some((320.0, 16.0));
        ctx.input.down = false;
        ctx.input.released = true;
        let _ = ctx.frame(&mut target, &mut app);
        ctx.input.released = false;

        let close = ctx
            .accessibility()
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.role() == accesskit::Role::Button && node.label() == Some("Đóng"))
                    .then_some(node.bounds())
                    .flatten()
            })
            .expect("nut Dong co bounds");
        let (cx, cy) = (
            f64::midpoint(close.x0, close.x1),
            f64::midpoint(close.y0, close.y1),
        );
        ctx.input.pointer = Some((cx as f32, cy as f32));
        ctx.input.pressed = true;
        ctx.input.down = true;
        let _ = ctx.frame(&mut target, &mut app);
        ctx.input.pressed = false;
        ctx.input.pointer = Some(((cx - 40.0) as f32, cy as f32));
        let from_button = ctx.frame(&mut target, &mut app);
        assert!(
            !from_button.drag_window,
            "giu nut Dong va keo khong duoc bat dau keo cua so"
        );
        ctx.input.down = false;
        ctx.input.released = true;
        let _ = ctx.frame(&mut target, &mut app);
        ctx.input.released = false;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 default startup mode is a combobox; opening it and choosing English persists E.
    /// VI: Chế độ mặc định D24 là combobox; mở ra và chọn Tiếng Anh lưu E.
    #[test]
    fn d24_default_mode_row_is_combobox_and_changes() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-default-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path.clone()));
        app.cfg.ui.theme = ThemeMode::Light;
        assert_eq!(app.cfg.ui.default_mode, DefaultMode::V);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let find = |ctx: &cpui::Context, role: accesskit::Role, label: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(id, node)| {
                    (node.role() == role && node.label() == Some(label)).then_some(*id)
                })
                .unwrap_or_else(|| panic!("khong thay node {label:?}"))
        };
        let combo = find(
            &ctx,
            accesskit::Role::ComboBox,
            "Chế độ mặc định khi khởi động",
        );
        let bounds = ctx
            .accessibility()
            .nodes
            .iter()
            .find(|(id, _)| *id == combo)
            .and_then(|(_, node)| node.bounds())
            .expect("combobox che do mac dinh co bounds");
        assert!(
            bounds.y0 >= 0.0 && bounds.y1 <= f64::from(WINDOW_HEIGHT),
            "combobox che do mac dinh phai nam trong cua so: {bounds:?}"
        );
        let click = |ctx: &mut cpui::Context, target_node| {
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node,
                data: None,
            };
            assert!(ctx.accessibility_action(request));
        };
        click(&mut ctx, combo);
        ctx.frame(&mut target, &mut app);
        let english = find(&ctx, accesskit::Role::ListBoxOption, "Tiếng Anh (E)");
        click(&mut ctx, english);
        ctx.frame(&mut target, &mut app);
        assert_eq!(app.cfg.ui.default_mode, DefaultMode::E);
        assert_eq!(Config::load(&path).ui.default_mode, DefaultMode::E);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 language combo is a small select (globe icon outside); its menu is no wider than the
    /// EN: select and switches the interface language.
    /// VI: Combo ngôn ngữ D24 là select cỡ nhỏ (icon quả địa cầu nằm ngoài); menu không rộng hơn
    /// VI: select và đổi ngôn ngữ giao diện.
    #[test]
    fn d24_language_select_menu_switches_language() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-lang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.ui.language = Language::Vi;
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);

        let find = |ctx: &cpui::Context, role: accesskit::Role, label: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(id, node)| {
                    (node.role() == role && node.label() == Some(label)).then_some(*id)
                })
                .unwrap_or_else(|| panic!("khong thay node {label:?}"))
        };
        let bounds = |ctx: &cpui::Context, id| {
            ctx.accessibility()
                .nodes
                .iter()
                .find(|(node_id, _)| *node_id == id)
                .and_then(|(_, node)| node.bounds())
                .unwrap_or_else(|| panic!("node khong co bounds"))
        };
        let click = |ctx: &mut cpui::Context, target_node| {
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node,
                data: None,
            };
            assert!(ctx.accessibility_action(request));
        };

        let combo = find(&ctx, accesskit::Role::ComboBox, "Ngôn ngữ giao diện");
        let combo_bounds = bounds(&ctx, combo);
        assert!(
            combo_bounds.x1 - combo_bounds.x0 <= 120.0,
            "combo ngon ngu phai gon (<=120 px): {combo_bounds:?}"
        );
        click(&mut ctx, combo);
        ctx.frame(&mut target, &mut app);
        let english = find(&ctx, accesskit::Role::ListBoxOption, "English");
        let option_bounds = bounds(&ctx, english);
        assert!(
            option_bounds.x1 - option_bounds.x0 <= combo_bounds.x1 - combo_bounds.x0,
            "menu ngon ngu khong duoc rong hon combo: option={option_bounds:?} combo={combo_bounds:?}"
        );
        click(&mut ctx, english);
        ctx.frame(&mut target, &mut app);
        assert_eq!(app.cfg.ui.language, Language::En);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D24 fixes text scale at 1.0 so Windows' 130% text setting cannot push any control or footer out of the fixed window.
    /// VI: D24 cố định cỡ chữ 1.0 để thiết lập cỡ chữ 130% của Windows không đẩy control hay footer ra khỏi cửa sổ cố định.
    #[test]
    fn d24_fixed_text_scale_keeps_footer_within_window_at_system_130_percent() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-text-scale-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path));
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.features.debug_log = true;

        let options = window_options();
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.75).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.set_system_text_scale(1.3);
        ctx.set_text_scale(options.text_scale);
        for (lang, labels) in [
            (
                Language::Vi,
                [
                    "Tiếng Anh",
                    "Unicode",
                    "Kiểu mới",
                    "Tổ hợp chuyển V/E",
                    "Chế độ mặc định khi khởi động",
                    "Bíp khi chuyển V/E",
                    "Khởi động cùng Windows",
                    "Ghi log gỡ lỗi",
                    "Reset",
                    "Mở",
                    "Xoá log",
                    "Khôi phục mặc định",
                    "Kiểm tra cập nhật",
                ],
            ),
            (
                Language::En,
                [
                    "Vietnamese",
                    "Unicode",
                    "New style",
                    "Mode switch hotkey",
                    "Default startup mode",
                    "Beep on switch",
                    "Start with Windows",
                    "Debug log",
                    "Reset",
                    "Open",
                    "Delete logs",
                    "Reset to defaults",
                    "Check for updates",
                ],
            ),
        ] {
            app.cfg.ui.language = lang;
            ctx.frame(&mut target, &mut app);
            let tree = ctx.accessibility();
            for label in labels {
                let bounds = tree
                    .nodes
                    .iter()
                    .find_map(|(_, node)| {
                        (node.label() == Some(label))
                            .then_some(node.bounds())
                            .flatten()
                    })
                    .unwrap_or_else(|| panic!("thieu nut {label}"));
                assert!(
                    bounds.x0 >= 0.0
                        && bounds.x1 <= 600.0
                        && bounds.y0 >= 0.0
                        && bounds.y1 <= f64::from(WINDOW_HEIGHT),
                    "{label} phai nam trong cua so 600x499: {bounds:?}"
                );
            }
        }
        assert_eq!(options.text_scale, cpui::TextScale::Fixed(1.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D28 — opening the hotkey/default selectors keeps the neutral outline colour of the
    /// EN: language button; selected modifier chips keep their solid orange background.
    /// VI: D28 — mở Select hotkey/chế độ mặc định vẫn giữ viền trung tính như nút ngôn ngữ;
    /// VI: chip modifier đang chọn vẫn giữ nền cam đặc.
    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn d28_open_selects_use_neutral_border_and_chips_stay_orange() {
        let light = theme::light();
        let quiet = quiet_select_theme(&light);
        assert_eq!(quiet.accent, light.border_strong);
        assert_eq!(quiet.ring, light.ring, "focus ring bàn phím vẫn màu cam");

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-d28-select-border-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let mut app = SettingsApp::new(test_host(dir.join("config.toml")));
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.ui.language = Language::En;
        let mut palette = light;
        palette.motion = 0.0;
        let mut ctx = cpui::Context::new(palette);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        ctx.frame(&mut target, &mut app);

        let find_id = |ctx: &cpui::Context, role: accesskit::Role, label: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(id, node)| {
                    (node.role() == role && node.label() == Some(label)).then_some(*id)
                })
                .unwrap_or_else(|| panic!("khong thay {label:?}"))
        };
        let bounds_of = |ctx: &cpui::Context, role: accesskit::Role, label: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(_, node)| {
                    (node.role() == role && node.label() == Some(label))
                        .then_some(node.bounds())
                        .flatten()
                })
                .unwrap_or_else(|| panic!("khong co bounds {label:?}"))
        };
        let click = |ctx: &mut cpui::Context, target_node| {
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node,
                data: None,
            };
            assert!(ctx.accessibility_action(request));
        };
        let orange_in = |pixels: &[u32], rect: accesskit::Rect| -> usize {
            let width = 600_usize;
            (rect.y0.floor() as usize..rect.y1.ceil() as usize)
                .flat_map(|y| {
                    (rect.x0.floor() as usize..rect.x1.ceil() as usize).map(move |x| (x, y))
                })
                .filter(|&(x, y)| {
                    let p = pixels[y * width + x] & 0x00ff_ffff;
                    let red = (p >> 16) & 0xff;
                    let green = (p >> 8) & 0xff;
                    let blue = p & 0xff;
                    red > 200 && red > green + 60 && green < 175 && blue < 150
                })
                .count()
        };

        let snapshot = target.snapshot();
        for label in ["Ctrl", "Shift"] {
            let rect = bounds_of(&ctx, accesskit::Role::Button, label);
            assert!(
                orange_in(&snapshot.pixels, rect) > 20,
                "chip {label} dang chon phai con nen cam"
            );
        }
        for label in ["Alt", "Win"] {
            let rect = bounds_of(&ctx, accesskit::Role::Button, label);
            assert_eq!(
                orange_in(&snapshot.pixels, rect),
                0,
                "chip {label} dang tat khong duoc co nen cam"
            );
        }

        for label in ["Mode switch hotkey", "Default startup mode"] {
            let combo = find_id(&ctx, accesskit::Role::ComboBox, label);
            click(&mut ctx, combo);
            ctx.frame(&mut target, &mut app);
            let rect = bounds_of(&ctx, accesskit::Role::ComboBox, label);
            let snapshot = target.snapshot();
            assert_eq!(
                orange_in(&snapshot.pixels, rect),
                0,
                "{label} dang mo khong duoc co vien cam"
            );
            for chip_label in ["Ctrl", "Shift"] {
                let rect = bounds_of(&ctx, accesskit::Role::Button, chip_label);
                assert!(
                    orange_in(&snapshot.pixels, rect) > 20,
                    "{label} dang mo: chip {chip_label} van phai co nen cam"
                );
            }
            click(&mut ctx, combo);
            ctx.frame(&mut target, &mut app);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D28 — vk=0 shows an empty trigger and an empty first menu row (no dash, no text), and
    /// EN: choosing Space then that blank row still restores modifier-only mode.
    /// VI: D28 — vk=0 hiện nút trống và dòng đầu danh sách trống (không gạch, không chữ); chọn
    /// VI: Space rồi chọn lại dòng trống vẫn trả về chế độ chỉ modifier.
    #[test]
    fn d28_hotkey_blank_trigger_and_first_row_are_empty_but_selectable() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-d28-blank-hotkey-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let mut app = SettingsApp::new(test_host(path.clone()));
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.ui.language = Language::En;
        let mut palette = theme::light();
        palette.motion = 0.0;
        let mut ctx = cpui::Context::new(palette);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        ctx.frame(&mut target, &mut app);

        let find_id = |ctx: &cpui::Context, role: accesskit::Role, label: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(id, node)| {
                    (node.role() == role && node.label() == Some(label)).then_some(*id)
                })
                .unwrap_or_else(|| panic!("khong thay {label:?}"))
        };
        let click = |ctx: &mut cpui::Context, target_node| {
            let request = accesskit::ActionRequest {
                action: accesskit::Action::Click,
                target_tree: accesskit::TreeId::ROOT,
                target_node,
                data: None,
            };
            assert!(ctx.accessibility_action(request));
        };
        let first_option = |ctx: &cpui::Context| {
            let tree = ctx.accessibility();
            let mut rows: Vec<_> = tree
                .nodes
                .iter()
                .filter_map(|(id, node)| {
                    (node.role() == accesskit::Role::ListBoxOption).then_some((
                        *id,
                        node.bounds()?,
                        node.label().map(str::to_owned),
                    ))
                })
                .collect();
            rows.sort_by(|a, b| a.1.y0.total_cmp(&b.1.y0));
            rows
        };

        let combo = find_id(&ctx, accesskit::Role::ComboBox, "Mode switch hotkey");
        click(&mut ctx, combo);
        ctx.frame(&mut target, &mut app);
        let rows = first_option(&ctx);
        let (_first_id, _, first_label) = rows.first().expect("danh sach co dong dau");
        assert!(
            matches!(first_label.as_deref(), Some("") | None),
            "dong dau phai trong: {first_label:?}"
        );
        assert!(
            rows.iter()
                .all(|(_, _, label)| label.as_deref() != Some("—")),
            "khong con gach ngang trong danh sach phim"
        );
        assert!(
            rows.iter()
                .any(|(_, _, label)| label.as_deref() == Some("Space"))
        );

        let space = find_id(&ctx, accesskit::Role::ListBoxOption, "Space");
        click(&mut ctx, space);
        ctx.frame(&mut target, &mut app);
        assert_eq!(app.cfg.hotkey.vk, 0x20);
        assert_eq!(app.key_vk, 0x20);

        let combo = find_id(&ctx, accesskit::Role::ComboBox, "Mode switch hotkey");
        click(&mut ctx, combo);
        ctx.frame(&mut target, &mut app);
        let rows = first_option(&ctx);
        let first = rows.first().expect("danh sach co dong dau");
        click(&mut ctx, first.0);
        ctx.frame(&mut target, &mut app);
        assert_eq!(app.cfg.hotkey.vk, 0);
        assert_eq!(app.key_vk, 0);
        assert_eq!(Config::load(&path).hotkey.vk, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D28 status cases: name, autostart/admin error/admin notice flags, save error, message.
    /// VI: Các ca trạng thái D28: tên, cờ lỗi autostart/admin/thông báo admin, lỗi lưu, thông điệp.
    type StatusCase = (
        &'static str,
        bool,
        bool,
        bool,
        Option<&'static str>,
        &'static str,
    );

    /// EN: D28/D32 — normal footer keeps 13 px nominal padding (14 px measured), and every
    /// EN: error/notice uses the shared status slot beside the language combo without moving it.
    /// VI: D28/D32 — đáy footer lúc thường giữ padding danh nghĩa 13 px (đo được 14 px), và mọi
    /// VI: lỗi/thông báo dùng ô trạng thái chung cạnh combo ngôn ngữ mà không đẩy footer xuống.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn d28_compact_footer_keeps_bottom_padding_with_status_line() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-d28-footer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let mut app = SettingsApp::new(test_host(dir.join("config.toml")));
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.ui.language = Language::En;
        let mut palette = theme::light();
        palette.motion = 0.0;
        let mut ctx = cpui::Context::new(palette);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        ctx.frame(&mut target, &mut app);

        let bounds = |ctx: &cpui::Context, label: &str| {
            ctx.accessibility()
                .nodes
                .iter()
                .find_map(|(_, node)| {
                    (node.label() == Some(label))
                        .then_some(node.bounds())
                        .flatten()
                })
                .unwrap_or_else(|| panic!("khong thay {label:?}"))
        };
        let base = bounds(&ctx, "Reset to defaults");
        let bottom_gap = f64::from(WINDOW_HEIGHT) - base.y1;
        assert!(
            (13.0..=15.0).contains(&bottom_gap),
            "footer phai co padding day 13 px: gap={bottom_gap} reset={base:?}"
        );
        assert!(base.y0 >= 0.0 && base.y1 <= f64::from(WINDOW_HEIGHT));

        let cases: [StatusCase; 5] = [
            (
                "autostart",
                true,
                false,
                false,
                None,
                "Could not change Start with Windows — see log",
            ),
            (
                "admin_error",
                false,
                true,
                false,
                None,
                "Could not change administrator mode — see log",
            ),
            (
                "admin_notice",
                false,
                false,
                true,
                None,
                "Administrator mode is off — quit and reopen uvi",
            ),
            (
                "save_error",
                false,
                false,
                false,
                Some("Could not write config.toml: disk full"),
                "Could not write config.toml: disk full",
            ),
            (
                "all_flags",
                true,
                true,
                true,
                None,
                "Could not change administrator mode — see log",
            ),
        ];
        for (name, autostart_error, admin_error, admin_notice, save_error, message) in cases {
            app.autostart_error = autostart_error;
            app.admin_error = admin_error;
            app.admin_notice = admin_notice;
            app.save_error = save_error.map(str::to_owned);
            ctx.frame(&mut target, &mut app);
            let footer = bounds(&ctx, "Reset to defaults");
            assert_eq!(
                footer.y0, base.y0,
                "{name}: footer khong duoc dich len tren"
            );
            assert_eq!(footer.y1, base.y1, "{name}: footer khong duoc dich xuong");
            let status = bounds(&ctx, message);
            let language = bounds(&ctx, "Interface language");
            assert!(
                status.y0 >= language.y0 && status.y1 <= language.y1,
                "{name}: thong bao phai nam trong dong ngon ngu: status={status:?} language={language:?}"
            );
            assert!(
                footer.y1 < f64::from(WINDOW_HEIGHT),
                "{name}: footer phai nam trong cua so 600x499: {footer:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: D32 — the debug warning row still leaves at least 7 px below the footer in both languages at 175% DPI.
    /// VI: D32 — dòng cảnh báo debug vẫn để ít nhất 7 px dưới footer ở cả hai ngôn ngữ tại DPI 175%.
    #[test]
    fn d32_debug_warning_keeps_footer_bottom_padding() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-d32-debug-footer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let mut app = SettingsApp::new(test_host(dir.join("config.toml")));
        app.cfg.ui.theme = ThemeMode::Light;
        app.cfg.features.debug_log = true;
        let options = window_options();
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.75).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.set_system_text_scale(1.3);
        ctx.set_text_scale(options.text_scale);
        for (lang, reset_label) in [
            (Language::Vi, "Khôi phục mặc định"),
            (Language::En, "Reset to defaults"),
        ] {
            app.cfg.ui.language = lang;
            ctx.frame(&mut target, &mut app);
            let reset = ctx
                .accessibility()
                .nodes
                .iter()
                .find_map(|(_, node)| {
                    (node.label() == Some(reset_label))
                        .then_some(node.bounds())
                        .flatten()
                })
                .unwrap_or_else(|| panic!("khong thay {reset_label:?}"));
            let gap = f64::from(WINDOW_HEIGHT) - reset.y1;
            assert!(
                (6.0..=8.0).contains(&gap),
                "{lang:?}: cảnh báo debug phải còn 7 px dưới footer: gap={gap} reset={reset:?}"
            );
            assert!(reset.y0 >= 0.0 && reset.y1 < f64::from(WINDOW_HEIGHT));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: B1 — Settings save keeps an external field change and unknown TOML keys while applying
    /// EN: the draft change; after saving, the new baseline lets a second external change survive.
    /// VI: B1 — lưu từ Settings giữ thay đổi field bên ngoài và key TOML lạ trong khi áp dụng thay
    /// VI: đổi bản nháp; sau khi lưu, baseline mới để thay đổi ngoài lần hai tiếp tục được giữ.
    #[test]
    fn b1_settings_save_merges_external_edits_and_preserves_unknown_keys() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-b1-merge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let initial = r#"
version = 1
future_root = "keep-root"

[input]
code_table = "unicode"
modern_ortho = true
future_input = 3

[features]
beep_on_switch = false
debug_log = false
run_as_admin = false
future_features = "keep-features"

[hotkey]
ctrl = true
shift = true
alt = false
win = false
vk = 0

[ui]
icon_style = "auto"
language = "vi"
theme = "system"
default_mode = "v"
future_ui = 7

[plugin]
enabled = true
"#;
        std::fs::write(&path, initial).expect("ghi config ban dau");
        let mut app = SettingsApp::new(test_host(path.clone()));
        app.cfg.ui.theme = ThemeMode::Dark;

        let external = initial.replace("beep_on_switch = false", "beep_on_switch = true");
        std::fs::write(&path, external).expect("sua file ben ngoai");
        app.save();
        assert!(app.save_error.is_none(), "{:?}", app.save_error);

        let mut expected = Config::read(&path).expect("doc sau merge");
        expected.features.beep_on_switch = true;
        expected.ui.theme = ThemeMode::Dark;
        assert_eq!(app.cfg, expected);
        assert_eq!(app.baseline, expected);
        assert_eq!(Config::read(&path).expect("doc file"), expected);
        let text = std::fs::read_to_string(&path).expect("doc text");
        assert!(text.contains("future_root = \"keep-root\""), "{text}");
        assert!(text.contains("future_input = 3"), "{text}");
        assert!(
            text.contains("future_features = \"keep-features\""),
            "{text}"
        );
        assert!(text.contains("future_ui = 7"), "{text}");
        assert!(text.contains("[plugin]"), "{text}");

        let second_external = text.replace("alt = false", "alt = true");
        std::fs::write(&path, &second_external).expect("sua file lan hai");
        app.save();
        assert!(app.save_error.is_none(), "{:?}", app.save_error);
        expected.hotkey.alt = true;
        assert_eq!(app.cfg, expected);
        assert_eq!(app.baseline, expected);
        assert_eq!(Config::read(&path).expect("doc lai"), expected);
        let text = std::fs::read_to_string(&path).expect("doc text lai");
        assert!(text.contains("future_root = \"keep-root\""), "{text}");
        assert!(text.contains("[plugin]"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: B1 — reload-on-change updates draft, baseline, key and snapshot; pending `save_error`
    /// EN: blocks it, and an invalid external file keeps the draft while logging once.
    /// VI: B1 — reload khi file đổi cập nhật bản nháp, baseline, phím và snapshot; `save_error` đang
    /// VI: có chặn nó, còn file ngoài hỏng giữ bản nháp và chỉ log một lần.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn b1_reload_if_changed_updates_draft_and_respects_save_error() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-b1-reload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        Config::default().save_atomic(&path).expect("ghi config");
        let logs = Rc::new(RefCell::new(Vec::<String>::new()));
        let logs_for_host = Rc::clone(&logs);
        let mut host = test_host(path.clone());
        host.log = Box::new(move |message| {
            logs_for_host.borrow_mut().push(message.to_owned());
        });
        let mut app = SettingsApp::new(host);
        app.cfg.features.debug_log = true;

        let mut disk = Config::read(&path).expect("doc config");
        disk.ui.theme = ThemeMode::Dark;
        disk.hotkey.vk = 0x56;
        disk.save_atomic(&path).expect("ghi thay doi hop le");
        let disk_bytes = std::fs::read(&path).expect("doc bytes");
        assert!(app.reload_if_changed(), "phai reload khi file doi");
        assert_eq!(app.cfg, disk);
        assert_eq!(app.baseline, disk);
        assert_eq!(app.key_vk, 0x56);
        assert_eq!(app.config_snapshot.as_deref(), Some(disk_bytes.as_slice()));
        assert!(!app.reload_if_changed(), "khong doi thi khong reload");

        let draft_before = app.cfg.clone();
        app.save_error = Some("save failed".to_owned());
        let mut second = disk.clone();
        second.features.beep_on_switch = true;
        second.save_atomic(&path).expect("ghi thay doi lan hai");
        let snapshot_before = app.config_snapshot.clone();
        assert!(!app.reload_if_changed(), "save_error phai chan reload");
        assert_eq!(app.cfg, draft_before, "khong duoc mat ban nhap");
        assert_eq!(app.baseline, disk);
        assert_eq!(app.config_snapshot, snapshot_before);

        app.save_error = None;
        assert!(app.reload_if_changed(), "het loi thi reload lai");
        assert_eq!(app.cfg, second);
        assert_eq!(app.baseline, second);

        let corrupt = "day khong phai toml {{{\n";
        std::fs::write(&path, corrupt).expect("ghi file hong ben ngoai");
        logs.borrow_mut().clear();
        assert!(!app.reload_if_changed(), "file hong khong thay ban nhap");
        assert_eq!(app.cfg, second, "giu ban nhap khi file hong");
        assert_eq!(app.baseline, second);
        assert_eq!(
            app.config_snapshot.as_deref(),
            Some(corrupt.as_bytes()),
            "snapshot phai nho bytes hong de khong log lap"
        );
        assert_eq!(
            logs.borrow().len(),
            1,
            "phai log mot lan: {:?}",
            logs.borrow()
        );
        assert!(logs.borrow()[0].contains("external config invalid"));
        assert!(
            !app.reload_if_changed(),
            "khong doi bytes thi khong log lai"
        );
        assert_eq!(logs.borrow().len(), 1);

        app.save();
        assert!(app.save_error.is_some(), "API save phai tu choi file hong");
        assert_eq!(std::fs::read_to_string(&path).expect("doc lai"), corrupt);
        assert!(
            logs.borrow()
                .iter()
                .any(|line| line.contains("cannot save config")),
            "{:?}",
            logs.borrow()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: B4 — global reset whose save fails must not call autostart or administrator side effects.
    /// VI: B4 — khôi phục mặc định khi lưu lỗi không được gọi side effect autostart hay quản trị viên.
    #[test]
    fn b4_reset_all_save_failure_skips_autostart_and_admin_side_effects() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("settings-b4-reset-error-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        let corrupt = "day khong phai toml {{{\n";
        std::fs::write(&path, corrupt).expect("ghi file hong");
        let calls = Rc::new(RefCell::new(Vec::<&'static str>::new()));
        let autostart_calls = Rc::clone(&calls);
        let admin_calls = Rc::clone(&calls);
        let mut host = test_host(path.clone());
        host.autostart_is_enabled = Box::new(|| true);
        host.set_autostart = Box::new(move |_| {
            autostart_calls.borrow_mut().push("set_autostart");
            true
        });
        host.apply_run_as_admin = Box::new(move |_| {
            admin_calls.borrow_mut().push("apply_run_as_admin");
            AdminModeOutcome::Applied
        });
        let mut app = SettingsApp::new(host);
        let mut target =
            cpui::Offscreen::new(WINDOW_WIDTH, WINDOW_HEIGHT, 1.0).expect("tao offscreen");
        let mut ctx = cpui::Context::new(theme::light());
        ctx.frame(&mut target, &mut app);
        let reset_all = ctx
            .accessibility()
            .nodes
            .iter()
            .find_map(|(id, node)| {
                (node.role() == accesskit::Role::Button
                    && node.label() == Some("Khôi phục mặc định"))
                .then_some(*id)
            })
            .expect("co nut Khoi phuc mac dinh");
        assert!(ctx.accessibility_action(accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: reset_all,
            data: None,
        }));
        ctx.frame(&mut target, &mut app);
        assert!(
            app.save_error.is_some(),
            "reset phai that bai khi file config hong"
        );
        assert!(
            calls.borrow().is_empty(),
            "khong duoc goi side effect: {:?}",
            calls.borrow()
        );
        assert_eq!(std::fs::read_to_string(&path).expect("doc lai"), corrupt);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
