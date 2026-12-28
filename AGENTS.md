# AGENTS.md — uvi

> Hướng dẫn cho coding agent và người đóng góp làm việc trên `uvi`. Đọc trước khi sửa mã.
> [README](README.md) giới thiệu ứng dụng; hành vi hiện hành được xác định bởi mã nguồn và test.

## 1. Tổng quan

`uvi` là bộ gõ tiếng Việt cho Windows 10/11 x64, viết bằng Rust. Ứng dụng dùng Simple Telex,
hỗ trợ Unicode và Unicode Compound, có V mode (tiếng Việt) và E mode (tiếng Anh). Giữ thay đổi
nhỏ, đúng phạm vi yêu cầu; không thêm tính năng, dependency hay tầng trừu tượng khi chưa cần.

**Toolchain:** Rust stable ≥ 1.101.0, edition 2024, target `x86_64-pc-windows-msvc`; cần MSVC
Build Tools và Windows SDK. `Cargo.toml` khai báo mức tối thiểu, `rust-toolchain.toml` theo kênh
`stable`. Khi đổi mức này, cập nhật `Cargo.toml`, `README.md` và `AGENTS.md` trong cùng thay đổi.

## 2. Các crate

| Crate | Trách nhiệm |
|---|---|
| `uvi-lang` | Kiểu dữ liệu từ đang gõ, phân tích, modifier, đặt dấu, dựng chữ, bảng mã — thuần |
| `uvi-session` | Trạng thái V/E, `on_key`, `Effect`, biên từ, commit, backspace — thuần |
| `uvi-config` | Đọc, ghi `config.toml`, giá trị mặc định và kiểm tra cấu hình |
| `uvi-update` | Chính sách cập nhật thuần: manifest ký Ed25519, semver, SHA-256, allowlist ZIP — thuần |
| `uvi-win` | Lớp Win32 duy nhất: hook bàn phím, hook chuột chỉ bump epoch vô hiệu hoá lịch sử, xuất ký tự, khay, phím tắt, tự khởi động, nâng quyền, log, HTTPS WinHTTP, khởi chạy lại sau cập nhật |
| `uvi-settings` | Cửa sổ Settings bằng CPUI, chạy trong cùng `uvi.exe` |
| `uvi-app` | Binary `uvi.exe`: ghép engine, phiên gõ, cấu hình, hook, UI và dịch vụ cập nhật thủ công |
| `uvi-selftest` | Harness kiểm thử transport thật; không phải binary sản phẩm |

Hướng phụ thuộc giữa các crate là một chiều: `uvi-lang` không phụ thuộc crate nội bộ nào;
`uvi-session`, `uvi-config` → `uvi-lang`; `uvi-win` → `uvi-session`; `uvi-settings` → `uvi-config`
và CPUI; `uvi-update` không phụ thuộc crate nội bộ nào; `uvi-selftest` → `uvi-session`, `uvi-win`;
`uvi-app` → `uvi-config`, `uvi-session`, `uvi-win`, `uvi-settings`, `uvi-update`. Không tạo
vòng phụ thuộc, không đưa Win32 vào crate thuần, không dồn logic engine hoặc UI vào `uvi-app`.

## 3. Luật kiến trúc

- **Một binary, một process bình thường.** Sản phẩm là `uvi.exe`; không thêm CLI, subcommand hay tiến trình con.
  Các cờ nội bộ hiện hành: `--startup`, `--admin-restart`, `--update-restart`. Hai ngoại lệ hẹp được phép
  khởi chạy lại chính exe: bật/tắt chế độ quản trị viên và hoàn tất cập nhật thủ công; bản kế nhiệm chờ
  mutex một-instance. Trong lúc bàn giao có thể có hai tiến trình `uvi.exe` trong thời gian ngắn, không
  có helper, service hay cơ chế spawn chung nào khác.
- **Không TSF, không IPC hoặc shared memory mới.** COM chỉ được dùng trong `uvi-win` cho
  Task Scheduler và shell dispatch hạ quyền. Không thêm COM/TSF cho UI, engine hay tích hợp ứng dụng.
- **`uvi-lang` và `uvi-session` là crate thuần.** Không dùng `windows`, `std::fs`, `std::net`,
  `std::thread`, `std::process`, `std::env`, `SystemTime` hay thời gian hệ thống ngầm. I/O và thời gian
  truyền vào qua tham số. Không cấp phát heap trên đường xử lý phím.
- **`on_key` là cửa duy nhất vào policy gõ và phải là hàm thuần.** Không `SendInput`, đọc registry,
  ghi log hay I/O bên trong; mọi tác động ra ngoài đi qua `Effect`.
