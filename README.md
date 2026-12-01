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

## Cài đặt bằng MSI

Tải `Douyin-DL-windows-x64-<version>.msi` từ GitHub Releases và chạy. Gói là **per-user**:

- Cài vào `%LOCALAPPDATA%\Douyin Downloader`, không cần quyền quản trị.
- Tạo shortcut **Douyin Downloader** trong Start Menu.
- Gỡ cài đặt qua Settings → Apps (uninstall sẽ xóa thư mục ứng dụng và shortcut).

Build lại MSI (cần WiX Toolset 3.14):

```powershell
cargo wix -b "C:\path\to\wix314" -L -sice:ICE38 -L -sice:ICE43 -L -sice:ICE64
```

Các `-sice` là cảnh báo đặc thù của gói per-user; MSI vẫn cài/gỡ đúng.

## Cập nhật phiên bản mới

Ứng dụng kiểm tra `releases/latest` của repo khi khởi động. Khi có bản mới:

1. Tải asset **MSI** Windows x64 của bản mới.
2. Kiểm tra đúng kích thước và **SHA-256** lấy từ GitHub release asset digest.
3. Thoát app, chạy `msiexec /i <msi> /passive /norestart` (per-user, không cần admin), chờ cài xong rồi mở lại app.

Cơ chế áp dụng cho bản cài bằng MSI per-user. Bản phát hành phải kèm asset `.msi` có tên chứa `windows` và `x64`/`amd64`; thiếu digest/kích thước thì app từ chối cập nhật.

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

## Đóng góp

Trước khi mở pull request, đọc [quy trình review](docs/code-review/README.md). Mọi thay đổi vào `main` cần CI xanh, ít nhất một approval từ người không phải tác giả, và không còn comment `blocker:` hoặc `major:` đang mở.

Chạy các kiểm tra cục bộ:

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```
