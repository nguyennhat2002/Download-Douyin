# Quy trình review code

Tài liệu đồng hành với `CODE_REVIEW_STANDARDS.md`. Tiêu chuẩn định nghĩa review tốt trông như thế nào; tài liệu này định nghĩa ai làm gì, khi nào, và cách nhóm giữ sự nhất quán.

---

## 1. Vai trò

| Vai trò | Trách nhiệm |
|---|---|
| **Tác giả** | Giữ PR nhỏ, tự review, cung cấp context và bằng chứng test, trả lời mọi thread, không merge khi chưa có approval. |
| **Reviewer** | Phản hồi trong SLA, gán severity cho mọi comment, chỉ approve khi thay đổi sẵn sàng ship, từ chối nếu không quen. |
| **Maintainer** | Quyền merge, thực thi gate, phân xử khi bất đồng, chạy audit hàng tháng, bảo vệ `main`. |
| **Review owner** (luân phiên) | Metrics, buổi calibration, onboarding, thay đổi quy trình. |

Một người có thể giữ nhiều vai trò trong nhóm nhỏ, nhưng không bao giờ vừa là tác giả vừa là người approve duy nhất cho cùng một PR.

---

## 2. Luồng

```
Ý tưởng
  |
  |  design note nếu XL / Tier 1 / kiến trúc
  v
PR nháp -----> CI (fmt, clippy, test, build)
  |                 |
  |                 v
  |          Sẵn sàng review
  |                 |
  v                 v
Tự review ---> Gán reviewer (CODEOWNERS + round-robin)
                    |
                    v
              Vòng review 1
               /          \
      yêu cầu sửa        approve
           |                |
           v                v
        Sửa lại --> Review lại --> Merge (squash)
           |
   2 vòng không hội tụ
           |
           v
   Họp 15 phút, ghi lại quyết định
```

---

## 3. Từng bước

### 3.1 Trước khi code

Viết design note ngắn trong issue hoặc PR cho:

- Thay đổi XL (>800 dòng).
- Dependency mới.
- Thay đổi update, cookies, subprocess, CI, hoặc định dạng dữ liệu.
- Bất cứ thứ gì khó rollback.

Ghi chú mười dòng: vấn đề, các phương án đã cân nhắc, hướng chọn, rủi ro, kế hoạch test. Mục đích là tránh một PR 600 dòng giải quyết sai vấn đề.

### 3.2 Mở PR nháp sớm

- Mở khi commit đầu tiên được push, không cần hoàn hảo.
- Title theo Conventional Commit.
- Mô tả dùng template; "why" quan trọng hơn "what".
- Giữ draft đến khi CI xanh và tự review xong.

### 3.3 Tác giả tự review

Trước khi yêu cầu review:

1. Đọc diff của mình từ đầu đến cuối trên GitHub UI.
2. Chạy `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, và `cargo test`.
3. Xóa debug code, code comment out, và thay đổi không liên quan.
4. Điền template, gồm bằng chứng test.
5. Kiểm tra kích thước; tách nếu vượt 400 dòng mà không có lý do.

Tự review bắt được một phần đáng kể lỗi và rút review xuống một vòng.

### 3.4 Yêu cầu review

- Mark ready và request reviewer theo CODEOWNERS.
- Nếu không có CODEOWNERS phù hợp, round-robin trong nhóm. Không mặc định cùng một người.
- Tác giả có thể đề xuất reviewer nhưng không được chọn người approve duy nhất cho thay đổi Tier 1.
- Reviewer xác nhận trong 4 giờ làm việc. Nếu không kịp SLA, reassign trong thread thay vì để PR nằm.

### 3.5 Review

1. Đọc mô tả và issue liên quan trước.
2. Review theo thứ tự trong tiêu chuẩn (mục 6).
3. Để comment có severity trong một lần, không nhỏ giọt.
4. Gửi đúng một trong: **Approve**, **Request changes**, **Comment**.
5. Nếu chỉ có câu hỏi, dùng **Comment**, không dùng **Request changes**.

SLA:

| Kích thước PR | Phản hồi đầu tiên | Review đầy đủ |
|---|---|---|
| S (≤100) | 4 giờ làm việc | Trong ngày |
| M (101-400) | 4 giờ làm việc | 1 ngày làm việc |
| L (401-800) | 4 giờ làm việc | 2 ngày làm việc |
| XL (>800) | 4 giờ làm việc | Thống nhất ngày trong thread |

Phản hồi đầu tiên có thể là "Tôi sẽ review trước 15:00" hoặc "Tôi không phải người phù hợp, chuyển cho X". Im lặng không phải phản hồi.

### 3.6 Sửa lại

- Tác giả xử lý mọi thread. Không push im lặng.
- Trả lời bằng `fixed in <sha>`, `won't fix: <lý do>`, hoặc `follow-up: #<issue>`.
- Không force-push sau khi review bắt đầu trừ khi history không dùng được. Nếu buộc phải, dùng `--force-with-lease` và request review lại.
- Chỉ request review lại khi mọi thread đã trả lời và CI xanh.

### 3.7 Approve và merge

- Reviewer chỉ approve khi bảy điều bắt buộc đã thỏa.
- Tác giả merge (hoặc maintainer nếu tác giả không có quyền) bằng **squash**.
- Xóa branch.
- Nếu thay đổi hiển thị với người dùng, cập nhật changelog hoặc release notes trong cùng PR.

### 3.8 Sau merge

- Theo dõi release tiếp theo để phát hiện regression.
- Issue follow-up được tạo trước merge, không phải "để sau".
- Nếu lỗi lọt ra, thêm regression test trước, rồi fix. Test là sản phẩm bàn giao; fix là hệ quả.

---

## 4. Khi nào chuyển sang đồng bộ

Chuyển sang call 15 phút khi:

- Hai vòng đã qua mà không hội tụ.
- Bất đồng về thiết kế, không phải một dòng code.
- Thread vượt mười reply.
- Ai đó bị block và chi phí chờ lớn hơn chi phí gọi.

Sau call, đăng comment tóm tắt quyết định và owner của follow-up. Nếu quyết định mang tính kiến trúc, viết ADR một trang.

---

## 5. Escalation

| Tình huống | Đường đi |
|---|---|
| Tác giả và reviewer bất đồng về lỗi | Maintainer quyết trong 1 ngày làm việc. |
| Bất đồng về kiến trúc | Viết ADR, rồi maintainer quyết. |
| Reviewer không sẵn sàng | Reassign trong thread; không chờ im lặng. |
| Lo ngại bảo mật | Dừng merge. Security owner review. Không thảo luận chi tiết exploit trong PR. |
| Quy trình chặn release | Maintainer có thể approve ngoại lệ có ghi chú; log lại và xem ở retro. |

---

## 6. Label và automation

**Label**

- `risk:security` - kích hoạt quy tắc hai reviewer.
- `size:S` / `size:M` / `size:L` / `size:XL` - tác giả đặt; dùng cho SLA và metrics.
- `review:blocked` - tác giả đang chờ quyết định bên ngoài.
- `hotfix` - đường incident.

**Cấu hình GitHub (một lần)**

- Protect `main`: require PR, 1 approval, dismiss stale approvals, require CODEOWNERS, require status check `fmt` và `check`, require conversation resolution, require linear history, block force push.
- Chỉ bật squash merge; tắt merge commit và rebase merge.
- Bật tự động xóa head branch.
- Áp dụng quy tắc cho cả administrator.

**Giới hạn thực thi**

