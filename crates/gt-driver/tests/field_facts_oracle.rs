//! Kiểm kê GĐ1 (2026-11-30): M7 theo dõi giá trị nguyên của TRƯỜNG local (`w.n`, `(*p).n`) để chứng minh `⊳` nhắc trường của đối số.
//! Oracle độ ĐÚNG (soundness) qua pipeline thật: bộ sinh tạo hàm `run(a, b)` thao tác trên `w: Bx` (ghi trường, ghi cả struct, mượn `&!`,
//! nhánh, vòng, lời gọi ghi qua `&!`) rồi gọi `need(w)` có `⊳ v.n > K`. Thân `need` trả DẤU 1000 khi tiền điều kiện SAI. Với mọi đầu vào:
//!  - `check` ĐỎ chỉ được là E0901 (chắc chắn sai) hoặc E0902 (không chứng minh được, đối số không Copy);
//!  - `check` XANH ⇒ chạy thông dịch: hoặc abort `precondition` (kiểm lúc chạy còn giữ), hoặc thoát bình thường mà KHÔNG có dấu 1000.
//!    Dấu 1000 xuất hiện = M7 đã "chứng minh" (và xoá kiểm) một tiền điều kiện sai ⇒ âm tính giả.
//!
//! Một nửa chương trình có `⊐ Copy for Bx` (không chứng minh được ⇒ kiểm lúc chạy), nửa kia không Copy (không chứng minh được ⇒ E0902).
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn c(&mut self) -> i64 {
        self.below(9) as i64 - 1
    }
}

fn stmts(r: &mut Rng, depth: u32, id: &mut u32, out: &mut String) {
    let n = 1 + r.below(3);
    for _ in 0..n {
        let k = r.below(if depth < 2 { 13 } else { 10 });
        let c = r.c();
        let s = match k {
            0 => format!("w.n ← {c}i32;"),
            1 => format!("w.m ← {c}i32;"),
            2 => "w.n ← w.m;".to_string(),
            3 => "w.m ← w.n;".to_string(),
            4 => format!("w.n ← w.n - {}i32;", r.below(3)),
            5 => format!("w ← Bx {{ n: {c}i32, m: w.n }};"),
            6 => "set(&!w);".to_string(),
            7 => format!("w.n ← a + {}i32;", r.below(3)),
            8 => {
                *id += 1;
                format!("q{id} ≔ &!w; q{id}.n ← q{id}.m;")
            }
            9 => format!("⎇ w.n <= {c}i32 {{ ⏎ 0i32; }}"),
            10 | 11 => {
                let mut t = String::new();
                let mut e = String::new();
                stmts(r, depth + 1, id, &mut t);
                stmts(r, depth + 1, id, &mut e);
                let f = if r.below(2) == 0 { "n" } else { "m" };
                format!("⎇ w.{f} > {c}i32 {{ {t} }} ⇝ {{ {e} }}")
            }
            _ => {
                let mut t = String::new();
                *id += 1;
                let i = *id;
                stmts(r, depth + 1, id, &mut t);
                format!("⟳ i{i} in 0..2 {{ {t} }}")
            }
        };
        out.push_str(&s);
        out.push(' ');
    }
}

fn program(r: &mut Rng, copy: bool, a: i64, b: i64) -> (String, String) {
    let k = r.below(5) as i64;
    let mut body = String::new();
    stmts(r, 0, &mut 0, &mut body);
    // nửa số chương trình chặn lời gọi bằng một điều kiện trên `w.n` (gần K) để có ca CHỨNG MINH được
    let tail = if r.below(2) == 0 {
        format!(
            "⎇ w.n > {}i32 {{ need(w) }} ⇝ {{ 0i32 }}",
            k + r.below(3) as i64 - 1
        )
    } else {
        "need(w)".to_string()
    };
    let mut src = String::from("▢ Bx { n: i32, m: i32 }\n");
    if copy {
        src.push_str("⊐ Copy for Bx { }\n");
    }
    let _ = writeln!(
        src,
        "ƒ need(v: Bx) → i32 ! ∅ ⊳ v.n > {k}i32 {{ ⎇ v.n > {k}i32 {{ 1i32 }} ⇝ {{ 1000i32 }} }}"
    );
    src.push_str("ƒ set(v: &!Bx) ! ∅ { v.n ← 0i32; }\n");
    let _ = writeln!(
        src,
        "ƒ run(a: i32, b: i32) → i32 ! ∅ {{ μw ≔ Bx {{ n: a, m: b }}; {body}{tail} }}"
    );
    let _ = writeln!(src, "ƒ main() → i32 ! ∅ {{ run({a}i32, {b}i32) }}");
    (src, body)
}

