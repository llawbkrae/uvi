//! EN: D25 — Windows integrity levels, token queries, and the executable's High mandatory label.
//! VI: D25 — mức toàn vẹn của Windows, truy vấn token và nhãn bắt buộc High của file thực thi.
//!
//! EN: A Task Scheduler task with `RunLevel=Highest` is capped by the executable's mandatory label.
//! EN: `TokenElevation` alone is not enough: a Full token can still be Medium integrity and UIPI-limited.
//! VI: Task Scheduler `Highest` vẫn bị chặn bởi nhãn bắt buộc của file exe. Chỉ `TokenElevation` là chưa đủ:
//! VI: token Full vẫn có thể ở Medium integrity và bị UIPI chặn.

use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, ACL_SIZE_INFORMATION, AclSizeInformation, GetAce, GetAclInformation,
    GetSecurityDescriptorSacl, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation,
    LABEL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SYSTEM_MANDATORY_LABEL_ACE,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::SystemServices::{
    SECURITY_MANDATORY_HIGH_RID, SYSTEM_MANDATORY_LABEL_ACE_TYPE,
};
use windows::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::{BOOL, PCWSTR, w};

use crate::WinError;

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// EN: True when the integrity RID is at least High (`SECURITY_MANDATORY_HIGH_RID`).
/// VI: Đúng khi RID toàn vẹn từ High trở lên (`SECURITY_MANDATORY_HIGH_RID`).
pub fn is_high_rid(rid: u32) -> bool {
    rid >= u32::try_from(SECURITY_MANDATORY_HIGH_RID).unwrap_or(0x3000)
}

fn rid_of_sid(sid: PSID) -> Option<u32> {
    // SAFETY: EN — `sid` comes from a live TOKEN_MANDATORY_LABEL or mandatory-label ACE;
    // SAFETY: EN — the API validates the SID buffer and the last sub-authority is read in range.
    // SAFETY: VI — `sid` lấy từ TOKEN_MANDATORY_LABEL hoặc ACE mandatory-label còn hiệu lực;
    // SAFETY: VI — API kiểm tra bộ đệm SID và sub-authority cuối được đọc trong phạm vi.
    unsafe {
        let count = *GetSidSubAuthorityCount(sid);
        if count == 0 {
            return None;
        }
        Some(*GetSidSubAuthority(sid, u32::from(count - 1)))
    }
}

fn token_integrity_rid(token: HANDLE) -> Option<u32> {
    let mut needed = 0u32;
    // SAFETY: EN — the first query asks for the required size only; no buffer is read.
    // SAFETY: VI — lần hỏi đầu chỉ lấy kích thước cần thiết; không đọc bộ đệm.
    let _ = unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            None,
            0,
            std::ptr::from_mut(&mut needed),
        )
    };
    if needed == 0 {
        return None;
    }
    let mut buffer = vec![0u8; usize::try_from(needed).ok()?];
    // SAFETY: EN — buffer is writable for `needed` bytes; the returned TOKEN_MANDATORY_LABEL
    // SAFETY: EN — and its SID stay alive until this function returns.
    // SAFETY: VI — bộ đệm đủ `needed` byte; TOKEN_MANDATORY_LABEL và SID trả về còn sống tới khi hàm trả.
    unsafe {
        let read = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            std::ptr::from_mut(&mut needed),
        );
        read.ok()?;
        let label = std::ptr::read_unaligned(buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>());
        rid_of_sid(label.Label.Sid)
    }
}

/// EN: Integrity RID of a process token; `None` when the process cannot be queried.
/// VI: RID toàn vẹn của token tiến trình; `None` khi không truy vấn được tiến trình.
pub fn process_integrity_rid(pid: u32) -> Option<u32> {
    // SAFETY: EN — only opens a query-limited handle and closes both handles on every path.
    // SAFETY: VI — chỉ mở handle hỏi thông tin và đóng cả hai handle ở mọi nhánh.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut token = HANDLE::default();
        if OpenProcessToken(process, TOKEN_QUERY, std::ptr::from_mut(&mut token)).is_err() {
            let _ = CloseHandle(process);
            return None;
        }
        let rid = token_integrity_rid(token);
        let _ = CloseHandle(token);
        let _ = CloseHandle(process);
        rid
    }
}