GitHub branch protection chỉ thực thi được một approval và một CODEOWNER review. Nó không diễn đạt được "hai approval chỉ cho Tier 1". Approval thứ hai là quy tắc quy trình, được kiểm tra trong audit hàng tháng, trừ khi repository dùng ruleset nhắm vào các path Tier 1. Đừng giả vờ công cụ thực thi nhiều hơn thực tế.

Với repository một maintainer, yêu cầu CODEOWNER review sẽ chặn mọi merge, vì tác giả không thể approve PR của mình. Cấp quyền bypass cho maintainer và ghi lại từng lần bypass trong PR. Solo path trong tiêu chuẩn (mục 12) là quy trình; bypass là cơ chế.

**Workflow file**

`.github/workflows/ci.yml` chạy formatting trên Linux và clippy, test, build trên Windows. Windows là target chính vì sản phẩm ship dưới dạng MSI.

---

## 7. Metrics

Theo dõi hàng tháng. Dùng để cải thiện quy trình, không bao giờ để xếp hạng người.

| Metric | Định nghĩa | Mục tiêu ban đầu |
|---|---|---|
| Thời gian đến review đầu tiên | Trung vị số giờ từ ready-for-review đến review đầu tiên | ≤4 giờ làm việc |
| PR cycle time | Trung vị số giờ từ ready-for-review đến merge | ≤2 ngày làm việc |
| Tỷ lệ PR nhỏ | % PR có ≤400 dòng thay đổi | ≥80% |
| Độ phủ review | % commit vào `main` đi qua PR có review | 100% |
| Tỷ lệ rework | % PR có yêu cầu sửa sau khi đã approve | ≤20% |
| Lỗi lọt ra | Lỗi người dùng nhìn thấy, phát hiện sau mỗi release | ≤1, giảm dần |

**Không theo dõi:** số comment mỗi PR, số dòng review mỗi giờ, hoặc tốc độ approve của từng reviewer. Những chỉ số này thưởng cho khối lượng và tốc độ thay vì phán đoán.

---

## 8. Calibration

Chất lượng không nhất quán thường đến từ severity không nhất quán, không phải từ nỗ lực không đều. Calibration là cơ chế sửa điều đó.

Hàng tháng, 45 phút:

1. Chọn hai PR đã merge: một sạch, một gây tranh cãi.
2. Mọi người review độc lập cả hai trong 15 phút và ghi finding kèm severity.
3. So sánh: chỗ nào severity lệch hơn một mức?
4. Với mỗi bất đồng, quyết định severity nào đúng và vì sao.
5. Nếu pattern lặp lại, bổ sung ví dụ vào tiêu chuẩn.

Kết quả: một đoạn trong ghi chú retro, cộng PR sửa tiêu chuẩn nếu cần. Theo thời gian, việc này xây dựng vốn từ severity chung - cách bền vững duy nhất để sửa "review của chúng ta không nhất quán".

---

## 9. Audit

Hàng tháng, review owner lấy mẫu năm PR đã merge và kiểm tra:

- Có approval từ người không phải tác giả?
- Comment có severity?
- Các mục `major:` đã resolve hoặc có issue?
- CI có chạy và đạt?
- PR có trong giới hạn kích thước? Nếu không, có lý do?

Finding được đưa vào retro của nhóm, không đi vào cá nhân. Hai lần bỏ sót liên tiếp trên cùng một gate nghĩa là gate không thực tế hoặc không được thực thi. Sửa gate, không sửa người.

---

## 10. Onboarding reviewer

- **Tuần 1:** theo dõi hai buổi review, đọc tiêu chuẩn, review một PR nhỏ và được mentor review lại chính các comment của mình.
- **Tuần 2:** review PR S và M độc lập; mentor kiểm tra mẫu.
- **Tuần 3:** reviewer đầy đủ, gồm một PR Tier 1 với reviewer thứ hai.
- Reviewer mới không cần phát hiện mọi thứ. Cần đặt câu hỏi tốt và gán severity trung thực.

---

## 11. Nhịp

