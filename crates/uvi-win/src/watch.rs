//! Thread C helper: watch one file with `ReadDirectoryChangesW` (config hot reload, D11).
//! VI: Helper cho thread C: theo dõi một file bằng `ReadDirectoryChangesW` (hot reload config, D11).

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows::core::PCWSTR;

use crate::WinError;

/// EN: Bytes of `FILE_NOTIFY_INFORMATION` before the variable UTF-16 file name.
/// VI: Số byte của `FILE_NOTIFY_INFORMATION` trước tên file UTF-16 biến độ dài.
const NOTIFY_HEADER: usize = 12;

/// EN: Buffer size for directory notifications; Linux/Win32 events are small and coalesced.
/// VI: Kích thước buffer thông báo thư mục; sự kiện nhỏ và được gộp.
const NOTIFY_BUF_BYTES: usize = 8192;

/// EN: Owning wrapper that closes the directory handle on every return path.
/// VI: Wrapper sở hữu để đóng handle thư mục trên mọi đường trả về.
struct DirHandle(HANDLE);

impl Drop for DirHandle {
    fn drop(&mut self) {
        // SAFETY: EN - `self.0` was returned by `CreateFileW` and is closed exactly once here.
        // SAFETY: VI - `self.0` do `CreateFileW` trả về và được đóng đúng một lần tại đây.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// EN: Whether any notification record names `target` (ASCII case-insensitive).
/// VI: Có bản ghi thông báo nào mang tên `target` không (so khớp ASCII không phân biệt hoa thường).
pub(crate) fn notify_contains(bytes: &[u8], target: &str) -> bool {
    let mut offset = 0usize;
    while offset + NOTIFY_HEADER <= bytes.len() {
        let next = u32::from_ne_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]);
        let name_len_u32 = u32::from_ne_bytes([
            bytes[offset + 8],
            bytes[offset + 9],
            bytes[offset + 10],
            bytes[offset + 11],
        ]);
        let Ok(name_len) = usize::try_from(name_len_u32) else {
            return false;
        };
        let start = offset + NOTIFY_HEADER;
        let Some(end) = start.checked_add(name_len) else {
            return false;
        };
        if end > bytes.len() || name_len % 2 != 0 {
            return false;
        }
        let mut units = Vec::with_capacity(name_len / 2);
        let mut index = start;
        while index < end {
            units.push(u16::from_ne_bytes([bytes[index], bytes[index + 1]]));
            index += 2;
        }
        if String::from_utf16(&units).is_ok_and(|name| name.eq_ignore_ascii_case(target)) {
            return true;
        }
        let Ok(next_len) = usize::try_from(next) else {
            return false;
        };
        if next_len == 0 {
            break;
        }
        if next_len < NOTIFY_HEADER {
            return false;
        }
        let Some(following) = offset.checked_add(next_len) else {
            return false;
        };
        offset = following;
    }
    false
}

