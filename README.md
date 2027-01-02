# uvi — bộ gõ tiếng Việt cho Windows

`uvi` là bộ gõ tiếng Việt cho Windows 10/11 x64, viết bằng Rust.

> **Trạng thái:** bản hiện tại là **0.2.1**, phân phối dạng portable (giải nén là chạy, không có bộ cài) và **chưa ký số**. Hãy sao lưu dữ liệu quan trọng trước khi dùng.

## Bắt đầu nhanh

1. Mở [trang Releases](https://github.com/llawbkrae/uvi/releases) và tải `uvi-v0.2.1-windows-x64.zip` cùng tệp `.zip.sha256` đi kèm.
2. Kiểm tra SHA-256 (dấu vân tay điện tử của tệp) trong PowerShell tại thư mục chứa ZIP:

   ```powershell
   $zip = '.\uvi-v0.2.1-windows-x64.zip'
   $expected = (Get-Content "$zip.sha256").Split()[0]
   if ((Get-FileHash $zip -Algorithm SHA256).Hash -ieq $expected) { 'SHA-256: OK' } else { 'SHA-256: SAI' }
   ```

   Kết quả phải là `SHA-256: OK`. Nếu là `SAI`, xoá tệp và tải lại; đừng chạy tệp không khớp.
3. Giải nén vào thư mục bạn có quyền ghi, ví dụ `%LOCALAPPDATA%\Programs\uvi`, rồi chạy `uvi.exe`. Lần chạy đầu mở Settings.

**SmartScreen/antivirus:** vì `uvi.exe` chưa ký số và dùng hook phím/chuột toàn cục, Windows hoặc antivirus có thể cảnh báo. Chỉ tiếp tục khi tệp đúng từ Release của repo và SHA-256 khớp.

Chi tiết: [Cài đặt, cập nhật và gỡ cài đặt](https://github.com/llawbkrae/uvi/blob/master/user-guide/install.md)

## Sử dụng hằng ngày

- **Đổi V/E:** `Ctrl+Shift` (chỉ hai phím modifier), nhấp đúp biểu tượng khay, hoặc bấm **Tiếng Việt**/**Tiếng Anh** trong Settings.
- **Mở Settings:** chuột phải biểu tượng khay → **Mở**. Đóng Settings không thoát ứng dụng; ứng dụng vẫn chạy nền.
- **Thoát hẳn:** chuột phải biểu tượng khay → **Thoát**.
- **Mặc định:** V mode, Simple Telex, Unicode, đặt dấu kiểu mới, tổ hợp `Ctrl+Shift`.
- **Cập nhật:** trong Settings bấm **Kiểm tra cập nhật**. Ứng dụng chỉ nối mạng khi bạn bấm, không tự kiểm tra.

Chi tiết: [Cách dùng và thiết lập](https://github.com/llawbkrae/uvi/blob/master/user-guide/usage.md)

## Cấu hình và log

`config.toml` nằm cạnh `uvi.exe`, không nằm trong AppData. Hãy giữ lại file này khi thay bản mới vì nó chứa toàn bộ thiết lập của bạn.

Log nằm ở `%LOCALAPPDATA%\uvi\logs\`. Ngay cả khi ghi log gỡ lỗi tắt, dòng khởi động và lỗi vẫn được ghi. Log có thể chứa nội dung phím, tiêu đề cửa sổ và tên ứng dụng — hãy kiểm tra trước khi gửi cho người khác.

Chi tiết: [Cách dùng và thiết lập](https://github.com/llawbkrae/uvi/blob/master/user-guide/usage.md) · [Bảo mật và riêng tư](https://github.com/llawbkrae/uvi/blob/master/user-guide/security.md)

## Giới hạn đã biết

- Không gõ được ở màn hình bảo mật UAC, Ctrl+Alt+Del, màn hình khoá, tiến trình SYSTEM hoặc phiên khác.
- Một số game chặn input giả lập; cửa sổ quyền cao cần `uvi` cũng chạy quyền cao (UIPI).
- `ArrowLeft`/`ArrowRight` chỉ mở lại từ khi con trỏ ở **cuối từ**; sửa dấu bằng chuột chưa được hỗ trợ.
- Trên Firefox, một số ô nhập đặc biệt (OTP, số, email, ô đã đầy ký tự) có thể bị mất thêm một ký tự khi sửa dấu.

## Bảo mật — đọc trước khi bật quyền Quản trị viên

> **⚠️ Ba cảnh báo quan trọng:**
>
> 1. **Tệp chưa ký số:** chỉ chạy khi tải từ Release chính thức và SHA-256 khớp.
> 2. **Quản trị viên + Khởi động cùng Windows là leo thang đặc quyền:** mỗi lần đăng nhập, `uvi.exe` chạy quyền Quản trị viên không hỏi UAC. Chỉ bật tổ hợp này khi `uvi.exe` và `config.toml` ở thư mục chỉ Quản trị viên ghi được, ví dụ `C:\Program Files\uvi\`. Ứng dụng không kiểm tra hay chặn tổ hợp nguy hiểm này. Cách đặt đúng: xem [hướng dẫn cài đặt](https://github.com/llawbkrae/uvi/blob/master/user-guide/install.md).
> 3. **Log gỡ lỗi có thể ghi nội dung bạn gõ:** mặc định tắt; chỉ bật khi cần chẩn đoán và tắt ngay sau đó.

`uvi` dùng hook bàn phím toàn cục để xem phím trước ứng dụng đích rồi gửi chữ thay thế. Lịch sử tối đa 8 từ chỉ trong RAM. Ứng dụng không tiêm DLL, không cài TSF/IME, không mở cổng lắng nghe, không có telemetry và không tự cập nhật.

Chi tiết: [Bảo mật và riêng tư](https://github.com/llawbkrae/uvi/blob/master/user-guide/security.md)

## Gỡ cài đặt

1. Mở Settings, tắt **Khởi động cùng Windows** và **Chạy dưới quyền Quản trị viên** nếu đang bật.
2. Chuột phải biểu tượng khay → **Thoát**, rồi xoá thư mục ứng dụng.
3. Tuỳ chọn: xoá `%LOCALAPPDATA%\uvi\logs`.

Nếu không mở được ứng dụng, hãy xoá mục tự khởi động thủ công theo hướng dẫn chi tiết: [Cài đặt, cập nhật và gỡ cài đặt](https://github.com/llawbkrae/uvi/blob/master/user-guide/install.md)

## Tự build từ mã nguồn

Yêu cầu: Windows 10/11 x64, Rust stable từ 1.101.0, MSVC Build Tools kèm Windows SDK. Thoát `uvi` đang chạy trước khi build vì Windows khoá file đang chạy.

```powershell
cargo build --release --locked
.\target\release\uvi.exe
```

## Báo lỗi

Mở [issue](https://github.com/llawbkrae/uvi/issues), kèm phiên bản `uvi` (trong Settings), phiên bản Windows, bước tái hiện và mong đợi/thực tế. Đừng gửi `config.toml`, log chứa nội dung phím hoặc bí mật.

## Giấy phép

Mã nguồn theo **MITNC-1.0 (MIT + NO CLAUDE)** — xem [LICENSE](LICENSE). Thông tin bên thứ ba nằm trong [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

[![](https://img.shields.io/badge/powered_by-dsh-4D6BFE?style=flat-square&logo=deepseek&logoColor=white)](https://github.com/deepseek-ai/deepseek-harness)