/// EN: Whether a process token is at High integrity or above (the UIPI-capable boundary).
/// VI: Tiến trình có token từ High integrity trở lên (ranh giới để vượt UIPI) hay không.
pub fn process_is_high(pid: u32) -> Option<bool> {
    process_integrity_rid(pid).map(is_high_rid)
}

fn label_rid_from_acl(sacl: *mut ACL) -> Option<u32> {
    // SAFETY: EN — `sacl` is a live ACL pointer returned by GetSecurityDescriptorSacl; every
    // SAFETY: EN — ACE is bounded by the ACL and checked for size before the cast.
    // SAFETY: VI — `sacl` là ACL sống do GetSecurityDescriptorSacl trả về; mỗi ACE nằm trong ACL
    // SAFETY: VI — và được kiểm tra kích thước trước khi ép kiểu.
    unsafe {
        let mut info = ACL_SIZE_INFORMATION::default();
        GetAclInformation(
            sacl,
            std::ptr::from_mut(&mut info).cast(),
            u32::try_from(size_of::<ACL_SIZE_INFORMATION>()).ok()?,
            AclSizeInformation,
        )
        .ok()?;
        for index in 0..info.AceCount {
            let mut ace = std::ptr::null_mut::<std::ffi::c_void>();
            GetAce(sacl, index, std::ptr::from_mut(&mut ace)).ok()?;
            if ace.is_null() {
                continue;
            }
            let header = &*ace.cast::<windows::Win32::Security::ACE_HEADER>();
            if u32::from(header.AceType) != SYSTEM_MANDATORY_LABEL_ACE_TYPE
                || usize::from(header.AceSize) < size_of::<SYSTEM_MANDATORY_LABEL_ACE>()
            {
                continue;
            }
            let label = &*ace.cast::<SYSTEM_MANDATORY_LABEL_ACE>();
            let sid = PSID(std::ptr::from_ref(&label.SidStart).cast_mut().cast());
            return rid_of_sid(sid);
        }
    }
    None
}

/// EN: The mandatory-label integrity RID of a file; `None` when it has no label or cannot be read.
/// VI: RID toàn vẹn trong nhãn bắt buộc của file; `None` khi không có nhãn hoặc không đọc được.
pub fn image_integrity_rid(path: &Path) -> Option<u32> {
    let path = wide(path);
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: EN — `path` is NUL-terminated; the API allocates `descriptor`, which is freed below.
    // SAFETY: VI — `path` kết thúc bằng NUL; API cấp bộ nhớ cho `descriptor`, được giải phóng bên dưới.
    let code = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(path.as_ptr()),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            std::ptr::from_mut(&mut descriptor),
        )
    };
    if code != ERROR_SUCCESS {
        return None;
    }
    // SAFETY: EN — `descriptor` is valid until LocalFree; the SACL pointer remains inside it.
    // SAFETY: VI — `descriptor` còn hiệu lực tới khi LocalFree; con trỏ SACL nằm bên trong nó.
    let rid = unsafe {
        let mut present = BOOL::default();
        let mut defaulted = BOOL::default();
        let mut sacl = std::ptr::null_mut::<ACL>();
        let read = GetSecurityDescriptorSacl(
            descriptor,
            std::ptr::from_mut(&mut present),
            std::ptr::from_mut(&mut sacl),
            std::ptr::from_mut(&mut defaulted),
        );
        if read.is_ok() && present.as_bool() && !sacl.is_null() {
            label_rid_from_acl(sacl)
        } else {
            None
        }
    };
    // SAFETY: EN — GetNamedSecurityInfoW allocated `descriptor` with LocalAlloc; free it once.
    // SAFETY: VI — GetNamedSecurityInfoW cấp `descriptor` bằng LocalAlloc; giải phóng đúng một lần.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
    }
    rid
}

