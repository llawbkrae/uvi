//! `uvi.exe` — một binary, một process.
//!
//! EN: Threads: main = A (Win32/tray in Phase 1, then the single CPUI loop from the first
//! EN: Settings open), B `hook` + policy, C `config` hot reload. A short-lived `update` worker
//! EN: exists only after a manual check/download click; `cpui` is lazy (R9).
//! VI: Thread: main = A (Win32/tray ở Phase 1, rồi vòng CPUI duy nhất từ lần mở Settings đầu),
//! VI: B `hook` + policy, C `config` hot reload. Worker `update` ngắn hạn chỉ tồn tại sau khi
//! VI: người dùng bấm kiểm tra/tải; `cpui` được nạp lazy (R9).
//!
//! Luồng một phím:
//! ```text
//! WH_KEYBOARD_LL (B) → input::translate → on_key → Effect
//!                                    ├─ Pass   → CallNextHookEx
//!                                    ├─ Eat    → nuốt
//!                                    └─ Replace→ SendInput (backspace + chữ)
//! ```
//!
//! **Bản release là app GUI** (`windows_subsystem = "windows"`): không mở cửa sổ console, nên
//! chẩn đoán đi ra **file** (`%LOCALAPPDATA%\uvi\logs`), không ra `stdout` — xem [`uvi_win::log`].
//! Đây cũng là điều kiện để cài là dùng: autostart không được bật cửa sổ đen.

// App chạy nền: không console. Đổi ở đây là đổi UX toàn bộ (autostart, double-click).
#![windows_subsystem = "windows"]

mod update;

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use arc_swap::ArcSwap;
use uvi_config::{Config, DefaultMode, Language, ThemeMode};
use uvi_session::{Context, Effect, Key, KeyEvent, SessionState, on_key};
use uvi_win::tray::Command;
use uvi_win::{crash, focus, hook, hotkey, input, output, watch};

/// EN: Shared config snapshot (D11): threads A/B/C swap/load it lock-free; thread B reads it per key.
/// VI: Snapshot config dùng chung (D11): thread A/B/C đổi/đọc không lock; thread B đọc mỗi phím.
static CFG: LazyLock<ArcSwap<Config>> = LazyLock::new(|| ArcSwap::from_pointee(Config::default()));

/// Trạng thái V/E — thread A ghi, thread B đọc qua message.
static VN: AtomicBool = AtomicBool::new(true);

/// EN: hướng A phase tracker: 1 = Win32/tray, 2 = CPUI event loop (main thread), 3 = fallback.
/// VI: Theo dõi pha hướng A: 1 = Win32/tray, 2 = vòng CPUI (main thread), 3 = dự phòng.
const PHASE_TRAY: u8 = 1;
const PHASE_CPUI: u8 = 2;
const PHASE_FALLBACK: u8 = 3;
static APP_PHASE: AtomicU8 = AtomicU8::new(PHASE_TRAY);

/// Thread id của B, để A gửi lệnh đổi chế độ.
static HOOK_TID: AtomicU32 = AtomicU32::new(0);

/// EN: Set when the hook thread loop returned; the main/tray thread logs and exits (B7).
/// VI: Bật khi vòng lặp thread hook trả về; thread main/tray ghi log rồi thoát (B7).
static FATAL_EXIT: AtomicBool = AtomicBool::new(false);

/// Số lần gửi `SendInput` — để biết policy có sinh hiệu ứng hay không.
static REPLACES: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Trạng thái phiên gõ. Chỉ thread B chạm vào (hook callback chạy trên đúng thread đó).
    static SESSION: RefCell<SessionState> = RefCell::new(SessionState::new());
    /// EN: D15 — modifier-only chord state owned by the hook thread (R12, no locks/heap).
    /// VI: D15 — trạng thái tổ hợp chỉ modifier của thread hook (R12, không lock/heap).
    static CHORD_TRACKER: Cell<hotkey::ChordTracker> = const { Cell::new(hotkey::ChordTracker::new()) };
    /// EN: Last foreground/mouse invalidation epoch seen by the hook thread.
    /// VI: Epoch vô hiệu hoá do đổi foreground/click chuột gần nhất mà thread hook đã thấy.
    static LAST_HISTORY_EPOCH: Cell<u64> = const { Cell::new(0) };
}

/// EN: Maps the configured appearance to the Win32 tray menu theme.
/// VI: Ánh xạ giao diện cấu hình sang theme menu tray Win32.
fn menu_theme(theme: ThemeMode) -> uvi_win::theme::MenuTheme {
    match theme {
        ThemeMode::System => uvi_win::theme::MenuTheme::System,
        ThemeMode::Light => uvi_win::theme::MenuTheme::Light,
        ThemeMode::Dark => uvi_win::theme::MenuTheme::Dark,
    }
}

/// EN: Maps the configured UI language to the two-item tray menu language.
/// VI: Ánh xạ ngôn ngữ giao diện đã cấu hình sang ngôn ngữ menu tray hai mục.
fn tray_menu_language(language: Language) -> uvi_win::tray::MenuLanguage {
    match language {
        Language::Vi => uvi_win::tray::MenuLanguage::Vietnamese,
        Language::En => uvi_win::tray::MenuLanguage::English,
    }
}

/// EN: Warning shown when a `--startup` launch is below High integrity; the app stays usable.
/// VI: Cảnh báo khi lần chạy `--startup` chưa đạt High integrity; ứng dụng vẫn dùng được.
fn startup_admin_warning_text(language: Language) -> &'static str {
    match language {
        Language::Vi => {
            "uvi đang tự khởi động nhưng chưa chạy ở mức toàn vẹn High.\n\n\
             Bộ gõ có thể không hoạt động trong các ứng dụng đang chạy bằng quyền Quản trị viên.\n\
             Hãy thoát uvi rồi mở lại bằng tay để Windows nâng quyền; sau đó kiểm tra lại mục \
             Khởi động cùng Windows."
        }
        Language::En => {
            "uvi started automatically but is not running at High integrity.\n\n\
             Typing may not work in apps running as administrator.\n\
             Quit uvi and open it manually so Windows can elevate it; then check Start with Windows again."
        }
    }
}

/// EN: J2 — initial V/E mode comes from `ui.default_mode` (missing in old configs means V).
/// VI: J2 — chế độ V/E ban đầu lấy từ `ui.default_mode` (config cũ thiếu key thì là V).
fn default_vn(cfg: &Config) -> bool {
    cfg.ui.default_mode == DefaultMode::V
}

/// EN: Applies D25 before the single-instance mutex; returns true when a new instance was launched.
/// VI: Áp dụng D25 trước mutex một-instance; trả true khi đã khởi chạy tiến trình mới.
fn prepare_admin_before_mutex(
    from_startup: bool,
    high_integrity: bool,
    cfg: &mut Config,
    path: &Path,
) -> bool {
    if !cfg.features.run_as_admin || high_integrity {
        return false;
    }
    if from_startup {
        uvi_win::log_line!(
            "admin: --startup at non-High integrity - not requesting UAC; continuing in this session"
        );
        return false;
    }
    match uvi_win::elevate::relaunch_as_admin() {
        Ok(()) => {
            uvi_win::log_line!("admin: relaunching elevated");
            true
        }
        Err(e) => {
            uvi_win::log_line!(
                "admin: elevation failed ({e}) - disabling run_as_admin, continuing as standard user"
            );
            cfg.features.run_as_admin = false;
            if let Err(save) = cfg.save_atomic(path) {
                uvi_win::log_line!("admin: cannot save run_as_admin=false: {save}");
            }
            false
        }
    }
}

fn show_startup_admin_warning(language: Language) {
    uvi_win::log_line!("admin: warning dialog shown for non-High startup");
    uvi_win::warning_box("uvi", startup_admin_warning_text(language));
}

fn main() {
    // EN: J13 — install the panic hook and unhandled exception filter before any fallible startup work.
    // VI: J13 — cài panic hook và bộ lọc unhandled exception trước mọi việc khởi động có thể lỗi.
    let crash_path = uvi_win::crash::install();

    // EN: Internal flags: --startup, --admin-restart, --update-restart. Wait 3 s for autostart.
    // VI: Cờ nội bộ: --startup, --admin-restart, --update-restart. Chờ 3 giây khi autostart gọi.
    let from_startup = std::env::args().any(|a| a == "--startup");
    let admin_restart = std::env::args().any(|a| a == uvi_win::elevate::ADMIN_RESTART_FLAG);
    let update_restart = std::env::args().any(|a| a == uvi_win::elevate::UPDATE_RESTART_FLAG);
    if from_startup {
        std::thread::sleep(Duration::from_secs(3));
    }

    // EN: Log to a **file** from the first line — the GUI app has no console, so `println!`
    // would vanish. `debug_log` in config controls whether debug/heartbeat lines are written (R13).
    // VI: Log ra **file** ngay từ dòng đầu — app GUI không có console nên `println!` sẽ mất hút.
    // `debug_log` trong config quyết định các dòng debug/nhịp tim có được ghi hay không (R13).
    let log_path = uvi_win::log::init(false).ok();

    let path = Config::path_near_exe();
    let mut cfg = Config::load(&path);
    uvi_win::log::set_debug(cfg.features.debug_log);

    if !path.exists()
        && let Err(e) = cfg.save_atomic(&path)
    {
        uvi_win::log_line!("cannot save config: {e}");
    }
    uvi_win::log_line!(
        "startup · version={} · build={} · os={} · arch={} · config={} · log={} · crash={} · debug_log={}",
        env!("CARGO_PKG_VERSION"),
        uvi_win::BUILD_DATE,
        uvi_win::windows_version(),
        std::env::consts::ARCH,
        path.display(),
        log_path.as_ref().map_or_else(
            || "(could not open)".to_string(),
            |p| p.display().to_string()
        ),
        crash_path.display(),
        cfg.features.debug_log
    );
    uvi_win::log_line!("mode hotkey: {}", describe_hotkey(&cfg.hotkey));
    let high_integrity = uvi_win::self_high_integrity() == Some(true);
    uvi_win::log_line!(
        "admin: high_integrity={high_integrity} · token_elevated={}",
        uvi_win::self_elevated() == Some(true)
    );
    // EN: D25 — when persistent admin mode is on, relaunch elevated before acquiring the mutex.
    // VI: D25 — khi chế độ Quản trị viên thường trực bật, khởi động lại elevated trước khi chiếm mutex.
    if prepare_admin_before_mutex(from_startup, high_integrity, &mut cfg, &path) {
        return;
    }
    let initial_vn = default_vn(&cfg);
    uvi_win::log_line!(
        "default mode: {} · theme: {:?}",
        if initial_vn { "V" } else { "E" },
        cfg.ui.theme
    );
    let selected_theme = menu_theme(cfg.ui.theme);
    let theme_ok = uvi_win::theme::set_menu_theme(selected_theme);
    uvi_win::log_line!("theme: menu {selected_theme:?} ok={theme_ok}");
    VN.store(initial_vn, Ordering::Release);

    // EN: J12 must run **before** installing the hook: two instances = two hooks = doubled text.
    // VI: J12 — phải có **trước** khi cài hook: hai instance = hai hook = chữ nhân đôi.
    let Some(_instance) = uvi_win::single::acquire(admin_restart || update_restart) else {
        uvi_win::log_line!("another instance is already running - exiting");
        return;
    };
    // EN: D25 — reconcile Run/Task only after winning the single-instance slot; never prompts UAC.
    // VI: D25 — đối soát Run/Task chỉ sau khi thắng suất instance duy nhất; không bao giờ hỏi UAC.
    if uvi_win::autostart::ensure_startup(&mut cfg.features.run_as_admin) {
        match cfg.save_atomic(&path) {
            Ok(()) => uvi_win::log_line!(
                "autostart: saved run_as_admin=false (task missing, not high integrity)"
            ),
            Err(e) => uvi_win::log_line!("autostart: cannot save run_as_admin=false: {e}"),
        }
    }
    uvi_win::log_line!(
        "autostart: run_as_admin={} · registry={} · task={}",
        cfg.features.run_as_admin,
        uvi_win::registry::is_enabled(),
        uvi_win::autostart::is_task_registered()
    );
    let startup_admin_warning = from_startup && cfg.features.run_as_admin && !high_integrity;
    let interface_language = cfg.ui.language;
    CFG.store(Arc::new(cfg));
    if startup_admin_warning {
        show_startup_admin_warning(interface_language);
    }

    let hook_thread = match std::thread::Builder::new()
        .name("hook".into())
        .spawn(run_hook)
    {
        Ok(handle) => handle,
        Err(e) => {
            // EN: Log and exit cleanly instead of panicking on the startup path.
            // VI: Ghi log rồi thoát êm thay vì panic trên đường khởi động.
            uvi_win::log_line!("cannot create hook thread: {e}");
            return;
        }
    };
    let config_path = path.clone();
    let config_thread = match std::thread::Builder::new()
        .name("config".into())
        .spawn(move || run_config_watch(&config_path))
    {
        Ok(handle) => Some(handle),
        Err(e) => {
            // EN: Without the watcher the IME still works; log and continue (no hot reload).
            // VI: Không có watcher thì bộ gõ vẫn chạy; ghi log và tiếp tục (không hot reload).
            uvi_win::log_line!("cannot create config thread: {e}");
            None
        }
    };

    // EN: hướng A — the main thread owns the tray window and Win32 loop in Phase 1, then keeps
    // EN: the single CPUI event loop from the first Settings open until the process exits (R9).
    // VI: hướng A — main thread sở hữu cửa sổ tray và vòng Win32 ở Phase 1, rồi giữ vòng sự kiện
    // VI: CPUI duy nhất từ lần mở Settings đầu tới khi process thoát (R9).
    run_messages(path);
    let _ = hook_thread;
    drop(config_thread);
}

