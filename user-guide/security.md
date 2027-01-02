# Bảo mật và riêng tư

Trang này giải thích ở mức người dùng có thể hiểu được `uvi` chạm vào hệ thống như thế nào, dữ liệu nào ở lại máy và những tổ hợp thiết lập nào cần thận trọng. Xem thêm [Cài đặt, cập nhật và gỡ cài đặt](https://github.com/llawbkrae/uvi/blob/master/user-guide/install.md) và [Cách dùng và thiết lập](https://github.com/llawbkrae/uvi/blob/master/user-guide/usage.md).

## 1. Hook bàn phím và chuột

`uvi` dùng hook bàn phím toàn cục `WH_KEYBOARD_LL` — cơ chế của Windows cho phép ứng dụng xem phím trước khi ứng dụng đích nhận — rồi gửi ký tự thay thế bằng `SendInput`.

`uvi` cũng cài hook chuột toàn cục `WH_MOUSE_LL` nhưng chỉ tăng một bộ đếm trong RAM khi có nút chuột được nhấn, để vô hiệu hoá lịch sử từ đã chốt. Hook chuột không lưu toạ độ, không ghi log và không chặn sự kiện chuột.

Vì dùng hook toàn cục, antivirus hoặc SmartScreen có thể cảnh báo — đặc biệt khi `uvi.exe` chưa ký số. Chỉ chạy tệp từ Release chính thức sau khi SHA-256 khớp.

## 2. Lịch sử từ chỉ nằm trong RAM

Lịch sử tối đa 8 từ gần nhất chỉ nằm trong RAM để `ArrowLeft`/`ArrowRight` mở lại từ khi con trỏ ở cuối từ.

Lịch sử không ghi ra đĩa và bị xoá khi đổi focus/cửa sổ hoặc khi gặp phím rời vùng từ. Đóng ứng dụng là mất lịch sử này.

## 3. Những gì `uvi` không làm

- Không tiêm DLL vào tiến trình khác.
- Không cài TSF/IME.
- Không mở cổng lắng nghe.
- Không có telemetry (thu thập dữ liệu sử dụng từ máy người dùng).
- Không tự động kiểm tra hay tự cài cập nhật.

Bình thường chỉ có một tiến trình `uvi.exe`, không có dịch vụ nền hay tiến trình phụ. Riêng lúc khởi động lại để cập nhật (hoặc đổi quyền), bản cũ và bản mới có thể cùng tồn tại trong vài giây; ứng dụng chỉ cho phép một bản chạy tại một thời điểm.

## 4. Mạng: chỉ khi bạn bấm cập nhật

Chỉ khi bạn bấm **Kiểm tra cập nhật** / **Cập nhật** trong Settings, ứng dụng mới mở kết nối HTTPS tới repo GitHub Releases cố định (`api.github.com`, `github.com`) cùng host CDN mà GitHub chuyển hướng tới, để lấy metadata/tải gói và xác minh chữ ký manifest Ed25519 + SHA-256.

- Không gửi token hay dữ liệu người dùng.
- Không gọi mạng nào khác.
- Mọi gói phải qua chữ ký manifest Ed25519 (chữ ký số kiểm tra gói đúng do dự án phát hành), SHA-256 và danh sách tệp được phép trong gói ZIP trước khi thay tệp; lỗi giữ nguyên bản cài.
- Không có cập nhật tự động.

## 5. Ghi log phím

Ghi log gỡ lỗi mặc định **tắt**. Khi bật, cơ chế mặc định từ chối (default-deny: chỉ ghi khi chứng minh được an toàn, mọi trường hợp còn lại đều bị từ chối) áp dụng như sau:

- Nội dung phím và dữ liệu replay chỉ được ghi khi ô đang focus là control văn bản Win32 cổ điển `Edit`/`RichEdit*` đọc được class/style và không có cờ mật khẩu `ES_PASSWORD`.
- Mọi focus khác — trình duyệt, Electron, terminal, UWP/WinUI, control tự vẽ — đều bị từ chối ghi.
- Khi focus là ô mật khẩu hoặc không xác định được, dữ liệu phím đã giữ trong bộ nhớ bị xoá; khi tắt ghi log, sự kiện mới không được ghi và phím gõ trong lúc tắt không được giữ lại để ghi sau.
- Tắt ghi log không xoá các file đã ghi trên đĩa — dùng **Xoá log** trong Settings nếu cần.

Đây vẫn là biện pháp **best-effort** (cố gắng hết sức nhưng không bảo đảm tuyệt đối): nếu ứng dụng dùng control `Edit`/`RichEdit*` cho ô mật khẩu nhưng không đặt cờ `ES_PASSWORD`, hoặc khai báo kiểu control không đúng, nội dung vẫn có thể được ghi. Log còn có thể chứa tiêu đề cửa sổ, tên ứng dụng.

Vì vậy chỉ bật ghi log khi cần chẩn đoán, tắt ngay sau đó, và không công khai log khi chưa kiểm tra. Vị trí và tên file log xem tại [Cách dùng và thiết lập](https://github.com/llawbkrae/uvi/blob/master/user-guide/usage.md).

## 6. Quyền Quản trị viên

Chế độ này mặc định **tắt**. Khi bật công tắc **Chạy dưới quyền Quản trị viên**, `uvi` hiện hộp UAC (hộp đồng ý của Windows khi nâng quyền) và mở lại bằng quyền cao; các lần mở tay sau vẫn hỏi UAC mỗi lần. Nếu huỷ UAC, công tắc trở về tắt.

Chạy elevated (ở quyền Quản trị viên) giúp gõ được trong cửa sổ cũng đang chạy quyền cao — nếu không, Windows chặn tiến trình quyền thấp gửi phím vào tiến trình quyền cao (giới hạn UIPI, User Interface Privilege Isolation).

## 7. Khởi động cùng Windows

Mặc định **tắt**.

- Khi bật mà không kèm Quản trị viên, `uvi` thêm giá trị `uvi` vào `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- Khi bật **cả** Quản trị viên, `uvi` tạo task đăng nhập tên `uvi` trong Task Scheduler với quyền cao nhất và bỏ mục Run; hai cơ chế loại trừ nhau.
- Tắt **Khởi động cùng Windows** sẽ xoá cả hai (phần thuộc về bản `uvi.exe` hiện tại).

> **⚠️ Cảnh báo leo thang đặc quyền khi bật Quản trị viên + Khởi động cùng Windows:** mỗi lần đăng nhập, Windows sẽ chạy `uvi.exe` ở quyền Quản trị viên mà không hỏi UAC. Nếu `uvi.exe` nằm ở thư mục người dùng ghi được (Downloads, Desktop, thư mục làm việc…), mã độc chạy dưới quyền người dùng có thể can thiệp vào thư mục đó để khiến bản chạy quyền cao thực thi mã khác. **Ứng dụng không kiểm tra hay chặn tổ hợp đó.** Chỉ bật tổ hợp này khi `uvi.exe` và `config.toml` ở trong thư mục chỉ Quản trị viên ghi được, ví dụ `C:\Program Files\uvi\`. Nếu giữ ứng dụng ở thư mục thường, hãy chỉ dùng quyền Quản trị viên thủ công (mỗi lần mở đều hỏi UAC) hoặc không bật cả hai công tắc cùng lúc.
>
> Task `uvi` cũ trỏ tới `uvi.exe` ở vị trí khác sẽ không bị ứng dụng tự xoá hay ghi đè. Khi chuyển `uvi.exe` sang thư mục khác, hãy xoá task `uvi` cũ trong Task Scheduler trước khi bật lại tự khởi động ở chế độ Quản trị viên.
