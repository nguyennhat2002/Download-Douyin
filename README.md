# douyin-dl

Ứng dụng desktop viết bằng Rust để tải video từ link Douyin (`douyin.com`, `iesdouyin.com`).

## Yêu cầu

- Rust và Cargo
- `yt-dlp` được cài đặt và gọi được từ `PATH`
- `ffmpeg` trong `PATH` (khuyến nghị, cần khi ghép MP4 hoặc trích xuất âm thanh MP3)

## Chạy ứng dụng

```powershell
cargo run
```

Hoặc tạo bản release:

```powershell
cargo build --release
.\target\release\douyin-dl.exe
```

## Tính năng chính

- Dán một hoặc nhiều link Douyin, hoặc dán trực tiếp **đoạn văn bản chia sẻ** từ app Douyin (tự động trích xuất và lọc trùng link).
- Chọn **chất lượng**: Tốt nhất (MP4), Mặc định (`yt-dlp`), Tối đa 1080p (MP4), Tối đa 720p (MP4), hoặc Chỉ âm thanh (MP3).
- Hỗ trợ **Cookies** từ trình duyệt (`Chrome`, `Edge`, `Firefox`, `Brave`, `Opera`) kèm tùy chọn **Profile riêng cho Douyin** (tự động xuất `cookies.txt` đã giải mã qua CDP và fallback trích xuất trực tiếp luồng video khi `yt-dlp` bị chặn `403`), hoặc chọn file `cookies.txt` thủ công.
- Chọn hoặc mở nhanh **thư mục lưu** ngay trong giao diện.
- Theo dõi tiến độ, nhật ký trực tiếp và **hủy tải** bất kỳ lúc nào.

Có thể truyền link khi khởi động để điền sẵn vào giao diện:

```powershell
cargo run -- "https://www.douyin.com/video/VIDEO_ID"
```

Công cụ gọi `yt-dlp` làm bộ trích xuất và tải video. Khả năng tải phụ thuộc vào extractor và quyền truy cập của link. Chỉ tải nội dung bạn có quyền sử dụng.