| Nghi thức | Tần suất | Thời lượng | Kết quả |
|---|---|---|---|
| Retro review | Hàng tuần | 15 phút | Blocker, điểm sót, một cải thiện |
| Calibration | Hàng tháng | 45 phút | Thống nhất severity, cập nhật tiêu chuẩn |
| Review metrics | Hàng tháng | 15 phút | Xu hướng, một hành động |
| Review tiêu chuẩn | Hàng quý | 60 phút | Tiêu chuẩn cập nhật, quy tắc bị xóa |

---

## 12. Kế hoạch áp dụng: 90 ngày đầu

### Tuần 1 - biến gate thành thật

- Chạy `cargo fmt --all` một lần và commit là `chore: apply rustfmt`.
- Sửa baseline clippy: `cargo clippy --fix --all-targets --allow-dirty`, rồi xem lại diff bằng tay.
- Thêm `.github/workflows/ci.yml`, PR template, và CODEOWNERS.
- Protect `main` với required check `fmt` và `check`.

Không có tuần này, phần còn lại chỉ là tài liệu. Gate phải tồn tại trước thói quen.

Trạng thái 02/12/2026: đã chạy `cargo fmt --all` và `cargo clippy --fix`; còn bật branch protection.

### Tuần 2-4 - biến thành thói quen

- Áp dụng tiền tố severity và mục tiêu 400 dòng.
- Bắt đầu retro 15 phút hàng tuần.
- Chạy buổi calibration đầu tiên trên hai PR cũ.
- Ghi baseline metrics: first-review latency, kích thước PR, cycle time.

### Tháng 2 - làm cho nhất quán

- Thực thi quy tắc hai reviewer cho Tier 1.
- Thêm regression test cho update verification, argument boundaries, và path handling.
- Tách `main.rs` theo trách nhiệm khi các vùng được sửa. Không viết lại toàn bộ.

### Tháng 3 - làm cho bền

- So metrics với mục tiêu và chỉnh ngưỡng.
- Audit năm PR; sửa gate bị bỏ qua nhiều nhất.
- Công bố scorecard một trang cho nhóm.
- Quyết định giữ, đổi, hoặc bỏ từng quy tắc. Xóa những gì không ai tuân theo.

---

## 13. Baseline: các khoảng trống đã biết trong repository này

Các vấn đề cụ thể mà quy trình nên bắt. Đây là điểm bắt đầu, không phải bản án cho nhóm.

| Khoảng trống | Bằng chứng | Severity | Hành động đầu tiên |
|---|---|---|---|
| Không có CI | Chưa có CI chạy trước thay đổi này; workflow đã thêm nhưng chưa thực thi | Process blocker | Bật workflow và yêu cầu `fmt` và `check`. |
| UI nguyên khối | `ui()` hơn 600 dòng trong `main.rs` 2.734 dòng | Major (khả năng bảo trì) | Tách theo feature khi vùng đó được sửa. |
| Error dạng string | 25 chỗ `map_err` format thành `String` | Minor | Đưa `thiserror` vào boundary module, dần dần. |
| Phạm vi test | 13 test, phần lớn là helper thuần; không có test cho đường verify digest/size của update | Major | Thêm test table-driven cho các path bảo mật. |
| Update không ký | Có kiểm tra SHA-256 và exact size; không có verify chữ ký | Major (bảo mật) | Thêm minisign hoặc cosign trước khi chạy binary mới. |

Đã xử lý trong đợt dọn baseline ngày 02/12/2026: formatting (20 chỗ), 14 cảnh báo clippy, và argument injection (validate host + `--`, kèm 3 test mới).

Repo có điểm mạnh thật sự đáng giữ: không `unwrap()` trong production, cleanup temp file bằng RAII, cancellation flag cho công việc chạy dài, và kiểm tra size + digest khi update. Tiêu chuẩn nên ghi nhận những điều này thành quy tắc, không thay thế chúng.
