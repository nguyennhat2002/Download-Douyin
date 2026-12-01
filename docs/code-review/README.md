# Review code tại douyin-dl

Thư mục này là hệ thống review của nhóm. Tài liệu được version cùng code để có thể review, phản biện và thay đổi như bất kỳ thay đổi nào khác.

| Tài liệu | Dùng để làm gì | Thời gian đọc |
|---|---|---|
| [CODE_REVIEW_STANDARDS.md](CODE_REVIEW_STANDARDS.md) | Cần tìm gì, mức severity, quy tắc Rust, điều kiện approval. | 15 phút |
| [REVIEW_PROCESS.md](REVIEW_PROCESS.md) | Vai trò, quy trình, SLA, escalation, metrics, rollout 90 ngày. | 12 phút |
| [../../.github/pull_request_template.md](../../.github/pull_request_template.md) | Mẫu mọi tác giả PR phải điền. | 2 phút |

---

## Bản tóm tắt 60 giây

1. **Mọi PR:** CI xanh, ít nhất một approval từ người không phải tác giả, không còn blocker, mọi thread đã resolve.
2. **Mọi comment:** bắt đầu bằng `blocker:`, `major:`, `minor:`, `nit:`, hoặc `q:`.
3. **Mọi PR:** mục tiêu ≤400 dòng thay đổi. Trên 800 cần design note và maintainer đồng ý.
4. **Mọi review:** phản hồi đầu tiên trong 4 giờ làm việc, review đầy đủ trong 1 ngày làm việc.
5. **Thay đổi Tier 1** (update, cookies, subprocess, CI, dependency): hai reviewer, một người là CODEOWNER.
6. **Mọi merge:** squash, xóa branch, tạo issue follow-up trước khi merge.

Quy tắc nào không được CI hoặc branch protection thực thi thì chỉ là gợi ý. Tuần 1 của rollout biến những quy tắc quan trọng thành gate.

---

## Vì sao có những quy tắc này

Repository xoay quanh `main.rs` 2.734 dòng (cộng `cdp.rs` 631 dòng) với hàm `ui()` hơn 600 dòng. Khi thiết lập quy trình, formatting bị `cargo fmt --check` từ chối và clippy có 14 cảnh báo; cả hai đã được dọn sạch trong cùng ngày. Mười test ban đầu chỉ bao phủ các helper thuần; đường verify self-update vẫn chưa có test. Điều này không lạ với dự án ở giai đoạn này, nhưng đây chính là kiểu dự án khiến review hoặc thành thủ tục đóng dấu, hoặc thành nút thắt.

Hệ thống vì thế tối ưu cho ba thứ:

- **Diff nhỏ**, vì chất lượng review giảm mạnh sau vài trăm dòng.
- **Severity rõ ràng**, vì "trông sai" và "sẽ mất dữ liệu" không nên cùng trọng số.
- **Cơ chế tự động**, vì người nên dành thời gian review cho thiết kế và failure mode, không phải thứ tự import.

---

## Baseline hiện tại (02/12/2026)

| Kiểm tra | Kết quả |
|---|---|
| `cargo test` | 13 passed |
| `cargo clippy --all-targets` | 0 cảnh báo |
| `cargo fmt --all --check` | Đạt |
| CI | Chưa có (đã thêm workflow, chưa bật) |
| `main.rs` | 2.734 dòng |
| `ui()` | hơn 600 dòng |
| `unwrap()` trong production | 0 |

Danh sách đầy đủ các khoảng trống và thứ tự khắc phục nằm ở `REVIEW_PROCESS.md`, mục 13.

---

## Tuần đầu

Các lệnh dưới đây đã được chạy một lần vào 02/12/2026; giữ lại để tái lập trên máy mới hoặc sau khi reset môi trường.

```bash
# 1. Chuẩn hóa formatting (một lần, xem lại diff)
cargo fmt --all

# 2. Sửa lint máy móc, rồi xem lại bằng tay
cargo clippy --fix --all-targets --allow-dirty
cargo clippy --all-targets -- -D warnings

# 3. Xác nhận test xanh
cargo test --all-targets
```

Sau đó commit các file `.github/`, bật branch protection cho `main`, và yêu cầu status check `fmt` và `check`. Tiêu chuẩn chỉ thật sự có hiệu lực khi CI đỏ chặn được merge.

---

## FAQ

**Có phải sửa mọi `nit:` không?**
Không. Bạn có thể từ chối mà không cần giải thích. `minor:` nên sửa nếu nhanh, nếu không thì tạo issue. `major:` và `blocker:` không được bỏ qua.

**Nếu reviewer sai thì sao?**
Trả lời bằng lý do kỹ thuật, không dựa vào chức danh. Nếu sau hai vòng vẫn không thống nhất, escalate lên maintainer hoặc gọi call 15 phút.

**Không có ai review thì sao?**
Reassign ngay trong thread. Nếu dự án chỉ có một maintainer, dùng solo path trong tiêu chuẩn (mục 12): chờ 24 giờ, tự review theo checklist, merge kèm ghi chú.

**PR chỉ sửa docs có cần CI không?**
Có. Chi phí thấp, và link hỏng hay file thừa vẫn là lỗi. Không cần review sâu.

**Tôi có thể tự merge PR của mình không?**
Không với approval của chính bạn. Bạn có thể merge sau khi người khác approve.

**Sao không dùng AI review?**
Có thể dùng như bước đầu, nhưng không thay thế approval của người chịu trách nhiệm. Tiêu chuẩn giả định có một người đã đọc diff và sẵn sàng ship.

---

## Thay đổi quy trình

Mở PR vào thư mục này. Áp dụng đúng quy tắc review: một approval, CI xanh, không có quy tắc chết. Owner review tiêu chuẩn mỗi quý và xóa những gì nhóm không còn tuân theo.
