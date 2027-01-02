# Cài đặt, cập nhật và gỡ cài đặt

Hướng dẫn này dành cho người dùng cuối. Nếu bạn chỉ cần chạy nhanh, hãy làm theo mục 1; các mục sau giải thích vì sao cần kiểm tra tệp và cách dọn sạch khi gỡ.

## 1. Tải và kiểm tra tệp

1. Mở [trang Releases](https://github.com/llawbkrae/uvi/releases) và tải hai tệp của bản cần dùng: `uvi-v<version>-windows-x64.zip` và tệp `.zip.sha256` đi kèm, ví dụ `uvi-v0.2.1-windows-x64.zip`.
2. SHA-256 là dấu vân tay điện tử của tệp ZIP. Tệp `.zip.sha256` chứa vân tay đúng; bạn so vân tay của tệp vừa tải với vân tay đó để biết tệp có nguyên vẹn và đúng nguồn không.
3. Mở PowerShell tại thư mục chứa ZIP và chạy:

   ```powershell
   $zip = '.\uvi-v0.2.1-windows-x64.zip'
   $expected = (Get-Content "$zip.sha256").Split()[0]
   if ((Get-FileHash $zip -Algorithm SHA256).Hash -ieq $expected) { 'SHA-256: OK' } else { 'SHA-256: SAI' }
   ```

4. Kết quả phải là `SHA-256: OK`. Nếu là `SHA-256: SAI`, xoá tệp vừa tải, tải lại từ Release và kiểm tra lần nữa. Đừng chạy tệp không khớp.

Bạn cũng có thể sao chép vân tay trong tệp `.zip.sha256` và đối chiếu thủ công với kết quả của `Get-FileHash`, nhưng cách trên tự so khớp nên ít sai sót hơn.

## 2. Giải nén và chạy lần đầu

- Giải nén vào thư mục bạn có quyền ghi, ví dụ `%LOCALAPPDATA%\Programs\uvi`. Cách đặt này giúp lần chạy đầu tạo được `config.toml` mà không cần quyền Quản trị viên.
- ZIP gồm `uvi.exe`, README, `LICENSE`, `THIRD_PARTY_NOTICES.md` và giấy phép CPUI (`third_party/cpui/LICENSE`, `third_party/cpui/NOTICE`). Không có bộ cài, không có lối tắt Start Menu và không tự ghi vào Program Files.
- Chạy `uvi.exe`. Cửa sổ Settings tự mở ở lần chạy đầu và mỗi lần chạy sau; đóng Settings không thoát ứng dụng.

## 3. SmartScreen và antivirus

SmartScreen là cơ chế của Windows cảnh báo về chương trình tải từ internet chưa có chữ ký số và chưa có uy tín. Vì `uvi.exe` chưa ký số, lần chạy đầu có thể bị chặn với thông báo “Windows protected your PC”.

Trình diệt virus cũng có thể cảnh báo vì bộ gõ dùng hook bàn phím/chuột toàn cục (cơ chế xem phím trước khi ứng dụng đích nhận) — hành vi này dễ bị hiểu nhầm là đáng ngờ.

Chỉ tiếp tục khi cả hai điều kiện đều đúng: tệp đến từ trang Releases của repo và SHA-256 khớp. Nếu không xác minh được nguồn gốc, hãy xoá tệp thay vì cho phép chạy.

## 4. Tuỳ chọn: đặt trong Program Files

Chỉ cần cách này nếu bạn muốn bật **Khởi động cùng Windows** kèm **Chạy dưới quyền Quản trị viên**. Lý do và cảnh báo đầy đủ nằm ở [Bảo mật và riêng tư](https://github.com/llawbkrae/uvi/blob/master/user-guide/security.md).

Mở PowerShell bằng quyền Quản trị viên tại thư mục đã giải nén:

```powershell
New-Item -ItemType Directory -Force 'C:\Program Files\uvi'
Copy-Item .\uvi.exe 'C:\Program Files\uvi\'
Copy-Item .\config.toml 'C:\Program Files\uvi\'   # chỉ khi đã có config cần giữ
```

**Lưu ý quyền ghi:** khi `uvi.exe` nằm trong Program Files, tiến trình chạy quyền thường không ghi được `config.toml`. Muốn đổi thiết lập, hãy chạy `C:\Program Files\uvi\uvi.exe` bằng quyền Quản trị viên.

## 5. Cập nhật thủ công

- Trong Settings, bấm **Kiểm tra cập nhật**. `uvi` chỉ gọi GitHub Releases khi bạn bấm; không tự kiểm tra lúc khởi động hay định kỳ.
- Nếu có bản mới, bấm **Cập nhật** để tải gói ZIP. Ứng dụng xác minh manifest (danh sách tệp và mã băm của gói) có chữ ký Ed25519 (chữ ký số để kiểm tra gói đúng do dự án phát hành) và SHA-256 trước khi thay tệp.
- Bấm **Khởi động lại** để thay cả gói, giữ nguyên `config.toml` và file lạ trong thư mục.
- Cần quyền ghi vào thư mục cài đặt. Nếu cài trong Program Files, hãy bật **Chạy dưới quyền Quản trị viên** hoặc chạy `uvi.exe` bằng quyền Quản trị viên trước khi cập nhật.
- Các tệp `*.uvi-old` được giữ để khôi phục thủ công nếu bản mới gặp sự cố; bạn có thể xoá chúng khi đã chạy ổn định.
- Cách cũ vẫn dùng được: tải ZIP từ Releases, kiểm tra SHA-256, tự giải nén và thay `uvi.exe`, giữ lại `config.toml`.

Xem thêm: [Cách dùng và thiết lập](https://github.com/llawbkrae/uvi/blob/master/user-guide/usage.md) · [Bảo mật và riêng tư](https://github.com/llawbkrae/uvi/blob/master/user-guide/security.md)

## 6. Gỡ cài đặt

1. Mở Settings (chuột phải biểu tượng khay → **Mở**). Nếu `uvi` nằm trong Program Files, hãy mở bằng quyền Quản trị viên để đổi được thiết lập.
2. Tắt **Khởi động cùng Windows**; tắt **Chạy dưới quyền Quản trị viên** nếu đang bật. Ứng dụng có thể hỏi UAC (hộp đồng ý của Windows khi nâng quyền) và tự mở lại ở quyền thường.
3. Chọn **Thoát** trong menu chuột phải của biểu tượng khay. Thoát ứng dụng không tự tắt mục tự khởi động, nên bước 2 cần làm trước.
4. Xoá thư mục đã giải nén (`uvi.exe`, `config.toml`, file giấy phép, các tệp `*.uvi-old` nếu có).
5. Tuỳ chọn: xoá `%LOCALAPPDATA%\uvi\logs`, hoặc bấm **Xoá log** trong Settings trước khi thoát.

### Dọn sạch thủ công khi không mở được ứng dụng

- **Registry:** dùng Registry Editor xoá giá trị `uvi` trong `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- **Task Scheduler:** mở Task Scheduler, kiểm tra task `uvi` trong Task Scheduler Library có trỏ tới `uvi.exe` cũ của bạn không, rồi xoá task đó.
- Sau đó xoá thư mục ứng dụng và log như trên.

Ứng dụng chỉ thêm mục tự khởi động khi bạn bật **Khởi động cùng Windows** trong Settings. Xem cơ chế Run key và Task Scheduler tại [Bảo mật và riêng tư](https://github.com/llawbkrae/uvi/blob/master/user-guide/security.md).
