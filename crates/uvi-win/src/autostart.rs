//! EN: D25 — Windows autostart: HKCU Run for medium mode, Task Scheduler logon task for elevated mode.
//! VI: D25 — tự khởi động Windows: HKCU Run cho quyền thường, task đăng nhập Task Scheduler cho quyền cao.
//!
//! EN: The elevated task needs an already-elevated caller. Nothing here shows a UAC prompt.
//! VI: Task elevated cần tiến trình gọi đã elevated. Không hàm nào ở đây tự hiện UAC.

use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, HANDLE, HLOCAL, LocalFree, VARIANT_FALSE, VARIANT_TRUE,
};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::TaskScheduler::{
    IExecAction, ILogonTrigger, IRegisteredTask, ITaskFolder, ITaskService, TASK_ACTION_EXEC,
    TASK_CREATE_OR_UPDATE, TASK_INSTANCES_IGNORE_NEW, TASK_LOGON_INTERACTIVE_TOKEN,
    TASK_RUNLEVEL_HIGHEST, TASK_TRIGGER_LOGON, TaskScheduler,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Interface, PWSTR};

use crate::WinError;
use crate::com::ComGuard;

/// EN: Exact task name in the Task Scheduler root folder.
/// VI: Tên task chính xác trong thư mục gốc Task Scheduler.
pub const TASK_NAME: &str = "uvi";
/// EN: Wait after logon so the shell and other startup apps are ready.
/// VI: Chờ sau đăng nhập để shell và các ứng dụng khởi động khác sẵn sàng.
const LOGON_DELAY: &str = "PT5S";

fn connect() -> Result<ITaskService, WinError> {
    // SAFETY: EN — create the in-proc Task Scheduler 2.0 service object.
    // SAFETY: VI — tạo đối tượng dịch vụ Task Scheduler 2.0 in-proc.
    let service: ITaskService = unsafe {
        CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(WinError::Win)?
    };
    let empty = VARIANT::default();
    // SAFETY: EN — connect to the local task service with empty server/credential variants.
    // SAFETY: VI — kết nối dịch vụ task cục bộ với các VARIANT server/thông tin đăng nhập rỗng.
    unsafe { service.Connect(&empty, &empty, &empty, &empty) }.map_err(WinError::Win)?;
    Ok(service)
}

fn current_user_sid() -> Result<String, WinError> {
    // SAFETY: EN — query this process token; buffers are sized from the API's own length reply.
    // SAFETY: VI — truy vấn token tiến trình này; bộ đệm có kích thước theo độ dài API trả về.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            std::ptr::from_mut(&mut token),
        )
        .map_err(WinError::Win)?;
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, std::ptr::from_mut(&mut needed));
        if needed == 0 {
            let _ = CloseHandle(token);
            return Err(WinError::NoAutostart);
        }
        let mut buffer = vec![0u8; usize::try_from(needed).map_err(|_| WinError::NoAutostart)?];
        let read = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            std::ptr::from_mut(&mut needed),
        );
        let _ = CloseHandle(token);
        read.map_err(WinError::Win)?;
        let user = std::ptr::read_unaligned(buffer.as_ptr().cast::<TOKEN_USER>());
        let mut raw = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, std::ptr::from_mut(&mut raw))
            .map_err(WinError::Win)?;
        let result = raw.to_string().map_err(|_| WinError::NoAutostart);
        let _ = LocalFree(Some(HLOCAL(raw.0.cast())));
        result
    }
}

/// EN: Current executable path as text; `None` means ownership cannot be proven.
/// VI: Đường dẫn exe hiện tại dạng chuỗi; `None` nghĩa là không thể chứng minh chủ sở hữu.
fn current_exe_text() -> Option<String> {
    std::env::current_exe()
        .ok()
        .map(|exe| exe.to_string_lossy().into_owned())
}

