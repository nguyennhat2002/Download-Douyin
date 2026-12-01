# Tiêu chuẩn review code

| | |
|---|---|
| **Trạng thái** | Đã áp dụng |
| **Owner** | Engineering lead (luân phiên mỗi quý) |
| **Áp dụng cho** | Mọi thay đổi merge vào `main` |
| **Cập nhật lần cuối** | 02/12/2026 |
| **Chu kỳ review** | Mỗi quý, dựa trên metrics trong `REVIEW_PROCESS.md` |

---

## 1. Mục đích

Review code bắt những gì automation không bắt được: giả định sai, edge case bị bỏ sót, boundary không an toàn, và thiết kế không chịu nổi thay đổi tiếp theo. Đây không phải tòa án style, cũng không phải bài kiểm tra thâm niên.

Ba kết quả, theo thứ tự ưu tiên:

1. **Đúng đắn và bảo mật** - thay đổi làm đúng điều nó tuyên bố và không thể bị lạm dụng.
2. **Dễ bảo trì** - người tiếp theo có thể sửa mà không cần khảo cổ.
3. **Chia sẻ kiến thức** - ít nhất một người khác hiểu thay đổi.

Một review đạt 1 và 2 nhưng mất ba ngày là thất bại về throughput. Một review merge trong một giờ nhưng không ai hiểu thay đổi là thất bại về rủi ro.

---

## 2. Phạm vi

**Cần người review**

- Rust source, test, build script, CI workflow, packaging (WiX), và thay đổi dependency.
- Text hướng tới người dùng và tài liệu khi chúng thay đổi hành vi hoặc contract.
- Cấu hình ảnh hưởng đến bảo mật, dữ liệu, hoặc hành vi release.

**Do automation xử lý, reviewer không cần comment**

- Formatting và thứ tự import (`cargo fmt`).
- Sửa lint máy móc (`cargo clippy --fix`).
- Lockfile thay đổi nhưng manifest không đổi.

**Từ chối, không review**

- Secret, credential, cookie, hoặc token.
- Binary sinh tự động hoặc code vendored không rõ nguồn gốc.
- Thay đổi bypass CI hoặc branch protection.

---

## 3. Điều kiện bắt buộc

Mọi pull request phải thỏa cả bảy điều trước khi merge. Các ngoại lệ được phép nằm ở mục 12.

| # | Yêu cầu |
|---|---|
| 1 | CI xanh: `fmt`, `clippy -D warnings`, test, build. |
| 2 | Ít nhất một approval từ người không phải tác giả (hai với Tier 1, xem mục 11). |
| 3 | Không còn comment `blocker:` nào đang mở. |
| 4 | Không còn comment `major:` nào đang mở, trừ khi được defer theo mục 4. |
| 5 | Mọi thread review đã resolve. |
| 6 | PR template đã điền đầy đủ, gồm bằng chứng test. |
| 7 | Không có secret, debug artifact, code bị comment out. |

---

## 4. Phân loại severity

Mọi comment review bắt đầu bằng tiền tố severity. Đây là cơ chế thống nhất cốt lõi: nó cho tác giả biết điều gì là bắt buộc và cho nhóm một ngôn ngữ chung để trả lời "điều này có đáng chặn merge không".

| Tiền tố | Ý nghĩa | Ví dụ điển hình | Ảnh hưởng merge |
|---|---|---|---|
| `blocker:` | Lỗi không được phép ship. | Mất dữ liệu, lỗ hổng bảo mật, panic trên luồng bình thường, build hỏng, output sai mà không báo. | Không được merge. Không defer. |
| `major:` | Vấn đề thật, không nên ship nguyên trạng. | Thiếu xử lý lỗi trên luồng thực tế, race condition, thiết kế không scale, thiếu test cho logic mới, regression hiệu năng trên hot path. | Không merge trừ khi maintainer chấp nhận rủi ro trong thread và có issue follow-up kèm owner + ngày. |
| `minor:` | Đáng sửa, không đáng chặn. | Trùng lặp, đặt tên khó hiểu, thiếu doc comment, API khó dùng. | Sửa nếu nhanh (<15 phút); nếu không, tác giả có thể mở follow-up. |
| `nit:` | Sở thích hoặc polish. | Cách dùng từ, câu log, idiom khác. | Tác giả có thể từ chối mà không cần giải thích. |
| `q:` | Câu hỏi thật sự, không phải finding. | "Điều gì xảy ra nếu thư mục output chỉ đọc?" | Phải trả lời; có thể chuyển thành severity khác. |

