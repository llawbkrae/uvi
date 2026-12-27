//! A2 — chính sách vị trí cài đặt cho task đăng nhập chạy quyền cao.
//!
//! EN: The elevated logon task (`RunLevel=Highest`) may only be registered or kept when the
//! EN: canonical executable lives inside the canonical Program Files known folder and every
//! EN: directory from its parent up to Program Files, plus the executable itself, passes an
//! EN: owner/DACL check. Any error or unreadable owner/DACL denies by default.
//! VI: Task đăng nhập elevated (`RunLevel=Highest`) chỉ được tạo hoặc giữ khi exe sau
//! VI: `canonicalize` nằm trong Known Folder Program Files chuẩn, và mọi thư mục từ cha exe lên
//! VI: tới Program Files cùng chính exe đều qua kiểm tra owner/DACL. Mọi lỗi hoặc không đọc được
//! VI: owner/DACL đều bị từ chối (default-deny).
//!
//! EN: A directory's inherited `CREATOR OWNER` ACE with `(OI)(CI)(IO)(F)` (the default Program
//! EN: Files ACL) is inherit-only: it grants nothing on the directory being checked. Such ACEs
//! EN: are ignored for that object; the executable is checked separately and its owner must be
//! EN: trusted too. Effective allow ACEs with write/delete/ACL-change rights are only accepted
//! EN: for Administrators, SYSTEM, or `TrustedInstaller`.
//! VI: ACE `CREATOR OWNER` kế thừa dạng `(OI)(CI)(IO)(F)` (ACL mặc định của Program Files) là
//! VI: inherit-only: nó không cấp quyền trên chính đối tượng đang kiểm tra. Các ACE đó được bỏ
//! VI: qua cho đối tượng ấy; exe được kiểm tra riêng và owner của nó cũng phải tin cậy. ACE
//! VI: allow hiệu lực có quyền ghi/xoá/đổi ACL chỉ được chấp nhận cho Administrators, SYSTEM
//! VI: hoặc `TrustedInstaller`.

use std::ffi::c_void;
use std::fmt;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_SUCCESS, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT,
};
use windows::Win32::Security::{
    ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation, DACL_SECURITY_INFORMATION, GetAce,
    GetAclInformation, GetLengthSid, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
    IsValidSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemServices::{
    ACCESS_ALLOWED_ACE_TYPE, ACCESS_ALLOWED_CALLBACK_ACE_TYPE,
    ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE, ACCESS_ALLOWED_OBJECT_ACE_TYPE,
    ACCESS_DENIED_ACE_TYPE, ACCESS_DENIED_CALLBACK_ACE_TYPE,
    ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE, ACCESS_DENIED_OBJECT_ACE_TYPE,
};
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{BOOL, PCWSTR, PWSTR};

/// EN: Built-in Administrators group.
/// VI: Nhóm Administrators dựng sẵn.
const ADMINISTRATORS_SID: &str = "S-1-5-32-544";
/// EN: Local SYSTEM account.
/// VI: Tài khoản SYSTEM cục bộ.
const SYSTEM_SID: &str = "S-1-5-18";
/// EN: Windows `TrustedInstaller` service account.
/// VI: Tài khoản dịch vụ `TrustedInstaller` của Windows.
const TRUSTED_INSTALLER_SID: &str =
    "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

// EN: Access bits that let a trustee replace the executable, its directory, or its ACL.
// VI: Các bit quyền cho phép trustee thay exe, thư mục chứa nó hoặc ACL của chúng.
const FILE_WRITE_DATA: u32 = 0x0000_0002;
const FILE_APPEND_DATA: u32 = 0x0000_0004;
const FILE_WRITE_EA: u32 = 0x0000_0010;
const FILE_DELETE_CHILD: u32 = 0x0000_0040;
const FILE_WRITE_ATTRIBUTES: u32 = 0x0000_0100;
const DELETE: u32 = 0x0001_0000;
const WRITE_DAC: u32 = 0x0004_0000;
const WRITE_OWNER: u32 = 0x0008_0000;
const ACCESS_SYSTEM_SECURITY: u32 = 0x0100_0000;
const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
const GENERIC_ALL: u32 = 0x1000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;

/// EN: Any allow ACE that includes one of these bits must come from a trusted trustee.
/// VI: Mọi ACE allow chứa một trong các bit này phải do trustee tin cậy cấp.
const UNSAFE_ACCESS_MASK: u32 = FILE_WRITE_DATA
    | FILE_APPEND_DATA
    | FILE_WRITE_EA
    | FILE_DELETE_CHILD
    | FILE_WRITE_ATTRIBUTES
    | DELETE
    | WRITE_DAC
    | WRITE_OWNER
    | ACCESS_SYSTEM_SECURITY
    | MAXIMUM_ALLOWED
    | GENERIC_ALL
    | GENERIC_WRITE;

/// EN: `INHERIT_ONLY_ACE` flag value from the low byte of `ACE_FLAGS`; such an ACE does not apply
/// EN: to the object that owns the DACL, only to its children.
/// VI: Giá trị cờ `INHERIT_ONLY_ACE` trong byte thấp của `ACE_FLAGS`; ACE loại này không áp dụng
/// VI: cho chính đối tượng sở hữu DACL mà chỉ cho các đối tượng con.
const INHERIT_ONLY_FLAG: u8 = 0x08;

/// EN: Short, stable reason returned to the UI/log for a blocked elevated autostart.
/// VI: Lý do ngắn, ổn định trả cho UI/log khi elevated autostart bị chặn.
const REASON_KNOWN_FOLDER: &str = "Program Files known folder is unavailable";
const REASON_CURRENT_EXE: &str = "current executable path is unavailable";
const REASON_PATH_ENCODING: &str = "executable or Program Files path is not valid Unicode";
const REASON_CANONICALIZE: &str = "executable or Program Files path cannot be canonicalized";
const REASON_OUTSIDE_PROGRAM_FILES: &str =
    "executable is outside the standard Program Files folder";
const REASON_SECURITY_INFO: &str = "owner or DACL cannot be read";
const REASON_OWNER: &str = "owner of the executable or its directory is untrusted or unreadable";
const REASON_DACL: &str = "DACL is absent or NULL";
const REASON_ACL_MALFORMED: &str = "DACL is malformed";
const REASON_UNSUPPORTED_ACE: &str = "DACL contains an unsupported ACE type";
const REASON_UNSAFE_ACE: &str =
    "DACL grants write, delete, or ACL-change rights to an untrusted trustee";

/// EN: Why the current executable is not allowed to use the elevated logon task.
/// VI: Lý do exe hiện tại không được phép dùng task đăng nhập elevated.
#[derive(Debug)]
enum PolicyError {
    KnownFolder(String),
    CurrentExe(String),
    PathEncoding(String),
    Canonicalize {
        path: String,
        error: String,
    },
    OutsideProgramFiles {
        exe: String,
        program_files: String,
    },
    SecurityInfo {
        path: String,
        code: u32,
    },
    OwnerUnreadable {
        path: String,
    },
    OwnerUntrusted {
        path: String,
        owner: String,
    },
    DaclMissing {
        path: String,
    },
    AclMalformed {
        path: String,
        detail: &'static str,
    },
    UnsupportedAce {
        path: String,
        ace_type: u32,
    },
    UnsafeAce {
        path: String,
        trustee: String,
        mask: u32,
    },
    UnresolvedAce {
        path: String,
        mask: u32,
    },
}

impl PolicyError {
    fn reason(&self) -> &'static str {
        match self {
            Self::KnownFolder(_) => REASON_KNOWN_FOLDER,
            Self::CurrentExe(_) => REASON_CURRENT_EXE,
            Self::PathEncoding(_) => REASON_PATH_ENCODING,
            Self::Canonicalize { .. } => REASON_CANONICALIZE,
            Self::OutsideProgramFiles { .. } => REASON_OUTSIDE_PROGRAM_FILES,
            Self::SecurityInfo { .. } => REASON_SECURITY_INFO,
            Self::OwnerUnreadable { .. } | Self::OwnerUntrusted { .. } => REASON_OWNER,
            Self::DaclMissing { .. } => REASON_DACL,
            Self::AclMalformed { .. } => REASON_ACL_MALFORMED,
            Self::UnsupportedAce { .. } => REASON_UNSUPPORTED_ACE,
            Self::UnsafeAce { .. } | Self::UnresolvedAce { .. } => REASON_UNSAFE_ACE,
        }
    }
}

