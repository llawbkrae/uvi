//! EN: Undo winit's raw keyboard/mouse registration so `WH_KEYBOARD_LL` sees keys in our own window.
//! VI: Gỡ đăng ký raw bàn phím/chuột của winit để `WH_KEYBOARD_LL` thấy phím khi cửa sổ mình focus.

use std::mem::size_of;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices};

use crate::WinError;

/// EN: HID usage page for generic desktop devices (mouse and keyboard).
/// VI: HID usage page cho thiết bị desktop thông dụng (chuột và bàn phím).
const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
const HID_USAGE_GENERIC_MOUSE: u16 = 0x02;
const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;

/// EN: Removes CPUI/winit's raw mouse+keyboard registration (same as `DeviceEvents::Never`);
/// EN: Windows then calls this process's `WH_KEYBOARD_LL` in its own focused window again.
/// VI: Gỡ đăng ký raw chuột+bàn phím của CPUI/winit (tương đương `DeviceEvents::Never`);
/// VI: Windows gọi lại `WH_KEYBOARD_LL` của process này khi cửa sổ của nó focus.
pub fn release_raw_input() -> Result<(), WinError> {
    let devices = [
        RAWINPUTDEVICE {
            usUsagePage: HID_USAGE_PAGE_GENERIC,
            usUsage: HID_USAGE_GENERIC_MOUSE,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: HWND::default(),
        },
        RAWINPUTDEVICE {
            usUsagePage: HID_USAGE_PAGE_GENERIC,
            usUsage: HID_USAGE_GENERIC_KEYBOARD,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: HWND::default(),
        },
    ];
    // SAFETY: EN — `devices` is a valid RAWINPUTDEVICE array; RIDEV_REMOVE requires a null target.
    // SAFETY: VI — `devices` là mảng RAWINPUTDEVICE hợp lệ; RIDEV_REMOVE đòi target rỗng.
    let size = u32::try_from(size_of::<RAWINPUTDEVICE>()).unwrap_or(u32::MAX);
    let result = unsafe { RegisterRawInputDevices(&devices, size) };
    result.map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EN: Releasing raw input twice is harmless (the function has no partial state).
    /// VI: Gỡ raw input hai lần vẫn vô hại (hàm không giữ trạng thái từng phần).
    #[test]
    fn l1_release_raw_input_is_idempotent() {
        assert!(release_raw_input().is_ok());
        assert!(release_raw_input().is_ok());
    }
}