/// EN: Lexically normalizes a Windows path for ownership checks: trims outer spaces/quotes,
/// EN: lowercases, maps `/` to `\`, drops `\\?\`/`\\.\` prefixes, and resolves `.`/`..`.
/// VI: Chuẩn hoá từ vựng đường dẫn Windows để kiểm tra chủ sở hữu: bỏ khoảng trắng/ngoặc kép
/// VI: ngoài cùng, chuyển chữ thường, đổi `/` thành `\`, bỏ tiền tố `\\?\`/`\\.\`, xử lý `.`/`..`.
fn normalize_windows_path(raw: &str) -> String {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .map_or(trimmed, str::trim);
    let lower = unquoted.replace('/', "\\").to_lowercase();
    let (unc, rest) = if let Some(rest) = lower.strip_prefix("\\\\?\\unc\\") {
        (true, rest)
    } else if let Some(rest) = lower.strip_prefix("\\\\?\\") {
        (false, rest)
    } else if let Some(rest) = lower.strip_prefix("\\\\.\\") {
        (false, rest)
    } else if let Some(rest) = lower.strip_prefix("\\\\") {
        (true, rest)
    } else {
        (false, lower.as_str())
    };
    // EN: Keep the UNC server/share or drive root segments from being popped by `..`.
    // VI: Giữ các đoạn server/share của UNC hoặc gốc ổ đĩa để `..` không xoá mất.
    let root_depth = if unc {
        2
    } else {
        usize::from(rest.as_bytes().get(1) == Some(&b':'))
    };
    let mut components: Vec<&str> = Vec::new();
    for component in rest.split('\\') {
        match component {
            "" | "." => {}
            ".." => {
                if components.len() > root_depth {
                    components.pop();
                }
            }
            _ => components.push(component),
        }
    }
    let mut normalized = if unc {
        String::from("\\\\")
    } else {
        String::new()
    };
    normalized.push_str(&components.join("\\"));
    normalized
}

/// EN: Windows path equality: identical after normalization, ignoring case and separators.
/// VI: So khớp đường dẫn Windows: giống nhau sau chuẩn hoá, không phân biệt hoa thường và dấu phân cách.
fn windows_paths_match(left: &str, right: &str) -> bool {
    let left = normalize_windows_path(left);
    !left.is_empty() && left == normalize_windows_path(right)
}

/// EN: A task is ours only when it has actions and every action path runs the current exe.
/// VI: Task là của ta chỉ khi có action và mọi action path đều chạy đúng exe hiện tại.
fn actions_belong_to_exe(action_paths: &[String], current_exe: &str) -> bool {
    !action_paths.is_empty()
        && action_paths
            .iter()
            .all(|path| windows_paths_match(path, current_exe))
}

/// EN: True when a COM error means the task does not exist (file-not-found).
/// VI: Đúng khi lỗi COM nghĩa là task không tồn tại (file-not-found).
fn is_task_missing(error: &windows::core::Error) -> bool {
    error.code() == windows::core::HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0)
}

/// EN: Reads the action paths of a registered task. `None` means an action is not an executable
/// EN: action or cannot be read, so ownership cannot be proven.
/// VI: Đọc đường dẫn action của task đã đăng ký. `None` nghĩa là có action không phải executable
/// VI: hoặc không đọc được, nên không thể chứng minh chủ sở hữu.
fn task_action_paths(task: &IRegisteredTask) -> Option<Vec<String>> {
    // SAFETY: EN — every COM call checks its Result; the 1-based action indexes stay within
    // SAFETY: EN — 1..=count, and every interface/BSTR returned is owned and outlives its use.
    // SAFETY: VI — mọi lời gọi COM đều kiểm tra Result; chỉ số action 1-based nằm trong
    // SAFETY: VI — 1..=count, mọi interface/BSTR trả về đều được sở hữu và còn sống khi dùng.
    unsafe {
        let definition = task.Definition().ok()?;
        let actions = definition.Actions().ok()?;
        let mut count = 0i32;
        actions.Count(&mut count).ok()?;
        if count <= 0 {
            return Some(Vec::new());
        }
        let mut paths = Vec::with_capacity(usize::try_from(count).ok()?);
        for index in 1..=count {
            let action = actions.get_Item(index).ok()?;
            let mut kind = TASK_ACTION_EXEC;
            action.Type(&mut kind).ok()?;
            if kind != TASK_ACTION_EXEC {
                return None;
            }
            let exec: IExecAction = action.cast().ok()?;
            let mut path = BSTR::default();
            exec.Path(&mut path).ok()?;
            paths.push(path.to_string());
        }
        Some(paths)
    }
}

/// EN: True only when the task has at least one executable action and all of them run `exe_text`.
/// VI: Chỉ đúng khi task có ít nhất một action executable và tất cả đều chạy `exe_text`.
fn task_matches_exe(task: &IRegisteredTask, exe_text: &str) -> bool {
    task_action_paths(task)
        .as_deref()
        .is_some_and(|paths| actions_belong_to_exe(paths, exe_text))
}