impl fmt::Display for PolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KnownFolder(error) => {
                write!(f, "cannot resolve the Program Files known folder: {error}")
            }
            Self::CurrentExe(error) => write!(f, "cannot read current executable path: {error}"),
            Self::PathEncoding(path) => write!(f, "path is not valid Unicode: {path}"),
            Self::Canonicalize { path, error } => {
                write!(f, "cannot canonicalize `{path}`: {error}")
            }
            Self::OutsideProgramFiles { exe, program_files } => write!(
                f,
                "executable `{exe}` is not inside the canonical Program Files folder `{program_files}`"
            ),
            Self::SecurityInfo { path, code } => {
                write!(f, "cannot read owner/DACL of `{path}` (Win32 error {code})")
            }
            Self::OwnerUnreadable { path } => {
                write!(f, "owner of `{path}` is missing or unreadable")
            }
            Self::OwnerUntrusted { path, owner } => write!(
                f,
                "owner `{owner}` of `{path}` is not Administrators, SYSTEM, or TrustedInstaller"
            ),
            Self::DaclMissing { path } => write!(f, "`{path}` has no DACL or its DACL is NULL"),
            Self::AclMalformed { path, detail } => {
                write!(f, "DACL of `{path}` is malformed: {detail}")
            }
            Self::UnsupportedAce { path, ace_type } => write!(
                f,
                "DACL of `{path}` contains unsupported ACE type {ace_type}"
            ),
            Self::UnsafeAce {
                path,
                trustee,
                mask,
            } => write!(
                f,
                "DACL of `{path}` gives write/delete/ACL rights (mask {mask:#010X}) to untrusted trustee `{trustee}`"
            ),
            Self::UnresolvedAce { path, mask } => write!(
                f,
                "DACL of `{path}` gives write/delete/ACL rights (mask {mask:#010X}) through an object ACE whose trustee is not verified"
            ),
        }
    }
}

/// EN: Classification of a SID for the elevated-autostart policy.
/// VI: Phân loại SID cho chính sách elevated autostart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrusteeClass {
    Administrators,
    System,
    TrustedInstaller,
    Other,
}

fn classify_trustee(sid: &str) -> TrusteeClass {
    if sid.eq_ignore_ascii_case(ADMINISTRATORS_SID) {
        TrusteeClass::Administrators
    } else if sid.eq_ignore_ascii_case(SYSTEM_SID) {
        TrusteeClass::System
    } else if sid.eq_ignore_ascii_case(TRUSTED_INSTALLER_SID) {
        TrusteeClass::TrustedInstaller
    } else {
        TrusteeClass::Other
    }
}

/// EN: Only these three trustees may own, or hold effective write/delete/ACL rights on, the
/// EN: checked objects. Owners use the same allowlist.
/// VI: Chỉ ba trustee này được sở hữu hoặc giữ quyền ghi/xoá/đổi ACL hiệu lực trên các đối tượng
/// VI: đang kiểm tra. Owner cũng dùng cùng danh sách cho phép.
fn is_trusted_sid(sid: &str) -> bool {
    classify_trustee(sid) != TrusteeClass::Other
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then_some(&text[prefix.len()..])
}

/// EN: Normalizes an absolute Windows path to lowercased components: replaces `/` with `\`,
/// EN: removes `\\?\`/`\\.\` (converting `\\?\UNC\` to UNC), resolves `.`/`..`, and rejects
/// EN: relative, drive-relative, and root-escaping paths with `None`. Pure; never touches the disk.
/// VI: Chuẩn hoá đường dẫn Windows tuyệt đối thành các thành phần chữ thường: đổi `/` thành `\`,
/// VI: bỏ `\\?\`/`\\.\` (đổi `\\?\UNC\` thành UNC), xử lý `.`/`..`, và trả `None` cho đường dẫn
/// VI: tương đối, tương đối theo ổ đĩa hoặc thoát khỏi gốc. Thuần; không đụng đĩa.
fn normalized_components(raw: &str) -> Option<Vec<String>> {
    let replaced = raw.trim().replace('/', "\\");
    let (is_unc, rest) = if let Some(rest) = strip_prefix_ignore_case(&replaced, r"\\?\UNC\") {
        (true, rest)
    } else if let Some(rest) = strip_prefix_ignore_case(&replaced, r"\\?\") {
        (false, rest)
    } else if let Some(rest) = strip_prefix_ignore_case(&replaced, r"\\.\") {
        (false, rest)
    } else if let Some(rest) = replaced.strip_prefix(r"\\") {
        (true, rest)
    } else {
        (false, replaced.as_str())
    };
    let mut segments = rest.split('\\').filter(|segment| !segment.is_empty());
    let mut components: Vec<String> = Vec::new();
    if is_unc {
        let server = segments.next()?.to_ascii_lowercase();
        let share = segments.next()?.to_ascii_lowercase();
        components.push(r"\\".to_owned());
        components.push(server);
        components.push(share);
    } else {
        let first = segments.next()?;
        let bytes = first.as_bytes();
        if bytes.len() != 2 || bytes[1] != b':' || !bytes[0].is_ascii_alphabetic() {
            return None;
        }
        components.push(first.to_ascii_lowercase());
    }
    let root_depth = if is_unc { 3 } else { 1 };
    for segment in segments {
        match segment {
            "." => {}
            ".." => {
                if components.len() <= root_depth {
                    return None;
                }
                components.pop();
            }
            _ => components.push(segment.to_ascii_lowercase()),
        }
    }
    Some(components)
}