Quy tắc giữ severity trung thực:

- Một comment, một vấn đề. Không gộp blocker với nit.
- Nếu không gọi tên được failure mode, đó không phải blocker. "Tôi không thích" cùng lắm là `nit:`.
- Severity phản ánh tác động, không phải công sức. Một fix bảo mật một ký tự vẫn là `blocker:`.
- Không nâng severity sau khi tác giả đã xử lý phần cốt lõi. Mở comment mới thay vào đó.
- `major:` được defer cần số issue trong thread trước khi merge, không phải lời hứa.

---

## 5. Risk tier và độ sâu review

Không phải thay đổi nào cũng cần cùng mức soi. Phân loại PR trước khi review; tác giả đặt tier trong template, reviewer có thể nâng.

| Tier | Ví dụ trong repo này | Độ sâu review | Approval |
|---|---|---|---|
| **1 - Critical** | Self-update, trích xuất cookie, xây dựng subprocess, cấu hình CI/release, thêm dependency, bất cứ thứ gì xóa hoặc ghi đè file người dùng. | Từng dòng, input đối kháng, thử các failure path, kiểm tra test. | 2, một người là CODEOWNER |
| **2 - Standard** | Luồng download, UI state, parsing, cấu hình, thông báo lỗi. | Toàn bộ diff, kiểm tra test có assertion thật. | 1 |
| **3 - Low** | Docs, copy, comment, move/rename thuần. | Skim diff, xác nhận CI và không có sửa nhầm. | 1 |

Thay đổi Tier 1 cần thêm một người soi kể cả khi diff nhỏ. Tier 3 không cần review nghi thức, nhưng vẫn cần approval và CI xanh.

---

## 6. Thứ tự review

Review theo thứ tự này và dừng ở blocker đầu tiên. Không có giá trị khi đánh bóng đoạn code sẽ bị viết lại.

1. **Ý định** - PR có làm đúng mô tả, phạm vi có đúng?
2. **Đúng đắn** - edge case, input rỗng, partial failure, cancellation, retry.
3. **Bảo mật** - input không tin cậy, boundary subprocess, path, secret, tính toàn vẹn của update.
4. **Concurrency và tài nguyên** - thread, lock, channel, temp file, handle, shutdown.
5. **Test** - có test hành vi không, có fail nếu logic sai không?
6. **Thiết kế** - ranh giới module, coupling, naming, hình dạng API.
7. **Vận hành** - log, thông báo lỗi, phục hồi, rollback.
8. **Tài liệu** - README, CLI help, comment khi "why" không hiển nhiên.

---

## 7. Rubric theo từng khía cạnh

Dùng các câu hỏi này như checklist, không phải kịch bản. Không phải khía cạnh nào cũng áp dụng cho mọi PR.

