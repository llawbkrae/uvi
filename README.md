# uvi — bộ gõ tiếng Việt cho Windows

`uvi` là bộ gõ tiếng Việt cho Windows 10/11 x64, viết bằng Rust. Ở V mode, ứng dụng xử lý kiểu gõ **Simple Telex** (ví dụ gõ `owf` được `ờ`) với hai bảng mã Unicode và Unicode Compound. Ở E mode, phím đi qua nguyên vẹn như khi không có bộ gõ (gõ `owf` ra đúng `owf`).

> **Trạng thái:** bản hiện tại là **0.2.0**, phân phối dạng portable (giải nén là chạy, không có bộ cài) và **chưa ký số**. Hãy sao lưu dữ liệu quan trọng trước khi dùng.

## Tải và cài đặt

1. Mở [trang Releases](https://github.com/llawbkrae/uvi/releases) và tải hai tệp của bản cần dùng: `uvi-v<version>-windows-x64.zip` cùng tệp `.zip.sha256` đi kèm (ví dụ với bản hiện tại: `uvi-v0.2.0-windows-x64.zip`).
2. Kiểm tra SHA-256 (dấu vân tay điện tử của tệp tải về) trước khi giải nén. Mở PowerShell tại thư mục chứa tệp ZIP rồi chạy:

   ```powershell
   $zip = '.\uvi-v0.2.0-windows-x64.zip'
   $expected = (Get-Content "$zip.sha256").Split()[0]
   if ((Get-FileHash $zip -Algorithm SHA256).Hash -ieq $expected) { 'SHA-256: OK' } else { 'SHA-256: SAI' }
   ```

   Kết quả phải là `SHA-256: OK`. Nếu là `SHA-256: SAI`, xoá tệp vừa tải và tải lại; đừng chạy tệp không khớp.
3. Giải nén vào một thư mục bạn có quyền ghi, ví dụ `%LOCALAPPDATA%\Programs\uvi`. Cách đặt này giúp lần chạy đầu tạo được `config.toml` mà không cần quyền Quản trị viên.
4. Chạy `uvi.exe`. Cửa sổ Settings tự mở lên ở lần chạy đầu (và mỗi lần chạy sau, xem mục Sử dụng).

ZIP gồm `uvi.exe`, file README này, `LICENSE`, `THIRD_PARTY_NOTICES.md` và giấy phép của CPUI (`third_party/cpui/LICENSE`, `third_party/cpui/NOTICE`). Không có bước cài đặt, không có lối tắt trong Start Menu và không tự ghi vào Program Files. Ứng dụng chỉ thêm mục tự khởi động vào registry hoặc Task Scheduler khi bạn bật **Khởi động cùng Windows** trong Settings (xem mục Bảo mật).

**SmartScreen và trình diệt virus:** SmartScreen là cơ chế của Windows cảnh báo người dùng về chương trình tải từ internet chưa có chữ ký số và chưa có uy tín. Vì `uvi.exe` chưa ký số, lần chạy đầu từ ZIP tải về có thể bị SmartScreen chặn (“Windows protected your PC”), và trình diệt virus cũng có thể cảnh báo — bộ gõ dùng hook bàn phím/chuột toàn cục nên dễ bị nghi ngờ. Chỉ tiếp tục khi tệp đúng từ Release của repo và SHA-256 khớp; nếu không xác minh được nguồn gốc, hãy xoá tệp.

### Tuỳ chọn: đặt trong Program Files

Chỉ cần cách này nếu bạn muốn bật **Khởi động cùng Windows** kèm **Chạy dưới quyền Quản trị viên** (lý do nằm ở mục Bảo mật). Mở PowerShell bằng quyền Quản trị viên tại thư mục đã giải nén:

```powershell
New-Item -ItemType Directory -Force 'C:\Program Files\uvi'
Copy-Item .\uvi.exe 'C:\Program Files\uvi\'
Copy-Item .\config.toml 'C:\Program Files\uvi\'   # chỉ khi đã có config cần giữ
```

Khi `uvi.exe` nằm trong Program Files, tiến trình chạy quyền thường không ghi được `config.toml`. Muốn đổi thiết lập, hãy chạy `C:\Program Files\uvi\uvi.exe` bằng quyền Quản trị viên.

## Sử dụng

Sau khi chạy, biểu tượng V/E nằm ở khay hệ thống (Windows 11 có thể giấu trong mục `^`). Mỗi lần chạy — kể cả khi Windows tự khởi động — `uvi` tự mở Settings; đóng cửa sổ Settings không thoát ứng dụng, ứng dụng vẫn chạy nền trên khay.

- **Đổi V/E:** nhấn tổ hợp mặc định `Ctrl+Shift` (chỉ hai phím modifier, không cần phím thứ ba), nhấp đúp biểu tượng khay, hoặc bấm **Tiếng Việt** / **Tiếng Anh** ở hàng chế độ gõ trong Settings.
- **Mở Settings:** nhấp chuột phải biểu tượng khay rồi chọn **Mở**. Menu khay chỉ có **Mở** và **Thoát**.
- **Thoát hẳn:** nhấp chuột phải biểu tượng khay rồi chọn **Thoát**. Thoát ứng dụng không tự tắt mục tự khởi động.
- **Thiết lập thường dùng:** bảng mã, kiểu đặt dấu, tổ hợp chuyển V/E, chế độ mặc định khi khởi động, tiếng bíp khi chuyển, ngôn ngữ và giao diện của Settings. Chữ **Reset** cạnh một hàng đưa hàng đó về mặc định. **Khôi phục mặc định** đưa toàn bộ cấu hình về mặc định, đồng thời tắt **Khởi động cùng Windows** và tắt chế độ Quản trị viên (khi lưu cấu hình thành công).
- **Cập nhật thủ công:** trong Settings, bấm **Kiểm tra cập nhật**. `uvi` chỉ gọi GitHub Releases khi bạn bấm; không tự kiểm tra lúc khởi động hay định kỳ. Nếu có bản mới, bấm **Cập nhật** để tải gói ZIP, xác minh manifest có chữ ký Ed25519 và SHA-256, rồi bấm **Khởi động lại** để thay cả gói (giữ nguyên `config.toml` và file lạ). Cần quyền ghi vào thư mục cài đặt; nếu cài trong Program Files, hãy bật **Chạy dưới quyền Quản trị viên** hoặc chạy `uvi.exe` bằng quyền Quản trị viên trước khi cập nhật. Các tệp `*.uvi-old` được giữ để khôi phục thủ công nếu bản mới gặp sự cố; có thể xoá chúng khi đã chạy ổn định. Cách cũ (tải ZIP từ trang Releases, tự giải nén và thay `uvi.exe`) vẫn dùng được.

## Cấu hình và log

**`config.toml` nằm cạnh `uvi.exe`**, không nằm trong AppData. Ở lần chạy đầu, nếu thư mục ghi được, `uvi` tạo file này với cấu hình mặc định; nếu không ghi được, ứng dụng vẫn chạy bằng mặc định và ghi lỗi vào log. Settings ghi lại file mỗi khi bạn đổi thiết lập, và ứng dụng cũng tự nạp lại khi bạn sửa file (với nội dung hợp lệ) trong lúc đang chạy. Hãy giữ lại `config.toml` khi thay bản mới — file này chứa toàn bộ thiết lập của bạn.

Cấu hình mặc định khi cài mới:

| Thiết lập | Mặc định |
|---|---|
| Chế độ gõ khi khởi động | V (tiếng Việt) |
| Kiểu gõ và bảng mã | Simple Telex, Unicode, đặt dấu kiểu mới |
| Tổ hợp chuyển V/E | `Ctrl+Shift` (chỉ modifier) |
| Khởi động cùng Windows, Quản trị viên, ghi log gỡ lỗi, tiếng bíp | Đều tắt |

**Log** nằm ở `%LOCALAPPDATA%\uvi\logs\`, gồm `uvi-YYYY-MM-DD.log` (hoạt động và lỗi), `crash-YYYY-MM-DD.log` (khi ứng dụng gặp sự cố) và `replay.log` (khi xuất dữ liệu phát lại phím để chẩn đoán). Ngay cả khi ghi log gỡ lỗi đang tắt, các dòng khởi động và lỗi vẫn được ghi; chi tiết gỡ lỗi, trong đó có nội dung phím, chỉ được ghi khi bạn bật công tắc đó. Trong Settings, mục thư mục log có nút **Mở** để mở thư mục và **Xoá log** để xoá ngay các file log do `uvi` tạo, không hỏi xác nhận. Log có thể chứa nội dung phím, tiêu đề cửa sổ và tên ứng dụng — hãy xem lại và che thông tin nhạy cảm trước khi gửi cho người khác.

## Bảo mật, riêng tư và giới hạn

### Cách `uvi` hoạt động

`uvi` dùng hook bàn phím toàn cục `WH_KEYBOARD_LL` — cơ chế của Windows cho phép ứng dụng xem phím trước khi ứng dụng đích nhận — rồi gửi ký tự thay thế bằng `SendInput`. `uvi` cũng cài hook chuột toàn cục `WH_MOUSE_LL` nhưng chỉ tăng một bộ đếm trong RAM khi có nút chuột được nhấn, để vô hiệu hoá lịch sử từ đã chốt; không lưu toạ độ, không ghi log và không chặn sự kiện chuột. Lịch sử tối đa 8 từ gần nhất chỉ nằm trong RAM để `ArrowLeft/ArrowRight` mở lại từ khi con trỏ ở cuối từ; không ghi ra đĩa và bị xoá khi đổi focus/cửa sổ hoặc khi gặp phím rời vùng từ. Ứng dụng không tiêm DLL vào tiến trình khác, không cài TSF/IME, không mở cổng lắng nghe và không có telemetry (thu thập dữ liệu sử dụng từ máy người dùng). `uvi` không tự động kiểm tra hay tự cài cập nhật; chỉ khi bạn bấm **Kiểm tra cập nhật** / **Cập nhật** trong Settings, ứng dụng mới mở kết nối HTTPS tới repo GitHub Releases cố định (`api.github.com`, `github.com`) cùng host CDN mà GitHub chuyển hướng tới, để lấy metadata/tải gói và xác minh chữ ký manifest Ed25519 + SHA-256; ứng dụng không gửi token hay dữ liệu người dùng. Bình thường chỉ có một tiến trình `uvi.exe`, không có dịch vụ nền hay tiến trình phụ; riêng lúc khởi động lại để cập nhật (hoặc đổi quyền), bản cũ và bản mới bàn giao trong vài giây và dùng chung mutex một-instance.

### Ghi log phím

Ghi log gỡ lỗi mặc định **tắt**. Khi bật, cơ chế mặc định từ chối (default-deny: chỉ ghi khi chứng minh được an toàn, mọi trường hợp còn lại đều bị từ chối) áp dụng như sau: nội dung phím và dữ liệu replay chỉ được ghi khi ô đang focus là control văn bản Win32 cổ điển `Edit`/`RichEdit*` đọc được class/style và không có cờ mật khẩu `ES_PASSWORD`. Mọi focus khác — trình duyệt, Electron, terminal, UWP/WinUI, control tự vẽ — đều bị từ chối ghi. Khi focus là ô mật khẩu hoặc không xác định được, dữ liệu phím đã giữ trong bộ nhớ bị xoá; khi tắt ghi log, sự kiện mới không được ghi và phím gõ trong lúc tắt không được giữ lại để ghi sau. Tắt ghi log không xoá các file đã ghi trên đĩa — dùng **Xoá log** nếu cần.

Đây vẫn là biện pháp **best-effort** (cố gắng hết sức nhưng không bảo đảm tuyệt đối): nếu ứng dụng dùng control `Edit`/`RichEdit*` cho ô mật khẩu nhưng không đặt cờ `ES_PASSWORD`, hoặc khai báo kiểu control không đúng, nội dung vẫn có thể được ghi; log còn có thể chứa tiêu đề cửa sổ, tên ứng dụng. Vì vậy chỉ bật ghi log khi cần chẩn đoán, tắt ngay sau đó, và không công khai log khi chưa kiểm tra.

### Quyền Quản trị viên

Chế độ này mặc định **tắt**. Khi bật công tắc **Chạy dưới quyền Quản trị viên**, `uvi` hiện hộp UAC (hộp đồng ý của Windows khi nâng quyền) và mở lại bằng quyền cao; các lần mở tay sau vẫn hỏi UAC mỗi lần. Nếu huỷ UAC, công tắc trở về tắt. Chạy elevated (ở quyền Quản trị viên) giúp gõ được trong cửa sổ cũng đang chạy quyền cao — nếu không, Windows chặn tiến trình quyền thấp gửi phím vào tiến trình quyền cao (giới hạn UIPI, User Interface Privilege Isolation).

### Khởi động cùng Windows

Mặc định **tắt**. Khi bật mà không kèm Quản trị viên, `uvi` thêm giá trị `uvi` vào `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Khi bật **cả** Quản trị viên, `uvi` tạo task đăng nhập tên `uvi` trong Task Scheduler với quyền cao nhất và bỏ mục Run; hai cơ chế loại trừ nhau. Tắt **Khởi động cùng Windows** sẽ xoá cả hai (phần thuộc về bản `uvi.exe` hiện tại).

> **⚠️ Cảnh báo leo thang đặc quyền khi bật Quản trị viên + Khởi động cùng Windows:** mỗi lần đăng nhập, Windows sẽ chạy `uvi.exe` ở quyền Quản trị viên mà không hỏi UAC. Nếu `uvi.exe` nằm ở thư mục người dùng ghi được (Downloads, Desktop, thư mục làm việc…), mã độc chạy dưới quyền người dùng có thể can thiệp vào thư mục đó để khiến bản chạy quyền cao thực thi mã khác. **Ứng dụng không kiểm tra hay chặn tổ hợp đó.** Chỉ bật tổ hợp này khi `uvi.exe` và `config.toml` ở trong thư mục chỉ Quản trị viên ghi được, ví dụ `C:\Program Files\uvi\`. Nếu giữ ứng dụng ở thư mục thường, hãy chỉ dùng quyền Quản trị viên thủ công (mỗi lần mở đều hỏi UAC) hoặc không bật cả hai công tắc cùng lúc.
>
> Task `uvi` cũ trỏ tới `uvi.exe` ở vị trí khác sẽ không bị ứng dụng tự xoá hay ghi đè. Khi chuyển `uvi.exe` sang thư mục khác, hãy xoá task `uvi` cũ trong Task Scheduler trước khi bật lại tự khởi động ở chế độ Quản trị viên.

### Giới hạn đã biết

- Không gõ được ở màn hình bảo mật của UAC, màn hình Ctrl+Alt+Del, màn hình khoá, tiến trình SYSTEM hoặc tiến trình ở phiên (session) khác.
- Một số game chặn input giả lập nên không nhận được chữ thay thế.
- Cửa sổ đang chạy quyền cao cần `uvi` cũng chạy elevated mới gõ được (giới hạn UIPI nêu trên).
- `ArrowLeft/ArrowRight` chỉ mở lại được từ khi con trỏ dừng đúng **cuối từ** (trước dấu cách/dấu câu); đặt con trỏ giữa từ rồi gõ phím dấu không sửa dấu từ cũ. Sửa dấu bằng chuột (click vào từ) chưa được hỗ trợ.
- Trên Firefox, `uvi` chèn tạm ký tự `U+202F` rồi xoá ngay để huỷ phần gợi ý autofill đang bôi chọn trước khi sửa chữ, nhờ đó giữ nguyên autofill của Firefox. Cách này áp dụng cho mọi ô nhập trong cửa sổ `firefox.exe`; ô từ chối ký tự đó (ví dụ `maxlength` đã đầy, ô OTP/số/email lọc ký tự) có thể bị mất thêm một ký tự.

## Gỡ cài đặt và dọn sạch

1. Mở Settings (nhấp chuột phải biểu tượng khay → **Mở**). Nếu `uvi` nằm trong Program Files, hãy mở bằng quyền Quản trị viên để đổi được thiết lập.
2. Tắt **Khởi động cùng Windows**; tắt **Chạy dưới quyền Quản trị viên** nếu đang bật. Ứng dụng có thể hỏi UAC và tự mở lại ở quyền thường.
3. Chọn **Thoát** trong menu chuột phải của biểu tượng khay.
4. Xoá thư mục đã giải nén (`uvi.exe`, `config.toml`, các file giấy phép, các tệp `*.uvi-old` nếu có…).
5. Tuỳ chọn: xoá `%LOCALAPPDATA%\uvi\logs`, hoặc bấm **Xoá log** trong Settings trước khi thoát.

Nếu không mở được ứng dụng: dùng Registry Editor xoá giá trị `uvi` trong `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; mở Task Scheduler, kiểm tra task `uvi` trong Task Scheduler Library có trỏ tới `uvi.exe` cũ của bạn không rồi xoá task đó; sau đó xoá thư mục ứng dụng và log như trên.

## Tự build từ mã nguồn

Yêu cầu: Windows 10/11 x64, Rust stable từ 1.101.0, MSVC Build Tools kèm Windows SDK. Từ thư mục gốc của dự án:

```powershell
cargo build --release --locked
.\target\release\uvi.exe
```

Ứng dụng kết quả nằm tại `target\release\uvi.exe`. Nếu `uvi.exe` đang chạy, hãy thoát trước khi build vì Windows sẽ khoá file đang chạy.

## Báo lỗi

Mở [issue](https://github.com/llawbkrae/uvi/issues) trên repo, kèm phiên bản `uvi` (xem trong Settings), phiên bản Windows, các bước tái hiện và hành vi mong đợi/thực tế. Nếu đính kèm log, hãy bỏ thông tin nhạy cảm trước; đừng gửi `config.toml` hoặc log còn chứa nội dung phím bạn đã gõ.

## Giấy phép

Mã nguồn `uvi` theo giấy phép **MITNC-1.0 — MIT + NO CLAUDE License** — xem [LICENSE](LICENSE). CPUI và các thư viện phụ giữ giấy phép riêng; thông tin chi tiết nằm trong `THIRD_PARTY_NOTICES.md` đi kèm bản phát hành.
