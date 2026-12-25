//! V4-02 (FB-V4-02, 2026-12-07): D5 — một chỗ chỉ thay đổi được (gán `←`, `&!`, receiver `&!self`) khi KHÔNG có lớp tham chiếu `&`
//! chia sẻ nào trên đường từ gốc tới chỗ đó (kể cả `&` bọc ngoài một `&!`: `&&!T`, hay trường `&!` của struct sau `&`).
//! Bộ sinh: tham số `x` có kiểu là chuỗi lớp ngẫu nhiên (độ dài 1–5) trong {`&`, `&!`, struct-bọc `Si { f: … }`}, lớp ngoài cùng LUÔN là tham chiếu;
//! lá là `u64` (hoặc `Cnt` cho receiver). Biểu thức chỗ dựng bằng `*` tường minh hoặc auto-deref qua `.f`. Hai thao tác 3, 4 (FB-REBOR-1) đưa CHỖ kiểu `&!u64` vào đối số / `≔` có kiểu, tức tái mượn NGẦM. Mô hình ĐỘC LẬP: chỗ ghi được ⇔ MỌI
//! lớp tham chiếu trên đường là `&!` ⇔ `gritc check` xanh; ngược lại ĐỎ chỉ E0308. Ba thao tác: ghi `←`, mượn `&!`, gọi `&!self`.
//! Trước sửa: nhánh `Deref`/autoderef của `place_mutable` chỉ xét lớp NGOÀI CÙNG (exe SIGSEGV 139 với `&!(**s1)`).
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
}

#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Shared,
    Unique,
    Wrap,
}

#[test]
fn place_mutability_through_ref_layers_matches_an_independent_model() {
    let mut r = Rng(0xD_50A1_1CE5);
    let (mut red, mut green, mut by_op) = (0usize, 0usize, [0usize; 5]);
    let dir = std::env::temp_dir().join(format!("gt-unique-path-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    for case in 0..400 {
        let op = case % 5; // 0 = ghi, 1 = mượn `&!`, 2 = `&!self`, 3 = đối số, 4 = `≔` có kiểu
        let n = 1 + r.below(5) as usize;
        let mut layers = vec![if r.below(2) == 0 {
            Layer::Shared
        } else {
            Layer::Unique
        }];
        while layers.len() < n {
            layers.push(match r.below(5) {
                0 => Layer::Shared,
                1 | 2 => Layer::Unique,
                _ => Layer::Wrap,
            });
        }
        // lớp `Wrap` cuối cùng không có gì để bọc ngoài lá: thêm lá là tham chiếu `&!` để mọi đường kết thúc ở `u64`/`Cnt` sau một deref
        if *layers.last().expect("lớp") == Layer::Wrap {
            layers.push(Layer::Unique);
        }
        // tái mượn ngầm cần CHỖ kiểu `&!u64`: lớp ref trong cùng phải là `&!`
        if op >= 3 {
            *layers.last_mut().expect("lớp") = Layer::Unique;
        }
        let leaf = if op == 2 { "Cnt" } else { "u64" };
        // kiểu lồng từ trong ra ngoài; mỗi `Wrap` là struct riêng `Si<'a> { f: <phần còn lại> }`
        let mut structs = String::new();
        let mut ty = leaf.to_string();
        let mut wrap_names: Vec<String> = Vec::new();
        for (i, l) in layers.iter().enumerate().rev() {
            ty = match l {
                Layer::Shared => format!("&'a {ty}"),
                Layer::Unique => format!("&!'a {ty}"),
                Layer::Wrap => {
                    let nm = format!("S{i}");
                    structs.push_str(&format!("▢ {nm}<'a> {{ f: {ty} }}\n"));
                    wrap_names.push(nm.clone());
                    format!("{nm}<'a>")
                }
            };
        }
        // kiểu tham số: bỏ `'a` (elision ở vị trí tham số)
        let pty = ty.replace("'a ", "").replace("<'a>", "");
        // biểu thức chỗ: `*` tường minh cho lớp ref; `.f` cho Wrap (auto-deref khi đang đứng trên ref)
        let mut e = String::from("x");
        // `inner` = biểu thức bên trong khi `e` vừa là `(*inner)`: lớp `Wrap` kế tiếp có thể dùng auto-deref `inner.f`
        let mut inner: Option<String> = None;
        for l in &layers {
            match l {
                Layer::Shared | Layer::Unique => {
                    inner = Some(e.clone());
                    e = format!("(*{e})");
                }
                Layer::Wrap => {
                    e = match inner.take() {
                        Some(i) if r.below(2) == 0 => format!("{i}.f"),
                        _ => format!("{e}.f"),
                    };
                }
            }
        }
        // lá cuối cùng sau lớp Wrap cuối là lớp ref (đã ép ở trên) nên `e` kết thúc bằng deref của lá
        let body = match op {
            0 => format!("{e} ← 7u64;"),
            1 => format!("q ≔ &!{e}; *q ← 7u64;"),
            2 => format!("{e}.set(7u64);"),
            // `inner` là chỗ kiểu `&!u64` mà `e` deref
            3 => format!("take({});", inner.as_deref().expect("lá là ref")),
            _ => format!(
                "q: &!u64 ≔ {}; *q ← 7u64;",
                inner.as_deref().expect("lá là ref")
            ),
        };
        let cnt = if op == 2 {
            "▢ Cnt { n: u64 }\n⊐ Cnt { ƒ set(&!self, v: u64) ! ∅ { self.n ← v; } }\n"
        } else if op == 3 {
            "ƒ take(v: &!u64) ! ∅ { *v ← 7u64; }\n"
        } else {
            ""
        };
        let src = format!(
            "{cnt}{structs}ƒ f(x: {pty}) ! ∅ {{ {body} }}\nƒ main() → u64 ! ∅ {{ 0u64 }}\n"
        );
        let want_green = layers.iter().all(|l| *l != Layer::Shared);
        let f = dir.join(format!("c{case}.gt"));
        std::fs::write(&f, &src).expect("ghi");
        let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
            .args(["check", "--json"])
            .arg(&f)
            .output()
            .expect("chạy gritc");
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        let line = text
            .lines()
            .rev()
            .find(|l| l.starts_with('{'))
            .unwrap_or("");
        let v: serde_json::Value = serde_json::from_str(line).expect("JSON");
        let verdict = v["verdict"].as_str().unwrap_or("");
        let codes: Vec<&str> = v["diagnostics"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|d| d["level"].as_str() == Some("error"))
                    .filter_map(|d| d["code"].as_str())
                    .collect()
            })
            .unwrap_or_default();
        if want_green {
            assert_eq!(verdict, "green", "ca {case}: {codes:?}\n{src}");
            green += 1;
        } else {
            assert_eq!(verdict, "red", "ca {case}: {codes:?}\n{src}");
            assert!(
                !codes.is_empty() && codes.iter().all(|c| *c == "E0308"),
                "ca {case}: {codes:?}\n{src}"
            );
            red += 1;
            by_op[op] += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        red >= 120 && green >= 60 && by_op.iter().all(|c| *c >= 15),
        "red {red} green {green} theo thao tác {by_op:?}"
    );
}