/// EN: Thread B — installs the hook, runs policy, and receives mode-change commands.
/// VI: Thread B — cài hook, chạy policy, nhận lệnh đổi chế độ.
fn run_hook() {
    HOOK_TID.store(uvi_win::current_thread_id(), Ordering::Release);
    let initial_vn = VN.load(Ordering::Acquire);
    SESSION.with(|cell| {
        if let Ok(mut st) = cell.try_borrow_mut() {
            let _ = st.set_vn(initial_vn);
        }
    });
    let result = hook::run(
        on_hook_key,
        |vn| {
            VN.store(vn, Ordering::Release);
            SESSION.with(|cell| {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    let _ = st.set_vn(vn);
                }
            });
            // EN: Defer the mode line to the main/tray thread; no file I/O on the hook thread (B7).
            // VI: Hoãn dòng đổi chế độ cho thread main/tray; không I/O file trên thread hook (B7).
            uvi_win::log::defer_line(format_args!("{}", if vn { "V mode" } else { "E mode" }));
            uvi_win::tray::notify_diagnostics(uvi_win::tray::DiagKind::Drain);
        },
        flush_pending,
        reset_chord_tracker,
    );
    // EN: Any return from the hook loop is fatal. Report through the main/tray diagnostics queue
    // EN: instead of writing logs/exiting on the hook thread (B7); main flushes and exits.
    // VI: Mọi lần vòng lặp hook trả về đều chí mạng. Báo qua hàng đợi chẩn đoán main/tray thay vì
    // VI: ghi log/thoát trên thread hook (B7); main flush log rồi thoát.
    match result {
        Ok(()) => uvi_win::log::defer_line(format_args!(
            "hook thread stopped: vong lap message ket thuc - exiting process"
        )),
        Err(e) => {
            uvi_win::log::defer_line(format_args!("hook thread stopped: {e} - exiting process"));
        }
    }
    FATAL_EXIT.store(true, Ordering::Release);
    uvi_win::tray::notify_diagnostics(uvi_win::tray::DiagKind::Drain);
}

/// EN: Drops the modifier-only chord state after the lock/secure desktop hid a key-up.
/// VI: Xoá trạng thái tổ hợp chỉ modifier sau khi màn hình khoá/desktop bảo mật che mất sự kiện nhả phím.
fn reset_chord_tracker() {
    CHORD_TRACKER.with(|cell| cell.set(hotkey::ChordTracker::new()));
    SESSION.with(|cell| {
        if let Ok(mut st) = cell.try_borrow_mut() {
            st.forget_history();
        }
    });
}

/// EN: Effective hotkey from config; `vk = 0` is modifier-only (detected by the hook).
/// VI: Phím tắt hiệu lực từ config; `vk = 0` là chỉ tổ hợp modifier (hook tự dò).
fn effective_hotkey(cfg: &Config) -> (hotkey::Modifiers, u32) {
    let hk = &cfg.hotkey;
    let mods = hotkey::Modifiers {
        ctrl: hk.ctrl,
        shift: hk.shift,
        alt: hk.alt,
        win: hk.win,
    };
    (mods, hk.vk)
}

/// EN: Thread C — waits for `config.toml` changes and republishes the shared config.
/// VI: Thread C — chờ `config.toml` thay đổi rồi công bố lại config dùng chung.
fn run_config_watch(path: &Path) {
    loop {
        if let Err(e) = watch::watch_file(path, || reload_config(path)) {
            uvi_win::log_line!("config watch stopped: {e} - retrying after 1s");
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

/// EN: Reloads `path` after a short settle delay, updates debug flag + shared snapshot, and
/// EN: wakes thread A to re-register the hotkey. Runs on thread C (never in the hook callback).
/// VI: Đọc lại `path` sau một khoảng chờ ngắn, cập nhật cờ debug + snapshot dùng chung, rồi
/// VI: đánh thức thread A đăng ký lại phím tắt. Chạy trên thread C (không bao giờ trong callback hook).
fn reload_config(path: &Path) {
    let cfg = match read_stable_config(path) {
        Ok(cfg) => cfg,
        Err(e) => {
            // EN: B2 — a bad or unfinished external edit must keep the last working snapshot.
            // VI: B2 — bản sửa tay hỏng hoặc chưa ghi xong phải giữ snapshot tốt gần nhất.
            uvi_win::log_line!("config reload ignored (keeping current config): {e}");
            return;
        }
    };
    // EN: A single editor save can raise two directory notifications; ignore identical reloads.
    // VI: Một lần lưu của editor có thể sinh hai thông báo thư mục; bỏ qua reload trùng nội dung.
    if *CFG.load_full() == cfg {
        return;
    }
    uvi_win::log::set_debug(cfg.features.debug_log);
    uvi_win::log_line!(
        "config reload: code_table={:?} modern_ortho={} debug_log={} beep_on_switch={} hotkey={} icon_style={:?} lang={:?} theme={:?} default_mode={:?}",
        cfg.input.code_table,
        cfg.input.modern_ortho,
        cfg.features.debug_log,
        cfg.features.beep_on_switch,
        describe_hotkey(&cfg.hotkey),
        cfg.ui.icon_style,
        cfg.ui.language,
        cfg.ui.theme,
        cfg.ui.default_mode
    );
    CFG.store(Arc::new(cfg));
    uvi_win::tray::notify_config_changed();
    uvi_settings::notify_config_changed();
}

/// EN: Number of stable reads required before a hot reload trusts the file content (B2).
/// VI: Số lần đọc ổn định cần có trước khi hot reload tin nội dung file (B2).
const CONFIG_STABLE_READS: usize = 2;
/// EN: Attempts to read a file that an editor may still be truncating/rewriting (B2).
/// VI: Số lần thử đọc file mà editor có thể vẫn đang cắt/ghi lại (B2).
const CONFIG_READ_ATTEMPTS: usize = 5;
/// EN: Settle time between hot-reload reads (B2).
/// VI: Thời gian chờ giữa các lần đọc hot reload (B2).
const CONFIG_SETTLE: Duration = Duration::from_millis(50);

/// EN: Reads a file hot-reload style: only a valid config whose raw bytes match across two
/// EN: consecutive reads is accepted. Read/parse errors and empty/truncated content are returned,
/// EN: never replaced with defaults; startup still uses `Config::load` for the default fallback.
/// VI: Đọc file theo kiểu hot reload: chỉ nhận config hợp lệ có bytes thô trùng nhau ở hai lần đọc
/// VI: liên tiếp. Lỗi đọc/parse và nội dung rỗng/cụt được trả về, không thay bằng default; lúc khởi
/// VI: động vẫn dùng `Config::load` để fallback default.
fn read_stable_config(path: &Path) -> std::io::Result<Config> {
    let mut previous: Option<Vec<u8>> = None;
    let mut last_error: Option<std::io::Error> = None;
    let mut stable_reads = 0usize;
    for _ in 0..CONFIG_READ_ATTEMPTS {
        // EN: Editors may truncate then rewrite in place; wait before sampling the file.
        // VI: Trình soạn thảo có thể cắt rồi ghi lại tại chỗ; chờ trước khi lấy mẫu file.
        std::thread::sleep(CONFIG_SETTLE);
        let bytes = match std::fs::read(path) {
            Ok(bytes) => {
                last_error = None;
                bytes
            }
            Err(e) => {
                previous = None;
                stable_reads = 0;
                last_error = Some(e);
                continue;
            }
        };
        if previous.as_deref() == Some(bytes.as_slice()) {
            stable_reads += 1;
        } else {
            previous = Some(bytes);
            stable_reads = 1;
        }
        if stable_reads < CONFIG_STABLE_READS {
            continue;
        }
        let Some(bytes) = previous.as_deref() else {
            continue;
        };
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "empty/truncated config file",
            ));
        }
        let text = std::str::from_utf8(bytes).map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("config is not UTF-8: {e}"),
            )
        })?;
        return Config::from_toml_str_checked(text);
    }
    Err(last_error.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "config file did not settle after repeated reads",
        )
    }))
}

/// EN: A12 — whether the V/E switch beep is enabled by the shared config.
/// VI: A12 — cờ cấu hình dùng chung có bật tiếng bíp khi chuyển V/E hay không.
fn beep_enabled(cfg: &Config) -> bool {
    cfg.features.beep_on_switch
}

