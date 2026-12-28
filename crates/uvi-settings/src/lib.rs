//! EN: `uvi-settings` — I1/I3 Settings window rendered by CPUI 0.4 inside the same `uvi.exe`.
//! EN: Lazy main-thread Phase 2 (hướng A): no CPUI object exists before the first open.
//! VI: `uvi-settings` — cửa sổ Settings I1/I3 vẽ bằng CPUI 0.4 trong cùng `uvi.exe`.
//! VI: Lazy main-thread Phase 2 (hướng A): chưa có đối tượng CPUI nào trước lần mở đầu tiên.

#![forbid(unsafe_code)]

mod theme;
mod ui;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

use cpui::Waker;
use uvi_config::Config;

/// EN: D25 — result of applying the persistent "Run as administrator" switch.
/// VI: D25 — kết quả áp dụng công tắc thường trực "Chạy dưới quyền Quản trị viên".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminModeOutcome {
    /// EN: Accepted; the process may be relaunching and this Settings window is closing.
    /// VI: Đã chấp nhận; tiến trình có thể đang khởi động lại và cửa sổ Settings này sắp đóng.
    Applied,
    /// EN: Refused or cancelled; the caller must revert the switch to its previous value.
    /// VI: Bị từ chối hoặc huỷ; bên gọi phải trả công tắc về giá trị trước đó.
    Rejected,
    /// EN: Preference saved in the new state but relaunch failed; the user must quit and reopen uvi.
    /// VI: Tùy chọn đã lưu trạng thái mới nhưng không khởi động lại được; người dùng phải thoát và mở lại uvi.
    RestartRequired,
}

/// EN: Manual update state shown by Settings; the host owns all network and file work.
/// VI: Trạng thái cập nhật thủ công hiển thị trong Settings; host đảm nhận mọi việc mạng và tệp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateView {
    Idle,
    Checking,
    UpToDate,
    Available { version: String },
    Downloading { version: String },
    Ready { version: String },
    Error(String),
}

/// EN: Host services supplied by `uvi-app` (path, version/build for About, log folder, logging).
/// VI: Dịch vụ host do `uvi-app` cung cấp (đường dẫn, version/build cho About, thư mục log, ghi log).
pub struct SettingsHost {
    /// EN: `config.toml` path beside `uvi.exe`; every changed control is saved atomically here.
    /// VI: Đường dẫn `config.toml` cạnh `uvi.exe`; mỗi control đổi được ghi atomic xuống đây.
    pub config_path: PathBuf,
    /// EN: Package version shown in the About line.
    /// VI: Phiên bản package hiện ở dòng About.
    pub version: &'static str,
    /// EN: D15 — reads the current runtime V/E mode (`true` = Vietnamese).
    /// VI: D15 — đọc chế độ V/E đang chạy (`true` = Tiếng Việt).
    pub mode_is_vn: Box<dyn Fn() -> bool>,
    /// EN: D15 — toggles V/E through the same path as hotkey/tray; returns the new VN mode.
    /// VI: D15 — đổi V/E qua cùng đường với hotkey/tray; trả chế độ VN mới.
    pub toggle_mode: Box<dyn FnMut() -> bool>,
    /// EN: Called once after the CPUI event loop starts; the host releases winit raw input here.
    /// VI: Gọi một lần sau khi vòng sự kiện CPUI bắt đầu; host gỡ raw input của winit tại đây.
    pub on_loop_started: Box<dyn FnMut()>,
    /// EN: Opens the log folder (Win32 `ShellExecute` lives in `uvi-app`).
    /// VI: Mở thư mục log (`ShellExecute` Win32 nằm ở `uvi-app`).
    pub open_logs: Box<dyn FnMut()>,
    /// EN: Deletes uvi-owned log files; returns the count or an error message.
    /// VI: Xoá các file log do uvi sở hữu; trả số file đã xoá hoặc thông báo lỗi.
    pub clear_logs: Box<dyn FnMut() -> Result<usize, String>>,
    /// EN: Reads whether this executable is registered in the current user's Windows Run key.
    /// VI: Đọc việc executable này đã được ghi trong khoá Run của người dùng Windows hay chưa.
    pub autostart_is_enabled: Box<dyn Fn() -> bool>,
    /// EN: Sets the current user's autostart state; returns false when the registry write fails.
    /// VI: Bật/tắt autostart của người dùng hiện tại; trả false khi ghi registry thất bại.
    pub set_autostart: Box<dyn FnMut(bool) -> bool>,
    /// EN: D25 — applies the persistent admin-mode choice (may relaunch uvi and quit this process).
    /// VI: D25 — áp dụng lựa chọn chế độ Quản trị viên thường trực (có thể khởi động lại uvi và thoát tiến trình này).
    pub apply_run_as_admin: Box<dyn FnMut(bool) -> AdminModeOutcome>,
    /// EN: Reads the current manual-update state without blocking.
    /// VI: Đọc trạng thái cập nhật thủ công hiện tại mà không chặn.
    pub update_state: Box<dyn Fn() -> UpdateView>,
    /// EN: Starts a manual update check on the background update worker.
    /// VI: Bắt đầu kiểm tra cập nhật thủ công trên luồng cập nhật nền.
    pub start_update_check: Box<dyn FnMut()>,
    /// EN: Starts downloading the verified update previously found by a check.
    /// VI: Bắt đầu tải bản cập nhật đã được kiểm tra trước đó.
    pub start_update_download: Box<dyn FnMut()>,
    /// EN: Applies the downloaded update and requests restart; returns true on success.
    /// VI: Áp dụng bản cập nhật đã tải và yêu cầu khởi động lại; trả true khi thành công.
    pub apply_update: Box<dyn FnMut() -> bool>,
    /// EN: Writes a one-line diagnostic to the app log.
    /// VI: Ghi một dòng chẩn đoán vào log ứng dụng.
    pub log: Box<dyn FnMut(&str)>,
}