fn task_registered_in(root: &ITaskFolder) -> bool {
    // SAFETY: EN — read-only lookup of our exact task; absence is a normal answer.
    // SAFETY: VI — tra cứu chỉ đọc đúng task của ta; không tồn tại là câu trả lời bình thường.
    unsafe { root.GetTask(&BSTR::from(TASK_NAME)) }.is_ok()
}

fn task_owned_in(root: &ITaskFolder, exe_text: &str) -> bool {
    // SAFETY: EN — read-only lookup of the exact task name; absence is not ownership.
    // SAFETY: VI — tra cứu chỉ đọc đúng tên task; không tồn tại nghĩa là không sở hữu.
    let Ok(task) = (unsafe { root.GetTask(&BSTR::from(TASK_NAME)) }) else {
        return false;
    };
    task_matches_exe(&task, exe_text)
}

/// EN: Whether our elevated logon task (named `uvi`, running this executable) currently exists.
/// VI: Task đăng nhập elevated của ta (tên `uvi`, chạy đúng exe này) hiện có tồn tại không.
pub fn is_task_registered() -> bool {
    let Some(exe_text) = current_exe_text() else {
        return false;
    };
    let _com = ComGuard::new();
    let Ok(service) = connect() else {
        return false;
    };
    // SAFETY: EN — read-only lookup of the root folder; a missing folder is not ownership.
    // SAFETY: VI — tra cứu chỉ đọc thư mục gốc; không có thư mục nghĩa là không sở hữu.
    let Ok(root) = (unsafe { service.GetFolder(&BSTR::from("\\")) }) else {
        return false;
    };
    task_owned_in(&root, &exe_text)
}

/// EN: Registers/updates the per-user logon task with highest privileges; caller must be elevated.
/// VI: Đăng ký/cập nhật task đăng nhập theo user với quyền cao nhất; bên gọi phải elevated.
pub fn register_logon_task() -> Result<(), WinError> {
    if crate::self_high_integrity() != Some(true) {
        return Err(WinError::NoAutostart);
    }
    let exe = std::env::current_exe().map_err(|_| WinError::NoAutostart)?;
    if crate::integrity::ensure_image_high(&exe)? {
        crate::log_line!("autostart: executable label set to High integrity");
    }
    let dir = exe.parent().ok_or(WinError::NoAutostart)?;
    let exe_text = exe.to_string_lossy().into_owned();
    let dir_text = dir.to_string_lossy().into_owned();
    let sid = current_user_sid()?;
    let _com = ComGuard::new();
    let service = connect()?;
    // SAFETY: EN — all COM pointers stay valid in this scope; every Result is checked.
    // SAFETY: VI — mọi con trỏ COM còn sống trong phạm vi này; mọi Result đều được kiểm tra.
    unsafe {
        let root = service
            .GetFolder(&BSTR::from("\\"))
            .map_err(WinError::Win)?;
        // EN: Create/update only when the existing name is ours or absent; never overwrite a task
        // EN: that points at another executable or whose action cannot be verified.
        // VI: Chỉ tạo/cập nhật khi tên đã có là của ta hoặc chưa có; không ghi đè task trỏ tới
        // VI: exe khác hay task không kiểm chứng được action.
        match root.GetTask(&BSTR::from(TASK_NAME)) {
            Ok(existing) => {
                if !task_matches_exe(&existing, &exe_text) {
                    crate::log_line!(
                        "autostart: task `{TASK_NAME}` belongs to another executable - not overwriting"
                    );
                    return Err(WinError::NoAutostart);
                }
            }
            Err(e) if is_task_missing(&e) => {}
            Err(e) => return Err(WinError::Win(e)),
        }
        let definition = service.NewTask(0).map_err(WinError::Win)?;
        let info = definition.RegistrationInfo().map_err(WinError::Win)?;
        info.SetDescription(&BSTR::from(
            "uvi — bộ gõ tiếng Việt tự khởi động khi đăng nhập (quyền Quản trị viên)",
        ))
        .map_err(WinError::Win)?;
        info.SetAuthor(&BSTR::from("uvi")).map_err(WinError::Win)?;

        let principal = definition.Principal().map_err(WinError::Win)?;
        principal
            .SetUserId(&BSTR::from(sid.as_str()))
            .map_err(WinError::Win)?;
        principal
            .SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN)
            .map_err(WinError::Win)?;
        principal
            .SetRunLevel(TASK_RUNLEVEL_HIGHEST)
            .map_err(WinError::Win)?;
        definition.SetPrincipal(&principal).map_err(WinError::Win)?;

        let triggers = definition.Triggers().map_err(WinError::Win)?;
        let trigger = triggers.Create(TASK_TRIGGER_LOGON).map_err(WinError::Win)?;
        let logon: ILogonTrigger = trigger.cast().map_err(WinError::Win)?;
        logon
            .SetUserId(&BSTR::from(sid.as_str()))
            .map_err(WinError::Win)?;
        logon
            .SetDelay(&BSTR::from(LOGON_DELAY))
            .map_err(WinError::Win)?;

        let actions = definition.Actions().map_err(WinError::Win)?;
        let action = actions.Create(TASK_ACTION_EXEC).map_err(WinError::Win)?;
        let exec: IExecAction = action.cast().map_err(WinError::Win)?;
        exec.SetPath(&BSTR::from(exe_text.as_str()))
            .map_err(WinError::Win)?;
        exec.SetArguments(&BSTR::from("--startup"))
            .map_err(WinError::Win)?;
        exec.SetWorkingDirectory(&BSTR::from(dir_text.as_str()))
            .map_err(WinError::Win)?;

        let settings = definition.Settings().map_err(WinError::Win)?;
        settings.SetEnabled(VARIANT_TRUE).map_err(WinError::Win)?;
        settings
            .SetStartWhenAvailable(VARIANT_TRUE)
            .map_err(WinError::Win)?;
        settings
            .SetDisallowStartIfOnBatteries(VARIANT_FALSE)
            .map_err(WinError::Win)?;
        settings
            .SetStopIfGoingOnBatteries(VARIANT_FALSE)
            .map_err(WinError::Win)?;
        settings
            .SetExecutionTimeLimit(&BSTR::from("PT0S"))
            .map_err(WinError::Win)?;
        settings
            .SetMultipleInstances(TASK_INSTANCES_IGNORE_NEW)
            .map_err(WinError::Win)?;
        definition.SetSettings(&settings).map_err(WinError::Win)?;

        let empty = VARIANT::default();
        root.RegisterTaskDefinition(
            &BSTR::from(TASK_NAME),
            &definition,
            TASK_CREATE_OR_UPDATE.0,
            &empty,
            &empty,
            TASK_LOGON_INTERACTIVE_TOKEN,
            &empty,
        )
        .map_err(WinError::Win)?;
    }
    Ok(())
}

