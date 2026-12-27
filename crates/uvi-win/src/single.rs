//! J12 — single instance bằng named mutex.
//!
//! Hai instance = **hai `WH_KEYBOARD_LL`** = mỗi phím bị xử lý hai lần, chữ nhân đôi.
//! Đây là lý do J12 phải có trước khi dùng thật, không phải "tiện nghi".
//!
//! Mutex đặt trong `Local\` (per-session) chứ không `Global\`: dự án chạy một phiên người dùng,
//! và `Global\` sẽ đòi quyền tạo object toàn máy.

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::core::w;

/// Giữ mutex sống suốt process. Bỏ rơi = nhả mutex.
pub struct SingleInstance(HANDLE);

/// EN: `wait_for_previous` is set only for D25's `--admin-restart` handoff: the new instance
/// waits up to 10 s for the old owner to exit instead of treating an existing mutex as fatal.
/// VI: `wait_for_previous` chỉ bật cho bàn giao `--admin-restart` D25: bản mới chờ tối đa 10 giây
/// để bản cũ thoát thay vì coi mutex đang tồn tại là lỗi.
pub fn acquire(wait_for_previous: bool) -> Option<SingleInstance> {
    // EN: D25 — the first instance must OWN the mutex (bInitialOwner = true) so an `--admin-restart`
    // EN: successor can wait on it until the old owner exits. Existence alone is still the J12 guard.
    // VI: D25 — instance đầu phải SỞ HỮU mutex (bInitialOwner = true) để bản kế nhiệm `--admin-restart`
    // VI: chờ được tới khi chủ cũ thoát. Việc kiểm tra tồn tại vẫn là chốt J12.
    // SAFETY: tên là hằng chuỗi tĩnh; mutex không cần security attribute.
    let handle = unsafe { CreateMutexW(None, true, w!("Local\\uvi_single_instance")) }.ok()?;
    // SAFETY: `GetLastError` không có tham số.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if wait_for_previous {
            // SAFETY: handle vừa mở; chờ tín hiệu rồi giữ handle làm chủ mutex.
            let waited = unsafe { WaitForSingleObject(handle, 10_000) };
            if waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED {
                return Some(SingleInstance(handle));
            }
        }
        // SAFETY: handle vừa mở, đóng được; process khác vẫn giữ mutex.
        unsafe {
            let _ = CloseHandle(handle);
        }
        return None;
    }
    Some(SingleInstance(handle))
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: handle do `acquire` tạo, chưa đóng lần nào.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