| Khía cạnh | Reviewer hỏi | Dấu hiệu xấu |
|---|---|---|
| **Đúng đắn** | Có xử lý input rỗng, rất lớn, sai định dạng, trùng lặp, đồng thời? Partial failure thì sao? | Giả định thành công, bỏ qua return value, off-by-one, vòng lặp không giới hạn. |
| **Xử lý lỗi** | Mọi failure được xử lý, propagate kèm context, hay bỏ qua có lý do? | `unwrap()` trong production, `let _ =` trên thao tác ghi hoặc status subprocess, error string không có context. |
| **Bảo mật** | Input có thể đi vào shell, path, URL, hoặc log mà không validate? | Chuỗi lệnh ghép bằng string, `..` trong path, secret trong log, update không ký, temp file quyền rộng. |
| **Concurrency** | Ai sở hữu dữ liệu này? Có thể deadlock, race, hoặc leak thread? Cancellation có được tôn trọng? | Giữ lock qua I/O, channel không giới hạn, thread detach không shutdown, `sleep` trên UI thread. |
| **Test** | Test có fail nếu hành vi sai? Bug đã có regression test chưa? | Assertion vào implementation detail, test chỉ kiểm tra "không panic", thiếu case đối kháng. |
| **Thiết kế** | Trách nhiệm có nằm đúng module? API có khó dùng sai? | Hàm god, global state ẩn, tham số boolean, abstraction rò rỉ. |
| **Hiệu năng** | Có nằm trên hot path hoặc UI thread? Bộ nhớ có bị chặn? | Block event loop, đọc cả file vào bộ nhớ, O(n²) trên input người dùng. |
| **Khả năng quan sát** | Log có cho biết cái gì thất bại và ở đâu? | Thất bại im lặng, "error occurred" chung chung, secret trong log, không gắn với item đang xử lý. |
| **Docs** | Hành vi mới có làm README, CLI help, release notes lỗi thời? | Hướng dẫn cũ, flag không tài liệu, comment lặp lại code. |

---

## 8. Tiêu chuẩn Rust cho repository này

### 8.1 Gate tự động

Các gate này do CI thực thi. Reviewer không comment về chúng; reviewer comment về những gì công cụ không thấy.

| Gate | Lệnh | Thực thi bởi |
|---|---|---|
| Formatting | `cargo fmt --all --check` | CI job `fmt` |
| Lints | `cargo clippy --all-targets --locked -- -D warnings` | CI job `check` |
| Tests | `cargo test --all-targets --locked` | CI job `check` |
| Build | `cargo build --locked` | CI job `check` |

Một lint suppression (`#[allow(...)]`) cần comment giải thích vì sao lint sai trong trường hợp này. Ưu tiên `#[allow]` phạm vi hẹp trên item hơn là allow ở cấp crate.

### 8.2 Xử lý lỗi

- Code production không được gọi `unwrap()` hoặc `expect()` trừ khi invariant được chứng minh và nêu rõ, ví dụ `expect("regex is a compile-time constant")`.
- API fallible mới trả về `Result<T, E>` với error có kiểu, không phải `Result<T, String>`. Thêm `thiserror` khi error có kiểu đầu tiên xuất hiện (giải trình theo mục 8.9) và chuyển thành chuỗi cho người dùng ở boundary UI.
- `map_err(|e| format!("...: {e}"))` chấp nhận được ở boundary; không chấp nhận làm error model bên trong.
- `let _ =` chỉ được dùng cho channel send và cleanup best-effort. Mọi trường hợp khác cần comment giải thích vì sao bỏ qua lỗi là an toàn.
- Không bao giờ bỏ qua status của subprocess ghi hoặc move file.
- Thông báo lỗi phải nêu operation và input: `"không thể ghi file cập nhật: {path}"`, không phải `"lỗi"`.

### 8.3 Concurrency và UI thread

- `ui()` chạy trên event loop. Không blocking I/O, không `thread::sleep`, không `Command::output()` bên trong.
- Việc nặng chuyển sang worker thread; kết quả trả về qua `Sender<DownloadEvent>`.
- Mọi worker chạy dài kiểm tra cancellation flag ít nhất mỗi 100 ms.
- Không giữ lock qua I/O, blocking call, hoặc channel send có thể block.
- Thread được spawn có owner và đường shutdown. Detach là quyết định, không phải tai nạn.

### 8.4 Subprocess và input không tin cậy

- Dùng `.arg()` / `.args()`. Không bao giờ build chuỗi shell, không bao giờ gọi `sh -c` hoặc `cmd /c` với input nội suy.
- Validate URL theo allowlist scheme và host bên trong hàm build argument, không chỉ ở call site.
- Đặt `--` trước positional argument không tin cậy khi tool hỗ trợ end-of-options.
- Resolve đường dẫn tool một lần và tái sử dụng; không resolve lại cho từng item.
- Trên Windows, spawn qua `hidden_command()` để cửa sổ console không nháy.