/// EN: Deletes our task only when its actions run this executable. A missing or foreign task is
/// EN: left untouched and counts as success; a still-present task after deletion is an error.
/// VI: Chỉ xoá task của ta khi action của nó chạy đúng exe này. Task không có hoặc task lạ được
/// VI: để nguyên và tính là thành công; task còn tồn tại sau khi xoá là lỗi.
pub fn remove_logon_task() -> Result<(), WinError> {
    let Some(exe_text) = current_exe_text() else {
        return Ok(());
    };
    let _com = ComGuard::new();
    let service = connect()?;
    // SAFETY: EN — read the exact task, delete it only after proving its actions run this exe,
    // SAFETY: EN — and verify the name disappears afterwards.
    // SAFETY: VI — đọc đúng task, chỉ xoá sau khi chứng minh action của nó chạy đúng exe này,
    // SAFETY: VI — và kiểm tra tên task biến mất sau đó.
    unsafe {
        let root = service
            .GetFolder(&BSTR::from("\\"))
            .map_err(WinError::Win)?;
        let Ok(task) = root.GetTask(&BSTR::from(TASK_NAME)) else {
            return Ok(());
        };
        if !task_matches_exe(&task, &exe_text) {
            crate::log_line!(
                "autostart: task `{TASK_NAME}` belongs to another executable - not deleting"
            );
            return Ok(());
        }
        let result = root.DeleteTask(&BSTR::from(TASK_NAME), 0);
        if task_registered_in(&root) {
            return Err(match result {
                Ok(()) => WinError::NoAutostart,
                Err(e) => WinError::Win(e),
            });
        }
    }
    Ok(())
}

/// EN: The autostart state shown in Settings for the current admin-mode choice.
/// VI: Trạng thái autostart hiển thị trong Settings theo chế độ admin đang chọn.
pub fn is_enabled(_run_as_admin: bool) -> bool {
    is_task_registered() || crate::registry::is_enabled()
}