/// EN: Blocks on `ReadDirectoryChangesW` for the parent directory and calls `on_change` when
/// EN: any event names the watched file; returns only on a Win32 error.
/// VI: Chặn trên `ReadDirectoryChangesW` của thư mục cha và gọi `on_change` khi có sự kiện mang
/// VI: tên file được theo dõi; chỉ trả về khi có lỗi Win32.
pub fn watch_file(path: &Path, mut on_change: impl FnMut()) -> Result<(), WinError> {
    let parent = path.parent().ok_or(WinError::NoWatch)?;
    let target = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(WinError::NoWatch)?;
    let parent_w: Vec<u16> = parent
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: EN - `parent_w` is NUL-terminated; `CreateFileW` opens an existing directory with
    // SAFETY: EN - backup semantics so it can receive directory change notifications.
    // SAFETY: VI - `parent_w` kết thúc NUL; `CreateFileW` mở thư mục hiện có với backup semantics
    // SAFETY: VI - để nhận thông báo thay đổi thư mục.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(parent_w.as_ptr()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )?
    };
    let guard = DirHandle(handle);
    let filter =
        FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE;
    let mut buf = [0u64; NOTIFY_BUF_BYTES / std::mem::size_of::<u64>()];
    loop {
        let mut returned = 0u32;
        // SAFETY: EN - synchronous `ReadDirectoryChangesW` writes at most `buf`'s byte size into
        // SAFETY: EN - the aligned buffer; `guard.0` stays open for the whole loop.
        // SAFETY: VI - `ReadDirectoryChangesW` đồng bộ ghi tối đa kích thước byte của `buf` vào
        // SAFETY: VI - buffer căn lề; `guard.0` còn mở suốt vòng lặp.
        unsafe {
            ReadDirectoryChangesW(
                guard.0,
                buf.as_mut_ptr().cast(),
                u32::try_from(std::mem::size_of_val(&buf)).unwrap_or(u32::MAX),
                false,
                filter,
                Some(std::ptr::from_mut(&mut returned)),
                None,
                None,
            )?;
        }
        // SAFETY: EN - `ReadDirectoryChangesW` initialized the first `returned` bytes of `buf`.
        // SAFETY: VI - `ReadDirectoryChangesW` đã ghi `returned` byte đầu tiên của `buf`.
        let bytes = unsafe {
            let len = usize::try_from(returned)
                .unwrap_or(0)
                .min(std::mem::size_of_val(&buf));
            std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), len)
        };
        // EN: Empty notification means buffer overflow; reload to be safe.
        // VI: Thông báo rỗng nghĩa là tràn buffer; reload cho chắc.
        if bytes.is_empty() || notify_contains(bytes, target) {
            on_change();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    /// EN: Build one `FILE_NOTIFY_INFORMATION` record with `name` and `next` offset.
    /// VI: Dựng một bản ghi `FILE_NOTIFY_INFORMATION` với `name` và offset `next`.
    fn record(next: u32, action: u32, name: &str) -> Vec<u8> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut out = Vec::new();
        out.extend_from_slice(&next.to_ne_bytes());
        out.extend_from_slice(&action.to_ne_bytes());
        let name_bytes = u32::try_from(units.len() * 2).expect("ten vua u32");
        out.extend_from_slice(&name_bytes.to_ne_bytes());
        for unit in units {
            out.extend_from_slice(&unit.to_ne_bytes());
        }
        out
    }

    #[test]
    fn watch_notify_contains_matches_target_name() {
        let first_name = "config.toml.tmp";
        let first_len = NOTIFY_HEADER + first_name.encode_utf16().count() * 2;
        let first = record(
            u32::try_from(first_len).expect("do dai vua u32"),
            3,
            first_name,
        );
        let second = record(0, 5, "CONFIG.TOML");
        let mut bytes = first;
        bytes.extend_from_slice(&second);
        assert!(notify_contains(&bytes, "config.toml"));
        assert!(!notify_contains(&bytes, "other.toml"));
        assert!(!notify_contains(&[], "config.toml"));
        assert!(!notify_contains(&[0u8; 11], "config.toml"));
    }

    #[test]
    fn watch_file_reports_changes_to_target_name() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tao thu muc tam");
        let path = dir.join("config.toml");
        std::fs::write(&path, "a = 1\n").expect("ghi file ban dau");
        let hit = Arc::new(AtomicBool::new(false));
        let hit_watcher = Arc::clone(&hit);
        let watch_path = path.clone();
        // EN: The watcher blocks inside ReadDirectoryChangesW in a detached thread.
        // VI: Watcher chặn trong ReadDirectoryChangesW ở thread tách rời.
        let _watcher = thread::Builder::new()
            .name("watch-test".into())
            .spawn(move || {
                let _ = watch_file(&watch_path, move || {
                    hit_watcher.store(true, Ordering::SeqCst);
                });
            })
            .expect("spawn watcher");
        thread::sleep(Duration::from_millis(150));
        std::fs::write(&path, "a = 2\n").expect("ghi file thay doi");
        let deadline = Instant::now() + Duration::from_secs(3);
        while !hit.load(Ordering::SeqCst) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(hit.load(Ordering::SeqCst), "watcher khong bao thay doi");
    }
}