/// EN: Main thread (A) — tray window + hotkey + Win32 loop; on Settings request hands off once to
/// EN: the CPUI event loop (hướng A) and falls back to a Win32 pump if CPUI dies.
/// VI: Main thread (A) — cửa sổ tray + phím tắt + vòng Win32; khi có yêu cầu Settings chuyển một
/// VI: lần sang vòng CPUI (hướng A) và quay lại Win32 pump nếu CPUI chết.
fn run_messages(config_path: PathBuf) {
    let (mods, vk) = effective_hotkey(&CFG.load_full());

    let signal = match uvi_win::tray::run_phase1(
        mods,
        vk,
        VN.load(Ordering::Acquire),
        true,
        |cmd| {
            let phase = APP_PHASE.load(Ordering::Acquire);
            match cmd {
                Command::ToggleMode => {
                    let vn = !VN.load(Ordering::Acquire);
                    VN.store(vn, Ordering::Release);
                    let tid = HOOK_TID.load(Ordering::Acquire);
                    if let Err(e) = hook::post_mode(tid, vn) {
                        uvi_win::log_line!("cannot change mode: {e}");
                    }
                    if beep_enabled(&CFG.load_full()) {
                        let ok = uvi_win::beep();
                        uvi_win::log_line!("beep: played (ok={ok})");
                    }
                    uvi_settings::notify_mode_changed();
                }
                Command::OpenSettings => {
                    if phase == PHASE_CPUI {
                        uvi_settings::request_open();
                        uvi_win::log_line!("settings: window open requested (Phase 2)");
                    } else if phase == PHASE_FALLBACK {
                        uvi_win::log_line!(
                            "settings: CPUI event loop is dead - cannot open; restart uvi"
                        );
                    } else {
                        uvi_win::log_line!(
                            "settings: window open requested - switching to CPUI (Phase 2)"
                        );
                    }
                }
                Command::Quit => {
                    if phase == PHASE_CPUI {
                        uvi_settings::request_quit();
                        uvi_win::log_line!("exit requested (CPUI)");
                    } else {
                        uvi_win::log_line!("exit requested");
                    }
                }
            }

            // EN: Metrics: if `calls = 0` the hook is NOT being invoked — not an engine bug.
            // VI: Số đo: nếu `calls = 0` thì hook KHÔNG được gọi — không phải lỗi engine.
            let st = hook::stats();
            let (sent, blocked) = output::stats();
            uvi_win::log_debug!(
                "hook: calls={} swallow={} skipped={} replaces={} outbox_fallbacks={} · send: ok={sent} blocked={blocked} · \
             callback us={} max={}",
                st.calls,
                st.swallowed,
                st.skipped,
                REPLACES.load(Ordering::Relaxed),
                hook::outbox_full_fallbacks(),
                st.last_us,
                st.max_us
            );
            VN.load(Ordering::Acquire)
        },
        || effective_hotkey(&CFG.load_full()),
        || menu_theme(CFG.load_full().ui.theme),
        || tray_menu_language(CFG.load_full().ui.language),
        handle_diagnostics,
    ) {
        Ok(signal) => signal,
        Err(e) => {
            uvi_win::log_line!("tray loop stopped: {e}");
            uvi_win::tray::shutdown();
            return;
        }
    };

    if signal == uvi_win::tray::TraySignal::OpenSettings {
        enter_settings_phase(config_path);
    } else {
        uvi_win::tray::shutdown();
    }
}

/// EN: Phase 1 → Phase 2 handoff: calls `cpui::run_in_background` once on the main thread, wraps
/// EN: panic in `catch_unwind`, and keeps the tray/hook alive in a Win32 pump if CPUI dies.
/// VI: Chuyển Phase 1 → Phase 2: gọi `cpui::run_in_background` một lần trên main thread, bọc
/// VI: panic bằng `catch_unwind`, và giữ tray/hook sống bằng Win32 pump nếu CPUI chết.
fn enter_settings_phase(config_path: PathBuf) {
    APP_PHASE.store(PHASE_CPUI, Ordering::Release);
    uvi_win::tray::enter_embedded();
    uvi_settings::request_open();
    uvi_win::log_line!("cpui: handoff Phase 1 -> Phase 2 (run_in_background once on main thread)");
    let auto_set_path = config_path.clone();
    let update_service = update::UpdateService::new(env!("CARGO_PKG_VERSION"));
    let host = uvi_settings::SettingsHost {
        config_path,
        version: env!("CARGO_PKG_VERSION"),
        mode_is_vn: Box::new(|| VN.load(Ordering::Acquire)),
        toggle_mode: Box::new(uvi_win::tray::toggle_mode_now),
        on_loop_started: Box::new(|| match uvi_win::raw_input::release_raw_input() {
            Ok(()) => {
                uvi_win::log_line!(
                    "raw input: winit registration removed - hook receives keys again in uvi windows"
                );
            }
            Err(e) => {
                uvi_win::log_line!("raw input: cannot remove winit registration: {e}");
            }
        }),
        open_logs: Box::new(|| {
            if let Err(e) = uvi_win::tray::open_path(&uvi_win::log::dir()) {
                uvi_win::log_line!("cannot open log folder: {e}");
            } else {
                uvi_win::log_line!("settings: opened log folder");
            }
        }),
        clear_logs: Box::new(|| {
            let result = uvi_win::log::clear();
            uvi_win::replay::clear();
            result.map_err(|error| error.to_string())
        }),
        autostart_is_enabled: Box::new(|| uvi_win::autostart::is_enabled(false)),
        set_autostart: Box::new(move |enabled| {
            let run_as_admin = Config::load(&auto_set_path).features.run_as_admin;
            match uvi_win::autostart::set_enabled(enabled, run_as_admin) {
                Ok(()) => {
                    uvi_win::log_line!(
                        "autostart: {} (admin={run_as_admin})",
                        if enabled { "enabled" } else { "disabled" }
                    );
                    true
                }
                Err(e) => {
                    uvi_win::log_line!("autostart: change failed ({e})");
                    false
                }
            }
        }),
        apply_run_as_admin: Box::new(apply_admin_mode),
        update_state: {
            let service = Arc::clone(&update_service);
            Box::new(move || service.view())
        },
        start_update_check: {
            let service = Arc::clone(&update_service);
            Box::new(move || service.start_check())
        },
        start_update_download: {
            let service = Arc::clone(&update_service);
            Box::new(move || service.start_download())
        },
        apply_update: {
            let service = Arc::clone(&update_service);
            Box::new(move || {
                let restarting = service.apply();
                if restarting {
                    uvi_settings::request_quit();
                }
                restarting
            })
        },
        log: Box::new(|message: &str| uvi_win::log_line!("{message}")),
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| uvi_settings::run_in_background(host)));
    let mut normal = false;
    match outcome {
        Ok(Ok(())) => {
            normal = true;
            uvi_win::log_line!("cpui: run_in_background returned Ok(()) after exit");
        }
        Ok(Err(e)) => uvi_win::log_line!("cpui: run_in_background error: {e}"),
        Err(_) => {
            uvi_win::log_line!("cpui: caught panic from event loop/App::ui via catch_unwind");
        }
    }
    if !normal {
        APP_PHASE.store(PHASE_FALLBACK, Ordering::Release);
        uvi_win::log_line!(
            "cpui: event loop died - falling back to Win32 pump (not creating CPUI a second time)"
        );
        if let Err(e) = uvi_win::tray::run_fallback_until_quit() {
            uvi_win::log_line!("fallback loop stopped: {e}");
        }
    }
    uvi_win::tray::shutdown();
}

/// EN: D25 — applies the persistent admin-mode toggle; may relaunch uvi and request this process quit.
/// VI: D25 — áp dụng công tắc chế độ Quản trị viên thường trực; có thể khởi động lại uvi và xin thoát tiến trình này.
fn apply_admin_mode(enabled: bool) -> uvi_settings::AdminModeOutcome {
    use uvi_settings::AdminModeOutcome;
    let high_integrity = uvi_win::self_high_integrity() == Some(true);
    let elevated = uvi_win::self_elevated() == Some(true);
    if enabled {
        if high_integrity {
            let autostart_on = uvi_win::registry::read_value().is_some()
                || uvi_win::autostart::is_task_registered();
            if autostart_on && let Err(e) = uvi_win::autostart::set_enabled(true, true) {
                uvi_win::log_line!("admin: cannot convert autostart to elevated ({e})");
                return AdminModeOutcome::Rejected;
            }
            uvi_win::log_line!("admin: administrator mode enabled");
            return AdminModeOutcome::Applied;
        }
        match uvi_win::elevate::relaunch_as_admin() {
            Ok(()) => {
                uvi_win::log_line!("admin: UAC requested - relaunching elevated");
                uvi_settings::request_quit();
                AdminModeOutcome::Applied
            }
            Err(e) => {
                uvi_win::log_line!("admin: cannot launch elevated instance ({e})");
                AdminModeOutcome::Rejected
            }
        }
    } else if elevated {
        if let Err(e) = uvi_win::autostart::demote_to_user_autostart() {
            uvi_win::log_line!("admin: cannot remove elevated task ({e})");
            return AdminModeOutcome::Rejected;
        }
        match uvi_win::elevate::relaunch_as_user() {
            Ok(()) => {
                uvi_win::log_line!("admin: disabled - relaunching as standard user");
                uvi_settings::request_quit();
                AdminModeOutcome::Applied
            }
            Err(e) => {
                uvi_win::log_line!(
                    "admin: cannot relaunch as standard user ({e}) - quit and reopen uvi"
                );
                AdminModeOutcome::RestartRequired
            }
        }
    } else {
        uvi_win::log_line!("admin: administrator mode disabled (standard user)");
        AdminModeOutcome::Applied
    }
}

// EN: The ordered outbox lives in `uvi_win::hook`: hook callback only **enqueues** there and
// asks the hook thread to send; it never calls `SendInput` (blocking input queue drops the hook).
// VI: Outbox có thứ tự nằm ở `uvi_win::hook`: callback hook chỉ **xếp hàng** rồi xin thread hook
// gửi; không gọi `SendInput` trong callback (chặn input queue sẽ làm Windows bỏ hook).
thread_local! {
    /// EN: True while queued output is pending/in flight; Pass keys are deferred until it drains.
    /// VI: Đúng khi output đang chờ/đang gửi; phím Pass được hoãn cho tới khi gửi xong.
    static OUTPUT_BUSY: Cell<bool> = const { Cell::new(false) };
}

/// EN: Whether output work is pending or currently being sent on the hook thread.
/// VI: Có output đang chờ hoặc đang được gửi trên thread hook hay không.
fn output_busy() -> bool {
    OUTPUT_BUSY.with(Cell::get)
}

/// EN: Capacity of the fixed send-outcome log ring handed from the hook thread to main/tray (B7).
/// VI: Sức chứa ring log kết quả gửi cố định chuyển từ thread hook sang main/tray (B7).
const SEND_LOG_CAP: usize = 64;

const SEND_KIND_BACKSPACES: u8 = 0;
const SEND_KIND_TEXT: u8 = 1;
const SEND_KIND_RAW: u8 = 2;

/// EN: One `SendInput` outcome; queued with `try_lock` on the hook thread, logged on main/tray.
/// VI: Một kết quả `SendInput`; xếp hàng bằng `try_lock` trên thread hook, ghi log trên main/tray.
#[derive(Clone, Copy)]
struct SendLogRecord {
    seq: u64,
    has_seq: bool,
    kind: u8,
    expected: usize,
    sent: usize,
    error: u32,
}

const EMPTY_SEND_LOG: SendLogRecord = SendLogRecord {
    seq: 0,
    has_seq: false,
    kind: 0,
    expected: 0,
    sent: 0,
    error: 0,
};

