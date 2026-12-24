# logstat

Lọc và tổng hợp log CSV (dòng đầu là tiêu đề) hoặc JSON Lines (`.jsonl`, `.ndjson`).
Với mỗi nhóm in `count`, `sum`, `min`, `max`, `avg` (2 chữ số, hoà về chẵn), `p50`, `p95`
(phân vị theo hạng gần nhất).

```text
logstat [--group COL|day|hour] [--value COL] [--time COL] [--where COL{=,!=,~,>,<}VALUE]...
        [--since TS] [--until TS] [--sort key|count|sum|max|p95] [--top N]
        [-o table|csv|json] [--fingerprint] FILE...
```

- Mặc định `--group level --value latency_ms --time ts --sort key -o table`. `-` là stdin (dòng đầu `{` thì đọc là JSON Lines).
- `--where` lặp được, mọi điều kiện phải đúng. `~` là glob (`*`, `?`), `>`/`<` so số nguyên không dấu.
- Thời gian nhận dạng `YYYY-MM-DD[THH:MM[:SS[.f]]][Z|±HH:MM]`, quy về UTC. `--since` gồm mốc, `--until` không gồm.
- Ô giá trị không phải số nguyên không dấu vẫn được đếm ở `count`; nhóm không có số nào in trống (JSON: `null`).
- `--sort` theo số xếp giảm dần, hoà thì khoá tăng. `--top N` cắt sau khi xếp.
- `--fingerprint` ghi `sha256  crc32  đường_dẫn` ra stderr.
- Mã thoát: 0 có hàng khớp, 1 không có hàng khớp hoặc lỗi dữ liệu, 2 sai đối số.
- Giới hạn: JSON Lines giữ cây của từng dòng trong Arena tới khi thoát; tổng vượt u64 bị chặn ở u64 và cảnh báo.

Gói thư viện dùng: std, csv, json, datetime, numfmt, strutil, collections, checksum, hashes, encoding.

Kiểm với bản tham chiếu: `python3 apps/check_app.py logstat`.
