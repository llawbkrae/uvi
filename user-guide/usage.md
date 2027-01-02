# Cách dùng và thiết lập

## 1. Dùng hằng ngày

Sau khi chạy, biểu tượng V/E nằm ở khay hệ thống (Windows 11 có thể giấu trong mục `^`). Mỗi lần chạy — kể cả khi Windows tự khởi động — `uvi` tự mở Settings; đóng cửa sổ Settings không thoát ứng dụng.

- **Đổi V/E:** nhấn tổ hợp mặc định `Ctrl+Shift` (chỉ hai phím modifier, không cần phím thứ ba), nhấp đúp biểu tượng khay, hoặc bấm **Tiếng Việt** / **Tiếng Anh** ở hàng chế độ gõ trong Settings.
- **Mở Settings:** nhấp chuột phải biểu tượng khay rồi chọn **Mở**. Menu khay chỉ có **Mở** và **Thoát**.
- **Thoát hẳn:** nhấp chuột phải biểu tượng khay rồi chọn **Thoát**. Thoát không tự tắt mục tự khởi động.

Ở V mode, `uvi` xử lý Simple Telex, ví dụ gõ `owf` được `ờ`. Ở E mode, phím đi qua nguyên vẹn như khi không có bộ gõ.

## 2. Thiết lập trong Settings

Các thiết lập thường dùng gồm bảng mã, kiểu đặt dấu, tổ hợp chuyển V/E, chế độ mặc định khi khởi động, tiếng bíp khi chuyển, bật ghi log gỡ lỗi, khởi động cùng Windows, chạy dưới quyền Quản trị viên, ngôn ngữ và giao diện của Settings.

- Chữ **Reset** cạnh một hàng đưa riêng hàng đó về mặc định.
- **Khôi phục mặc định** đưa toàn bộ cấu hình về mặc định, đồng thời tắt **Khởi động cùng Windows** và tắt chế độ Quản trị viên (khi lưu cấu hình thành công).
- **Kiểm tra cập nhật** chỉ nối mạng khi bạn bấm; xem [Cài đặt, cập nhật và gỡ cài đặt](https://github.com/llawbkrae/uvi/blob/master/user-guide/install.md).

### Cấu hình mặc định

| Thiết lập | Mặc định |
|---|---|
| Chế độ gõ khi khởi động | V (tiếng Việt) |
| Kiểu gõ và bảng mã | Simple Telex, Unicode, đặt dấu kiểu mới |
| Tổ hợp chuyển V/E | `Ctrl+Shift` (chỉ modifier) |
| Khởi động cùng Windows, Quản trị viên, ghi log gỡ lỗi, tiếng bíp | Đều tắt |

## 3. File `config.toml`

**`config.toml` nằm cạnh `uvi.exe`**, không nằm trong AppData.

- Ở lần chạy đầu, nếu thư mục ghi được, `uvi` tạo file này với cấu hình mặc định; nếu không ghi được, ứng dụng vẫn chạy bằng mặc định và ghi lỗi vào log.
- Settings ghi lại file mỗi khi bạn đổi thiết lập.
- Ứng dụng tự nạp lại khi bạn sửa file (với nội dung hợp lệ) trong lúc đang chạy.
- Hãy giữ lại `config.toml` khi thay bản mới — file này chứa toàn bộ thiết lập của bạn.

## 4. Log

Log nằm ở `%LOCALAPPDATA%\uvi\logs\`:

- `uvi-YYYY-MM-DD.log` — hoạt động và lỗi của ngày đó.
- `crash-YYYY-MM-DD.log` — khi ứng dụng gặp sự cố.
- `replay.log` — dữ liệu phát lại phím để chẩn đoán, khi được xuất ra.

Ngay cả khi ghi log gỡ lỗi đang tắt, các dòng khởi động và lỗi vẫn được ghi; chi tiết gỡ lỗi, trong đó có nội dung phím, chỉ được ghi khi bạn bật công tắc đó. Xem cách bật/tắt và rủi ro tại [Bảo mật và riêng tư](https://github.com/llawbkrae/uvi/blob/master/user-guide/security.md).

Trong Settings, mục thư mục log có nút **Mở** để mở thư mục và **Xoá log** để xoá ngay các file log do `uvi` tạo, không hỏi xác nhận. Tắt ghi log không xoá các file đã ghi trên đĩa.

Log có thể chứa nội dung phím, tiêu đề cửa sổ và tên ứng dụng — hãy xem lại và che thông tin nhạy cảm trước khi gửi cho người khác.

## 5. Giới hạn đã biết

- Không gõ được ở màn hình bảo mật của UAC, màn hình Ctrl+Alt+Del, màn hình khoá, tiến trình SYSTEM hoặc tiến trình ở phiên (session) khác.
- Một số game chặn input giả lập nên không nhận được chữ thay thế.
- Cửa sổ đang chạy quyền cao cần `uvi` cũng chạy elevated mới gõ được (giới hạn UIPI, User Interface Privilege Isolation: Windows chặn tiến trình quyền thấp gửi phím vào tiến trình quyền cao).
- `ArrowLeft`/`ArrowRight` chỉ mở lại được từ khi con trỏ dừng đúng **cuối từ** (trước dấu cách/dấu câu); đặt con trỏ giữa từ rồi gõ phím dấu không sửa dấu từ cũ.
- Sửa dấu bằng chuột (click vào từ) chưa được hỗ trợ.
- Trên Firefox, `uvi` chèn tạm ký tự `U+202F` rồi xoá ngay để huỷ phần gợi ý autofill đang bôi chọn trước khi sửa chữ, nhờ đó giữ nguyên autofill của Firefox. Cách này áp dụng cho mọi ô nhập trong cửa sổ `firefox.exe`; ô từ chối ký tự đó (ví dụ `maxlength` đã đầy, ô OTP/số/email lọc ký tự) có thể bị mất thêm một ký tự.

## 6. Liên kết liên quan

- Cài đặt/cập nhật/gỡ: [Cài đặt, cập nhật và gỡ cài đặt](https://github.com/llawbkrae/uvi/blob/master/user-guide/install.md)
- Quyền, log và riêng tư: [Bảo mật và riêng tư](https://github.com/llawbkrae/uvi/blob/master/user-guide/security.md)