- **E mode đi xuyên 100%.** Trả phím thẳng cho hệ điều hành bằng `CallNextHookEx`, không đưa vào engine,
  không buffer, không xử lý modifier. Không thêm ngoại lệ "gần như E mode".
- **Không thêm validity gate, spell-check hay tự khôi phục phím.** Không tự dịch hành vi gõ sang quy tắc
  mới từ cảm giác; xác nhận bằng ví dụ thực tế và test trước. Sửa hành vi phải có test đi kèm.
- **UI dùng CPUI, ghim chính xác `cpui = "=0.4.3"` chỉ trong `uvi-settings`.** Không nâng phiên bản,
  đổi framework hoặc tạo event loop CPUI thứ hai khi chưa có yêu cầu. Giữ khởi tạo theo nhu cầu:
  không tạo CPUI trước yêu cầu mở Settings đầu tiên (kể cả lần tự mở sau khởi động); event loop chạy
  trên main thread và chỉ được tạo một lần cho mỗi process. UI lỗi không được làm chết hook/khay.
- **Không thêm thread thường trực hoặc async.** Ba thread thường trực do ứng dụng tạo là main/tray, hook và worker
  cấu hình; thread nội bộ của CPUI/winit không tính. Ngoại lệ hẹp: một thread `update` ngắn hạn chỉ được tạo khi
  người dùng bấm kiểm tra/tải cập nhật, tự kết thúc sau thao tác; không polling, không chạy nền. Không dùng `tokio`.
- **`unsafe` chỉ thuộc `uvi-win`.** Mỗi khối phải có `// SAFETY:` song ngữ giải thích vì sao hợp lệ.
  Ngoại lệ duy nhất là test đếm cấp phát `crates/uvi-lang/tests/no_alloc.rs`, không nằm trong binary.
- **Dependency phải có lý do.** Không thêm crate nếu vài dòng mã đủ dùng. Kiểm tra giấy phép của
  dependency mới và cập nhật `Cargo.lock` bằng Cargo. Không sửa tay `Cargo.lock` hay `third_party/`.

## 4. An toàn và dữ liệu

- Callback hook phải sống sót và nhanh (mục tiêu ≤1 ms một phím): không cấp phát nặng, I/O, chờ khóa
  hay `SendInput`. Bọc entry bằng `catch_unwind`; panic không được vượt qua FFI. Chỉ bỏ qua sự kiện
  injected của chính mình, không bỏ qua mọi sự kiện injected.
- `WH_MOUSE_LL` chỉ được tăng một bộ đếm khi nhấn nút chuột để vô hiệu hoá lịch sử từ trong RAM; không
  lưu toạ độ, không ghi log, không chặn sự kiện chuột, không thêm thread.
- Log mặc định tắt. Khi bật, ghi vào `%LOCALAPPDATA%\uvi\logs\`; không log nội dung ô mật khẩu.
  Không tắt các biện pháp bảo vệ hiện có chỉ để tiện chẩn đoán.
- Ứng dụng không có telemetry và không tự động kiểm tra/cài cập nhật. Ngoại lệ duy nhất là cập nhật thủ công:
  khi người dùng bấm trong Settings, app được gọi HTTPS tới repo GitHub Releases cố định (`llawbkrae/uvi`) và
  host CDN do GitHub chuyển hướng tới để lấy release, manifest, chữ ký và gói ZIP; không gọi mạng nào khác, không gửi token hay dữ liệu
  người dùng. Mọi gói phải qua chữ ký manifest Ed25519 + SHA-256 + allowlist ZIP trước khi thay tệp; lỗi phải
  giữ nguyên bản cài.
- Chạy `uvi.exe` hoặc `uvi-selftest` có cài hook bàn phím chỉ khi được phép và đã hiểu tác động:
  nó có thể xung đột với bộ gõ khác, đụng cấu hình, autostart hoặc Scheduled Task thật. Dùng môi
  trường/cấu hình cô lập khi cần thử; không xoá hay sửa thiết lập người dùng để làm test xanh.
- Không đưa token, mật khẩu, khóa API, nội dung `config.toml`, log phím hay đường dẫn cá nhân vào mã,
  tài liệu, commit, issue hoặc đầu ra công khai. Không chạy lệnh phá dữ liệu chưa commit khi chưa được duyệt.

## 5. Quy ước mã và test

- Viết tài liệu công khai bằng tiếng Việt; định danh, tên file và tên test bằng tiếng Anh không dấu.
  Comment trong `.rs` dùng cặp EN rồi VI, cùng ý, ngắn gọn; giữ marker `SAFETY:` và `TODO`.
- Mỗi hành vi mới cần test có tên mang ID chức năng. Không xoá, bỏ qua hay nới lỏng test hiện hành
  để test xanh; nếu test cũ sai, sửa có lý do và ghi rõ trong thay đổi.
- Fixture oracle phải đến từ nguồn độc lập với engine. Không sinh kỳ vọng bằng chính engine, không sửa
  tay fixture để che lỗi; báo lại khi oracle và kết quả lệch nhau.
- Giữ các bất biến: backspace xoá ký tự hiển thị cuối (kể cả dấu tổ hợp), commit không đổi văn bản,
  Unicode ↔ Compound round-trip đúng. Không test nào ngoài `uvi-selftest` được gọi `SendInput`.
- `uvi-win` dùng `thiserror`; `uvi-app` dùng `anyhow` ở biên. Không `unwrap()`/`expect()` trên đường hook
  hoặc khởi động. Không đổi hành vi công khai mà không cập nhật README và test liên quan.

## 6. Kiểm tra trước khi hoàn tất

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --quiet
cargo build --release
```