/// EN: Enables/disables autostart using the storage for the selected admin mode.
/// VI: Bật/tắt autostart bằng kho lưu trữ tương ứng chế độ admin đang chọn.
pub fn set_enabled(enabled: bool, run_as_admin: bool) -> Result<(), WinError> {
    if !enabled {
        if is_task_registered() {
            remove_logon_task()?;
        }
        crate::registry::set_autostart(false)?;
        return Ok(());
    }
    if run_as_admin {
        if crate::self_high_integrity() != Some(true) {
            return Err(WinError::NoAutostart);
        }
        register_logon_task()?;
        if !is_task_registered() {
            return Err(WinError::NoAutostart);
        }
        crate::registry::set_autostart(false)?;
        return Ok(());
    }
    if is_task_registered() {
        remove_logon_task()?;
    }
    crate::registry::set_autostart(true)
}

/// EN: First elevated switch after disabling admin mode: drop the task and keep autostart medium.
/// VI: Khi tắt chế độ admin: bỏ task elevated, nếu autostart đang bật thì giữ nó ở dạng Run quyền thường.
pub fn demote_to_user_autostart() -> Result<(), WinError> {
    let task = is_task_registered();
    let autostart_on = task || crate::registry::is_enabled();
    if task {
        remove_logon_task()?;
    }
    if autostart_on {
        crate::registry::set_autostart(true)?;
    }
    Ok(())
}