/// EN: True when `path` is strictly below `root` after normalization; `root` itself is not inside.
/// VI: Đúng khi `path` nằm dưới `root` sau chuẩn hoá; chính `root` không được tính là nằm trong.
fn path_is_strictly_inside(path: &str, root: &str) -> bool {
    let (Some(path), Some(root)) = (normalized_components(path), normalized_components(root))
    else {
        return false;
    };
    path.len() > root.len() && path.starts_with(&root)
}

/// EN: One ACE reduced to the fields the policy cares about; `sid` is a SID string, when read.
/// VI: Một ACE rút gọn còn các trường chính sách cần; `sid` là chuỗi SID khi đọc được.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AceInput<'a> {
    ace_type: u32,
    flags: u8,
    mask: u32,
    sid: Option<&'a str>,
    well_formed: bool,
}

/// EN: Result of judging one ACE. Deny ACEs are not evaluated (conservative default-deny).
/// VI: Kết quả xét một ACE. ACE deny không được đánh giá (default-deny thận trọng).
#[derive(Debug, Clone, PartialEq, Eq)]
enum AceFinding {
    Keep,
    Malformed,
    Unsupported(u32),
    UntrustedTrustee { trustee: String, mask: u32 },
    UnresolvedTrustee { mask: u32 },
}

/// EN: Pure ACE policy: effective allow ACEs may carry write/delete/ACL rights only for the
/// EN: trusted trustees; inherit-only ACEs do not apply to this object; unknown types deny.
/// VI: Chính sách ACE thuần: ACE allow hiệu lực chỉ được mang quyền ghi/xoá/đổi ACL cho trustee
/// VI: tin cậy; ACE inherit-only không áp dụng cho đối tượng này; loại lạ bị từ chối.
fn assess_ace(ace: &AceInput<'_>) -> AceFinding {
    if !ace.well_formed {
        return AceFinding::Malformed;
    }
    if ace.flags & INHERIT_ONLY_FLAG != 0 {
        return AceFinding::Keep;
    }
    match ace.ace_type {
        ACCESS_ALLOWED_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_ACE_TYPE => {
            if ace.mask & UNSAFE_ACCESS_MASK == 0 {
                return AceFinding::Keep;
            }
            match ace.sid {
                Some(sid) if is_trusted_sid(sid) => AceFinding::Keep,
                Some(sid) => AceFinding::UntrustedTrustee {
                    trustee: sid.to_owned(),
                    mask: ace.mask,
                },
                None => AceFinding::UnresolvedTrustee { mask: ace.mask },
            }
        }
        // EN: Object ACEs carry optional GUIDs before the SID; their trustee is not parsed, so a
        // EN: dangerous object ACE is always refused rather than guessed.
        // VI: ACE object có GUID tùy chọn trước SID; không phân tích trustee nên ACE object nguy
        // VI: hiểm luôn bị từ chối thay vì đoán.
        ACCESS_ALLOWED_OBJECT_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE => {
            if ace.mask & UNSAFE_ACCESS_MASK == 0 {
                AceFinding::Keep
            } else {
                AceFinding::UnresolvedTrustee { mask: ace.mask }
            }
        }
        ACCESS_DENIED_ACE_TYPE
        | ACCESS_DENIED_CALLBACK_ACE_TYPE
        | ACCESS_DENIED_OBJECT_ACE_TYPE
        | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => AceFinding::Keep,
        other => AceFinding::Unsupported(other),
    }
}

fn sid_to_string(sid: PSID) -> Option<String> {
    let mut raw = PWSTR::null();
    // SAFETY: EN — `sid` is a valid SID pointer supplied by the caller (OS security descriptor or
    // SAFETY: EN — ConvertStringSidToSidW); the API allocates a NUL-terminated string in `raw`.
    // SAFETY: VI — `sid` là con trỏ SID hợp lệ do bên gọi cung cấp (security descriptor của OS
    // SAFETY: VI — hoặc ConvertStringSidToSidW); API cấp chuỗi kết thúc NUL trong `raw`.
    unsafe { ConvertSidToStringSidW(sid, std::ptr::from_mut(&mut raw)).ok()? };
    // SAFETY: EN — `raw` is the NUL-terminated string allocated above and stays alive until
    // SAFETY: EN — LocalFree below.
    // SAFETY: VI — `raw` là chuỗi kết thúc NUL được cấp ở trên và còn sống tới LocalFree bên dưới.
    let text = unsafe { raw.to_string().ok() };
    // SAFETY: EN — ConvertSidToStringSidW allocated the string with LocalAlloc; free it once.
    // SAFETY: VI — ConvertSidToStringSidW cấp chuỗi bằng LocalAlloc; giải phóng đúng một lần.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(raw.0.cast())));
    }
    text
}

