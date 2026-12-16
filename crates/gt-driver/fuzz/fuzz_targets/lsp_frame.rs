#![no_main]
//! Fuzz khung JSON-RPC của máy chủ LSP (`gt_driver::lsp::serve`, docs/LSP_DESIGN.md bước 2, Q-LSP6): với MỌI chuỗi byte làm luồng vào,
//! `serve` phải (1) không panic ra ngoài, (2) kết thúc (libFuzzer `-timeout`), (3) trả mã thoát 0 hoặc 1, (4) viết ra ĐÚNG một chuỗi khung
//! `Content-Length: N\r\n\r\n<JSON đối tượng>` (không khung cụt, không byte thừa), (5) không có `E9901` trong `publishDiagnostics`
//! (checker giả không bao giờ trả `E9901` và không chậm ⇒ một `E9901` = ICE/ngân sách của lsp.rs trên đầu vào ≤ 2 KiB).
//! Hai chế độ (byte đầu): chẵn = byte thô (kiểm khung); lẻ = phần còn lại cắt theo `\n`, mỗi đoạn được bọc khung ĐÚNG (kiểm xử lý thông điệp:
//! JSON hỏng, phương thức lạ, tham số sai, văn bản tuỳ ý). Checker giả: nhanh, tất định (một Error `E0001` nếu văn bản chứa `!`, ngược lại
//! không có chẩn đoán); resolve/types dùng cho hover/định nghĩa là mã THẬT. Hạt giống: `fuzz/corpus/lsp_frame/` (khung và dòng JSON mẫu).
use gt_diag::Level;
use gt_driver::lsp::{Host, RawDiag, serve};
use libfuzzer_sys::fuzz_target;
use serde_json::Value;
use std::io::Cursor;
use std::time::Duration;

fn fake_check(_me: &str, inputs: &[gt_resolve::SourceInput], _edition: u32) -> Vec<RawDiag> {
    let bang = inputs.iter().any(|i| i.text.contains('!'));
    if bang {
        vec![(0, 0, Level::Error, "E0001".to_string(), "giả".to_string())]
    } else {
        Vec::new()
    }
}

fn frames(out: &[u8]) -> Result<Vec<Value>, String> {
    let mut v = Vec::new();
    let mut rest = out;
    while !rest.is_empty() {
        let s = std::str::from_utf8(rest).map_err(|_| "đầu ra không UTF-8".to_string())?;
        let (hdr, body) = s.split_once("\r\n\r\n").ok_or("khung thiếu \\r\\n\\r\\n")?;
        let n: usize = hdr
            .strip_prefix("Content-Length: ")
            .ok_or("tiêu đề không phải Content-Length")?
            .parse()
            .map_err(|_| "độ dài không phải số".to_string())?;
        let b = body.as_bytes();
        let json = b.get(..n).ok_or("khung bị cắt")?;
        let val: Value = serde_json::from_slice(json).map_err(|e| format!("JSON hỏng: {e}"))?;
        v.push(val);
        rest = b.get(n..).unwrap_or_default();
    }
    Ok(v)
}

fuzz_target!(|data: &[u8]| {
    let Some((mode, body)) = data.split_first() else {
        return;
    };
    let input: Vec<u8> = if mode & 1 == 0 {
        body.to_vec()
    } else {
        let mut v = Vec::new();
        for line in body.split(|b| *b == b'\n') {
            v.extend_from_slice(format!("Content-Length: {}\r\n\r\n", line.len()).as_bytes());
            v.extend_from_slice(line);
        }
        v
    };
    let host = Host::new(fake_check, Duration::from_secs(5));
    let mut out: Vec<u8> = Vec::new();
    let code = serve(Cursor::new(input), &mut out, &host);
    assert!(code == 0 || code == 1, "mã thoát lạ: {code}");
    let fr = match frames(&out) {
        Ok(f) => f,
        Err(e) => panic!("đầu ra không phải chuỗi khung hợp lệ: {e}"),
    };
    for f in &fr {
        assert!(f.is_object(), "khung ra không phải đối tượng: {f}");
        if f.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics") {
            let Some(ds) = f.pointer("/params/diagnostics").and_then(Value::as_array) else {
                panic!("publishDiagnostics thiếu diagnostics: {f}");
            };
            for d in ds {
                if d.get("code").and_then(Value::as_str) == Some("E9901") {
                    let m = d.get("message").and_then(Value::as_str).unwrap_or("");
                    assert!(
                        !(m.contains("nội bộ") || m.contains("ngân sách") || m.contains("đang treo")),
                        "E9901 do ICE/ngân sách/treo trong lsp.rs (checker giả không bao giờ lỗi): {f}"
                    );
                }
            }
        }
    }
});
