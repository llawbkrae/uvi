//! EN: Manual update service: one short-lived worker per user-triggered check/download.
//! VI: Dịch vụ cập nhật thủ công: một luồng ngắn mỗi lần người dùng bấm kiểm tra/tải.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use uvi_settings::UpdateView;
use uvi_update::{
    MAX_MANIFEST_SIZE, MAX_RELEASES_RESPONSE_SIZE, MAX_SIGNATURE_SIZE, Manifest, PackageFile,
    Version, extract_package, manifest_url, package_url, parse_latest_release, parse_releases,
    releases_api_url, releases_latest_url, select_release, signature_url, verify_archive,
    verify_signed_manifest,
};

const API_HEADERS: &str =
    "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";
const DOWNLOAD_HEADERS: &str = "Accept: application/octet-stream\r\n";
const UPDATE_TEMP_SUFFIX: &str = ".uvi-new";
const UPDATE_BACKUP_SUFFIX: &str = ".uvi-old";

#[derive(Debug)]
enum State {
    Idle,
    Checking,
    UpToDate,
    Available {
        version: Version,
        manifest: Manifest,
    },
    Downloading {
        version: Version,
    },
    Ready {
        version: Version,
        files: Vec<PackageFile>,
    },
    Applying {
        version: Version,
    },
    Error(String),
}

/// EN: Shared manual-update state; callbacks from Settings call into this service.
/// VI: Trạng thái cập nhật thủ công dùng chung; callback từ Settings gọi vào dịch vụ này.
pub struct UpdateService {
    state: Mutex<State>,
    current_version: Version,
    install_exe: Option<PathBuf>,
}