/// EN: Evaluates a live DACL using only Win32 read calls; no filesystem or ACL is modified.
/// VI: Đánh giá một DACL đang sống chỉ bằng lời gọi đọc Win32; không sửa hệ tệp hay ACL.
#[allow(clippy::too_many_lines)]
fn evaluate_dacl(path: &Path, dacl: *const ACL) -> Result<(), PolicyError> {
    let path_text = path.display().to_string();
    if dacl.is_null() {
        return Err(PolicyError::DaclMissing { path: path_text });
    }
    // SAFETY: EN — `dacl` points to a live ACL kept by the caller (a security descriptor or a
    // SAFETY: EN — synthetic in-memory ACL). GetAclInformation writes only ACL_SIZE_INFORMATION;
    // SAFETY: EN — GetAce returns pointers bounded by that ACL, and every ACE size is checked
    // SAFETY: EN — before a field beyond the 4-byte ACE_HEADER is read with read_unaligned.
    // SAFETY: VI — `dacl` trỏ tới ACL còn sống do bên gọi giữ (security descriptor hoặc ACL tổng
    // SAFETY: VI — hợp trong bộ nhớ). GetAclInformation chỉ ghi ACL_SIZE_INFORMATION; GetAce trả
    // SAFETY: VI — con trỏ nằm trong ACL, và kích thước ACE được kiểm tra trước khi đọc trường sau
    // SAFETY: VI — ACE_HEADER 4 byte bằng read_unaligned.
    unsafe {
        let mut info = ACL_SIZE_INFORMATION::default();
        let info_size = u32::try_from(size_of::<ACL_SIZE_INFORMATION>()).unwrap_or(u32::MAX);
        GetAclInformation(
            dacl,
            std::ptr::from_mut(&mut info).cast(),
            info_size,
            AclSizeInformation,
        )
        .map_err(|_| PolicyError::AclMalformed {
            path: path_text.clone(),
            detail: "GetAclInformation failed",
        })?;
        for index in 0..info.AceCount {
            let mut ace_ptr = std::ptr::null_mut::<c_void>();
            GetAce(dacl, index, std::ptr::from_mut(&mut ace_ptr)).map_err(|_| {
                PolicyError::AclMalformed {
                    path: path_text.clone(),
                    detail: "GetAce failed",
                }
            })?;
            if ace_ptr.is_null() {
                return Err(PolicyError::AclMalformed {
                    path: path_text.clone(),
                    detail: "GetAce returned NULL",
                });
            }
            let header = std::ptr::read_unaligned(ace_ptr.cast::<ACE_HEADER>());
            let size = usize::from(header.AceSize);
            if size < size_of::<ACE_HEADER>() {
                return Err(PolicyError::AclMalformed {
                    path: path_text.clone(),
                    detail: "ACE is smaller than its header",
                });
            }
            let ace_type = u32::from(header.AceType);
            let mask_bearing = matches!(
                ace_type,
                ACCESS_ALLOWED_ACE_TYPE
                    | ACCESS_ALLOWED_CALLBACK_ACE_TYPE
                    | ACCESS_ALLOWED_OBJECT_ACE_TYPE
                    | ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE
                    | ACCESS_DENIED_ACE_TYPE
                    | ACCESS_DENIED_CALLBACK_ACE_TYPE
                    | ACCESS_DENIED_OBJECT_ACE_TYPE
                    | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE
            );
            let mask_offset = size_of::<ACE_HEADER>();
            let sid_offset = mask_offset + size_of::<u32>();
            let mut well_formed = true;
            let mut mask = 0u32;
            let mut sid = None;
            if mask_bearing {
                if size < sid_offset {
                    well_formed = false;
                } else {
                    mask = std::ptr::read_unaligned(
                        ace_ptr.cast::<u8>().add(mask_offset).cast::<u32>(),
                    );
                }
            }
            let is_simple_allow = matches!(
                ace_type,
                ACCESS_ALLOWED_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_ACE_TYPE
            );
            if well_formed && is_simple_allow && mask & UNSAFE_ACCESS_MASK != 0 {
                // EN: SID starts at offset 8 and must fit inside the ACE with its full length.
                // VI: SID bắt đầu ở offset 8 và phải nằm trọn trong ACE theo độ dài thật của nó.
                if size < sid_offset.saturating_add(8) {
                    well_formed = false;
                } else {
                    let sid_ptr = PSID(ace_ptr.cast::<u8>().add(sid_offset).cast());
                    let valid = IsValidSid(sid_ptr).as_bool();
                    let sid_len = if valid {
                        usize::try_from(GetLengthSid(sid_ptr)).unwrap_or(0)
                    } else {
                        0
                    };
                    if !valid || sid_len < 8 || sid_offset.saturating_add(sid_len) > size {
                        well_formed = false;
                    } else {
                        sid = sid_to_string(sid_ptr);
                        if sid.is_none() {
                            well_formed = false;
                        }
                    }
                }
            }
            let finding = assess_ace(&AceInput {
                ace_type,
                flags: header.AceFlags,
                mask,
                sid: sid.as_deref(),
                well_formed,
            });
            match finding {
                AceFinding::Keep => {}
                AceFinding::Malformed => {
                    return Err(PolicyError::AclMalformed {
                        path: path_text.clone(),
                        detail: "ACE is too small or has an invalid SID",
                    });
                }
                AceFinding::Unsupported(ace_type) => {
                    return Err(PolicyError::UnsupportedAce {
                        path: path_text.clone(),
                        ace_type,
                    });
                }
                AceFinding::UntrustedTrustee { trustee, mask } => {
                    return Err(PolicyError::UnsafeAce {
                        path: path_text.clone(),
                        trustee,
                        mask,
                    });
                }
                AceFinding::UnresolvedTrustee { mask } => {
                    return Err(PolicyError::UnresolvedAce {
                        path: path_text.clone(),
                        mask,
                    });
                }
            }
        }
    }
    Ok(())
}

/// EN: Reads the owner and DACL of `path` and requires both to pass the policy.
/// VI: Đọc owner và DACL của `path` và yêu cầu cả hai qua chính sách.
fn check_object_security(path: &Path) -> Result<(), PolicyError> {
    let path_text = path.display().to_string();
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: EN — `wide` is NUL-terminated; GetNamedSecurityInfoW allocates `descriptor` with
    // SAFETY: EN — LocalAlloc and it is freed once below. Owner and DACL pointers read from it are
    // SAFETY: EN — used only while the descriptor is alive.
    // SAFETY: VI — `wide` kết thúc NUL; GetNamedSecurityInfoW cấp `descriptor` bằng LocalAlloc và
    // SAFETY: VI — nó được giải phóng đúng một lần bên dưới. Con trỏ owner/DACL đọc từ đó chỉ dùng
    // SAFETY: VI — khi descriptor còn sống.
    let code = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(wide.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            std::ptr::from_mut(&mut descriptor),
        )
    };
    if code != ERROR_SUCCESS {
        return Err(PolicyError::SecurityInfo {
            path: path_text,
            code: code.0,
        });
    }
    let result = (|| -> Result<(), PolicyError> {
        // SAFETY: EN — `descriptor` is valid until LocalFree below; both getters only read it and
        // SAFETY: EN — return pointers that stay inside it while it is alive.
        // SAFETY: VI — `descriptor` còn hiệu lực tới LocalFree bên dưới; hai hàm getter chỉ đọc nó
        // SAFETY: VI — và trả con trỏ nằm bên trong nó khi nó còn sống.
        unsafe {
            let mut owner = PSID(std::ptr::null_mut());
            let mut owner_defaulted = BOOL::default();
            GetSecurityDescriptorOwner(
                descriptor,
                std::ptr::from_mut(&mut owner),
                std::ptr::from_mut(&mut owner_defaulted),
            )
            .map_err(|_| PolicyError::OwnerUnreadable {
                path: path_text.clone(),
            })?;
            if owner.0.is_null() {
                return Err(PolicyError::OwnerUnreadable {
                    path: path_text.clone(),
                });
            }
            let owner_text = sid_to_string(owner).ok_or_else(|| PolicyError::OwnerUnreadable {
                path: path_text.clone(),
            })?;
            if !is_trusted_sid(&owner_text) {
                return Err(PolicyError::OwnerUntrusted {
                    path: path_text.clone(),
                    owner: owner_text,
                });
            }
            let mut present = BOOL::default();
            let mut dacl = std::ptr::null_mut::<ACL>();
            let mut dacl_defaulted = BOOL::default();
            GetSecurityDescriptorDacl(
                descriptor,
                std::ptr::from_mut(&mut present),
                std::ptr::from_mut(&mut dacl),
                std::ptr::from_mut(&mut dacl_defaulted),
            )
            .map_err(|_| PolicyError::AclMalformed {
                path: path_text.clone(),
                detail: "GetSecurityDescriptorDacl failed",
            })?;
            if !present.as_bool() || dacl.is_null() {
                return Err(PolicyError::DaclMissing {
                    path: path_text.clone(),
                });
            }
            evaluate_dacl(path, dacl)?;
        }
        Ok(())
    })();
    // SAFETY: EN — GetNamedSecurityInfoW allocated `descriptor` with LocalAlloc; free it once.
    // SAFETY: VI — GetNamedSecurityInfoW cấp `descriptor` bằng LocalAlloc; giải phóng đúng một lần.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
    }
    result
}