### 8.5 File và đường dẫn

- Dùng `Path` / `PathBuf` bên trong. Chỉ chuyển sang `String` ở boundary process.
- `to_string_lossy()` dùng để hiển thị, không dùng cho path sẽ được dùng lại.
- Canonicalize và kiểm tra containment trước khi xóa, rename, ghi đè.
- Temp file dùng RAII guard để mọi nhánh exit đều cleanup (`TempCleanup` là mẫu).
- Không ghi credential hoặc cookie vào vị trí ai cũng đọc được.

### 8.6 Code nhạy cảm bảo mật

Review Tier 1 áp dụng cho: `check_app_update`, `run_app_self_update`, `cdp.rs`, `build_yt_dlp_args`, `hidden_command`, CI workflow, release script, và thêm dependency.

Yêu cầu cụ thể:

- **Update:** HTTPS, exact size, và SHA-256 là baseline hiện tại. Kiểm tra chữ ký (minisign hoặc cosign) phải được thêm trước khi auto-updater được coi là hoàn chỉnh. Trong lúc chưa có, mọi thay đổi vào update path cần soi ở mức blocker.
- **Cookies:** không log, không commit, không để lại sau lần chạy lỗi.
- **Unsafe:** không `unsafe` nếu không có comment `// SAFETY:` chứng minh invariant, cộng thêm reviewer thứ hai.

### 8.7 Test

- Logic mới cần test. Bug fix cần regression test fail nếu không có fix.
- Parser nhạy cảm bảo mật (trích xuất URL, sanitize filename, so sánh digest) cần test table-driven với input đối kháng: rỗng, unicode, dấu phân cách path, dấu gạch ngang ở đầu, giá trị quá lớn.
- Thay đổi UI cần ghi chú test tay trong PR: các bước, kết quả mong đợi, kết quả thực tế. Screenshot cho thay đổi giao diện.
- Coverage là công cụ chẩn đoán, không phải gate. Module lõi (`cdp`, update, build argument) hướng tới 70%+ theo thời gian.

### 8.8 Cấu trúc và kích thước

- Hàm: 50 dòng là cảnh báo, 80 dòng là dấu hiệu xấu. `ui()` hơn 600 dòng là ngoại lệ đã biết; tách widget dần dần thay vì viết lại.
- File: 500 dòng là cảnh báo. `main.rs` 2.734 dòng nên được tách theo trách nhiệm (`ui`, `download`, `yt_dlp`, `update`, `config`) khi những vùng đó được sửa.
- Một thay đổi logic mỗi PR. Refactor tách khỏi thay đổi hành vi.
- Áp dụng boy-scout rule: để vùng vừa sửa tốt hơn một chút, không refactor dở dang.

### 8.9 Dependency

- Mỗi crate mới cần giải trình một dòng trong PR: thay thế gì, tình trạng bảo trì, license, ảnh hưởng kích thước binary.
- Ưu tiên `default-features = false` và feature rõ ràng.
- `cargo deny` / `cargo audit` chạy hàng tháng, không chạy mỗi PR, cho đến khi baseline sạch.

### 8.10 Naming, comment, commit

- Identifier và comment code bằng tiếng Anh. Chuỗi hướng tới người dùng bằng tiếng Việt, ngôn ngữ sản phẩm hiện tại, và tập trung một chỗ để sau này localization.
- Comment giải thích **why**, không phải **what**. Comment lặp lại code là nhiễu.
- Conventional Commits: `feat:`, `fix:`, `refactor:`, `test:`, `docs:`, `chore:`, `perf:`, `ci:`. Dùng thể mệnh lệnh, tối đa 72 ký tự.

---

## 9. Kích thước và hình dạng pull request

| Kích thước | Số dòng thay đổi* | Kỳ vọng |
|---|---|---|
| **S** | ≤100 | Review trong ngày. |
| **M** | 101-400 | Mục tiêu mặc định. |
| **L** | 401-800 | Tách nếu có thể; giải thích trong mô tả nếu không. |
| **XL** | >800 | Design note và maintainer đồng ý trước khi review. |

