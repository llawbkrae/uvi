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
| `uvi-win` | Lớp Win32 duy nhất: hook bàn phím, xuất ký tự, khay, phím tắt, tự khởi động, nâng quyền, log |
| `uvi-settings` | Cửa sổ Settings bằng CPUI, chạy trong cùng `uvi.exe` |
| `uvi-app` | Binary `uvi.exe`: ghép engine, phiên gõ, cấu hình, hook và UI |
| `uvi-selftest` | Harness kiểm thử transport thật; không phải binary sản phẩm |

Hướng phụ thuộc giữa các crate là một chiều: `uvi-lang` không phụ thuộc crate nội bộ nào;
`uvi-session`, `uvi-config` → `uvi-lang`; `uvi-win` → `uvi-session`; `uvi-settings` → `uvi-config`
và CPUI; `uvi-selftest` → `uvi-session`, `uvi-win`; `uvi-app` → bốn crate ghép sản phẩm. Không tạo
vòng phụ thuộc, không đưa Win32 vào crate thuần, không dồn logic engine hoặc UI vào `uvi-app`.

## 3. Luật kiến trúc

- **Một binary, một process.** Sản phẩm là `uvi.exe`; không thêm CLI, subcommand hay tiến trình con.
  Chỉ `--startup` và `--admin-restart` là cờ nội bộ hiện hành. Cơ chế tự khởi động lại khi bật/tắt
  chế độ quản trị viên là ngoại lệ hẹp; không mở rộng thành cơ chế spawn hay tự cập nhật chung.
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
- **Không thêm thread ứng dụng hoặc async.** Ba thread do ứng dụng tạo là main/tray, hook và worker
  cấu hình; thread nội bộ của CPUI/winit không tính. Không dùng `tokio`.
- **`unsafe` chỉ thuộc `uvi-win`.** Mỗi khối phải có `// SAFETY:` song ngữ giải thích vì sao hợp lệ.
  Ngoại lệ duy nhất là test đếm cấp phát `crates/uvi-lang/tests/no_alloc.rs`, không nằm trong binary.
- **Dependency phải có lý do.** Không thêm crate nếu vài dòng mã đủ dùng. Kiểm tra giấy phép của
  dependency mới và cập nhật `Cargo.lock` bằng Cargo. Không sửa tay `Cargo.lock` hay `third_party/`.

## 4. An toàn và dữ liệu

- Callback hook phải sống sót và nhanh (mục tiêu ≤1 ms một phím): không cấp phát nặng, I/O, chờ khóa
  hay `SendInput`. Bọc entry bằng `catch_unwind`; panic không được vượt qua FFI. Chỉ bỏ qua sự kiện
  injected của chính mình, không bỏ qua mọi sự kiện injected.
- Log mặc định tắt. Khi bật, ghi vào `%LOCALAPPDATA%\uvi\logs\`; không log nội dung ô mật khẩu.
  Không tắt các biện pháp bảo vệ hiện có chỉ để tiện chẩn đoán.
- Ứng dụng không có mạng, telemetry hay tự cập nhật. Không thêm các chức năng đó khi chưa được yêu cầu.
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
- Mơ hồ hoặc mâu thuẫn về phạm vi, hành vi hay dữ liệu: hỏi trước khi mở rộng. Nêu rõ giới hạn và
  phần chưa kiểm chứng khi bàn giao.