/// EN: Commands sent from the tray window (same main thread) to the CPUI event loop.
/// VI: Lệnh gửi từ cửa sổ tray (cùng main thread) tới vòng sự kiện CPUI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Open,
    Quit,
}

/// EN: Pending requests; guarded because the tray callback and CPUI update share the main thread.
/// VI: Yêu cầu đang chờ; có khoá vì callback tray và update CPUI dùng chung main thread.
static REQUESTS: Mutex<VecDeque<Request>> = Mutex::new(VecDeque::new());
/// EN: CPUI waker captured once from `App::update`.
/// VI: Waker CPUI lấy một lần từ `App::update`.
static WAKE: Mutex<Option<Waker>> = Mutex::new(None);

/// EN: Queues a request and wakes the CPUI loop if it is already running.
/// VI: Xếp yêu cầu vào hàng đợi và đánh thức vòng CPUI nếu đã chạy.
fn queue(request: Request) {
    if let Ok(mut queue) = REQUESTS.lock() {
        queue.push_back(request);
    }
    wake_loop();
}

/// EN: Wakes the CPUI event loop when a waker has been published.
/// VI: Đánh thức vòng sự kiện CPUI khi waker đã được công bố.
fn wake_loop() {
    if let Ok(slot) = WAKE.lock()
        && let Some(waker) = slot.as_ref()
    {
        waker.wake();
    }
}

/// EN: Asks CPUI to open (or focus) the Settings window; safe before the loop starts.
/// VI: Yêu cầu CPUI mở (hoặc đưa lên trước) cửa sổ Settings; an toàn cả trước khi vòng chạy.
pub fn request_open() {
    queue(Request::Open);
}

/// EN: Asks CPUI to quit its event loop (tray menu "Thoát" in Phase 2).
/// VI: Yêu cầu CPUI thoát vòng sự kiện (menu tray "Thoát" ở Phase 2).
pub fn request_quit() {
    queue(Request::Quit);
}

/// EN: Wakes CPUI so an open Settings window repaints after a mode change from outside.
/// VI: Đánh thức CPUI để cửa sổ Settings đang mở vẽ lại sau khi chế độ đổi từ bên ngoài.
pub fn notify_mode_changed() {
    wake_loop();
}

/// EN: Wakes CPUI so an open Settings window reloads the draft and repaints after a config change.
/// VI: Đánh thức CPUI để cửa sổ Settings đang mở đọc lại bản nháp và vẽ lại sau khi config đổi.
pub fn notify_config_changed() {
    wake_loop();
}

