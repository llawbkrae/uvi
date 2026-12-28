//! EN: Minimal HTTPS GET client via `WinHTTP` for manual update checks and downloads.
//! VI: Client HTTPS GET tối giản qua `WinHTTP` cho kiểm tra và tải cập nhật thủ công.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::core::{PCWSTR, w};

use crate::WinError;

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: handle do WinHTTP tao va chi dong mot lan trong Drop.
            // SAFETY: the handle was created by WinHTTP and is closed once in Drop.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn split_https_url(url: &str) -> Result<(String, String), WinError> {
    let rest = url.strip_prefix("https://").ok_or(WinError::InsecureUrl)?;
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, format!("/{path}")),
        None => (rest, "/".to_owned()),
    };
    let invalid_host = authority.is_empty()
        || authority.contains('@')
        || authority.contains(':')
        || authority.contains('?')
        || authority.contains('#')
        || authority
            .bytes()
            .any(|byte| !byte.is_ascii_graphic() || byte == b'\\');
    let invalid_path = path.contains('\r') || path.contains('\n') || path.contains('\0');
    if invalid_host || invalid_path {
        return Err(WinError::InsecureUrl);
    }
    Ok((authority.to_owned(), path))
}

/// EN: Performs a synchronous HTTPS GET with Windows certificate validation and a size cap.
/// VI: Thực hiện HTTPS GET đồng bộ với xác thực chứng chỉ của Windows và giới hạn kích thước.
#[allow(clippy::too_many_lines)]
pub fn http_get_https(url: &str, headers: &str, max_bytes: usize) -> Result<Vec<u8>, WinError> {
    if max_bytes == 0 || headers.contains('\0') {
        return Err(WinError::InsecureUrl);
    }
    let (host, path) = split_https_url(url)?;
    let agent = wide(concat!("uvi/", env!("CARGO_PKG_VERSION")));
    let host_wide = wide(&host);
    let path_wide = wide(&path);
    let headers_wide: Vec<u16> = headers.encode_utf16().collect();

    // SAFETY: EN — static UTF-16 agent string lives for this call; null proxy arguments are allowed.
    // SAFETY: VI — chuỗi UTF-16 tĩnh sống suốt lời gọi; tham số proxy null được phép.
    let mut session = unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session.is_null() {
        // SAFETY: same arguments as above; fall back for older proxy configuration.
        // SAFETY: cùng tham số như trên; dự phòng cho cấu hình proxy cũ hơn.
        session = unsafe {
            WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        };
    }
    if session.is_null() {
        return Err(WinError::NoNetwork);
    }
    let session = Handle(session);
    // SAFETY: session is a valid WinHTTP session handle.
    // SAFETY: session là handle phiên WinHTTP hợp lệ.
    unsafe { WinHttpSetTimeouts(session.0, 10_000, 15_000, 30_000, 60_000) }
        .map_err(WinError::Win)?;
    // SAFETY: host_wide is NUL-terminated and lives for this call.
    // SAFETY: host_wide kết thúc NUL và sống suốt lời gọi này.
    let connect = unsafe {
        WinHttpConnect(
            session.0,
            PCWSTR(host_wide.as_ptr()),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        )
    };
    if connect.is_null() {
        return Err(WinError::NoNetwork);
    }
    let connect = Handle(connect);
    // SAFETY: connect is valid; path_wide is NUL-terminated; only HTTPS is requested.
    // SAFETY: connect hợp lệ; path_wide kết thúc NUL; chỉ yêu cầu HTTPS.
    let request = unsafe {
        WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            PCWSTR(path_wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if request.is_null() {
        return Err(WinError::NoNetwork);
    }
    let request = Handle(request);
    let header_slice = (!headers_wide.is_empty()).then_some(headers_wide.as_slice());
    // SAFETY: request is valid; header slice stays alive for the call; no request body.
    // SAFETY: request hợp lệ; slice header còn sống trong lời gọi; không có body.
    unsafe { WinHttpSendRequest(request.0, header_slice, None, 0, 0, 0) }.map_err(WinError::Win)?;
    // SAFETY: request was sent; null reserved context is required.
    // SAFETY: request đã được gửi; ngữ cảnh reserved null theo yêu cầu.
    unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) }.map_err(WinError::Win)?;

    let mut status = 0u32;
    let mut status_len = u32::try_from(size_of::<u32>()).unwrap_or(4);
    // SAFETY: status and status_len point to valid writable storage for this call.
    // SAFETY: status và status_len trỏ tới bộ nhớ ghi hợp lệ trong lời gọi này.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &raw mut status_len,
            ptr::null_mut(),
        )
    }
    .map_err(WinError::Win)?;
    if status != 200 {
        return Err(WinError::HttpStatus(status));
    }

    let mut body = Vec::with_capacity(max_bytes.min(64 * 1024));
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let mut available = 0u32;
        // SAFETY: available points to valid writable storage.
        // SAFETY: available trỏ tới bộ nhớ ghi hợp lệ.
        unsafe { WinHttpQueryDataAvailable(request.0, &raw mut available) }
            .map_err(WinError::Win)?;
        if available == 0 {
            break;
        }
        let to_read = available.min(u32::try_from(buffer.len()).unwrap_or(u32::MAX));
        let mut read = 0u32;
        // SAFETY: buffer and read are valid for to_read bytes; request is open.
        // SAFETY: buffer và read hợp lệ cho to_read byte; request đang mở.
        unsafe {
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                to_read,
                &raw mut read,
            )
        }
        .map_err(WinError::Win)?;
        if read == 0 {
            break;
        }
        let read_len = usize::try_from(read).unwrap_or(usize::MAX);
        if body.len().saturating_add(read_len) > max_bytes {
            return Err(WinError::ResponseTooLarge);
        }
        body.extend_from_slice(&buffer[..read_len]);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn u1_net_url_parser_requires_https_and_rejects_userinfo_or_control_chars() {
        assert_eq!(
            split_https_url("https://api.github.com/repos/a/b/releases?per_page=30")
                .expect("URL hop le"),
            (
                "api.github.com".to_owned(),
                "/repos/a/b/releases?per_page=30".to_owned()
            )
        );
        assert!(split_https_url("http://github.com/x").is_err());
        assert!(split_https_url("https://user@github.com/x").is_err());
        assert!(split_https_url("https://github.com:443/x").is_err());
        assert!(split_https_url("https://github.com/x\nInjected").is_err());
    }
}