/// EN: Whether the file's mandatory label is High integrity.
/// VI: Nhãn bắt buộc của file có phải High integrity hay không.
pub fn image_is_high(path: &Path) -> Option<bool> {
    image_integrity_rid(path).map(is_high_rid)
}

fn set_image_label_high(path: &Path) -> Result<(), WinError> {
    let path = wide(path);
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: EN — the fixed SDDL is valid and `descriptor` is allocated by the API.
    // SAFETY: VI — SDDL cố định hợp lệ và `descriptor` do API cấp bộ nhớ.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("S:(ML;;NW;;;HI)"),
            SDDL_REVISION_1,
            std::ptr::from_mut(&mut descriptor),
            None,
        )
    }
    .map_err(WinError::Win)?;
    // SAFETY: EN — the SACL pointer aliases `descriptor`; SetNamedSecurityInfoW copies it before
    // SAFETY: EN — the descriptor is freed below. `path` is NUL-terminated.
    // SAFETY: VI — con trỏ SACL nằm trong `descriptor`; SetNamedSecurityInfoW sao nó trước khi
    // SAFETY: VI — descriptor bị giải phóng bên dưới. `path` kết thúc bằng NUL.
    let result = (|| -> Result<(), WinError> {
        unsafe {
            let mut present = BOOL::default();
            let mut defaulted = BOOL::default();
            let mut sacl = std::ptr::null_mut::<ACL>();
            GetSecurityDescriptorSacl(
                descriptor,
                std::ptr::from_mut(&mut present),
                std::ptr::from_mut(&mut sacl),
                std::ptr::from_mut(&mut defaulted),
            )
            .map_err(WinError::Win)?;
            if !present.as_bool() || sacl.is_null() {
                return Err(WinError::NoHighIntegrity(0));
            }
            let code = SetNamedSecurityInfoW(
                PCWSTR(path.as_ptr()),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION,
                None,
                None,
                None,
                Some(sacl),
            );
            if code == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(WinError::NoHighIntegrity(code.0))
            }
        }
    })();
    // SAFETY: EN — descriptor was allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
    // SAFETY: VI — descriptor do ConvertStringSecurityDescriptorToSecurityDescriptorW cấp bộ nhớ.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
    }
    result
}

/// EN: Ensures the executable's mandatory label is High; returns true when the label was changed.
/// VI: Bảo đảm nhãn bắt buộc của file thực thi là High; trả true khi nhãn bị thay đổi.
///
/// EN: Task Scheduler `Highest` is capped by this label: an unlabeled or Medium file runs at Medium.
/// VI: Task Scheduler `Highest` bị nhãn này giới hạn: file không nhãn hoặc Medium sẽ chạy ở Medium.
pub fn ensure_image_high(path: &Path) -> Result<bool, WinError> {
    if image_is_high(path) == Some(true) {
        return Ok(false);
    }
    set_image_label_high(path)?;
    if image_is_high(path) == Some(true) {
        Ok(true)
    } else {
        Err(WinError::NoHighIntegrity(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::GetCurrentProcessId;

    /// EN: Low and Medium are below UIPI's High-integrity boundary; High and System are at/above it.
    /// VI: Low và Medium dưới ranh giới High integrity của UIPI; High và System ở trên ranh giới.
    #[test]
    fn d25_high_integrity_boundary() {
        assert!(!is_high_rid(0x1000));
        assert!(!is_high_rid(0x2000));
        assert!(is_high_rid(0x3000));
        assert!(is_high_rid(0x4000));
    }

    /// EN: Reading our own token must succeed; this also exercises the buffer-size query.
    /// VI: Đọc token của chính tiến trình phải thành công; test này cũng chạy truy vấn kích thước bộ đệm.
    #[test]
    fn d25_current_process_integrity_is_readable() {
        // SAFETY: GetCurrentProcessId takes no arguments and always succeeds.
        let pid = unsafe { GetCurrentProcessId() };
        assert!(process_integrity_rid(pid).is_some());
    }
}