/// EN: Wakes CPUI so Settings repaints after the update worker changes state.
/// VI: Đánh thức CPUI để Settings vẽ lại sau khi luồng cập nhật đổi trạng thái.
pub fn notify_update_changed() {
    wake_loop();
}

/// EN: Stores the CPUI waker on first update; later requests wake the loop.
/// VI: Lưu waker CPUI ở update đầu; các yêu cầu sau dùng nó đánh thức vòng lặp.
pub(crate) fn publish_waker(waker: Waker) {
    if let Ok(mut slot) = WAKE.lock()
        && slot.is_none()
    {
        *slot = Some(waker);
    }
}

/// EN: Drains queued tray commands in order.
/// VI: Lấy toàn bộ lệnh tray đang chờ theo đúng thứ tự.
pub(crate) fn take_requests() -> Vec<Request> {
    REQUESTS
        .lock()
        .map_or_default(|mut queue| queue.drain(..).collect())
}

/// EN: Loads the Settings draft and the exact file bytes used as its snapshot; bad input defaults.
/// VI: Đọc bản nháp Settings và đúng bytes file dùng làm snapshot; nội dung hỏng dùng mặc định.
pub(crate) fn load_config(path: &std::path::Path) -> (Config, Option<Vec<u8>>) {
    let bytes = std::fs::read(path).ok();
    let cfg = bytes
        .as_deref()
        .and_then(|raw| std::str::from_utf8(raw).ok())
        .map_or_default(Config::from_toml_str);
    (cfg, bytes)
}

/// EN: Runs the CPUI event loop once on the process main thread (Phase 2).
/// VI: Chạy vòng sự kiện CPUI một lần trên main thread của process (Phase 2).
pub fn run_in_background(host: SettingsHost) -> Result<(), cpui::Error> {
    cpui::run_in_background(ui::window_options(), ui::SettingsApp::new(host))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EN: Serializes tests that replace or clear the process-global CPUI waker.
    /// VI: Tuần tự hoá các test thay thế hoặc xoá waker CPUI dùng chung toàn process.
    static WAKE_TEST_LOCK: Mutex<()> = Mutex::new(());

    /// EN: The request queue preserves FIFO order and is drained completely.
    /// VI: Hàng đợi yêu cầu giữ đúng thứ tự FIFO và được lấy hết.
    #[test]
    fn i1_settings_request_queue_is_fifo() {
        REQUESTS.lock().expect("khoa hang doi").clear();
        request_open();
        request_quit();
        request_open();
        assert_eq!(
            take_requests(),
            vec![Request::Open, Request::Quit, Request::Open]
        );
        assert_eq!(take_requests(), []);
    }

    /// EN: A mode-change notification before the CPUI loop starts is a harmless no-op.
    /// VI: Báo đổi chế độ trước khi vòng CPUI chạy là no-op vô hại.
    #[test]
    fn i1_notify_mode_changed_without_loop_is_safe() {
        let _guard = WAKE_TEST_LOCK.lock().expect("khoa test wake");
        if let Ok(mut slot) = WAKE.lock() {
            *slot = None;
        }
        notify_mode_changed();
    }

    /// EN: B1 — a config-change notification before the CPUI loop starts is a harmless no-op.
    /// VI: B1 — báo đổi config trước khi vòng CPUI chạy là no-op vô hại.
    #[test]
    fn b1_notify_config_changed_without_loop_is_safe() {
        let _guard = WAKE_TEST_LOCK.lock().expect("khoa test wake");
        if let Ok(mut slot) = WAKE.lock() {
            *slot = None;
        }
        notify_config_changed();
    }

    /// EN: B1 — `notify_config_changed` wakes an installed CPUI waker.
    /// VI: B1 — `notify_config_changed` đánh thức waker CPUI đã được cài.
    #[test]
    fn b1_notify_config_changed_wakes_installed_waker() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let _guard = WAKE_TEST_LOCK.lock().expect("khoa test wake");
        let wake_count = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&wake_count);
        let waker = Waker::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        });
        if let Ok(mut slot) = WAKE.lock() {
            *slot = Some(waker);
        }
        notify_config_changed();
        if let Ok(mut slot) = WAKE.lock() {
            *slot = None;
        }
        assert!(wake_count.load(Ordering::Relaxed) >= 1);
    }
}
