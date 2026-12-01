## Thay đổi gì và vì sao

<!-- Một đoạn. Thay đổi gì, và vì sao bây giờ? Link issue: Closes #123 -->

## Cách làm

<!-- Cách tiếp cận và các quyết định chính. Phương án nào bị loại, và vì sao? -->

## Risk tier

- [ ] **Tier 1 - Critical:** update, cookies, subprocess, CI/release, dependency, xóa hoặc ghi đè file người dùng
- [ ] **Tier 2 - Standard:** luồng download, UI state, parsing, cấu hình
- [ ] **Tier 3 - Low:** docs, copy, comment, move thuần

**Rollback:** <!-- revert commit / feature flag / bước tay -->

## Bằng chứng test

<!-- Dán lệnh đã chạy và kết quả. Thay đổi UI: các bước, mong đợi vs thực tế, screenshot. -->

```text
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Checklist tác giả

- [ ] Tôi đã đọc toàn bộ diff của mình
- [ ] Test đã thêm hoặc cập nhật; bug fix có regression test fail nếu không có fix
- [ ] Error path được xử lý, propagate kèm context, hoặc bỏ qua có lý do
- [ ] Không thêm `unwrap()` / `expect()` trong production
- [ ] Không có secret, cookie, token trong code, log, hoặc test fixture
- [ ] README / CLI help / release notes đã cập nhật nếu hành vi thay đổi
- [ ] PR ≤400 dòng thay đổi, hoặc mô tả giải thích vì sao
- [ ] Mọi comment review đã được trả lời

## Ghi chú cho reviewer

<!-- Tác giả: reviewer nên tập trung vào đâu? Điều gì bạn chưa chắc nhất? -->
