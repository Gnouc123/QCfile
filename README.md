# QCfile

App quản lý file nhẹ cho Windows 10, chạy cạnh File Explorer. Ưu tiên cao nhất là không làm mất file.

## Dùng lần đầu

1. Tải `qcfile.exe` ở mục [Releases](https://github.com/Gnouc123/QCfile/releases), để ở đâu cũng được rồi mở. Windows có thể hiện "Windows đã bảo vệ máy tính của bạn" vì file chưa có chữ ký: bấm **Thông tin thêm** rồi **Vẫn chạy**. Muốn cài vào máy: **Menu > Cài đặt, gỡ QCfile**. Lần sau có bản mới, tải về rồi mở là app hỏi cập nhật.
2. App sửa được file ở mọi nơi, trừ thư mục của Windows và Program Files. Xóa thì vào Thùng rác, Ctrl+Z lấy lại được khi app còn mở.
3. Muốn thử cho yên tâm: bật **Menu > Chế độ thử** rồi chọn một thư mục. App chỉ sửa được trong thư mục đó cho tới khi bạn tắt.

Nâng từ bản 0.8.0: chế độ thử giữ nguyên như bạn đang đặt, tắt ở **Menu > Chế độ thử**.

## Dùng thay File Explorer

Chọn **Menu > Cài đặt, gỡ QCfile**, rồi **Cài và thay File Explorer**. Từ đó Win+E, thư mục, ổ đĩa, This PC, Thùng rác và nút "Hiện trong thư mục" của app khác mở bằng QCfile. Cũng mục đó có nút **Trả về File Explorer** và **Gỡ QCfile**. App nào tự gọi thẳng `explorer.exe` cũng được chuyển sang QCfile, nhờ một tiến trình nhỏ chạy nền từ lúc đăng nhập Windows. Control Panel, file ZIP, thư viện và Quick access vẫn mở bằng Explorer. Không muốn cài thì đặt hai file trong thư mục [cai-dat](cai-dat) cạnh `qcfile.exe`, mở `Thay Explorer.cmd` để thay và `Tra ve Explorer.cmd` để trả về. Taskbar, menu Start và màn hình nền vẫn là của Explorer.

App khác muốn nhờ QCfile mở thư mục và chọn sẵn một file: xem [cai-dat/GOI-TU-APP-KHAC.md](cai-dat/GOI-TU-APP-KHAC.md).

## Chưa thử

App được kiểm tra tự động trên máy ảo Windows của GitHub. Bộ kiểm tra tự động chưa chạy trên máy thật nào, kể cả Windows 10 và máy yếu. Chưa kiểm tra với USB thật, ổ mạng thật, OneDrive và nhiều màn hình có mức phóng to khác nhau. Dữ liệu quan trọng nên có bản sao lưu.

Giao diện sáng hay tối theo cài đặt của Windows.

## Tìm nhanh

Máy có QCsearch đang chạy thì ô tìm hỏi QCsearch trước để ra kết quả trong thư mục con nhanh hơn. Không có thì QCfile tự dò từng thư mục. Tắt ở **Menu > Tìm nhanh bằng QCsearch**.

## Phím tắt

| Phím | Việc |
|---|---|
| Enter, Backspace | Mở, lên thư mục cha |
| Alt+← → | Lùi, tiến |
| Ctrl+T, Ctrl+W, Ctrl+Tab | Mở, đóng, đổi tab |
| Ctrl+L, Ctrl+F | Gõ đường dẫn (hoặc bấm chỗ trống trên thanh địa chỉ), tìm trong thư mục này và mọi thư mục con |
| Ctrl + lăn chuột, Ctrl + và Ctrl − | Đổi cỡ icon, tới dạng lưới có hình thu nhỏ |
| Alt+P | Bật tắt khung xem trước |
| Ctrl+C, Ctrl+X, Ctrl+V | Chép, cắt, dán |
| Kéo thả | Cùng ổ thì chuyển, khác ổ thì chép; Ctrl để chép, Shift để chuyển, Esc để hủy, nút phải để chọn |
| F2, Ctrl+Shift+N | Đổi tên (chọn nhiều mục thì đổi cả loạt), thư mục mới |
| Delete | Vào Thùng rác |
| Shift+Delete | Xóa hẳn, có hỏi lại |
| Ctrl+Z, Ctrl+Y | Hoàn tác, làm lại |
| Ctrl+H, F5, Esc | Hiện file ẩn (trừ file hệ thống mà Explorer cũng ẩn), đọc lại, dừng việc đang chạy |

Cài đặt và nhật ký nằm trong `%LOCALAPPDATA%\QCfile`. App không kết nối mạng.

Kế hoạch: [PLAN.md](PLAN.md). Thay đổi từng bản: [CHANGELOG.md](CHANGELOG.md).