/// EN: Startup reconciliation (D25): never prompts; keeps Run and Task from fighting. A task named
/// EN: `uvi` counts only when its actions run this executable; foreign tasks are left alone.
/// VI: Đối soát lúc khởi động (D25): không hỏi UAC; không để Run và Task tranh nhau. Task tên
/// VI: `uvi` chỉ được tính khi action chạy đúng exe này; task lạ được để nguyên.
/// Returns true when `run_as_admin` was changed and the config must be saved.
pub fn ensure_startup(run_as_admin: &mut bool) -> bool {
    let run_value = crate::registry::read_value();
    let task = is_task_registered();
    if run_value.is_none() && !task {
        return false;
    }
    let high_integrity = crate::self_high_integrity() == Some(true);
    if *run_as_admin {
        if task {
            if high_integrity {
                match std::env::current_exe()
                    .map_err(|_| WinError::NoAutostart)
                    .and_then(|exe| crate::integrity::ensure_image_high(&exe))
                {
                    Ok(true) => {
                        crate::log_line!("autostart: executable label set to High integrity");
                    }
                    Ok(false) => {}
                    Err(e) => {
                        crate::log_line!("autostart: cannot set executable High integrity ({e})");
                    }
                }
            }
            if let Err(e) = crate::registry::set_autostart(false) {
                crate::log_line!("autostart: cannot remove stale Run entry ({e})");
            }
            return false;
        }
        if high_integrity {
            match register_logon_task() {
                Ok(()) if is_task_registered() => {
                    let _ = crate::registry::set_autostart(false);
                    crate::log_line!("autostart: created elevated task");
                }
                Ok(()) => crate::log_line!("autostart: register returned Ok but task is missing"),
                Err(e) => {
                    crate::log_line!(
                        "autostart: cannot create task ({e}) - keeping Run as fallback"
                    );
                }
            }
            return false;
        }
        if run_value.is_some() {
            let _ = crate::registry::set_autostart(true);
        }
        *run_as_admin = false;
        crate::log_line!(
            "autostart: task missing and not high integrity - falling back to Run, disabling run_as_admin"
        );
        return true;
    }
    if task && high_integrity {
        match remove_logon_task() {
            Ok(()) => crate::log_line!("autostart: removed stale elevated task"),
            Err(e) => crate::log_line!("autostart: cannot remove stale elevated task ({e})"),
        }
    }
    if run_value.is_some()
        && let Err(e) = crate::registry::set_autostart(true)
    {
        crate::log_line!("autostart: cannot update Run entry ({e})");
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EN: D25 — reading the current token's user SID yields the SID string Task Scheduler expects.
    /// VI: D25 — đọc SID người dùng từ token hiện tại cho ra chuỗi SID mà Task Scheduler cần.
    #[test]
    fn d25_current_user_sid_is_a_sid_string() {
        let sid = current_user_sid().expect("doc duoc SID nguoi dung");
        assert!(sid.starts_with("S-1-"), "{sid}");
        assert!(sid.len() > 8, "{sid}");
    }

    /// EN: D25 — ownership accepts the same exe with case, slash, dot-segment, quote/space and
    /// EN: extended-length/UNC variations; lexical comparison never touches the filesystem.
    /// VI: D25 — quyền sở hữu chấp nhận cùng exe khác hoa thường, dấu gạch chéo, đoạn `.`/`..`,
    /// VI: ngoặc kép/khoảng trắng và tiền tố mở rộng/UNC; so sánh từ vựng không đụng hệ tệp.
    #[test]
    fn d25_task_path_matches_case_and_normalization() {
        let exe = r"C:\Program Files\uvi\uvi.exe";
        assert!(windows_paths_match(exe, exe));
        assert!(windows_paths_match(exe, r"c:\program files\UVI\UVI.EXE"));
        assert!(windows_paths_match(exe, r"C:/Program Files/uvi/uvi.exe"));
        assert!(windows_paths_match(
            exe,
            r"C:\Program Files\uvi\bin\..\uvi.exe"
        ));
        assert!(windows_paths_match(exe, r"C:\Program Files\uvi\.\uvi.exe"));
        assert!(windows_paths_match(exe, r"C:\Program Files\\uvi\\uvi.exe"));
        assert!(windows_paths_match(
            exe,
            r#"  "C:\Program Files\uvi\uvi.exe"  "#
        ));
        assert!(windows_paths_match(exe, r" C:\Program Files\uvi\uvi.exe "));
        assert!(windows_paths_match(
            exe,
            r"\\?\C:\Program Files\uvi\uvi.exe"
        ));
        assert!(windows_paths_match(
            r"\\Server\Share\uvi.exe",
            r"\\?\UNC\server\share\UVI.EXE"
        ));
        assert!(windows_paths_match(
            r"\\server\share\uvi.exe",
            r"\\SERVER\SHARE\uvi.exe"
        ));
    }

    /// EN: D25 — a task pointing at another executable, a look-alike name, or a non-path is foreign.
    /// VI: D25 — task trỏ tới exe khác, tên gần giống, hoặc không phải đường dẫn đều là task lạ.
    #[test]
    fn d25_task_path_rejects_different_executable() {
        let exe = r"C:\Program Files\uvi\uvi.exe";
        assert!(!windows_paths_match(
            exe,
            r"C:\Program Files\uvi-old\uvi.exe"
        ));
        assert!(!windows_paths_match(
            exe,
            r"C:\Program Files\uvi\uvi.exe.bak"
        ));
        assert!(!windows_paths_match(exe, r"C:\Program Files\uvi\uvi2.exe"));
        assert!(!windows_paths_match(exe, r"D:\Program Files\uvi\uvi.exe"));
        assert!(!windows_paths_match(exe, r"C:\Program Files\other.exe"));
        assert!(!windows_paths_match(
            exe,
            r"C:\Program Files\uvi\uvi.exe\..\x.exe"
        ));
        assert!(!windows_paths_match(
            exe,
            r#""C:\Program Files\uvi\uvi.exe" --startup"#
        ));
        assert!(!windows_paths_match(exe, ""));
        assert!(!windows_paths_match("", ""));
    }

    /// EN: D25 — a task is ours only when it has actions and every action path runs the current
    /// EN: exe; no action or mixed actions count as foreign.
    /// VI: D25 — task là của ta chỉ khi có action và mọi action đều chạy exe hiện tại; không có
    /// VI: action hoặc có action lẫn exe khác đều tính là lạ.
    #[test]
    fn d25_task_actions_must_all_be_current_exe() {
        let exe = r"C:\Apps\uvi\uvi.exe";
        assert!(actions_belong_to_exe(&[exe.to_owned()], exe));
        assert!(actions_belong_to_exe(
            &[exe.to_owned(), r"c:\apps\UVI\.\uvi.exe".to_owned()],
            exe
        ));
        assert!(!actions_belong_to_exe(&[], exe));
        assert!(!actions_belong_to_exe(
            &[r"C:\Other\uvi.exe".to_owned()],
            exe
        ));
        assert!(!actions_belong_to_exe(
            &[exe.to_owned(), r"C:\Other\uvi.exe".to_owned()],
            exe
        ));
    }
}
