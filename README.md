# uvi — bộ gõ tiếng Việt cho Windows

`uvi` là bộ gõ tiếng Việt cho Windows 10/11 x64, viết bằng Rust. Ứng dụng dùng **Simple Telex**, hỗ trợ hai bảng mã Unicode và Unicode Compound, và cho phép chuyển qua lại giữa V mode (tiếng Việt) với E mode (tiếng Anh); ở E mode, phím đi qua nguyên vẹn. Mục tiêu là một bộ gõ dùng được ngay với cấu hình mặc định hợp lý, không cần thiết lập trước.

## Cài đặt

**Yêu cầu:** Windows 10/11 x64, Rust stable ≥ 1.101.0 và MSVC Build Tools kèm Windows SDK.

Từ thư mục gốc dự án:

```powershell
cargo build --release
.\target\release\uvi.exe
```

Ứng dụng nằm tại `target\release\uvi.exe`. Nếu `uvi.exe` đang chạy, hãy thoát trước khi build. Lần chạy đầu dùng cấu hình mặc định và tự mở Settings; có thể bật **Khởi động cùng Windows** tại đó.

## Giấy phép

Mã nguồn `uvi` theo giấy phép **MITNC-1.0 — MIT + NO CLAUDE License** — xem [LICENSE](LICENSE).