/// EN: Fixed FIFO ring of send outcomes; overwriting the oldest bumps the drop count.
/// VI: Ring FIFO cố định các kết quả gửi; ghi đè bản cũ nhất thì tăng số lần bỏ.
struct SendLogRing {
    items: [SendLogRecord; SEND_LOG_CAP],
    head: usize,
    len: usize,
}

impl SendLogRing {
    const fn new() -> Self {
        Self {
            items: [EMPTY_SEND_LOG; SEND_LOG_CAP],
            head: 0,
            len: 0,
        }
    }

    fn push(&mut self, record: &SendLogRecord) -> bool {
        if self.len == SEND_LOG_CAP {
            self.items[self.head] = *record;
            self.head = (self.head + 1) % SEND_LOG_CAP;
            return true;
        }
        let idx = (self.head + self.len) % SEND_LOG_CAP;
        self.items[idx] = *record;
        self.len += 1;
        false
    }

    fn take_into(&mut self, out: &mut [SendLogRecord; SEND_LOG_CAP]) -> usize {
        let n = self.len;
        for (i, slot) in out.iter_mut().enumerate().take(n) {
            *slot = self.items[(self.head + i) % SEND_LOG_CAP];
        }
        self.head = 0;
        self.len = 0;
        n
    }
}

/// EN: Send outcomes waiting for the main/tray thread; the hook thread only `try_lock`s (B7).
/// VI: Các kết quả gửi chờ thread main/tray; thread hook chỉ `try_lock` (B7).
static SEND_LOGS: Mutex<SendLogRing> = Mutex::new(SendLogRing::new());

/// EN: Count of send outcomes dropped because the send-log ring was full or busy (B7).
/// VI: Số kết quả gửi bị bỏ vì ring log gửi đầy hoặc bận (B7).
static SEND_LOG_DROPS: AtomicUsize = AtomicUsize::new(0);

/// EN: Maximum bytes copied from `live_text` into one fixed-size key-log record.
/// VI: Số byte tối đa chép từ `live_text` vào một bản ghi log phím cố định.
const LIVE_TEXT_MAX: usize = 128;

/// EN: Maximum bytes kept for the raw composing keys (32 keys × 4 UTF-8 bytes, no allocation).
/// VI: Số byte tối đa giữ cho các phím thô đang soạn (32 phím × 4 byte UTF-8, không cấp phát).
const RAW_TEXT_MAX: usize = 128;

/// EN: Capacity of the thread-local key-log ring (records are fixed-size and `Copy`).
/// VI: Sức chứa ring log phím thread-local (bản ghi cố định và `Copy`).
const KEY_LOG_CAP: usize = 32;

/// EN: One key event after policy: key -> effect -> live text, all non-heap (`Copy`).
/// VI: Một sự kiện phím sau policy: phím -> effect -> text đang gõ, không cấp phát (`Copy`).
// EN: Four independent diagnostic flags map to log columns; not redundant state.
// VI: Bốn cờ chẩn đoán độc lập ứng với các cột log; không phải trạng thái trùng lặp.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy)]
struct KeyLogRecord {
    seq: u64,
    vk: u32,
    scan: u32,
    flags: u32,
    time: u32,
    extra: usize,
    mods: u8,
    layout: usize,
    key: Key,
    is_down: bool,
    mode_before: bool,
    mode_after: bool,
    effect: Effect,
    swallow: bool,
    queued: bool,
    deferred: bool,
    raw_before: [u8; RAW_TEXT_MAX],
    raw_before_len: u16,
    raw_after: [u8; RAW_TEXT_MAX],
    raw_after_len: u16,
    live_before: [u8; LIVE_TEXT_MAX],
    live_before_len: u16,
    live: [u8; LIVE_TEXT_MAX],
    live_text_len: u16,
    live_len_before: u32,
    live_len: u32,
}

/// EN: Blank record used to initialize the fixed arrays without heap allocation.
/// VI: Bản ghi rỗng để khởi tạo mảng cố định không cần cấp phát heap.
const EMPTY_RECORD: KeyLogRecord = KeyLogRecord {
    seq: 0,
    vk: 0,
    scan: 0,
    flags: 0,
    time: 0,
    extra: 0,
    mods: 0,
    layout: 0,
    key: Key::Other,
    is_down: false,
    mode_before: true,
    mode_after: true,
    effect: Effect::Pass,
    swallow: false,
    queued: false,
    deferred: false,
    raw_before: [0; RAW_TEXT_MAX],
    raw_before_len: 0,
    raw_after: [0; RAW_TEXT_MAX],
    raw_after_len: 0,
    live_before: [0; LIVE_TEXT_MAX],
    live_before_len: 0,
    live: [0; LIVE_TEXT_MAX],
    live_text_len: 0,
    live_len_before: 0,
    live_len: 0,
};

/// EN: Fixed-size FIFO ring of key-log records; overwriting the oldest bumps drop count.
/// VI: Ring FIFO cố định của bản ghi log phím; ghi đè bản cũ nhất thì tăng số lần bỏ.
struct KeyLogRing {
    items: [KeyLogRecord; KEY_LOG_CAP],
    head: usize,
    len: usize,
}

impl KeyLogRing {
    #[allow(clippy::large_stack_arrays)]
    const fn new() -> Self {
        Self {
            items: [EMPTY_RECORD; KEY_LOG_CAP],
            head: 0,
            len: 0,
        }
    }

    /// EN: Push one record; returns `true` when the oldest record had to be overwritten.
    /// VI: Đẩy một bản ghi; trả `true` khi phải ghi đè bản cũ nhất.
    fn push(&mut self, rec: &KeyLogRecord) -> bool {
        if self.len == KEY_LOG_CAP {
            self.items[self.head] = *rec;
            self.head = (self.head + 1) % KEY_LOG_CAP;
            return true;
        }
        let idx = (self.head + self.len) % KEY_LOG_CAP;
        self.items[idx] = *rec;
        self.len += 1;
        false
    }

    /// EN: Copy all buffered records to `out` in FIFO order and empty the ring.
    /// VI: Chép toàn bộ bản ghi sang `out` theo thứ tự FIFO rồi làm rỗng ring.
    fn take_into(&mut self, out: &mut [KeyLogRecord; KEY_LOG_CAP]) -> usize {
        let n = self.len;
        for (i, slot) in out.iter_mut().enumerate().take(n) {
            *slot = self.items[(self.head + i) % KEY_LOG_CAP];
        }
        self.head = 0;
        self.len = 0;
        n
    }

    /// EN: Drop every buffered record (A1/H6 — unsafe focus must not leave old key content).
    /// VI: Bỏ mọi bản ghi đang có (A1/H6 — focus không an toàn không được để lại nội dung phím cũ).
    fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }
}

/// EN: Monotonic sequence number for key-log records (diagnostic order vs `SendInput`).
/// VI: Số thứ tự tăng dần cho bản ghi log phím (đối chiếu thứ tự với `SendInput`).
static KEY_SEQ: AtomicU64 = AtomicU64::new(0);

/// EN: Fixed key-log ring written with `try_lock` by the hook thread and drained on main/tray (B7).
/// VI: Ring log phím cố định do thread hook ghi bằng `try_lock` và drain trên main/tray (B7).
static KEY_LOG: Mutex<KeyLogRing> = Mutex::new(KeyLogRing::new());

/// EN: Copy `live_text` into a fixed byte buffer, truncating on a UTF-8 boundary.
/// VI: Chép `live_text` vào bộ đệm byte cố định, cắt đúng biên UTF-8.
fn pack_live_text(text: &str) -> ([u8; LIVE_TEXT_MAX], u16) {
    let mut buf = [0u8; LIVE_TEXT_MAX];
    let mut n = text.len().min(LIVE_TEXT_MAX);
    while n > 0 && !text.is_char_boundary(n) {
        n -= 1;
    }
    buf[..n].copy_from_slice(&text.as_bytes()[..n]);
    (buf, u16::try_from(n).unwrap_or(u16::MAX))
}

/// EN: Readable modifier snapshot for the debug log.
/// VI: Ảnh chụp modifier dạng dễ đọc cho log debug.
fn format_modifiers(mods: u8) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if mods & input::MOD_CTRL != 0 {
        parts.push("ctrl");
    }
    if mods & input::MOD_SHIFT != 0 {
        parts.push("shift");
    }
    if mods & input::MOD_ALT != 0 {
        parts.push("alt");
    }
    if mods & input::MOD_WIN != 0 {
        parts.push("win");
    }
    if mods & input::MOD_CAPS != 0 {
        parts.push("caps");
    }
    if mods & input::MOD_NUM != 0 {
        parts.push("num");
    }
    if parts.is_empty() {
        "none".to_owned()
    } else {
        parts.join("+")
    }
}

/// EN: Coarse reason label derived from mode, effect and pre-key state.
/// VI: Nhãn lý do mức thô suy ra từ mode, effect và trạng thái trước phím.
fn reason_label(r: &KeyLogRecord) -> &'static str {
    match r.effect {
        Effect::ModeChanged { .. } => "mode_changed",
        Effect::Eat => "swallow",
        Effect::Pass if r.mode_before != r.mode_after => "mode_changed",
        Effect::Pass if !r.mode_before => "e_mode_pass",
        Effect::Pass if r.live_before_len > 0 => "commit_pass",
        Effect::Pass => "pass",
        Effect::Replace { backspaces, .. } if backspaces > 0 => "replace",
        Effect::Replace { .. } => "insert",
    }
}

fn format_mode(vn: bool) -> &'static str {
    if vn { "V" } else { "E" }
}

/// EN: Render one record as a single diagnostic log line (runs outside the callback).
/// VI: Đổi một bản ghi thành một dòng log chẩn đoán (chạy ngoài callback).
fn format_record(r: &KeyLogRecord) -> String {
    let raw_before =
        std::str::from_utf8(&r.raw_before[..usize::from(r.raw_before_len)]).unwrap_or("<invalid>");
    let raw_after =
        std::str::from_utf8(&r.raw_after[..usize::from(r.raw_after_len)]).unwrap_or("<invalid>");
    let live_before = std::str::from_utf8(&r.live_before[..usize::from(r.live_before_len)])
        .unwrap_or("<invalid>");
    let live_after =
        std::str::from_utf8(&r.live[..usize::from(r.live_text_len)]).unwrap_or("<invalid>");
    let mut out = String::new();
    let _ = write!(
        out,
        "seq={} vk={} scan={} flags=0x{:08X} ({}) time={} extra=0x{:X} mods={} layout=0x{:X} key={:?} down={} mode_before={} mode_after={} effect=",
        r.seq,
        r.vk,
        r.scan,
        r.flags,
        input::describe_hook_flags(r.flags),
        r.time,
        r.extra,
        format_modifiers(r.mods),
        r.layout,
        r.key,
        u8::from(r.is_down),
        format_mode(r.mode_before),
        format_mode(r.mode_after),
    );
    match r.effect {
        Effect::Pass => out.push_str("Pass"),
        Effect::Eat => out.push_str("Eat"),
        Effect::ModeChanged { vn } => {
            let _ = write!(out, "ModeChanged{{vn={vn}}}");
        }
        Effect::Replace { backspaces, text } => {
            let _ = write!(
                out,
                "Replace{{backspaces={backspaces},text={:?}}}",
                text.as_str()
            );
        }
    }
    let _ = write!(
        out,
        " reason={} swallow={} queued={} deferred={} raw_before={raw_before:?} raw_after={raw_after:?} live_before={live_before:?} live_after={live_after:?} live_len_before={} live_len={}",
        reason_label(r),
        u8::from(r.swallow),
        u8::from(r.queued),
        u8::from(r.deferred),
        r.live_len_before,
        r.live_len
    );
    out
}