Sau khi sửa mã, các lệnh trên phải đạt; nếu không chạy được, nói rõ lệnh nào và vì sao. Tắt
`uvi.exe` đang chạy trước khi build vì Windows khoá file. Không chạy bản trong `target\` để kết luận
hành vi hook. Sau khi chạy thử phải dọn tiến trình, hook và autostart do thử nghiệm tạo ra.

## 7. Git và giấy phép

- Không `git push`, tạo tag/release, xoá nhánh, force-push hay viết lại lịch sử khi chưa được yêu cầu.
  Không dùng `reset --hard`, `clean -fd` hay lệnh tương đương để xoá thay đổi chưa commit.
- Commit nhỏ, tập trung, theo conventional commits với mô tả tiếng Việt không dấu, ví dụ
  `fix(hook): bo qua su kien injected cua chinh uvi`. Không commit `target/`, log, bí mật hay file rác.
- Mã `uvi` theo **MITNC-1.0 (MIT + NO CLAUDE)**, source-available chứ không phải OSI open source.
  CPUI/Winc và dependency giữ giấy phép riêng; giữ nguyên `LICENSE`, `third_party/cpui/LICENSE` và
  `third_party/cpui/NOTICE`. Không đổi giấy phép dự án hay gỡ thông báo bên thứ ba khi chưa được duyệt.
- Release cập nhật được ký manifest bằng Ed25519; khóa riêng chỉ ở secret `UVI_UPDATE_SIGNING_KEY` hoặc ngoài
  repo, không commit/in ra; khóa công khai ở `scripts/update-public-key.hex` (được nhúng vào `uvi-update`) phải
  khớp khóa dùng khi phát hành.
- Mơ hồ hoặc mâu thuẫn về phạm vi, hành vi hay dữ liệu: hỏi trước khi mở rộng. Nêu rõ giới hạn và
  phần chưa kiểm chứng khi bàn giao.

## 8. Phát hành bản mới

Workflow release (`.github/workflows/release.yml`) tạo ZIP, `.sha256`, `update.json` rồi ký
`update.json` bằng Ed25519. Cần cấu hình secret `UVI_UPDATE_SIGNING_KEY` trên GitHub chứa khóa
riêng Ed25519 PKCS#8 PEM (không mật khẩu); khóa công khai trong `scripts/update-public-key.hex`
(được nhúng vào `uvi-update`) phải khớp khóa dùng khi ký.

Chạy một lần để tạo khóa (giữ khóa riêng ngoài repo, không commit hay in ra):

```powershell
python -m pip install cryptography
python scripts/sign-update.py generate-key --out "$env:USERPROFILE\.config\uvi\update-signing-key.pem"
```

Lệnh in ra khóa công khai dạng hex; ghi giá trị đó vào `scripts/update-public-key.hex` nếu đổi
khóa. Đưa nội dung khóa riêng vào secret `UVI_UPDATE_SIGNING_KEY`. Có thể chạy
`./scripts/package-release.ps1 -SkipBuild` rồi ký thử cục bộ bằng
`python scripts/sign-update.py sign dist/update.json --key-file <đường-dẫn-khóa>`; workflow mới là
nơi ký bản phát hành chính thức. Workflow cài dependency ký từ `scripts/requirements-signing.txt`
(ghim phiên bản + hash) và xác minh chữ ký bằng khóa công khai nhúng trước khi tạo release.