fn gritc(args: &[&str], f: &PathBuf) -> serde_json::Value {
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(args)
        .arg(f)
        .output()
        .expect("chạy gritc");
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or("");
    serde_json::from_str(line).unwrap_or_else(|e| {
        panic!(
            "JSON hỏng ({e}): {text}\n{}",
            String::from_utf8_lossy(&o.stderr)
        )
    })
}

#[test]
fn proved_field_preconditions_never_fail_at_run_time() {
    let n: u64 = std::env::var("GT_FIELD_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(120);
    let d = std::env::temp_dir().join(format!("gt-field-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    let mut r = Rng(0xF1E1_D5AF);
    let (mut green, mut red, mut aborted, mut ran) = (0, 0, 0, 0);
    let mut proved_programs = 0;
    for case in 0..n {
        let copy = case % 2 == 0;
        let (a, b) = (r.c() * 2, r.c());
        let (src, _) = program(&mut r, copy, a, b);
        let f = d.join(format!("p{case}.gt"));
        std::fs::write(&f, &src).expect("ghi");
        let chk = gritc(&["check", "--json"], &f);
        let codes: Vec<String> = chk["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|x| x["level"] == "error")
            .map(|x| x["code"].as_str().unwrap_or("").to_string())
            .collect();
        if chk["verdict"] == "red" {
            red += 1;
            assert!(
                codes.iter().all(|c| c == "E0901" || c == "E0902"),
                "ca {case}: lỗi ngoài E0901/E0902 (bộ sinh hỏng?) {codes:?}\n{src}"
            );
            continue;
        }
        green += 1;
        // Copy: không chứng minh được ⇒ ghi chú N0901 (kiểm lúc chạy); không Copy: xanh ⇒ đã chứng minh
        let runtime_checked = chk["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|x| x["code"] == "N0901");
        if !runtime_checked {
            proved_programs += 1;
        }
        let run = gritc(&["run", "--json", "--backend=interpreter"], &f);
        let rr = &run["run"];
        if rr["aborted"] == true {
            assert_eq!(
                rr["abort_kind"], "precondition",
                "ca {case}: abort lạ {rr}\n{src}"
            );
            aborted += 1;
            continue;
        }
        ran += 1;
        let v = rr["value"].as_str().unwrap_or("");
        let v = v
            .strip_prefix("Int(")
            .and_then(|s| s.split(',').next())
            .unwrap_or(v);
        let v: i64 = v
            .parse()
            .unwrap_or_else(|_| panic!("ca {case}: giá trị lạ {rr}\n{src}"));
        assert!(
            v < 1000,
            "ÂM TÍNH GIẢ ca {case}: M7 chứng minh `⊳` sai (need nhận v.n ≤ K mà không abort) — {rr}\n{src}"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
    eprintln!(
        "field_facts_oracle: {n} chương trình — xanh {green} (chạy xong {ran}, abort precondition {aborted}), đỏ {red}, xanh-không-kiểm {proved_programs}"
    );
    // bộ sinh phải phủ cả hai phía: có chương trình được CHỨNG MINH (không còn kiểm) và có chương trình bị từ chối / abort
    assert!(
        proved_programs * 10 >= n,
        "quá ít chương trình được chứng minh: {proved_programs}/{n}"
    );
    assert!(red * 10 >= n, "quá ít chương trình bị từ chối: {red}/{n}");
    assert!(aborted >= 1, "không có ca abort precondition nào");
}