/// EN: Whether a key-down in V mode may need one Replace slot in the outbox (B8 pre-check).
/// VI: Phím-down ở V mode có thể cần một slot Replace trong outbox hay không (pre-check B8).
fn policy_may_need_outbox(vn: bool, is_down: bool, key: Key) -> bool {
    if !vn || !is_down {
        return false;
    }
    match key {
        Key::Backspace => true,
        Key::Char(ch) => Key::is_word_char(ch),
        _ => false,
    }
}

/// EN: B8 — after an outbox-full fallback, clears composition history so later keys do not
/// EN: backspace text that passed through raw; keeps the V/E mode.
/// VI: B8 — sau fallback outbox đầy, xoá lịch sử soạn để phím sau không backspace nhầm chữ đã
/// VI: đi xuyên thô; giữ nguyên chế độ V/E.
fn reset_session_after_overflow(st: &mut SessionState) {
    let vn = st.is_vn();
    *st = SessionState::new();
    let _ = st.set_vn(vn);
}

/// EN: Per-event key-log gate (A1/H6). Only a debug-on key-down proven Safe may be recorded;
/// EN: unsafe focus (Password/Unknown) clears both rings; everything else is ignored.
/// VI: Cổng log phím theo sự kiện (A1/H6). Chỉ phím-down lúc debug bật đã chứng minh Safe mới
/// VI: được ghi; focus không an toàn (Password/Unknown) xoá cả hai ring; còn lại bỏ qua.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyLogGate {
    Ignore,
    Record,
    Clear,
}

/// EN: Pure gate decision from debug flag, key direction and the callback's safety proof.
/// VI: Quyết định thuần của cổng từ cờ debug, chiều phím và bằng chứng an toàn từ callback.
fn key_log_gate(debug: bool, is_down: bool, key_log_safe: bool) -> KeyLogGate {
    if !debug {
        KeyLogGate::Ignore
    } else if !key_log_safe {
        // EN: Clear even on key-up: a focus change to Password/Unknown must scrub old entries.
        // VI: Xoá cả ở key-up: focus đổi sang Password/Unknown phải xoá mục cũ.
        KeyLogGate::Clear
    } else if is_down {
        KeyLogGate::Record
    } else {
        KeyLogGate::Ignore
    }
}

/// EN: Policy for one key; returns Pass / Swallow / Defer for the hook.
/// VI: Policy cho một phím; trả Pass / Swallow / Defer cho hook.
/// EN: With debug log on, records one fixed-size key entry and posts a flush; no I/O here.
/// VI: Khi debug log bật, ghi một bản ghi phím cố định rồi đẩy yêu cầu flush; không I/O ở đây.
#[allow(clippy::too_many_lines)]
fn on_hook_key(ev: KeyEvent, info: hook::KeyEventInfo) -> hook::KeyAction {
    let vk = info.vk;
    // EN: `load_full` is a lock-free Arc clone (no heap allocation) and sees hot-reloaded config.
    // VI: `load_full` là phép clone Arc không lock (không cấp phát heap) và thấy config vừa reload.
    let cfg = CFG.load_full();
    // EN: D15 — modifier-only hotkey (vk=0) is detected on physical events inside the hook budget.
    // VI: D15 — hotkey chỉ modifier (vk=0) được dò trên sự kiện vật lý trong ngân sách hook.
    let modifier_only = hotkey::is_modifier_only(cfg.hotkey.vk);
    let required = hotkey::Modifiers {
        ctrl: cfg.hotkey.ctrl,
        shift: cfg.hotkey.shift,
        alt: cfg.hotkey.alt,
        win: cfg.hotkey.win,
    };
    let toggled_by_chord = CHORD_TRACKER.with(|cell| {
        let mut tracker = cell.get();
        let fired = tracker.observe(vk, ev.is_down, required, modifier_only);
        cell.set(tracker);
        fired
    });
    if toggled_by_chord {
        uvi_win::tray::request_toggle_mode();
    }
    let ctx = Context::new(cfg.render_cfg());
    let debug = uvi_win::log::is_debug();
    let log_seq = if debug && ev.is_down {
        KEY_SEQ.fetch_add(1, Ordering::Relaxed)
    } else {
        0
    };
    let mut swallow = false;
    let mut pass_effect = false;
    let mut in_vn = true;
    let mut mode_after = true;
    let mut queued = false;
    let mut effect_for_log = Effect::Pass;
    let mut raw_before = [0u8; RAW_TEXT_MAX];
    let mut raw_before_len = 0u16;
    let mut raw_after = [0u8; RAW_TEXT_MAX];
    let mut raw_after_len = 0u16;
    let mut live_before = [0u8; LIVE_TEXT_MAX];
    let mut live_before_len = 0u16;
    let mut live_len_before = 0u32;
    let mut live_buf = [0u8; LIVE_TEXT_MAX];
    let mut live_text_len = 0u16;
    let mut live_len = 0u32;
    let mut outbox_fallback = false;

    SESSION.with(|cell| {
        // EN: `try_borrow_mut`, not `borrow_mut`: the hook must not panic (R12).
        // VI: `try_borrow_mut` chứ không `borrow_mut`: hook không được panic (R12).
        let Ok(mut st) = cell.try_borrow_mut() else {
            return;
        };
        // EN: Focus changes and mouse button-downs bump the epoch; forget stale word snapshots.
        // VI: Đổi focus và nhấn nút chuột tăng epoch; quên snapshot từ cũ trước khi xử lý phím.
        let epoch = hook::history_epoch();
        let epoch_changed = LAST_HISTORY_EPOCH.with(|last| last.replace(epoch) != epoch);
        if epoch_changed {
            st.forget_history();
        }
        in_vn = st.is_vn();
        if debug {
            live_len_before = u32::try_from(st.live_len()).unwrap_or(u32::MAX);
            let (buf, n) = pack_live_text(st.live_text());
            live_before = buf;
            live_before_len = n;
            raw_before_len = u16::try_from(st.raw_text_into(&mut raw_before)).unwrap_or(u16::MAX);
        }
        if policy_may_need_outbox(in_vn, ev.is_down, ev.key) && !hook::outbox_has_room() {
            // EN: B8 — no outbox slot for a possible Replace: do not run policy (so no lost
            // EN: effect), clear stale composition and let the original key pass through.
            // VI: B8 — không còn slot outbox cho Replace có thể xảy ra: không chạy policy (khỏi
            // VI: mất effect), xoá trạng thái soạn cũ và cho phím gốc đi xuyên.
            reset_session_after_overflow(&mut st);
            outbox_fallback = true;
        } else {
            let mut have_effect = false;
            let mut replace_enqueue_failed = false;
            for effect in &on_key(&mut st, ev, &ctx) {
                match effect {
                    Effect::Pass | Effect::ModeChanged { .. } => pass_effect = true,
                    Effect::Eat => swallow = true,
                    Effect::Replace { .. } => {
                        if hook::enqueue_effect(log_seq, effect) {
                            queued = true;
                            swallow = true;
                        } else {
                            replace_enqueue_failed = true;
                        }
                    }
                }
                if !have_effect && !matches!(effect, Effect::ModeChanged { .. }) {
                    effect_for_log = *effect;
                    have_effect = true;
                }
            }
            if replace_enqueue_failed {
                // EN: Defensive B8 fallback if the outbox filled between pre-check and enqueue:
                // EN: never swallow a Replace that was not queued; clear stale state and pass.
                // VI: Fallback B8 phòng hờ nếu outbox đầy giữa pre-check và enqueue: không bao
                // VI: giờ nuốt Replace chưa xếp được; xoá trạng thái cũ và cho phím đi xuyên.
                reset_session_after_overflow(&mut st);
                outbox_fallback = true;
                queued = false;
                swallow = false;
                pass_effect = false;
                effect_for_log = Effect::Pass;
            }
        }
        mode_after = st.is_vn();
        // EN: Only snapshot live text and length when debug logging is on.
        // VI: Chỉ chụp text đang gõ và độ dài khi debug log đang bật.
        if debug {
            let (buf, n) = pack_live_text(st.live_text());
            live_buf = buf;
            live_text_len = n;
            live_len = u32::try_from(st.live_len()).unwrap_or(u32::MAX);
            raw_after_len = u16::try_from(st.raw_text_into(&mut raw_after)).unwrap_or(u16::MAX);
        }
    });
    if outbox_fallback {
        hook::note_outbox_full_fallback();
    }

    // EN: If policy says Pass while output work is pending/in flight, swallow now and let the
    // hook replay the raw key after that output. Otherwise a Pass key (space, Enter, arrow)
    // can reach the app before the earlier queued Replace characters (ordering bug 2026-12-19).
    // VI: Nếu policy trả Pass trong khi output đang chờ/đang gửi thì nuốt bây giờ và để hook
    // phát lại phím gốc sau output đó. Nếu không, phím Pass (space, Enter, mũi tên) có thể tới
    // app trước các ký tự Replace đang chờ (bug thứ tự 2026-12-19).
    // EN: Never defer in E mode: R8 requires 100% pass-through; mode switch flushes outputs first.
    // VI: Không bao giờ hoãn ở E mode: R8 đòi pass-through 100%; đổi mode đã flush output trước.
    let defer = !outbox_fallback && !swallow && pass_effect && in_vn && output_busy();
    if queued || defer {
        OUTPUT_BUSY.with(|busy| busy.set(true));
    }

    match key_log_gate(debug, ev.is_down, info.key_log_safe) {
        KeyLogGate::Record => {
            // EN: P3.5 replay ring — one entry per key-down (key + Effect + live text); `try_lock` only, no I/O (R12).
            // VI: Ring replay P3.5 — một mục mỗi lần nhấn phím (phím + Effect + live text); chỉ `try_lock`, không I/O (R12).
            let live = std::str::from_utf8(&live_buf[..usize::from(live_text_len)]).unwrap_or("");
            uvi_win::replay::record(vk, ev.key, ev.is_down, effect_for_log, live);

            // EN: Fixed-size ring write + atomic seq only — no heap, no I/O, no blocking lock (R12).
            // VI: Chỉ ghi ring cố định + atomic seq — không heap, không I/O, không lock chờ (R12).
            let record = KeyLogRecord {
                seq: log_seq,
                vk,
                scan: info.scan,
                flags: info.flags,
                time: info.time,
                extra: info.extra,
                mods: info.mods,
                layout: info.layout,
                key: ev.key,
                is_down: ev.is_down,
                mode_before: in_vn,
                mode_after,
                effect: effect_for_log,
                swallow,
                queued,
                deferred: defer,
                raw_before,
                raw_before_len,
                raw_after,
                raw_after_len,
                live_before,
                live_before_len,
                live: live_buf,
                live_text_len,
                live_len_before,
                live_len,
            };
            // EN: Shared fixed ring with `try_lock`; the main/tray thread drains/formats/writes (B7).
            // VI: Ring cố định dùng chung với `try_lock`; thread main/tray drain/định dạng/ghi (B7).
            match KEY_LOG.try_lock() {
                Ok(mut ring) => {
                    if ring.push(&record) {
                        hook::note_log_drop();
                    }
                }
                Err(_) => hook::note_log_drop(),
            }
        }
        KeyLogGate::Clear => {
            // EN: A1/H6 — focus is not proven Safe (Password/Unknown): never record this event and
            // EN: scrub both rings now, using try_lock only (no blocking, no I/O in the callback).
            // VI: A1/H6 — focus chưa chứng minh Safe (Password/Unknown): không ghi sự kiện này và
            // VI: xoá ngay cả hai ring, chỉ dùng try_lock (không chờ lock, không I/O trong callback).
            uvi_win::replay::clear_nonblocking();
            if let Ok(mut ring) = KEY_LOG.try_lock() {
                ring.clear();
            }
        }
        KeyLogGate::Ignore => {}
    }

    if queued || debug || defer {
        // EN: Post only an empty message — no I/O, no SendInput in the callback.
        // VI: Chỉ đẩy một message rỗng — không I/O, không SendInput trong callback.
        hook::request_output_flush();
    }
    if swallow {
        hook::KeyAction::Swallow
    } else if defer {
        hook::KeyAction::Defer
    } else {
        hook::KeyAction::Pass
    }
}