\* Không tính lockfile, code sinh tự động, và move thuần.

Chất lượng review giảm mạnh sau khoảng 400 dòng: reviewer skim và lỗi lọt ra. Một PR 2.000 dòng là merge kèm thủ tục, không phải review.

Chiến lược tách:

- Stacked PR: nền tảng, rồi hành vi, rồi cleanup.
- Refactor trước, không thay đổi hành vi, rồi mới thêm feature.
- Thay đổi máy móc (rename, move, format) để PR riêng.

---

## 10. Viết comment review

Định dạng:

```
severity: <vấn đề>. <vì sao quan trọng>. <hướng đề xuất>.
```

Tốt:

> `major: URL được thêm làm positional argument cuối mà không có "--". yt-dlp coi token bắt đầu bằng "-" là option, nên một caller tương lai truyền chuỗi chưa validate có thể biến URL thành flag (ví dụ --exec). Hiện tại extract_douyin_urls đã allowlist host, nhưng build_yt_dlp_args không thực thi contract đó. Thêm kiểm tra scheme/host và "--" trước URL, kèm test với input bắt đầu bằng dấu gạch ngang.`

Không tốt:

> `Cái này sai.`
>
> `Sao anh làm thế này?`
>
> `Tôi sẽ dùng struct ở đây.` (không có severity, không có tác động)

Quy tắc:

- Comment vào code, không vào con người: "hàm này", không phải "bạn".
- Giải thích failure mode, không chỉ sở thích.
- Đề xuất hướng đi, không viết lại toàn bộ. Nếu cần viết lại, nói rõ và vì sao.
- Nếu chưa chắc, dùng `q:`. Đừng khoác phỏng đoán thành blocker.
- Tác giả trả lời mọi thread; reviewer resolve. Tác giả không tự resolve để thread biến mất.

Tác giả trả lời, mỗi thread một lần:

- `fixed in <sha>`
- `won't fix: <lý do>` - chỉ hợp lệ với `minor:` và `nit:`
- `follow-up: #<issue>` - chỉ hợp lệ với `major:`, khi maintainer đã đồng ý

---

## 11. Approval và merge

Approval nghĩa là "tôi sẽ ship cái này", không phải "tôi đã skim".

| Loại thay đổi | Approval | Ghi chú |
|---|---|---|
| Chỉ docs | 1 | Vẫn cần CI. |
| Code thường | 1 | Tác giả không tự approve. |
| Nhạy cảm bảo mật (mục 8.6), gồm CI/release config | 2 | Một người phải là CODEOWNER. |
| Thêm dependency | 1 + maintainer | Cần giải trình. |
| Hotfix (incident) | 1 | Retrospective review trong 24 giờ; issue follow-up trong 48 giờ. |

Điều kiện merge là bảy điều bắt buộc ở mục 3. Merge bằng squash. Xóa branch sau merge. Approval cũ bị dismiss khi có commit mới.

---

## 12. Ngoại lệ

### Hotfix

1. Gắn label `hotfix` và link incident.
2. Một reviewer. CI vẫn phải xanh. Nếu CI không chạy được, dán lệnh kiểm tra tay và output vào PR.
3. Merge, deploy, theo dõi.
4. Retrospective review trong 24 giờ. Mọi finding thành issue có owner.
5. Hotfix không có vé "sẽ dọn sau". Issue cleanup là bắt buộc.

### Bypass khẩn cấp

Override branch protection chỉ được phép cho maintainer, chỉ trong incident đang active, và phải ghi vào incident log kèm lý do và người approve.

### Solo maintainer

Nếu không có reviewer thứ hai: mở PR, chờ 24 giờ, tự review theo mục 13, merge kèm ghi chú. Đây là ngoại lệ tạm thời cho dự án một người, không phải quy trình. Khi có contributor thứ hai, quy tắc hai reviewer cho Tier 1 áp dụng ngay.

---

## 13. Checklist nhanh cho reviewer

Trước khi approve, xác nhận:

