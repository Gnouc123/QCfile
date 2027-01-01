# Gọi QCfile từ app khác

Dành cho app như QCsearch, QCTaskManager. Cần QCfile từ bản 1.11.0. Chạy được cả khi Windows không có Explorer.

## Mở thư mục và chọn sẵn một mục

```
qcfile.exe --chon "D:\Kho ảnh\a, b.txt"
```

- Đưa đường dẫn đầy đủ, luôn để trong dấu ngoặc kép. Nhận tên có dấu, dấu cách, dấu phẩy, đường mạng `\\máy\chung\...`. Mỗi lần một mục.
- Mục là file hay thư mục đều được: QCfile mở nơi chứa nó và chọn nó. Đưa gốc ổ đĩa (`C:\`) hay gốc ổ mạng thì mở chính nơi đó.
- QCfile đang chạy thì dùng lại cửa sổ đó và đưa lên trước; tab nào đang ở thư mục đó thì dùng lại.
- Mục không còn: mở thư mục cha gần nhất còn mở được và nói rõ ở dòng dưới cùng. Không còn cả ổ đĩa thì mở This PC. Mục đang bị ẩn thì cũng nói rõ.
- Lệnh trả về mã 0 khi đã giao việc, không cho biết có chọn được mục hay không.
- Gọi từ app đang ở phía trước, bằng quyền thường. App chạy quyền quản trị mà gọi lúc QCfile chưa mở thì QCfile cũng chạy quyền quản trị.

Chỉ mở một thư mục, không chọn gì: `qcfile.exe "D:\Kho ảnh"`.

## Tìm qcfile.exe đã cài

1. Đọc giá trị mặc định của `HKCU\Software\Classes\Directory\shell\open\command`, do `Thay Explorer.cmd` ghi. Giá trị có dạng `"C:\Program Files\QCfile\qcfile.exe" --mo "%1"`: lấy phần trong cặp ngoặc kép đầu tiên.
2. Không có khóa đó, hoặc tên file không phải `qcfile.exe`: thử `C:\Program Files\QCfile\qcfile.exe`.
3. Kiểm tra file còn đó và phiên bản file (`FileVersion`) từ 1.11.0. Bản cũ hơn không hiểu `--chon`: nó chỉ mở cửa sổ, không báo lỗi.

`Tra ve Explorer.cmd` xóa khóa ở bước 1, nên phải có bước 2.