/// EN: Apply all queued outbox actions in FIFO order (effects and deferred raw keys together);
/// runs on the hook thread, outside the callback.
/// VI: Gửi toàn bộ hành động trong outbox theo thứ tự FIFO (effect và phím gốc đã hoãn xen đúng
/// thứ tự); chạy trên thread hook, ngoài callback.
///
/// EN: Copy the outbox out and clear it **before** `SendInput`: Windows can dispatch the next hook
/// callback reentrantly during `SendInput`; new actions are appended and drained on the next loop
/// iteration. Keeping effects and Pass keys in one FIFO preserves their original order.
/// VI: Chép outbox ra rồi xoá **trước** khi `SendInput`: Windows có thể gọi callback hook kế tiếp
/// xen ngang trong lúc `SendInput`; hành động mới được nối đuôi và drain ở vòng sau. Một FIFO
/// chung cho effect và phím Pass giữ đúng thứ tự gốc (bug ký tự lạc/thứ tự 2026-12-19).
fn log_send_outcome(input_seq: Option<u64>, kind: &str, outcome: output::SendOutcome) {
    if outcome.expected == 0 {
        return;
    }
    let seq = input_seq.map_or_else(|| "-".to_owned(), |value| value.to_string());
    let admin = if outcome.sent == outcome.expected {
        String::new()
    } else {
        format!(
            " fg_high={:?} self_high={:?}",
            uvi_win::foreground_high_integrity(),
            uvi_win::self_high_integrity()
        )
    };
    uvi_win::log_debug!(
        "out: input_seq={seq} kind={kind} expected={} sent={} error=0x{:08X}{admin}",
        outcome.expected,
        outcome.sent,
        outcome.error
    );
}

fn send_kind_label(kind: u8) -> &'static str {
    match kind {
        SEND_KIND_BACKSPACES => "backspaces",
        SEND_KIND_TEXT => "text",
        _ => "raw",
    }
}