/// EN: Program Files from the Known Folder API, never from an environment variable.
/// VI: Program Files lấy từ Known Folder API, không bao giờ từ biến môi trường.
fn program_files_known_folder() -> Result<String, String> {
    // SAFETY: EN — SHGetKnownFolderPath returns a CoTaskMemAlloc-allocated NUL-terminated string;
    // SAFETY: EN — it is read into a String and then freed once with CoTaskMemFree.
    // SAFETY: VI — SHGetKnownFolderPath trả chuỗi kết thúc NUL do CoTaskMemAlloc cấp; chuỗi được
    // SAFETY: VI — đọc vào String rồi giải phóng đúng một lần bằng CoTaskMemFree.
    let raw = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None) }
        .map_err(|error| format!("SHGetKnownFolderPath: {error}"))?;
    // SAFETY: EN — `raw` is the NUL-terminated string returned by SHGetKnownFolderPath and is
    // SAFETY: EN — freed only after this read.
    // SAFETY: VI — `raw` là chuỗi kết thúc NUL do SHGetKnownFolderPath trả về và chỉ được giải
    // SAFETY: VI — phóng sau lần đọc này.
    let text =
        unsafe { raw.to_string() }.map_err(|_| "known folder path is not valid Unicode".to_owned());
    // SAFETY: EN — SHGetKnownFolderPath allocated `raw` with CoTaskMemAlloc; free it once.
    // SAFETY: VI — SHGetKnownFolderPath cấp `raw` bằng CoTaskMemAlloc; giải phóng đúng một lần.
    unsafe {
        CoTaskMemFree(Some(raw.0.cast()));
    }
    text
}

fn canonical(path: &Path) -> Result<PathBuf, PolicyError> {
    std::fs::canonicalize(path).map_err(|error| PolicyError::Canonicalize {
        path: path.display().to_string(),
        error: error.to_string(),
    })
}

fn check_elevated_startup_inner() -> Result<(), PolicyError> {
    let known = program_files_known_folder().map_err(PolicyError::KnownFolder)?;
    let program_files = canonical(Path::new(&known))?;
    let current =
        std::env::current_exe().map_err(|error| PolicyError::CurrentExe(error.to_string()))?;
    let exe = canonical(&current)?;
    let program_files_text = program_files
        .to_str()
        .ok_or_else(|| PolicyError::PathEncoding(program_files.display().to_string()))?
        .to_owned();
    let exe_text = exe
        .to_str()
        .ok_or_else(|| PolicyError::PathEncoding(exe.display().to_string()))?
        .to_owned();
    let program_files_components = normalized_components(&program_files_text)
        .ok_or_else(|| PolicyError::PathEncoding(program_files_text.clone()))?;
    if !path_is_strictly_inside(&exe_text, &program_files_text) {
        return Err(PolicyError::OutsideProgramFiles {
            exe: exe_text,
            program_files: program_files_text,
        });
    }
    // EN: Check every directory from the parent up to and including Program Files: replacing a
    // EN: parent directory requires write/delete rights on its own parent, so ancestors matter.
    // VI: Kiểm tra mọi thư mục từ cha exe lên tới và gồm cả Program Files: thay thư mục cha cần
    // VI: quyền ghi/xoá trên thư mục cha của nó, nên các tổ tiên đều quan trọng.
    let mut directory = exe.parent();
    let mut reached_program_files = false;
    while let Some(dir) = directory {
        let dir_text = dir
            .to_str()
            .ok_or_else(|| PolicyError::PathEncoding(dir.display().to_string()))?;
        let dir_components = normalized_components(dir_text)
            .ok_or_else(|| PolicyError::PathEncoding(dir_text.to_owned()))?;
        if dir_components.len() < program_files_components.len()
            || !dir_components.starts_with(&program_files_components)
        {
            return Err(PolicyError::OutsideProgramFiles {
                exe: exe_text,
                program_files: program_files_text,
            });
        }
        check_object_security(dir)?;
        if dir_components == program_files_components {
            reached_program_files = true;
            break;
        }
        directory = dir.parent();
    }
    if !reached_program_files {
        return Err(PolicyError::OutsideProgramFiles {
            exe: exe_text,
            program_files: program_files_text,
        });
    }
    check_object_security(&exe)?;
    Ok(())
}

/// EN: Runs the full policy and logs the precise reason on failure.
/// VI: Chạy toàn bộ chính sách và ghi log lý do cụ thể khi từ chối.
pub(crate) fn check_elevated_startup() -> Result<(), &'static str> {
    match check_elevated_startup_inner() {
        Ok(()) => Ok(()),
        Err(error) => {
            crate::log_line!("install-security: elevated autostart blocked: {error}");
            Err(error.reason())
        }
    }
}

/// EN: `Some(reason)` when the current executable must not use an elevated logon task; `None`
/// EN: when the install location and ACLs pass. Logs the detailed reason on refusal.
/// VI: `Some(ly_do)` khi exe hiện tại không được dùng task đăng nhập elevated; `None` khi vị trí
/// VI: cài đặt và ACL đều đạt. Ghi log lý do cụ thể khi từ chối.
pub fn elevated_startup_block_reason() -> Option<&'static str> {
    check_elevated_startup().err()
}