impl UpdateService {
    pub fn new(version: &'static str) -> Arc<Self> {
        let current_version = Version::parse(version).unwrap_or_else(|_| {
            uvi_win::log_line!("update: invalid current package version: {version}");
            Version::new(0, 0, 0)
        });
        Arc::new(Self {
            state: Mutex::new(State::Idle),
            current_version,
            install_exe: std::env::current_exe().ok(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// EN: Maps the internal service state to the small view consumed by Settings.
    /// VI: Ánh xạ trạng thái nội bộ sang view nhỏ mà Settings dùng.
    pub fn view(&self) -> UpdateView {
        match &*self.lock() {
            State::Idle => UpdateView::Idle,
            State::Checking => UpdateView::Checking,
            State::UpToDate => UpdateView::UpToDate,
            State::Available { version, .. } => UpdateView::Available {
                version: version.to_string(),
            },
            State::Downloading { version } => UpdateView::Downloading {
                version: version.to_string(),
            },
            State::Ready { version, .. } | State::Applying { version } => UpdateView::Ready {
                version: version.to_string(),
            },
            State::Error(error) => UpdateView::Error(error.clone()),
        }
    }

    /// EN: Starts an explicit user-triggered check; ignored while another operation is active.
    /// VI: Bắt đầu kiểm tra do người dùng yêu cầu; bỏ qua khi thao tác khác đang chạy.
    pub fn start_check(self: &Arc<Self>) {
        {
            let mut state = self.lock();
            if !matches!(*state, State::Idle | State::UpToDate | State::Error(_)) {
                return;
            }
            *state = State::Checking;
        }
        uvi_win::log_line!("update: check requested");
        let service = Arc::clone(self);
        if let Err(error) = std::thread::Builder::new()
            .name("update".into())
            .spawn(move || service.run_check())
        {
            uvi_win::log_line!("update: cannot create update thread: {error}");
            *self.lock() = State::Error("Không tạo được luồng cập nhật".to_owned());
            uvi_settings::notify_update_changed();
        }
    }

    fn run_check(&self) {
        match self.fetch_candidate() {
            Ok(Some((version, manifest))) => {
                uvi_win::log_line!("update: found version {version}");
                *self.lock() = State::Available { version, manifest };
            }
            Ok(None) => {
                uvi_win::log_line!("update: already on latest eligible version");
                *self.lock() = State::UpToDate;
            }
            Err(error) => {
                uvi_win::log_line!("update: check failed: {error}");
                *self.lock() = State::Error(error);
            }
        }
        uvi_settings::notify_update_changed();
    }

    fn fetch_candidate(&self) -> Result<Option<(Version, Manifest)>, String> {
        let release = if self.current_version.pre.is_empty() {
            let bytes = match uvi_win::net::http_get_https(
                releases_latest_url(),
                API_HEADERS,
                MAX_RELEASES_RESPONSE_SIZE,
            ) {
                Ok(bytes) => bytes,
                Err(uvi_win::WinError::HttpStatus(404)) => return Ok(None),
                Err(error) => {
                    return Err(format!("Không tải được release ổn định mới nhất: {error}"));
                }
            };
            parse_latest_release(&bytes)
                .map_err(|error| error.to_string())?
                .filter(|release| release.version > self.current_version)
        } else {
            let releases_bytes = uvi_win::net::http_get_https(
                releases_api_url(),
                API_HEADERS,
                MAX_RELEASES_RESPONSE_SIZE,
            )
            .map_err(|error| format!("Không tải được danh sách release: {error}"))?;
            let releases = parse_releases(&releases_bytes).map_err(|error| error.to_string())?;
            select_release(&releases, &self.current_version)
        };
        let Some(release) = release else {
            return Ok(None);
        };
        let manifest_bytes = uvi_win::net::http_get_https(
            &manifest_url(&release.version),
            DOWNLOAD_HEADERS,
            MAX_MANIFEST_SIZE,
        )
        .map_err(|error| format!("Không tải được manifest: {error}"))?;
        let signature_bytes = uvi_win::net::http_get_https(
            &signature_url(&release.version),
            DOWNLOAD_HEADERS,
            MAX_SIGNATURE_SIZE,
        )
        .map_err(|error| format!("Không tải được chữ ký manifest: {error}"))?;
        let signature_hex = std::str::from_utf8(&signature_bytes)
            .map_err(|_| "Chữ ký manifest không phải UTF-8".to_owned())?;
        let manifest = verify_signed_manifest(&manifest_bytes, signature_hex)
            .map_err(|error| error.to_string())?;
        let manifest_version = manifest.version().map_err(|error| error.to_string())?;
        if manifest_version != release.version
            || manifest.tag != release.tag
            || manifest_version <= self.current_version
            || (self.current_version.pre.is_empty() && !manifest_version.pre.is_empty())
        {
            return Err("Manifest không khớp release đã chọn".to_owned());
        }
        Ok(Some((manifest_version, manifest)))
    }

    /// EN: Starts downloading the verified manifest's archive; ignored outside Available state.
    /// VI: Bắt đầu tải gói của manifest đã xác minh; bỏ qua nếu không ở trạng thái Available.
    pub fn start_download(self: &Arc<Self>) {
        let (version, manifest) = {
            let mut state = self.lock();
            let State::Available { version, manifest } = &*state else {
                return;
            };
            let version = version.clone();
            let manifest = manifest.clone();
            *state = State::Downloading {
                version: version.clone(),
            };
            (version, manifest)
        };
        uvi_win::log_line!("update: download requested version {version}");
        let service = Arc::clone(self);
        if let Err(error) = std::thread::Builder::new()
            .name("update".into())
            .spawn(move || service.run_download(version, &manifest))
        {
            uvi_win::log_line!("update: cannot create update thread: {error}");
            *self.lock() = State::Error("Không tạo được luồng cập nhật".to_owned());
            uvi_settings::notify_update_changed();
        }
    }

    fn run_download(&self, version: Version, manifest: &Manifest) {
        let result = (|| -> Result<Vec<PackageFile>, String> {
            let max_bytes = usize::try_from(manifest.asset.size)
                .map_err(|_| "Kích thước gói cập nhật quá lớn".to_owned())?;
            let archive =
                uvi_win::net::http_get_https(&package_url(&version), DOWNLOAD_HEADERS, max_bytes)
                    .map_err(|error| format!("Không tải được gói cập nhật: {error}"))?;
            verify_archive(manifest, &archive).map_err(|error| error.to_string())?;
            extract_package(&archive).map_err(|error| error.to_string())
        })();
        match result {
            Ok(files) => {
                uvi_win::log_line!("update: downloaded and verified version {version}");
                *self.lock() = State::Ready { version, files };
            }
            Err(error) => {
                uvi_win::log_line!("update: download failed: {error}");
                *self.lock() = State::Error(error);
            }
        }
        uvi_settings::notify_update_changed();
    }

    /// EN: Applies the downloaded package and restarts; returns true when restart was launched.
    /// VI: Áp dụng gói đã tải và khởi động lại; trả true khi đã khởi chạy bản mới.
    pub fn apply(&self) -> bool {
        let (version, files) = {
            let mut state = self.lock();
            let State::Ready { version, files } = &mut *state else {
                return false;
            };
            let version = version.clone();
            let files = std::mem::take(files);
            *state = State::Applying {
                version: version.clone(),
            };
            (version, files)
        };
        let Some(exe) = self.install_exe.clone() else {
            let error = "Không xác định được đường dẫn uvi.exe".to_owned();
            uvi_win::log_line!("update: apply failed: {error}");
            *self.lock() = State::Error(error);
            return false;
        };
        match install_package(&exe, &files, |path| {
            uvi_win::elevate::relaunch_for_update(path).map_err(|error| error.to_string())
        }) {
            Ok(()) => {
                uvi_win::log_line!("update: installed version {version}; restarting");
                true
            }
            Err(error) => {
                uvi_win::log_line!("update: apply failed: {error}");
                *self.lock() = State::Error(error);
                false
            }
        }
    }
}

fn sibling_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn target_path(install_dir: &Path, exe: &Path, package_path: &str) -> PathBuf {
    if package_path == "uvi.exe" {
        exe.to_path_buf()
    } else {
        install_dir.join(package_path)
    }
}

fn io_failure(action: &str, label: &str, error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::PermissionDenied {
        format!("{action} {label}: không có quyền ghi — hãy chạy uvi bằng quyền Quản trị viên")
    } else {
        format!("{action} {label}: {error}")
    }
}

fn install_package(
    exe: &Path,
    files: &[PackageFile],
    launch: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let install_dir = exe
        .parent()
        .ok_or_else(|| "Không xác định được thư mục cài đặt".to_owned())?;
    let docs = files.iter().filter(|file| file.path != "uvi.exe");
    let exe_file = files.iter().find(|file| file.path == "uvi.exe");
    let ordered: Vec<&PackageFile> = docs.chain(exe_file).collect();
    if ordered.is_empty() {
        return Err("Gói cập nhật không có tệp".to_owned());
    }

    let mut staged: Vec<(PathBuf, PathBuf, &'static str)> = Vec::with_capacity(ordered.len());
    let write_result = (|| -> Result<(), String> {
        for file in ordered {
            let target = target_path(install_dir, exe, file.path);
            if let Some(parent) = target.parent()
                && let Err(error) = fs::create_dir_all(parent)
            {
                return Err(io_failure("Không tạo được thư mục", file.path, &error));
            }
            let temp = sibling_with_suffix(&target, UPDATE_TEMP_SUFFIX);
            if temp.exists() {
                fs::remove_file(&temp)
                    .map_err(|error| io_failure("Không dọn được tệp tạm", file.path, &error))?;
            }
            let write_temp = (|| -> Result<(), String> {
                let mut handle = File::create(&temp)
                    .map_err(|error| io_failure("Không ghi được tệp", file.path, &error))?;
                handle
                    .write_all(&file.bytes)
                    .map_err(|error| io_failure("Không ghi được tệp", file.path, &error))?;
                handle
                    .sync_all()
                    .map_err(|error| io_failure("Không đồng bộ được tệp", file.path, &error))?;
                Ok(())
            })();
            if let Err(error) = write_temp {
                let _ = fs::remove_file(&temp);
                return Err(error);
            }
            staged.push((target, temp, file.path));
        }
        Ok(())
    })();
    if let Err(error) = write_result {
        for (_, temp, _) in &staged {
            let _ = fs::remove_file(temp);
        }
        return Err(error);
    }

    let mut replaced: Vec<(PathBuf, PathBuf, bool, &'static str)> = Vec::new();
    let apply_result = (|| -> Result<(), String> {
        for (target, temp, label) in &staged {
            let backup = sibling_with_suffix(target, UPDATE_BACKUP_SUFFIX);
            if backup.exists() {
                fs::remove_file(&backup)
                    .map_err(|error| io_failure("Không dọn được bản sao lưu", label, &error))?;
            }
            let had_original = target.exists();
            if had_original {
                fs::rename(target, &backup)
                    .map_err(|error| io_failure("Không đổi tên được tệp", label, &error))?;
            }
            if let Err(error) = fs::rename(temp, target) {
                let mut message = io_failure("Không thay được tệp", label, &error);
                if had_original && let Err(restore_error) = fs::rename(&backup, target) {
                    let _ = write!(
                        message,
                        "; không khôi phục được bản cũ ({restore_error}); bản sao lưu .uvi-old còn trong thư mục cài đặt"
                    );
                }
                return Err(message);
            }
            replaced.push((target.clone(), backup, had_original, label));
        }
        launch(exe)
    })();

    if let Err(error) = apply_result {
        let rollback_failures = restore_replaced(&replaced);
        for (_, temp, _) in &staged {
            let _ = fs::remove_file(temp);
        }
        if !rollback_failures.is_empty() {
            return Err(format!(
                "{error}; khôi phục chưa xong: {}",
                rollback_failures.join("; ")
            ));
        }
        return Err(error);
    }
    Ok(())
}

fn restore_replaced(replaced: &[(PathBuf, PathBuf, bool, &'static str)]) -> Vec<String> {
    let mut failures = Vec::new();
    for (target, backup, had_original, label) in replaced.iter().rev() {
        if *had_original {
            match fs::remove_file(target) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    failures.push(format!(
                        "{label}: không xoá được tệp mới ({error}); bản sao lưu .uvi-old còn trong thư mục cài đặt"
                    ));
                    continue;
                }
            }
            if let Err(error) = fs::rename(backup, target) {
                failures.push(format!(
                    "{label}: không khôi phục được bản cũ ({error}); bản sao lưu .uvi-old còn trong thư mục cài đặt"
                ));
            }
        } else if let Err(error) = fs::remove_file(target)
            && error.kind() != io::ErrorKind::NotFound
        {
            failures.push(format!("{label}: không dọn được tệp mới ({error})"));
        }
    }
    failures
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_TEST: AtomicUsize = AtomicUsize::new(1);

    fn temp_dir(name: &str) -> PathBuf {
        let id = NEXT_TEST.fetch_add(1, Ordering::Relaxed);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("update-{name}-{}-{id}", std::process::id()));
        fs::create_dir_all(&dir).expect("tao thu muc tam");
        dir
    }

    fn package() -> Vec<PackageFile> {
        vec![
            PackageFile {
                path: "uvi.exe",
                bytes: b"MZnew-exe".to_vec(),
            },
            PackageFile {
                path: "README.md",
                bytes: b"new readme".to_vec(),
            },
            PackageFile {
                path: "LICENSE",
                bytes: b"new license".to_vec(),
            },
            PackageFile {
                path: "THIRD_PARTY_NOTICES.md",
                bytes: b"new notices".to_vec(),
            },
            PackageFile {
                path: "third_party/cpui/LICENSE",
                bytes: b"new cpui license".to_vec(),
            },
            PackageFile {
                path: "third_party/cpui/NOTICE",
                bytes: b"new cpui notice".to_vec(),
            },
        ]
    }

    fn seed_install(dir: &Path) -> PathBuf {
        let exe = dir.join("uvi.exe");
        fs::write(&exe, b"MZold-exe").expect("ghi exe cu");
        fs::write(dir.join("README.md"), b"old readme").expect("ghi readme cu");
        fs::write(dir.join("LICENSE"), b"old license").expect("ghi license cu");
        fs::write(dir.join("THIRD_PARTY_NOTICES.md"), b"old notices").expect("ghi notices cu");
        let cpui = dir.join("third_party/cpui");
        fs::create_dir_all(&cpui).expect("tao thu muc cpui");
        fs::write(cpui.join("LICENSE"), b"old cpui license").expect("ghi cpui license cu");
        fs::write(cpui.join("NOTICE"), b"old cpui notice").expect("ghi cpui notice cu");
        fs::write(dir.join("config.toml"), b"version = 1\n").expect("ghi config");
        exe
    }

    #[test]
    fn u1_install_package_replaces_all_files_and_preserves_config() {
        let dir = temp_dir("apply-ok");
        let exe = seed_install(&dir);
        let launched = std::cell::Cell::new(false);
        install_package(&exe, &package(), |path| {
            assert_eq!(path, exe);
            launched.set(true);
            Ok(())
        })
        .expect("cap nhat thanh cong");
        assert!(launched.get());
        assert_eq!(fs::read(&exe).expect("doc exe"), b"MZnew-exe");
        assert_eq!(
            fs::read(exe.with_file_name("README.md")).expect("doc readme"),
            b"new readme"
        );
        assert_eq!(
            fs::read(dir.join("third_party/cpui/NOTICE")).expect("doc notice"),
            b"new cpui notice"
        );
        assert_eq!(
            fs::read(dir.join("config.toml")).expect("doc config"),
            b"version = 1\n"
        );
        assert_eq!(
            fs::read(sibling_with_suffix(&exe, UPDATE_BACKUP_SUFFIX)).expect("doc backup"),
            b"MZold-exe"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn u1_install_package_rolls_back_when_launch_fails() {
        let dir = temp_dir("apply-fail");
        let exe = seed_install(&dir);
        let error = install_package(&exe, &package(), |_| Err("launch failed".to_owned()))
            .expect_err("phai loi");
        assert_eq!(error, "launch failed");
        assert_eq!(fs::read(&exe).expect("doc exe"), b"MZold-exe");
        assert_eq!(
            fs::read(dir.join("README.md")).expect("doc readme"),
            b"old readme"
        );
        assert_eq!(
            fs::read(dir.join("third_party/cpui/NOTICE")).expect("doc notice"),
            b"old cpui notice"
        );
        assert_eq!(
            fs::read(dir.join("config.toml")).expect("doc config"),
            b"version = 1\n"
        );
        let leftovers: Vec<String> = fs::read_dir(&dir)
            .expect("doc thu muc")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(UPDATE_TEMP_SUFFIX))
            .collect();
        assert!(leftovers.is_empty(), "con tep tam: {leftovers:?}");
        let _ = fs::remove_dir_all(&dir);
    }
}