/// EN: Queue one non-empty `SendInput` outcome without file I/O or blocking on the hook thread (B7).
/// VI: Xếp một kết quả `SendInput` khác rỗng, không I/O file hay chờ khóa trên thread hook (B7).
fn queue_send_outcome(input_seq: Option<u64>, kind: u8, outcome: output::SendOutcome) {
    if outcome.expected == 0 {
        return;
    }
    let record = SendLogRecord {
        seq: input_seq.unwrap_or(0),
        has_seq: input_seq.is_some(),
        kind,
        expected: outcome.expected,
        sent: outcome.sent,
        error: outcome.error,
    };
    match SEND_LOGS.try_lock() {
        Ok(mut ring) => {
            if ring.push(&record) {
                SEND_LOG_DROPS.fetch_add(1, Ordering::Relaxed);
            }
        }
        Err(_) => {
            SEND_LOG_DROPS.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// EN: Drain queued `SendInput` outcomes on the main/tray thread and write their debug lines (B7).
/// VI: Drain kết quả `SendInput` đã xếp hàng trên thread main/tray và ghi dòng debug (B7).
fn drain_send_logs() {
    let mut batch = [EMPTY_SEND_LOG; SEND_LOG_CAP];
    let n = {
        let mut ring = SEND_LOGS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        ring.take_into(&mut batch)
    };
    for record in &batch[..n] {
        let outcome = output::SendOutcome {
            expected: record.expected,
            sent: record.sent,
            error: record.error,
        };
        let seq = record.has_seq.then_some(record.seq);
        log_send_outcome(seq, send_kind_label(record.kind), outcome);
    }
}

#[allow(clippy::large_stack_arrays)]
fn flush_pending() {
    let mut batch = [hook::OutAction::Effect {
        seq: 0,
        effect: Effect::Pass,
    }; hook::OUTBOX_CAP];
    loop {
        let n = hook::take_outbox(&mut batch);
        for action in &batch[..n] {
            match action {
                hook::OutAction::Effect { seq, effect } => {
                    let outcome = output::apply(effect);
                    queue_send_outcome(Some(*seq), SEND_KIND_BACKSPACES, outcome.backspaces);
                    queue_send_outcome(Some(*seq), SEND_KIND_TEXT, outcome.text);
                    hook::note_output();
                    REPLACES.fetch_add(1, Ordering::Relaxed);
                }
                hook::OutAction::RawKey { vk, scan, flags } => {
                    let outcome = output::send_raw(*vk, *scan, *flags);
                    queue_send_outcome(None, SEND_KIND_RAW, outcome);
                }
            }
        }
        if n == 0 {
            break;
        }
    }
    OUTPUT_BUSY.with(|busy| busy.set(false));
    // EN: No file I/O on the hook thread: ask main/tray to drain send outcomes and key log (B7).
    // VI: Không I/O file trên thread hook: nhờ main/tray drain kết quả gửi và key log (B7).
    uvi_win::tray::notify_diagnostics(uvi_win::tray::DiagKind::Drain);
}

/// EN: Drain the shared key-log ring on the main/tray thread, outside the callback (B7).
/// VI: Drain ring log phím dùng chung trên thread main/tray, ngoài callback (B7).
#[allow(clippy::large_stack_arrays)]
fn drain_key_log() {
    let mut batch = [EMPTY_RECORD; KEY_LOG_CAP];
    let n = {
        let mut ring = KEY_LOG
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        ring.take_into(&mut batch)
    };
    if n == 0 {
        return;
    }
    // EN: H6 (R13/A1): unless focus is proven Safe, write only a masked line — no vk, key,
    // EN: effect or text. Password and Unknown both refuse (not only ES_PASSWORD).
    // VI: H6 (R13/A1): trừ khi focus được chứng minh Safe, chỉ ghi dòng che — không vk, phím,
    // VI: effect hay text. Cả Password lẫn Unknown đều từ chối (không chỉ ES_PASSWORD).
    let (app, app_changed) = focus::observe_foreground();
    if !app.key_log_safe {
        uvi_win::replay::clear();
        uvi_win::log_debug!("key: focus not proven safe: key details hidden");
        return;
    }
    if app_changed {
        uvi_win::log_debug!("app: {}", app.fields());
    }
    for rec in &batch[..n] {
        uvi_win::log_debug!(
            "key: {} app={:?} pid={} focus_class={:?}",
            format_record(rec),
            app.exe,
            app.pid,
            app.focus_class
        );
    }
}

/// EN: Main/tray diagnostics handler (B7): drains deferred lines, callback-panic records, send
/// EN: outcomes and key-log records; writes the heartbeat on timer signals; exits on hook fatal.
/// VI: Bộ xử lý chẩn đoán chính/tray (B7): drain dòng hoãn, bản ghi panic callback, kết quả gửi
/// VI: và key-log; ghi nhịp tim khi có tín hiệu timer; thoát khi thread hook chí mạng.
fn handle_diagnostics(kind: uvi_win::tray::DiagKind) {
    uvi_win::log::flush_deferred();
    crash::drain_callback_panics();
    drain_send_logs();
    drain_key_log();
    if kind == uvi_win::tray::DiagKind::Heartbeat {
        hook::log_heartbeat();
    }
    if FATAL_EXIT.swap(false, Ordering::AcqRel) {
        // EN: The hook-loop reason was flushed above; exit from the main/tray thread (B7).
        // VI: Lý do vòng lặp hook đã được flush ở trên; thoát từ thread main/tray (B7).
        std::process::exit(1);
    }
}

/// Mô tả phím tắt cho dòng log lúc khởi động.
fn describe_hotkey(hk: &uvi_config::Hotkey) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if hk.ctrl {
        parts.push("Ctrl");
    }
    if hk.shift {
        parts.push("Shift");
    }
    if hk.alt {
        parts.push("Alt");
    }
    if hk.win {
        parts.push("Win");
    }
    let key = match hk.vk {
        0 => "(blank)".to_string(),
        0x20 => "Space".to_string(),
        vk => format!("VK{vk}"),
    };
    parts.push(&key);
    parts.join("+")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::large_stack_arrays)]

    use super::*;

    fn record_with_seq(seq: u64) -> KeyLogRecord {
        KeyLogRecord {
            seq,
            ..EMPTY_RECORD
        }
    }

    fn raw(text: &str) -> ([u8; RAW_TEXT_MAX], u16) {
        let mut buf = [0u8; RAW_TEXT_MAX];
        let n = text.len().min(RAW_TEXT_MAX);
        buf[..n].copy_from_slice(&text.as_bytes()[..n]);
        (buf, u16::try_from(n).expect("vua u16"))
    }

    /// EN: The log line must expose every field needed to diagnose stray characters.
    /// VI: Dòng log phải có đủ mọi trường cần để chẩn đoán ký tự lạc.
    #[test]
    fn l1_format_record_includes_all_diagnostic_fields() {
        let mut st = SessionState::new();
        let ctx = Context::default();
        // EN: First key sets the shadow to "d"; the second `dd` renders "đ" via Replace.
        // VI: Phím đầu đặt shadow thành "d"; `dd` lần hai render "đ" bằng Replace.
        let _ = on_key(&mut st, KeyEvent::char('d'), &ctx);
        let effects = on_key(&mut st, KeyEvent::char('d'), &ctx);
        let effect = effects
            .iter()
            .copied()
            .find(|e| matches!(e, Effect::Replace { .. }))
            .expect("dd phai sinh Replace");
        let (buf, live_text_len) = pack_live_text(st.live_text());
        let (live_before, live_before_len) = pack_live_text("d");
        let (raw_before, raw_before_len) = raw("d");
        let (raw_after, raw_after_len) = raw("dd");
        let rec = KeyLogRecord {
            seq: 7,
            vk: 0x44,
            scan: 0x20,
            flags: 0x0000_0010,
            time: 1234,
            extra: 0x7576_6900,
            mods: input::MOD_SHIFT | input::MOD_CAPS,
            layout: 0x0409,
            key: Key::Char('d'),
            is_down: true,
            mode_before: true,
            mode_after: true,
            effect,
            swallow: true,
            queued: true,
            deferred: false,
            raw_before,
            raw_before_len,
            raw_after,
            raw_after_len,
            live_before,
            live_before_len,
            live: buf,
            live_text_len,
            live_len_before: 1,
            live_len: u32::try_from(st.live_len()).expect("vua u32"),
        };
        let formatted = format_record(&rec);
        assert!(formatted.contains("seq=7"), "{formatted}");
        assert!(formatted.contains("vk=68"), "{formatted}");
        assert!(formatted.contains("scan=32"), "{formatted}");
        assert!(
            formatted.contains("flags=0x00000010 (injected)"),
            "{formatted}"
        );
        assert!(formatted.contains("time=1234"), "{formatted}");
        assert!(formatted.contains("extra=0x75766900"), "{formatted}");
        assert!(formatted.contains("mods=shift+caps"), "{formatted}");
        assert!(formatted.contains("layout=0x409"), "{formatted}");
        assert!(formatted.contains("key=Char('d')"), "{formatted}");
        assert!(formatted.contains("down=1"), "{formatted}");
        assert!(formatted.contains("mode_before=V"), "{formatted}");
        assert!(formatted.contains("mode_after=V"), "{formatted}");
        assert!(
            formatted.contains("effect=Replace{backspaces=1,text=\"đ\"}"),
            "{formatted}"
        );
        assert!(formatted.contains("reason=replace"), "{formatted}");
        assert!(formatted.contains("swallow=1"), "{formatted}");
        assert!(formatted.contains("deferred=0"), "{formatted}");
        assert!(formatted.contains("raw_before=\"d\""), "{formatted}");
        assert!(formatted.contains("raw_after=\"dd\""), "{formatted}");
        assert!(formatted.contains("live_before=\"d\""), "{formatted}");
        assert!(formatted.contains("live_after=\"đ\""), "{formatted}");
        assert!(formatted.contains("live_len_before=1"), "{formatted}");
        assert!(formatted.contains("live_len=2"), "{formatted}");
    }

    /// EN: Coarse reason labels distinguish E-mode pass, commit pass, Eat and insert.
    /// VI: Nhãn lý do mức thô phân biệt E-mode pass, commit pass, Eat và insert.
    #[test]
    fn l1_reason_label_covers_mode_and_effect_classes() {
        let e_mode = KeyLogRecord {
            mode_before: false,
            mode_after: false,
            ..EMPTY_RECORD
        };
        assert_eq!(reason_label(&e_mode), "e_mode_pass");
        let commit = KeyLogRecord {
            live_before_len: 2,
            ..EMPTY_RECORD
        };
        assert_eq!(reason_label(&commit), "commit_pass");
        let eat = KeyLogRecord {
            effect: Effect::Eat,
            ..EMPTY_RECORD
        };
        assert_eq!(reason_label(&eat), "swallow");
        let changed = KeyLogRecord {
            mode_before: true,
            mode_after: false,
            ..EMPTY_RECORD
        };
        assert_eq!(reason_label(&changed), "mode_changed");
    }

    /// EN: Ring keeps FIFO order and overwrites the oldest record when full without panic.
    /// VI: Ring giữ thứ tự FIFO và ghi đè bản cũ nhất khi đầy mà không panic.
    #[test]
    fn l1_key_log_ring_keeps_fifo_and_overwrites_oldest() {
        let mut ring = KeyLogRing::new();
        let cap = u64::try_from(KEY_LOG_CAP).expect("vua u64");
        for seq in 0..cap {
            assert!(!ring.push(&record_with_seq(seq)));
        }
        assert!(ring.push(&record_with_seq(cap)));
        let mut out = [EMPTY_RECORD; KEY_LOG_CAP];
        assert_eq!(ring.take_into(&mut out), KEY_LOG_CAP);
        assert_eq!(out[0].seq, 1);
        assert_eq!(out[KEY_LOG_CAP - 1].seq, cap);
        assert_eq!(ring.take_into(&mut out), 0);
    }

    /// EN: Live text copy stays on a UTF-8 boundary and never exceeds the fixed buffer.
    /// VI: Bản sao text đang gõ cắt đúng biên UTF-8 và không vượt bộ đệm cố định.
    #[test]
    fn l1_pack_live_text_truncates_on_boundary() {
        let text = format!("a{}", "đ".repeat(80));
        let (buf, n) = pack_live_text(&text);
        let n = usize::from(n);
        // EN: 128 falls inside the next `đ` pair, so the cut must land at exactly 127 bytes.
        // VI: 128 rơi vào giữa cặp `đ` kế tiếp, nên điểm cắt phải dừng đúng 127 byte.
        assert_eq!(n, 127);
        assert_eq!(
            std::str::from_utf8(&buf[..n]).expect("cat dung bien"),
            &text[..n]
        );
        // EN: Short text must be copied whole.
        // VI: Chuỗi ngắn phải được chép nguyên vẹn.
        let short = "việt";
        let (short_buf, short_n) = pack_live_text(short);
        assert_eq!(
            std::str::from_utf8(&short_buf[..usize::from(short_n)]).expect("nguyen ven"),
            short
        );
    }

    /// EN: Pass/Eat effects and key-up records still render the diagnostic fields correctly.
    /// VI: Effect Pass/Eat và bản ghi key-up vẫn in đúng các trường chẩn đoán.
    #[test]
    fn l1_format_record_covers_pass_eat_and_key_up() {
        let pass = KeyLogRecord {
            seq: 1,
            vk: 0x41,
            key: Key::Char('a'),
            is_down: false,
            effect: Effect::Pass,
            ..EMPTY_RECORD
        };
        let pass_line = format_record(&pass);
        assert!(pass_line.contains("down=0"), "{pass_line}");
        assert!(pass_line.contains("effect=Pass"), "{pass_line}");
        assert!(pass_line.contains("key=Char('a')"), "{pass_line}");

        let eat = KeyLogRecord {
            seq: 2,
            vk: 0x08,
            key: Key::Backspace,
            is_down: true,
            effect: Effect::Eat,
            ..EMPTY_RECORD
        };
        let eat_line = format_record(&eat);
        assert!(eat_line.contains("effect=Eat"), "{eat_line}");
        assert!(eat_line.contains("key=Backspace"), "{eat_line}");
    }

    /// EN: Ring keeps FIFO order across partial drains and repeated wraps.
    /// VI: Ring giữ thứ tự FIFO qua nhiều lần drain một phần và nhiều vòng ghi đè.
    #[test]
    fn l1_key_log_ring_keeps_fifo_across_partial_drains() {
        let mut ring = KeyLogRing::new();
        let cap = u64::try_from(KEY_LOG_CAP).expect("vua u64");
        for seq in 0..5 {
            assert!(!ring.push(&record_with_seq(seq)));
        }
        let mut out = [EMPTY_RECORD; KEY_LOG_CAP];
        assert_eq!(ring.take_into(&mut out), 5);
        assert_eq!(out[0].seq, 0);
        assert_eq!(out[4].seq, 4);
        for seq in 5..(5 + cap + 3) {
            ring.push(&record_with_seq(seq));
        }
        assert_eq!(ring.take_into(&mut out), KEY_LOG_CAP);
        assert_eq!(out[0].seq, 8);
        assert_eq!(out[KEY_LOG_CAP - 1].seq, cap + 7);
    }

    /// EN: A12 beep decision follows `features.beep_on_switch` (default off).
    /// VI: Quyết định bíp A12 theo `features.beep_on_switch` (mặc định tắt).
    #[test]
    fn a12_beep_enabled_follows_feature_flag() {
        let mut cfg = Config::default();
        assert!(!cfg.features.beep_on_switch);
        assert!(!beep_enabled(&cfg));

        cfg.features.beep_on_switch = true;
        assert!(beep_enabled(&cfg));
    }

    /// EN: `vk = 0` is modifier-only and stays 0; non-zero keys keep their value.
    /// VI: `vk = 0` là chỉ tổ hợp modifier và giữ nguyên 0; phím khác giữ nguyên giá trị.
    #[test]
    fn g1_hotkey_vk_zero_is_modifier_only() {
        let mut cfg = Config::default();
        let (mods, vk) = effective_hotkey(&cfg);
        assert_eq!(vk, 0);
        assert!(mods.ctrl && mods.shift && !mods.alt && !mods.win);
        assert_eq!(describe_hotkey(&cfg.hotkey), "Ctrl+Shift+(blank)");

        cfg.hotkey.vk = 0x41;
        cfg.hotkey.ctrl = false;
        cfg.hotkey.alt = true;
        let (mods, vk) = effective_hotkey(&cfg);
        assert_eq!(vk, 0x41);
        assert!(!mods.ctrl && mods.shift && mods.alt && !mods.win);
    }

    /// EN: J2 — startup mode follows `ui.default_mode`; legacy default is V.
    /// VI: J2 — chế độ khởi động theo `ui.default_mode`; mặc định cũ là V.
    #[test]
    fn j2_default_mode_selects_startup_vn() {
        let mut cfg = Config::default();
        assert!(default_vn(&cfg));
        cfg.ui.default_mode = DefaultMode::E;
        assert!(!default_vn(&cfg));
    }

    /// EN: D15 — config theme maps to the Win32 menu theme enum.
    /// VI: D15 — theme trong config ánh xạ sang enum theme menu Win32.
    #[test]
    fn i3_config_theme_maps_to_menu_theme() {
        assert_eq!(
            menu_theme(ThemeMode::System),
            uvi_win::theme::MenuTheme::System
        );
        assert_eq!(
            menu_theme(ThemeMode::Light),
            uvi_win::theme::MenuTheme::Light
        );
        assert_eq!(menu_theme(ThemeMode::Dark), uvi_win::theme::MenuTheme::Dark);
    }

    /// EN: D23 — tray menu language follows `ui.language`, independently of the V/E mode.
    /// VI: D23 — ngôn ngữ menu tray theo `ui.language`, độc lập với chế độ V/E.
    #[test]
    fn d23_tray_menu_language_follows_ui_language() {
        assert_eq!(
            tray_menu_language(Language::Vi),
            uvi_win::tray::MenuLanguage::Vietnamese
        );
        assert_eq!(
            tray_menu_language(Language::En),
            uvi_win::tray::MenuLanguage::English
        );
    }

    /// EN: Thread-C reload republishes the parsed config and toggles the log debug flag.
    /// VI: Reload của thread C công bố lại config đã đọc và bật/tắt cờ debug log.
    #[test]
    fn p3_hot_reload_replaces_shared_config_and_debug_flag() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("reload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            r#"
version = 1

[input]
code_table = "unicode_compound"
modern_ortho = false

[features]
beep_on_switch = true
debug_log = true

[hotkey]
ctrl = false
shift = true
alt = true
win = false
vk = 65

[ui]
icon_style = "color"
language = "en"
theme = "dark"
default_mode = "e"
"#,
        )
        .expect("ghi config tam");

        let old_debug = uvi_win::log::is_debug();
        reload_config(&path);
        let cfg = CFG.load_full();
        assert!(cfg.features.debug_log);
        assert!(cfg.features.beep_on_switch);
        assert!(!cfg.input.modern_ortho);
        assert_eq!(cfg.input.code_table, uvi_config::CodeTable::UnicodeCompound);
        assert_eq!(cfg.hotkey.vk, 65);
        assert_eq!(cfg.ui.icon_style, uvi_config::IconStyle::Auto);
        assert_eq!(cfg.ui.language, uvi_config::Language::En);
        assert_eq!(cfg.ui.theme, ThemeMode::Dark);
        assert_eq!(cfg.ui.default_mode, DefaultMode::E);
        assert!(uvi_win::log::is_debug());

        // EN: B2 — malformed or empty/truncated writes must keep the previous good snapshot.
        // VI: B2 — lần ghi hỏng hoặc rỗng/cụt phải giữ snapshot tốt trước đó.
        std::fs::write(&path, "day khong phai toml {{{").expect("ghi config hong");
        reload_config(&path);
        assert_eq!(
            CFG.load_full().input.code_table,
            uvi_config::CodeTable::UnicodeCompound
        );
        assert!(CFG.load_full().features.debug_log);
        assert!(uvi_win::log::is_debug());

        std::fs::write(&path, "").expect("ghi config rong");
        reload_config(&path);
        assert_eq!(
            CFG.load_full().input.code_table,
            uvi_config::CodeTable::UnicodeCompound
        );
        assert!(CFG.load_full().features.debug_log);
        assert!(uvi_win::log::is_debug());

        // EN: Restore process-wide state so other tests do not depend on this one.
        // VI: Khôi phục trạng thái toàn process để test khác không phụ thuộc test này.
        uvi_win::log::set_debug(old_debug);
        CFG.store(Arc::new(Config::default()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// EN: B7 — the send-outcome ring handed to the main/tray thread keeps FIFO and counts drops.
    /// VI: B7 — ring kết quả gửi chuyển cho thread main/tray giữ FIFO và đếm số lần bỏ.
    #[test]
    fn b7_send_log_ring_keeps_fifo_and_overwrites_oldest() {
        let mut ring = SendLogRing::new();
        let cap = u64::try_from(SEND_LOG_CAP).expect("vua u64");
        for seq in 0..cap {
            let record = SendLogRecord {
                seq,
                has_seq: true,
                kind: SEND_KIND_TEXT,
                expected: 2,
                sent: 2,
                error: 0,
            };
            assert!(!ring.push(&record));
        }
        let overflow = SendLogRecord {
            seq: cap,
            has_seq: false,
            kind: SEND_KIND_RAW,
            expected: 1,
            sent: 0,
            error: 87,
        };
        assert!(ring.push(&overflow));
        let mut out = [EMPTY_SEND_LOG; SEND_LOG_CAP];
        assert_eq!(ring.take_into(&mut out), SEND_LOG_CAP);
        assert_eq!(out[0].seq, 1);
        assert_eq!(out[SEND_LOG_CAP - 1].seq, cap);
        assert!(!out[SEND_LOG_CAP - 1].has_seq);
        assert_eq!(out[SEND_LOG_CAP - 1].kind, SEND_KIND_RAW);
        assert_eq!(out[SEND_LOG_CAP - 1].error, 87);
        assert_eq!(ring.take_into(&mut out), 0);
    }

    /// EN: B8 — only V-mode key-downs of word chars or Backspace may need an outbox Replace slot.
    /// VI: B8 — chỉ phím-down ở V mode là ký tự từ hoặc Backspace mới có thể cần slot Replace.
    #[test]
    fn b8_policy_outbox_precheck_only_for_v_mode_replace_keys() {
        assert!(policy_may_need_outbox(true, true, Key::Char('d')));
        assert!(policy_may_need_outbox(true, true, Key::Char('ệ')));
        assert!(policy_may_need_outbox(true, true, Key::Backspace));
        assert!(!policy_may_need_outbox(true, true, Key::Char(' ')));
        assert!(!policy_may_need_outbox(true, true, Key::Enter));
        assert!(!policy_may_need_outbox(true, true, Key::ArrowLeft));
        assert!(!policy_may_need_outbox(true, false, Key::Char('d')));
        assert!(!policy_may_need_outbox(false, true, Key::Char('d')));
        assert!(!policy_may_need_outbox(false, true, Key::Backspace));
    }

    /// EN: B8 — the overflow fallback clears stale composition but preserves the V/E mode.
    /// VI: B8 — fallback tràn xoá trạng thái soạn cũ nhưng giữ nguyên chế độ V/E.
    #[test]
    fn b8_reset_session_after_overflow_clears_composition_and_keeps_mode() {
        let ctx = Context::default();
        let mut vn = SessionState::new();
        let _ = on_key(&mut vn, KeyEvent::char('d'), &ctx);
        let _ = on_key(&mut vn, KeyEvent::char('d'), &ctx);
        assert_ne!(vn.live_text(), "");
        reset_session_after_overflow(&mut vn);
        assert!(vn.is_vn());
        assert_eq!(vn.live_text(), "");
        assert_eq!(vn.live_len(), 0);

        let mut en = SessionState::new();
        let _ = en.set_vn(false);
        let _ = on_key(&mut en, KeyEvent::char('x'), &ctx);
        reset_session_after_overflow(&mut en);
        assert!(!en.is_vn());
        assert_eq!(en.live_text(), "");
        assert_eq!(en.live_len(), 0);
    }

    /// EN: B8 — outbox full: the hook key passes through, session state clears, no Replace is
    /// EN: dropped silently; E mode still passes through 100% with a full outbox.
    /// VI: B8 — outbox đầy: phím đi xuyên, trạng thái phiên được xoá, không âm thầm mất Replace;
    /// VI: E mode vẫn đi xuyên 100% dù outbox đầy.
    #[test]
    fn b8_outbox_full_passes_key_and_clears_session_without_sendinput() {
        let info = hook::KeyEventInfo {
            vk: 0x44,
            scan: 0x20,
            flags: 0,
            time: 0,
            extra: 0,
            mods: 0,
            layout: 0,
            key_log_safe: false,
        };
        let mut buf = [hook::OutAction::Effect {
            seq: 0,
            effect: Effect::Pass,
        }; hook::OUTBOX_CAP];
        let _ = hook::take_outbox(&mut buf);
        SESSION.with(|cell| {
            if let Ok(mut st) = cell.try_borrow_mut() {
                *st = SessionState::new();
            }
        });
        reset_chord_tracker();

        let first = on_hook_key(KeyEvent::char('d'), info);
        assert_eq!(first, hook::KeyAction::Swallow);
        let live_before = SESSION.with(|cell| {
            cell.try_borrow()
                .map_or_default(|st| st.live_text().to_owned())
        });
        assert_eq!(live_before, "d");

        let mut extra = 0u64;
        while hook::enqueue_effect(100 + extra, &Effect::Eat) {
            extra += 1;
        }
        assert!(!hook::outbox_has_room());

        let fallbacks_before = hook::outbox_full_fallbacks();
        let second = on_hook_key(KeyEvent::char('d'), info);
        assert_eq!(second, hook::KeyAction::Pass);
        assert_eq!(hook::outbox_full_fallbacks(), fallbacks_before + 1);
        SESSION.with(|cell| {
            let st = cell.try_borrow().expect("borrow duoc session");
            assert!(st.is_vn());
            assert_eq!(st.live_text(), "");
            assert_eq!(st.live_len(), 0);
        });
        let drained = hook::take_outbox(&mut buf);
        assert_eq!(drained, hook::OUTBOX_CAP);
        assert!(matches!(
            buf[0],
            hook::OutAction::Effect {
                effect: Effect::Replace { .. },
                ..
            }
        ));
        assert!(
            buf[..drained]
                .iter()
                .all(|action| matches!(action, hook::OutAction::Effect { .. }))
        );

        SESSION.with(|cell| {
            if let Ok(mut st) = cell.try_borrow_mut() {
                *st = SessionState::new();
                let _ = st.set_vn(false);
            }
        });
        for i in 0..u64::try_from(hook::OUTBOX_CAP).expect("vua u64") {
            assert!(hook::enqueue_effect(1000 + i, &Effect::Eat));
        }
        assert!(!hook::outbox_has_room());
        let en_result = on_hook_key(KeyEvent::char('d'), info);
        assert_eq!(en_result, hook::KeyAction::Pass);
        assert_eq!(hook::take_outbox(&mut buf), hook::OUTBOX_CAP);

        SESSION.with(|cell| {
            if let Ok(mut st) = cell.try_borrow_mut() {
                *st = SessionState::new();
            }
        });
        reset_chord_tracker();
    }

    /// EN: A1/H6 — the key-log gate records only debug-on key-downs proven Safe; an unsafe focus
    /// EN: (Password/Unknown) clears and debug-off events are ignored.
    /// VI: A1/H6 — cổng log phím chỉ ghi phím-down lúc debug bật đã chứng minh Safe; focus không an
    /// VI: toàn (Password/Unknown) xoá ring, còn sự kiện lúc debug tắt bị bỏ qua.
    #[test]
    fn a1_h6_key_log_gate_records_only_safe_debug_key_down_and_clears_unsafe() {
        assert_eq!(key_log_gate(false, true, true), KeyLogGate::Ignore);
        assert_eq!(key_log_gate(false, true, false), KeyLogGate::Ignore);
        assert_eq!(key_log_gate(false, false, false), KeyLogGate::Ignore);
        assert_eq!(key_log_gate(true, true, true), KeyLogGate::Record);
        assert_eq!(key_log_gate(true, false, true), KeyLogGate::Ignore);
        assert_eq!(key_log_gate(true, true, false), KeyLogGate::Clear);
        assert_eq!(key_log_gate(true, false, false), KeyLogGate::Clear);
    }

    /// EN: A1/H6 — unsafe focus clears the key-log ring; after a password -> normal transition only
    /// EN: the new safe key remains (no stale password record).
    /// VI: A1/H6 — focus không an toàn xoá ring log phím; sau khi chuyển mật khẩu -> thường chỉ
    /// VI: còn phím an toàn mới (không còn bản ghi mật khẩu cũ).
    #[test]
    fn a1_h6_key_log_ring_clear_drops_unsafe_and_stale_records() {
        let mut ring = KeyLogRing::new();
        // EN: A debug-on Safe key-down is recorded.
        // VI: Phím-down an toàn lúc debug bật được ghi.
        if key_log_gate(true, true, true) == KeyLogGate::Record {
            assert!(!ring.push(&KeyLogRecord {
                key: Key::Char('a'),
                ..EMPTY_RECORD
            }));
        }
        assert_eq!(ring.len, 1);
        // EN: A password/unknown event is never recorded; Clear scrubs the previous safe entry.
        // VI: Sự kiện mật khẩu/không rõ không bao giờ được ghi; Clear xoá mục an toàn trước đó.
        assert_eq!(key_log_gate(true, true, false), KeyLogGate::Clear);
        ring.clear();
        assert_eq!(ring.len, 0);
        // EN: The next safe key is the only entry left.
        // VI: Phím an toàn kế tiếp là bản ghi duy nhất còn lại.
        if key_log_gate(true, true, true) == KeyLogGate::Record {
            assert!(!ring.push(&KeyLogRecord {
                key: Key::Char('n'),
                ..EMPTY_RECORD
            }));
        }
        let mut out = [EMPTY_RECORD; KEY_LOG_CAP];
        assert_eq!(ring.take_into(&mut out), 1);
        assert!(matches!(out[0].key, Key::Char('n')));
        assert_eq!(ring.take_into(&mut out), 0);
    }
}
