//! EN: Small RAII guard for a single-threaded COM apartment (D25).
//! VI: Bộ giữ nhỏ cho COM apartment đơn luồng (D25).

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

pub(crate) struct ComGuard {
    owned: bool,
}

impl ComGuard {
    pub(crate) fn new() -> Self {
        // SAFETY: EN — initialize the calling thread's COM apartment; no pointer arguments.
        // SAFETY: VI — khởi tạo COM apartment của thread đang gọi; không có tham số con trỏ.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self { owned: hr.is_ok() }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: EN — balances this guard's successful CoInitializeEx on the same thread.
            // SAFETY: VI — cân bằng đúng lần CoInitializeEx thành công của guard này trên cùng thread.
            unsafe { CoUninitialize() };
        }
    }
}