/// EN: Whether the current executable is allowed to use the elevated logon task.
/// VI: Exe hiện tại có được phép dùng task đăng nhập elevated hay không.
pub fn elevated_startup_allowed() -> bool {
    check_elevated_startup().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows::Win32::Security::{ACE_FLAGS, ACL_REVISION, AddAccessAllowedAceEx, InitializeAcl};

    const USERS_SID: &str = "S-1-5-32-545";
    const UNKNOWN_SID: &str = "S-1-5-21-1111111111-2222222222-3333333333-1001";
    const READ_ONLY_MASK: u32 = 0x0000_0001
        | 0x0000_0008
        | 0x0000_0020
        | 0x0000_0080
        | 0x0002_0000
        | 0x0010_0000
        | 0x2000_0000
        | 0x8000_0000;

    fn sid_from_text(text: &str) -> PSID {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let mut sid = PSID(std::ptr::null_mut());
        // SAFETY: EN — `wide` is NUL-terminated and `sid` receives an allocated SID freed by the
        // SAFETY: EN — test helper after use.
        // SAFETY: VI — `wide` kết thúc NUL và `sid` nhận SID được cấp phát, helper test giải phóng sau.
        let result =
            unsafe { ConvertStringSidToSidW(PCWSTR(wide.as_ptr()), std::ptr::from_mut(&mut sid)) };
        assert!(result.is_ok(), "khong tao duoc SID {text}");
        sid
    }

    fn free_sid(sid: PSID) {
        // SAFETY: EN — ConvertStringSidToSidW allocated `sid` with LocalAlloc; free it once.
        // SAFETY: VI — ConvertStringSidToSidW cấp `sid` bằng LocalAlloc; giải phóng đúng một lần.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(sid.0)));
        }
    }

    /// EN: Builds a synthetic in-memory DACL from (SID, mask, ACE flags) triples. Nothing on disk
    /// EN: or in the registry is touched.
    /// VI: Dựng DACL tổng hợp trong bộ nhớ từ các bộ ba (SID, mask, cờ ACE). Không đụng đĩa/registry.
    fn synthetic_acl(aces: &[(&str, u32, ACE_FLAGS)]) -> ([u32; 96], Vec<PSID>) {
        let mut buffer = [0u32; 96];
        let acl = buffer.as_mut_ptr().cast::<ACL>();
        let length = u32::try_from(size_of::<[u32; 96]>()).expect("kich thuoc buffer");
        // SAFETY: EN — `buffer` is aligned and large enough; `acl` is then used as a live ACL.
        // SAFETY: VI — `buffer` đủ lớn và căn lề; `acl` sau đó được dùng như ACL còn sống.
        let initialized = unsafe { InitializeAcl(acl, length, ACL_REVISION) };
        assert!(initialized.is_ok(), "khong khoi tao duoc ACL");
        let mut sids = Vec::with_capacity(aces.len());
        for (text, mask, flags) in aces {
            let sid = sid_from_text(text);
            // SAFETY: EN — `acl` lives in `buffer` and `sid` lives in `sids` for the test's scope.
            // SAFETY: VI — `acl` nằm trong `buffer` và `sid` nằm trong `sids` suốt phạm vi test.
            let added = unsafe { AddAccessAllowedAceEx(acl, ACL_REVISION, *flags, *mask, sid) };
            assert!(added.is_ok(), "khong them duoc ACE");
            sids.push(sid);
        }
        (buffer, sids)
    }

    fn simple_ace(ace_type: u32, mask: u32, sid: Option<&str>) -> AceInput<'_> {
        AceInput {
            ace_type,
            flags: 0,
            mask,
            sid,
            well_formed: true,
        }
    }

    /// EN: A2 — Program Files containment is component-wise, case-insensitive, and handles
    /// EN: verbatim prefixes, `.`/`..`, separators, and look-alike directory names.
    /// VI: A2 — Quan hệ nằm trong Program Files theo thành phần, không phân biệt hoa thường, xử lý
    /// VI: tiền tố mở rộng, `.`/`..`, dấu phân cách và tên thư mục gần giống.
    #[test]
    fn a2_path_containment_in_program_files() {
        let root = r"C:\Program Files";
        assert!(path_is_strictly_inside(
            r"C:\Program Files\uvi\uvi.exe",
            root
        ));
        assert!(path_is_strictly_inside(
            r"c:\program files\UVI\UVI.EXE",
            root
        ));
        assert!(path_is_strictly_inside(
            r"C:/Program Files/uvi/uvi.exe",
            root
        ));
        assert!(path_is_strictly_inside(
            r"\\?\C:\Program Files\uvi\uvi.exe",
            root
        ));
        assert!(path_is_strictly_inside(
            r"\\.\C:\Program Files\uvi\uvi.exe",
            root
        ));
        assert!(path_is_strictly_inside(
            r"C:\Program Files\uvi\bin\..\uvi.exe",
            root
        ));
        assert!(path_is_strictly_inside(
            r"\\?\C:\Program Files\uvi\.\uvi.exe",
            root
        ));
        assert!(path_is_strictly_inside(
            r"C:\Program Files\uvi",
            r"\\?\c:\program files"
        ));
        assert!(path_is_strictly_inside(
            r"C:\Program Files\uvi\sub\..\sub\uvi.exe",
            root
        ));
    }

    /// EN: A2 — look-alike prefixes, other roots, relative paths, and `..` escaping the root fail.
    /// VI: A2 — tiền tố gần giống, gốc khác, đường dẫn tương đối và `..` thoát khỏi gốc đều bị từ chối.
    #[test]
    fn a2_path_rejects_outside_and_non_absolute() {
        let root = r"C:\Program Files";
        assert!(!path_is_strictly_inside(root, root));
        assert!(!path_is_strictly_inside(
            r"C:\Program Files Old\uvi\uvi.exe",
            root
        ));
        assert!(!path_is_strictly_inside(r"C:\Program Filesx\uvi.exe", root));
        assert!(!path_is_strictly_inside(
            r"C:\ProgramData\uvi\uvi.exe",
            root
        ));
        assert!(!path_is_strictly_inside(
            r"C:\Users\me\AppData\Local\uvi\uvi.exe",
            root
        ));
        assert!(!path_is_strictly_inside(
            r"C:\Program Files\..\Users\me\uvi.exe",
            root
        ));
        assert!(!path_is_strictly_inside(
            r"D:\Program Files\uvi\uvi.exe",
            root
        ));
        assert!(!path_is_strictly_inside(r"Program Files\uvi.exe", root));
        assert!(!path_is_strictly_inside(r"\Program Files\uvi.exe", root));
        assert!(!path_is_strictly_inside(r"C:Program Files\uvi.exe", root));
        assert!(!path_is_strictly_inside(
            r"C:\Program Files\..\..\Windows\uvi.exe",
            root
        ));
        assert!(!path_is_strictly_inside(
            r"\\server\share\Program Files\uvi.exe",
            root
        ));
        assert!(!path_is_strictly_inside("", root));
        assert!(!path_is_strictly_inside(r"C:\Program Files\uvi.exe", ""));
    }

    /// EN: A2 — normalization resolves `.`/`..` and strips extended prefixes; root escape is `None`.
    /// VI: A2 — chuẩn hoá xử lý `.`/`..` và bỏ tiền tố mở rộng; thoát khỏi gốc trả `None`.
    #[test]
    fn a2_normalized_components() {
        let expected = vec![
            "c:".to_owned(),
            "program files".to_owned(),
            "uvi".to_owned(),
            "uvi.exe".to_owned(),
        ];
        assert_eq!(
            normalized_components(r"\\?\C:\Program Files\uvi\bin\..\uvi.exe").as_deref(),
            Some(expected.as_slice())
        );
        assert_eq!(
            normalized_components(r"c:/program files//UVI/./uvi.exe").as_deref(),
            Some(expected.as_slice())
        );
        assert_eq!(
            normalized_components(r"\\.\C:\Program Files\uvi\uvi.exe").as_deref(),
            Some(expected.as_slice())
        );
        assert_eq!(
            normalized_components(r"\\?\UNC\SERVER\Share\uvi\uvi.exe").as_deref(),
            Some(
                vec![
                    r"\\".to_owned(),
                    "server".to_owned(),
                    "share".to_owned(),
                    "uvi".to_owned(),
                    "uvi.exe".to_owned(),
                ]
                .as_slice()
            )
        );
        assert_eq!(normalized_components(r"C:\..\Windows\uvi.exe"), None);
        assert_eq!(normalized_components(r"\\server\share\..\x.exe"), None);
        assert_eq!(normalized_components(r"relative\uvi.exe"), None);
        assert_eq!(normalized_components(r"\Windows\uvi.exe"), None);
    }

    /// EN: A2 — only Administrators, SYSTEM, and `TrustedInstaller` SIDs are trusted; common user,
    /// EN: group, and creator-owner SIDs are not.
    /// VI: A2 — chỉ SID Administrators, SYSTEM và `TrustedInstaller` được tin cậy; SID người dùng,
    /// VI: nhóm thường và creator owner không được tin cậy.
    #[test]
    fn a2_trustee_classification() {
        assert_eq!(
            classify_trustee("S-1-5-32-544"),
            TrusteeClass::Administrators
        );
        assert_eq!(classify_trustee("S-1-5-18"), TrusteeClass::System);
        assert_eq!(
            classify_trustee("s-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"),
            TrusteeClass::TrustedInstaller
        );
        assert_eq!(classify_trustee("S-1-5-32-545"), TrusteeClass::Other);
        assert_eq!(classify_trustee("S-1-5-32-545"), TrusteeClass::Other);
        assert_eq!(classify_trustee("S-1-3-0"), TrusteeClass::Other);
        assert_eq!(classify_trustee(UNKNOWN_SID), TrusteeClass::Other);
        assert_eq!(classify_trustee(""), TrusteeClass::Other);
        assert!(is_trusted_sid("S-1-5-32-544"));
        assert!(is_trusted_sid("S-1-5-18"));
        assert!(is_trusted_sid(
            "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"
        ));
        assert!(!is_trusted_sid("S-1-5-32-545"));
        assert!(!is_trusted_sid(UNKNOWN_SID));
    }

    /// EN: A2 — every write/delete/ACL bit is dangerous, including generic and `MAXIMUM_ALLOWED`
    /// EN: bits; read/execute-only masks are not.
    /// VI: A2 — mọi bit ghi/xoá/đổi ACL đều nguy hiểm, kể cả bit generic và `MAXIMUM_ALLOWED`;
    /// VI: mask chỉ đọc/thực thi thì không.
    #[test]
    fn a2_unsafe_mask_bits() {
        for bit in [
            FILE_WRITE_DATA,
            FILE_APPEND_DATA,
            FILE_WRITE_EA,
            FILE_DELETE_CHILD,
            FILE_WRITE_ATTRIBUTES,
            DELETE,
            WRITE_DAC,
            WRITE_OWNER,
            ACCESS_SYSTEM_SECURITY,
            MAXIMUM_ALLOWED,
            GENERIC_ALL,
            GENERIC_WRITE,
        ] {
            assert_ne!(
                bit & UNSAFE_ACCESS_MASK,
                0,
                "bit {bit:#010X} phai nguy hiem"
            );
        }
        assert_eq!(READ_ONLY_MASK & UNSAFE_ACCESS_MASK, 0);
        assert_ne!((READ_ONLY_MASK | FILE_APPEND_DATA) & UNSAFE_ACCESS_MASK, 0);
        assert_ne!(0x0012_0116 & UNSAFE_ACCESS_MASK, 0);
        assert_ne!(0x001F_01FF & UNSAFE_ACCESS_MASK, 0);
    }

    /// EN: A2 — allow ACEs with dangerous rights pass only for trusted trustees; an allow ACE
    /// EN: for Users, an unknown SID, or an object ACE is refused (default-deny).
    /// VI: A2 — ACE allow có quyền nguy hiểm chỉ đạt cho trustee tin cậy; ACE allow cho Users,
    /// VI: SID lạ hoặc ACE object đều bị từ chối (default-deny).
    #[test]
    fn a2_allow_ace_default_deny() {
        let full = 0x001F_01FF;
        assert_eq!(
            assess_ace(&simple_ace(
                ACCESS_ALLOWED_ACE_TYPE,
                full,
                Some(ADMINISTRATORS_SID)
            )),
            AceFinding::Keep
        );
        assert_eq!(
            assess_ace(&simple_ace(ACCESS_ALLOWED_ACE_TYPE, full, Some(SYSTEM_SID))),
            AceFinding::Keep
        );
        assert_eq!(
            assess_ace(&simple_ace(
                ACCESS_ALLOWED_ACE_TYPE,
                full,
                Some(TRUSTED_INSTALLER_SID)
            )),
            AceFinding::Keep
        );
        assert_eq!(
            assess_ace(&simple_ace(ACCESS_ALLOWED_ACE_TYPE, full, Some(USERS_SID))),
            AceFinding::UntrustedTrustee {
                trustee: USERS_SID.to_owned(),
                mask: full,
            }
        );
        assert_eq!(
            assess_ace(&simple_ace(
                ACCESS_ALLOWED_ACE_TYPE,
                FILE_WRITE_DATA,
                Some(UNKNOWN_SID)
            )),
            AceFinding::UntrustedTrustee {
                trustee: UNKNOWN_SID.to_owned(),
                mask: FILE_WRITE_DATA,
            }
        );
        assert_eq!(
            assess_ace(&simple_ace(
                ACCESS_ALLOWED_ACE_TYPE,
                READ_ONLY_MASK,
                Some(USERS_SID)
            )),
            AceFinding::Keep
        );
        assert_eq!(
            assess_ace(&simple_ace(ACCESS_ALLOWED_ACE_TYPE, full, None)),
            AceFinding::UnresolvedTrustee { mask: full }
        );
        assert_eq!(
            assess_ace(&simple_ace(
                ACCESS_ALLOWED_CALLBACK_ACE_TYPE,
                GENERIC_WRITE,
                Some(USERS_SID)
            )),
            AceFinding::UntrustedTrustee {
                trustee: USERS_SID.to_owned(),
                mask: GENERIC_WRITE,
            }
        );
        assert_eq!(
            assess_ace(&simple_ace(
                ACCESS_ALLOWED_OBJECT_ACE_TYPE,
                DELETE,
                Some(ADMINISTRATORS_SID)
            )),
            AceFinding::UnresolvedTrustee { mask: DELETE }
        );
        assert_eq!(
            assess_ace(&simple_ace(
                ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE,
                WRITE_DAC,
                None
            )),
            AceFinding::UnresolvedTrustee { mask: WRITE_DAC }
        );
        assert_eq!(
            assess_ace(&simple_ace(
                ACCESS_ALLOWED_OBJECT_ACE_TYPE,
                READ_ONLY_MASK,
                None
            )),
            AceFinding::Keep
        );
    }

    /// EN: A2 — deny ACEs are ignored (never grant), unknown ACE types are refused, malformed ACEs
    /// EN: are refused, and inherit-only ACEs do not apply to the checked object.
    /// VI: A2 — ACE deny bị bỏ qua (không cấp quyền), loại ACE lạ bị từ chối, ACE hỏng bị từ chối,
    /// VI: ACE inherit-only không áp dụng cho đối tượng đang kiểm tra.
    #[test]
    fn a2_deny_unknown_malformed_and_inherit_only() {
        let full = 0x001F_01FF;
        assert_eq!(
            assess_ace(&simple_ace(ACCESS_DENIED_ACE_TYPE, full, Some(USERS_SID))),
            AceFinding::Keep
        );
        assert_eq!(
            assess_ace(&simple_ace(
                ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE,
                full,
                None
            )),
            AceFinding::Keep
        );
        assert_eq!(
            assess_ace(&simple_ace(2, 0, None)),
            AceFinding::Unsupported(2)
        );
        assert_eq!(
            assess_ace(&simple_ace(4, full, Some(USERS_SID))),
            AceFinding::Unsupported(4)
        );
        assert_eq!(
            assess_ace(&AceInput {
                ace_type: ACCESS_ALLOWED_ACE_TYPE,
                flags: 0,
                mask: full,
                sid: Some(USERS_SID),
                well_formed: false,
            }),
            AceFinding::Malformed
        );
        assert_eq!(
            assess_ace(&AceInput {
                ace_type: ACCESS_ALLOWED_ACE_TYPE,
                flags: INHERIT_ONLY_FLAG,
                mask: full,
                sid: Some(USERS_SID),
                well_formed: true,
            }),
            AceFinding::Keep
        );
        assert_eq!(
            assess_ace(&AceInput {
                ace_type: ACCESS_ALLOWED_ACE_TYPE,
                flags: INHERIT_ONLY_FLAG,
                mask: full,
                sid: Some(USERS_SID),
                well_formed: false,
            }),
            AceFinding::Malformed
        );
    }

    /// EN: A2 — evaluator over a synthetic DACL in memory: trusted full + read-only Users pass;
    /// EN: an untrusted write ACE is refused with the SID and mask; a dense full-control mask passes.
    /// VI: A2 — bộ đánh giá trên DACL tổng hợp trong bộ nhớ: full cho trusted + chỉ đọc cho Users
    /// VI: đạt; ACE ghi cho trustee lạ bị từ chối kèm SID/mask; mask toàn quyền dày đặc vẫn đạt.
    #[test]
    fn a2_evaluate_synthetic_acl() {
        let path = Path::new(r"C:\Program Files\uvi\uvi.exe");
        let full = 0x001F_01FF;
        let (acl_ok, sids_ok) = synthetic_acl(&[
            (ADMINISTRATORS_SID, full, ACE_FLAGS(0)),
            (SYSTEM_SID, full, ACE_FLAGS(0)),
            (TRUSTED_INSTALLER_SID, full, ACE_FLAGS(0)),
            (USERS_SID, READ_ONLY_MASK, ACE_FLAGS(0)),
        ]);
        assert!(evaluate_dacl(path, acl_ok.as_ptr().cast()).is_ok());
        for sid in sids_ok {
            free_sid(sid);
        }
        let (acl_bad, sids_bad) = synthetic_acl(&[
            (ADMINISTRATORS_SID, full, ACE_FLAGS(0)),
            (USERS_SID, FILE_APPEND_DATA, ACE_FLAGS(0)),
        ]);
        let error = evaluate_dacl(path, acl_bad.as_ptr().cast());
        assert!(matches!(
            error,
            Err(PolicyError::UnsafeAce { ref trustee, mask, .. })
                if trustee == USERS_SID && mask == FILE_APPEND_DATA
        ));
        for sid in sids_bad {
            free_sid(sid);
        }
        let (acl_empty, sids_empty) = synthetic_acl(&[]);
        assert!(evaluate_dacl(path, acl_empty.as_ptr().cast()).is_ok());
        for sid in sids_empty {
            free_sid(sid);
        }
        assert!(matches!(
            evaluate_dacl(path, std::ptr::null()),
            Err(PolicyError::DaclMissing { .. })
        ));
        // EN: A dense ALLOW mask that includes write bits for Users must still be refused.
        // VI: Mask ALLOW dày đặc có bit ghi cho Users vẫn phải bị từ chối.
        let (acl_dense, sids_dense) = synthetic_acl(&[(USERS_SID, 0x001F_01FF, ACE_FLAGS(0))]);
        assert!(matches!(
            evaluate_dacl(path, acl_dense.as_ptr().cast()),
            Err(PolicyError::UnsafeAce { .. })
        ));
        for sid in sids_dense {
            free_sid(sid);
        }
    }

    /// EN: A2 — error reasons are stable and non-empty for every failure variant.
    /// VI: A2 — lý do lỗi ổn định và không rỗng cho mọi biến thể thất bại.
    #[test]
    fn a2_policy_error_reasons() {
        let errors = [
            PolicyError::KnownFolder("x".to_owned()),
            PolicyError::CurrentExe("x".to_owned()),
            PolicyError::PathEncoding("x".to_owned()),
            PolicyError::Canonicalize {
                path: "x".to_owned(),
                error: "y".to_owned(),
            },
            PolicyError::OutsideProgramFiles {
                exe: "x".to_owned(),
                program_files: "y".to_owned(),
            },
            PolicyError::SecurityInfo {
                path: "x".to_owned(),
                code: 5,
            },
            PolicyError::OwnerUnreadable {
                path: "x".to_owned(),
            },
            PolicyError::OwnerUntrusted {
                path: "x".to_owned(),
                owner: USERS_SID.to_owned(),
            },
            PolicyError::DaclMissing {
                path: "x".to_owned(),
            },
            PolicyError::AclMalformed {
                path: "x".to_owned(),
                detail: "d",
            },
            PolicyError::UnsupportedAce {
                path: "x".to_owned(),
                ace_type: 4,
            },
            PolicyError::UnsafeAce {
                path: "x".to_owned(),
                trustee: USERS_SID.to_owned(),
                mask: FILE_WRITE_DATA,
            },
            PolicyError::UnresolvedAce {
                path: "x".to_owned(),
                mask: FILE_WRITE_DATA,
            },
        ];
        for error in &errors {
            assert_ne!(error.reason(), "");
            assert_ne!(error.to_string(), "");
        }
    }
}
