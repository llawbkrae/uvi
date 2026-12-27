//! EN: D25 — user-approved relaunch of `uvi.exe` elevated or back to medium integrity.
//! VI: D25 — khởi động lại `uvi.exe` có quyền cao hoặc về quyền thường theo yêu cầu người dùng.

use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CoCreateInstance, DISPATCH_METHOD, DISPPARAMS, IDispatch, IServiceProvider,
};
use windows::Win32::System::Variant::{
    VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BSTR, VT_I4, VariantClear,
};
use windows::Win32::UI::Shell::{
    CSIDL_DESKTOP, IShellBrowser, IShellFolderViewDual, IShellWindows, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW, SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH,
    ShellExecuteExW, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{BSTR, GUID, Interface, PCWSTR, w};

use crate::WinError;
use crate::com::ComGuard;

/// EN: Second and last startup flag allowed by D25; new instance waits for the old mutex owner.
/// VI: Cờ khởi động thứ hai và cuối cùng được D25 cho phép; bản mới chờ bản cũ nhả mutex.
pub const ADMIN_RESTART_FLAG: &str = "--admin-restart";

fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

/// EN: Starts a new elevated instance of this executable with `--admin-restart`.
/// VI: Khởi chạy bản elevated mới của chính exe này kèm `--admin-restart`.
pub fn relaunch_as_admin() -> Result<(), WinError> {
    let exe = std::env::current_exe().map_err(|_| WinError::NoShell)?;
    let file = wide(exe.as_os_str());
    let params: Vec<u16> = ADMIN_RESTART_FLAG
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let _com = ComGuard::new();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: u32::try_from(size_of::<SHELLEXECUTEINFOW>()).map_err(|_| WinError::NoShell)?,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: EN — `info` is initialized with valid NUL-terminated strings for the duration of the call.
    // SAFETY: VI — `info` được khởi tạo với chuỗi kết thúc NUL hợp lệ trong suốt thời gian gọi.
    unsafe { ShellExecuteExW(&mut info) }.map_err(WinError::Win)?;
    if !info.hProcess.is_invalid() {
        // SAFETY: EN — hProcess was returned by ShellExecuteExW and is owned by this call.
        // SAFETY: VI — hProcess do ShellExecuteExW trả về và thuộc quyền sở hữu của lời gọi này.
        unsafe {
            let _ = CloseHandle(info.hProcess);
        }
    }
    Ok(())
}

fn variant_i4(value: i32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: value },
            }),
        },
    }
}

fn variant_bstr(value: &str) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_BSTR,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 {
                    bstrVal: std::mem::ManuallyDrop::new(BSTR::from(value)),
                },
            }),
        },
    }
}

/// EN: Asks Explorer (medium integrity) to open this executable with `--admin-restart`.
/// VI: Nhờ Explorer (quyền thường) mở chính exe này kèm `--admin-restart`.
pub fn relaunch_as_user() -> Result<(), WinError> {
    let exe = std::env::current_exe().map_err(|_| WinError::NoShell)?;
    let exe_text = exe.to_string_lossy().into_owned();
    let _com = ComGuard::new();
    // SAFETY: EN — every COM interface below is used immediately and released at scope end.
    // SAFETY: VI — mọi giao diện COM dưới đây được dùng ngay rồi nhả khi hết phạm vi.
    unsafe {
        let shell: IShellWindows =
            CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).map_err(WinError::Win)?;
        let location = variant_i4(i32::try_from(CSIDL_DESKTOP).unwrap_or_default());
        let empty = VARIANT::default();
        let mut hwnd = 0i32;
        let dispatch = shell
            .FindWindowSW(&location, &empty, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)
            .map_err(WinError::Win)?;
        let provider: IServiceProvider = dispatch.cast().map_err(WinError::Win)?;
        let browser: IShellBrowser = provider
            .QueryService(&SID_STopLevelBrowser)
            .map_err(WinError::Win)?;
        let view = browser.QueryActiveShellView().map_err(WinError::Win)?;
        let view_dispatch: IDispatch = view
            .GetItemObject(SVGIO_BACKGROUND)
            .map_err(WinError::Win)?;
        let folder: IShellFolderViewDual = view_dispatch.cast().map_err(WinError::Win)?;
        let application = folder.Application().map_err(WinError::Win)?;

        let mut args = [
            variant_i4(SW_SHOWNORMAL.0),
            variant_bstr("open"),
            variant_bstr(""),
            variant_bstr(ADMIN_RESTART_FLAG),
            variant_bstr(&exe_text),
        ];
        let mut result = Ok(());
        let method: Vec<u16> = "ShellExecute"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let names = [PCWSTR(method.as_ptr())];
        let mut dispid = 0i32;
        let null_guid = GUID::from_u128(0);
        if let Err(e) = application.GetIDsOfNames(
            &null_guid,
            names.as_ptr(),
            1,
            0x0400,
            std::ptr::from_mut(&mut dispid),
        ) {
            result = Err(WinError::Win(e));
        }
        if result.is_ok() {
            let params = DISPPARAMS {
                rgvarg: args.as_mut_ptr(),
                rgdispidNamedArgs: std::ptr::null_mut(),
                cArgs: 5,
                cNamedArgs: 0,
            };
            if let Err(e) = application.Invoke(
                dispid,
                &null_guid,
                0x0400,
                DISPATCH_METHOD,
                &params,
                None,
                None,
                None,
            ) {
                result = Err(WinError::Win(e));
            }
        }
        for arg in &mut args {
            let _ = VariantClear(arg);
        }
        result?;
    }
    Ok(())
}