- [ ] Tôi giải thích được thay đổi này làm gì và vì sao.
- [ ] Tôi đã xem test và chúng sẽ fail nếu hành vi sai.
- [ ] Error path được xử lý, propagate kèm context, hoặc bỏ qua có lý do.
- [ ] Không có input không tin cậy đi vào shell, path, hoặc URL mà không validate.
- [ ] Không có secret, cookie, token trong log hoặc code.
- [ ] Hành vi mới đã được tài liệu hóa.
- [ ] PR có kích thước tôi thật sự review được; nếu không, tôi đã yêu cầu tách.
- [ ] Mọi comment tôi để lại có severity và yêu cầu rõ ràng.
- [ ] Tôi không approve chỉ để lịch sự.

---

## 14. Anti-pattern

| Anti-pattern | Vì sao có hại | Thay vào đó |
|---|---|---|
| Rubber-stamping | Lỗi lọt ra; review thành hình thức. | Review diff, không review danh tiếng tác giả. |
| Soi nit trong khi blocker còn mở | Làm chìm mất finding quan trọng. | Blocker trước; nit sau hoặc không. |
| Thiết kế lại trong comment | Kéo dài vô tận, tác giả nản. | Nếu thiết kế sai, nói một lần, đề xuất hướng, chuyển sang call. |
| "LGTM" không bằng chứng | Không có tín hiệu. | Nêu rõ bạn đã kiểm tra gì. |
| Review style bằng tay | Không nhất quán và lãng phí. | Tự động hóa fmt và clippy; không comment về chúng. |
| Scope creep | PR phình ra, review không bao giờ xong. | Tạo follow-up; giữ diff tập trung. |
| Tự approve code của mình | Không có kiểm tra độc lập. | Nhờ reviewer; nếu solo, dùng mục 12. |
| Review nhắm vào con người | Tác giả phòng thủ, vấn đề bị giấu. | Review thay đổi và failure mode. |

---

## 15. Ví dụ thực tế

**PR:** "Thêm profile cookie theo từng browser vào argument yt-dlp" (sửa `build_yt_dlp_args`).

**Comment:**

1. `major: URL được thêm làm positional argument cuối mà không có "--". yt-dlp coi token bắt đầu bằng "-" là option, nên một caller tương lai truyền chuỗi chưa validate có thể biến URL thành flag (ví dụ --exec). Hiện tại extract_douyin_urls đã allowlist host, nhưng build_yt_dlp_args không thực thi contract đó. Thêm kiểm tra scheme/host và "--" trước URL, kèm test với input bắt đầu bằng dấu gạch ngang.`

2. `minor: output_dir được chuyển bằng to_string_lossy(), âm thầm thay thế UTF-8 không hợp lệ. Path trên Windows có thể chứa unpaired surrogate. Hoặc nhận Path và chuyển ở boundary process, hoặc validate và trả lỗi.`

3. `nit: Chuỗi lỗi trộn tiếng Việt và tiếng Anh ("Lỗi parse JSON CDP"). Chọn một ngôn ngữ cho mỗi đối tượng; tiếng Anh cho lỗi cấp code giúp grep và tổng hợp log dễ hơn.`

**Vì sao đây là ví dụ chuẩn:** một `major:` (thật, chỉ xảy ra được qua một caller trong tương lai), một `minor:`, một `nit:`. Không có blocker, vì call path hiện tại đã allowlist. Gán #1 là blocker sẽ nâng quá mức; bỏ qua #1 sẽ để lại boundary bug tiềm ẩn. Phán đoán đó chính là thứ các buổi calibration rèn luyện.

> Đây là tình huống lịch sử dùng để luyện severity. Code hiện tại đã validate host và đặt `--` trước URL, kèm regression test.

---

## 16. Quản trị

- **Owner:** engineering lead, luân phiên mỗi quý.
- **Thay đổi:** PR vào file này, review như code.
- **Chu kỳ:** review mỗi quý dùng metrics trong `REVIEW_PROCESS.md`.
- **Quy tắc chết:** nếu một quy tắc thường xuyên bị bỏ qua, hãy thực thi hoặc xóa. Một tài liệu đầy quy tắc không được thực thi dạy nhóm bỏ qua phần còn lại.
