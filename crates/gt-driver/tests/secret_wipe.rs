//! A1 Giai đoạn 2 (ADR-P2-03): xoá `Secret` có bảo đảm. Mỗi giá trị `Secret` phải bị xoá (ghi 0 qua `gritrt_secret_wipe`) khi CHẾT (drop glue: hết phạm vi,
//! gán đè) và chỗ nguồn phải bị xoá ngay sau khi nó bị MOVE ra (vd `declassify(self)`), vì move để lại bản sao bit.
//! Oracle: chương trình sinh ngẫu nhiên (khai báo `Secret::new`, `declassify` — có hoặc không điều kiện —, khối lồng) với MÔ HÌNH độc lập tính
//! số lần xoá = số `declassify` thực sự chạy + số Secret còn sống lúc hết phạm vi; so với số đếm của thông dịch VÀ exe LLVM (`GRITRT_SECRET_REPORT=1`)
//! ở hồ sơ dev, release, release-o2 (O2 không được loại bỏ thao tác xoá). Giá trị `main` trả về (tổng các giá trị đã declassify) cũng phải khớp.
#[cfg(feature = "llvm")]
#[path = "support/test_dir.rs"]
mod test_dir;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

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

/// biến Secret trong phạm vi: (tên, giá trị, còn sống lúc chạy, dùng lại được theo luật tĩnh)
struct Gen {
    r: Rng,
    src: String,
    scopes: Vec<Vec<(String, u64, bool, bool)>>,
    n: u32,
    wipes: u64,
    sum: u64,
    stats: [u32; 6],
}

impl Gen {
    fn ind(&self) -> String {
        "  ".repeat(self.scopes.len() + 1)
    }
    fn end_scope(&mut self) {
        for (_, _, alive, _) in self.scopes.pop().unwrap_or_default() {
            if alive {
                self.wipes += 1;
            }
        }
    }
    fn stmt(&mut self, depth: u32) {
        let ind = self.ind();
        let live: Vec<(usize, usize)> = self
            .scopes
            .iter()
            .enumerate()
            .flat_map(|(s, v)| {
                v.iter()
                    .enumerate()
                    .filter(|(_, x)| x.2 && x.3)
                    .map(move |(i, _)| (s, i))
            })
            .collect();
        match self.r.below(8) {
            7 => {
                // B6 §30.6: `Secret<Vec<u64>>` dựng bằng `k` lần push (dung lượng 0 → 4 → 8 → 16): mỗi lần bỏ bộ đệm cũ xoá 1; chết thì xoá bộ đệm (1, nếu đã
                // cấp) rồi ô chứa tay cầm (1); `declassify` chỉ xoá ô nguồn (1).
                let k = self.r.below(13);
                let name = format!("b{}", self.n);
                self.n += 1;
                self.src.push_str(&format!(
                    "{ind}μv{name}: Vec<u64> ≔ Vec::new(&ar);\n{}{ind}{name} ≔ Secret::new(v{name});\n",
                    (0..k)
                        .map(|i| format!("{ind}v{name}.push({i}u64);\n"))
                        .collect::<String>()
                ));
                self.wipes += u64::from(k > 4) + u64::from(k > 8);
                if self.r.below(2) == 0 {
                    self.src.push_str(&format!(
                        "{ind}d{name} ≔ {name}.declassify();\n{ind}acc ← acc +% (d{name}.len() as u64);\n"
                    ));
                    self.sum = self.sum.wrapping_add(k);
                    self.wipes += 1;
                } else if let Some(sc) = self.scopes.last_mut() {
                    if k > 0 {
                        sc.push((format!("{name}.buf"), 0, true, false));
                    }
                    sc.push((name, 0, true, false));
                }
                self.stats[5] += 1;
            }
            6 => {
                // B6 (2026-12-22): `Secret<Owned<u64>>` — chết thì xoá KHỐI HEAP trước khi trả (1) rồi ô chứa con trỏ (1); `declassify` chỉ xoá ô nguồn (1),
                // khối heap đã rời lớp bí mật nên `into_inner` không xoá.
                let v = 1 + self.r.below(1000);
                let name = format!("h{}", self.n);
                self.n += 1;
                self.src.push_str(&format!(
                    "{ind}{name} ≔ Secret::new(Owned::new(&al, {v}u64));\n"
                ));
                if self.r.below(2) == 0 {
                    self.src.push_str(&format!(
                        "{ind}acc ← acc +% Owned::into_inner({name}.declassify());\n"
                    ));
                    self.sum = self.sum.wrapping_add(v);
                    self.wipes += 1;
                } else if let Some(sc) = self.scopes.last_mut() {
                    sc.push((format!("{name}.heap"), 0, true, false));
                    sc.push((name, 0, true, false));
                }
                self.stats[4] += 1;
            }
            5 => {
                // V4-35: `Secret<()>` (cỡ 0, không có byte để xoá): vẫn MỘT lần đếm mỗi điểm xoá đã thực thi — hết phạm vi (còn sống) hoặc `declassify` (move ra)
                let name = format!("z{}", self.n);
                self.n += 1;
                self.src
                    .push_str(&format!("{ind}{name} ≔ Secret::new(());\n"));
                if self.r.below(2) == 0 {
                    self.src
                        .push_str(&format!("{ind}_d{name} ≔ {name}.declassify();\n"));
                    self.wipes += 1;
                    if let Some(sc) = self.scopes.last_mut() {
                        sc.push((name, 0, false, false));
                    }
                } else if let Some(sc) = self.scopes.last_mut() {
                    // còn sống, không dùng lại bằng `declassify` (giá trị cộng vào tổng sẽ là `()`), xoá khi hết phạm vi
                    sc.push((name, 0, true, false));
                }
                self.stats[3] += 1;
            }
            0 | 1 => {
                let v = 1 + self.r.below(1000);
                let name = format!("s{}", self.n);
                self.n += 1;
                self.src
                    .push_str(&format!("{ind}{name} ≔ Secret::new({v}u64);\n"));
                if let Some(sc) = self.scopes.last_mut() {
                    sc.push((name, v, true, true));
                }
            }
            2 if !live.is_empty() => {
                let (s, i) = live[self.r.below(live.len() as u64) as usize];
                let (name, v) = (self.scopes[s][i].0.clone(), self.scopes[s][i].1);
                self.src
                    .push_str(&format!("{ind}acc ← acc +% {name}.declassify();\n"));
                self.sum = self.sum.wrapping_add(v);
                self.wipes += 1;
                self.scopes[s][i].2 = false;
                self.scopes[s][i].3 = false;
                self.stats[0] += 1;
            }
            3 if !live.is_empty() => {
                // declassify CÓ ĐIỀU KIỆN: chạy ⇒ xoá ngay sau move; không chạy ⇒ còn sống, xoá khi hết phạm vi (cờ drop)
                let (s, i) = live[self.r.below(live.len() as u64) as usize];
                let (name, v) = (self.scopes[s][i].0.clone(), self.scopes[s][i].1);
                let c = self.r.below(2) == 0;
                self.src.push_str(&format!(
                    "{ind}⎇ opq({c}) {{ acc ← acc +% {name}.declassify(); }} ⇝ {{ }}\n"
                ));
                if c {
                    self.sum = self.sum.wrapping_add(v);
                    self.wipes += 1;
                    self.scopes[s][i].2 = false;
                }
                self.scopes[s][i].3 = false;
                self.stats[1] += 1;
            }
            _ if depth < 3 => {
                self.src.push_str(&format!("{ind}{{\n"));
                self.scopes.push(Vec::new());
                for _ in 0..1 + self.r.below(4) {
                    self.stmt(depth + 1);
                }
                self.end_scope();
                self.src.push_str(&format!("{ind}}};\n"));
                self.stats[2] += 1;
            }
            _ => {}
        }
    }
}

fn program(seed: u64) -> (String, u64, u64, [u32; 6]) {
    let mut g = Gen {
        r: Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
        src: String::from(
            "ƒ opq(x: bool) → bool ! ∅ { x }\nƒ main() → u64 ! {mem} {\n  μacc ≔ 0u64;\n  al ≔ root_alloc();\n  μar ≔ al.arena();\n  {\n",
        ),
        scopes: vec![Vec::new()],
        n: 0,
        wipes: 0,
        sum: 0,
        stats: [0; 6],
    };
    for _ in 0..3 + g.r.below(8) {
        g.stmt(0);
    }
    g.end_scope();
    g.src.push_str("  };\n  acc\n}\n");
    (g.src, g.sum, g.wipes, g.stats)
}

fn inputs(main: &str) -> Vec<SourceInput> {
    vec![SourceInput {
        name: "main.gt".to_string(),
        text: main.to_string(),
    }]
}

/// (backend, giá trị main, số lần xoá Secret)
fn run(src: &str, tag: &str) -> Vec<(String, Option<u64>, u64)> {
    run_bytes(src, tag)
        .into_iter()
        .map(|(b, v, w, _)| (b, v, w))
        .collect()
}

/// như `run`, kèm số byte đã ghi 0 (chỉ exe báo; thông dịch không có bố cục)
fn run_bytes(src: &str, tag: &str) -> Vec<(String, Option<u64>, u64, Option<u64>)> {
    let mut res = check(&inputs(src), &Options::default()).expect("đầu vào hợp lệ");
    let errs: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| format!("{}: {}", d.code.as_str(), d.message))
        .collect();
    assert!(errs.is_empty(), "{tag}: gritc từ chối: {errs:?}\n{src}");
    #[allow(unused_mut)]
    let mut out = Vec::new();
    #[cfg(feature = "llvm")]
    {
        use gt_driver::pipeline::{attestation, mir_dump};
        let att = {
            let art = res.open_gate().expect("cổng mở");
            attestation(&res, &mir_dump(art))
        };
        let dir = test_dir::TestDir::new("gt-secret-wipe");
        for (pname, prof) in [
            ("dev", gt_codegen_llvm::Opt::Dev),
            ("release", gt_codegen_llvm::Opt::Release),
            ("release-o2", gt_codegen_llvm::Opt::ReleaseO2),
        ] {
            let exe = dir.join(format!("{tag}-{pname}.exe"));
            let result = dir.join(format!("{tag}-{pname}.result"));
            gt_driver::native::build_exe_profile(
                res.open_gate().expect("cổng"),
                &exe,
                true,
                &att,
                prof,
            )
            .unwrap_or_else(|e| panic!("{tag}/{pname}: backend lỗi: {e}\n{src}"));
            let o = std::process::Command::new(&exe)
                .env("GRITRT_SECRET_REPORT", "1")
                .env("GRITRT_RESULT_FILE", &result)
                .output()
                .expect("chạy exe");
            let err = String::from_utf8_lossy(&o.stderr).into_owned();
            assert_eq!(o.status.code(), Some(0), "{tag}/{pname}: {err}\n{src}");
            let wipes = err
                .lines()
                .find_map(|l| l.strip_prefix("gritrt_secret_wipes="))
                .and_then(|n| n.split_whitespace().next()?.parse::<u64>().ok())
                .unwrap_or_else(|| panic!("{tag}/{pname}: exe không báo số lần xoá: {err}"));
            let bytes = err
                .lines()
                .find(|l| l.starts_with("gritrt_secret_wipes="))
                .and_then(|l| l.split_once("bytes=")?.1.trim().parse::<u64>().ok());
            assert!(
                bytes.is_some(),
                "{tag}/{pname}: exe không báo số byte: {err}"
            );
            let val = std::fs::read_to_string(&result)
                .ok()
                .and_then(|v| v.trim().parse().ok());
            let _ = std::fs::remove_file(&exe);
            let _ = std::fs::remove_file(&result);
            out.push((format!("llvm-{pname}"), val, wipes, bytes));
        }
    }
    let art = res.take_gated().expect("cổng mở");
    let (r, stats) = gt_driver::runner::run_main_stats(art, 10_000_000);
    assert_eq!(
        r.end,
        RunEnd::Normal,
        "{tag}: thông dịch {:?}\n{src}",
        r.end
    );
    let val = r.value.as_deref().and_then(|v| {
        v.strip_prefix("Int(")?
            .split(',')
            .next()?
            .trim()
            .parse()
            .ok()
    });
    out.push(("interp".to_string(), val, stats.secret_wipes, None));
    out
}

#[test]
fn every_secret_is_wiped_when_it_dies_and_its_source_after_a_move_on_every_backend_and_profile() {
    let mut tally = [0u32; 6];
    for seed in 1..=32u64 {
        let (src, sum, wipes, st) = program(seed);
        for (k, v) in st.iter().enumerate() {
            tally[k] += v;
        }
        for (backend, got, w) in run(&src, &format!("sw{seed}")) {
            assert_eq!(got, Some(sum), "#{seed} ({backend}): giá trị sai\n{src}");
            assert_eq!(
                w, wipes,
                "#{seed} ({backend}): số lần xoá Secret sai (mô hình {wipes})\n{src}"
            );
        }
    }
    for (k, n) in [
        "declassify",
        "declassify có điều kiện",
        "khối lồng",
        // V4-35: ô cỡ 0 (`Secret::new(())`); mỗi điểm xoá đã thực thi vẫn đếm 1
        "Secret cỡ 0",
        "Secret<Owned>",
        "Secret<Vec>",
    ]
    .iter()
    .enumerate()
    {
        assert!(
            tally[k] >= if k >= 3 { 10 } else { 8 },
            "bộ sinh quá ít ca `{n}`: {tally:?}"
        );
    }
}

#[test]
fn hand_written_secret_lifetimes_wipe_exactly_as_specified() {
    // (thân, tổng declassify, số lần xoá kỳ vọng) — tính tay theo ADR-P2-03
    let cases: [(&str, u64, u64); 5] = [
        ("s ≔ Secret::new(5u64);", 0, 1),
        ("s ≔ Secret::new(5u64); acc ← acc +% s.declassify();", 5, 1),
        (
            "μs ≔ Secret::new(5u64); s ← Secret::new(7u64); acc ← acc +% s.declassify();",
            7,
            // tạm kết quả `new(7)` move sang tạm giữ (1) + drop giá trị cũ (1) + tạm giữ move vào `s` (1) + `declassify` (1) — MIR đã đọc
            4,
        ),
        (
            "a ≔ Secret::new(1u64); b ≔ Secret::new(2u64); { c ≔ Secret::new(3u64); };",
            0,
            3,
        ),
        // qua hàm `keep`: tạm đối số (1) + `k` move vào `_0` (1) + `_0` khi trả về (1) + `s` hết phạm vi (1)
        ("s ≔ keep(Secret::new(1u64));", 0, 4),
    ];
    for (i, (body, sum, wipes)) in cases.iter().enumerate() {
        let src = format!(
            "ƒ keep(k: Secret<u64>) → Secret<u64> ! ∅ {{ k }}\nƒ main() → u64 ! ∅ {{\n  μacc ≔ 0u64;\n  {{\n    {body}\n  }};\n  acc\n}}\n"
        );
        for (backend, got, w) in run(&src, &format!("hand{i}")) {
            assert_eq!(got, Some(*sum), "ca {i} ({backend})\n{src}");
            assert_eq!(w, *wipes, "ca {i} ({backend}): số lần xoá\n{src}");
        }
    }
}

/// V4-35 (Gemini V4, quyết định hợp đồng B6 `docs/PHASE2_ADR_DRAFTS.md` §18.1): đơn vị đếm của kênh bằng chứng xoá `Secret` là MỘT điểm xoá ĐÃ THỰC THI, KỂ CẢ kiểu cỡ 0
/// (`Secret<()>`: không có byte nào để ghi, `bytes` cộng 0). Trước sửa `gt-rt::gritrt_secret_wipe` trả sớm cho `len == 0` TRƯỚC khi đếm ⇒ exe đếm ít hơn thông dịch MIR.
/// Số đếm TÍNH TAY (cùng quy tắc với `hand_written_secret_lifetimes_wipe_exactly_as_specified`, mỗi lần xoá một dòng):
///  - `s ≔ Secret::new(());`: `s` hết phạm vi = 1
///  - `s ≔ Secret::new(()); _u ≔ s.declassify();`: `declassify` move `s` ra, xoá chỗ nguồn = 1 (cờ drop chặn xoá lần hai)
///  - `a ≔ Secret::new(()); b ≔ Secret::new(7u64);`: mẫu của báo cáo (exe từng báo 1, đúng là 2) = 2
///  - `s ≔ keep0(Secret::new(()));`: tạm đối số (1) + `k` move vào `_0` (1) + `_0` khi trả về (1) + `s` hết phạm vi (1) = 4
///  - `s ≔ Secret::new(Secret::new(()));`: tạm trong move vào ngoài (1) + `s` hết phạm vi: glue xoá ô ngoài (1) rồi ô trong (1) = 3 (đối chứng hình `u64` đo bằng exe: `gritrt_secret_wipes=3 bytes=24`)
///  - vòng 3 lần `s ≔ Secret::new(());` = 3 (mỗi lần hết phạm vi thân vòng)
#[test]
fn zero_sized_secret_wipes_count_like_the_interpreter_v4_35() {
    let cases: [(&str, &str, u64); 6] = [
        ("drop", "s ≔ Secret::new(());", 1),
        ("declassify", "s ≔ Secret::new(()); _u ≔ s.declassify();", 1),
        ("with_u64", "a ≔ Secret::new(()); b ≔ Secret::new(7u64);", 2),
        ("through_fn", "s ≔ keep0(Secret::new(()));", 4),
        ("nested", "s ≔ Secret::new(Secret::new(()));", 3),
        (
            "loop3",
            "μi ≔ 0u64; ⟳ i < 3u64 ↓ 3u64 - i { s ≔ Secret::new(()); i ← i + 1u64; }",
            3,
        ),
    ];
    let mut bad = Vec::new();
    for (name, body, wipes) in cases {
        let src = format!(
            "ƒ keep0(k: Secret<()>) → Secret<()> ! ∅ {{ k }}\nƒ main() → u64 ! ∅ {{\n  {body}\n  0u64\n}}\n"
        );
        for (backend, got, w) in run(&src, &format!("zst-{name}")) {
            assert_eq!(got, Some(0), "{name} ({backend})\n{src}");
            if w != wipes {
                bad.push(format!("{name} ({backend}): xoá {w}, kỳ vọng {wipes}"));
            }
        }
    }
    assert!(bad.is_empty(), "số lần xoá lệch kỳ vọng tính tay: {bad:#?}");
}

/// FB-S15a (ADR-P2-13 §13.5): `Option::unwrap(Some)` trên `Option<T>` chứa Secret chép giá trị vào ô tạm rồi XOÁ ô đó (V3-14a, `option_op` của codegen); thông dịch MIR
/// (mô hình tham chiếu của số xoá) từng bỏ lần xoá này ⇒ oracle exe ≡ thông dịch không bắt được codegen bỏ xoá `unwrap`. Mỗi ca: (tên, `main`, số lần xoá kỳ vọng) —
/// số đếm TÍNH TAY, mỗi lần xoá một dòng:
///  - `Some(Secret::new(7))`: tạm `Secret::new` move vào `Some` (R1) ; `o` move vào `unwrap` (R2, Wipe(o) trên cạnh trở về) ; ô tạm `opt.tmp` của `unwrap` (R5, V3-14a) ;
///    `v` hết phạm vi (R4) = 4 (drop `o` ở cuối bị cờ chặn vì `o` đã move)
///  - `None` (`o ≔ none()`): `unwrap` không chạy; lần xoá DUY NHẤT là `Return` của `none()` (R3: `_0 = None` kiểu `Option<Secret<u64>>` bị xoá khi trả về, ADR-P2-03);
///    drop `o` ở biến thể `None` KHÔNG xoá (Glue::Variants) = 1
///  - vòng 3 lần: 3 × 4 = 12 (mỗi lần lặp `unwrap` chạy một lần)
///  - `Option<(u8, Secret<u64>)>`: Wipe(_3) tạm `Secret::new` vào tuple (R1) ; Wipe(_2) tuple tạm vào `Some` (R1) ; Wipe(_1) `o` trên cạnh trở về của `unwrap` (R2) ;
///    `opt.tmp` (R5) ; drop `t` qua Glue::Fields → Glue::Wipe (R4) = 5
///  - `Option<u64>::unwrap` trong module CÓ Secret: `s` hết phạm vi (1); `Option<u64>` KHÔNG chứa Secret ⇒ KHÔNG xoá thêm = 1
#[test]
fn option_unwrap_of_a_secret_payload_wipes_its_temporary_on_every_backend_fb_s15a() {
    let cases: [(&str, &str, u64); 5] = [
        (
            "some_unwrap",
            "ƒ main() → u64 ! ∅ {\n  o ≔ Some(Secret::new(7u64));\n  ⎇ o.is_some() { v ≔ o.unwrap(); }\n  0u64\n}\n",
            4,
        ),
        (
            "none",
            "ƒ none() → Option<Secret<u64>> ! ∅ { None }\nƒ main() → u64 ! ∅ {\n  o ≔ none();\n  ⎇ o.is_some() { v ≔ o.unwrap(); }\n  0u64\n}\n",
            1,
        ),
        (
            "loop3",
            "ƒ main() → u64 ! ∅ {\n  μi ≔ 0u64;\n  ⟳ i < 3u64 ↓ 3u64 - i {\n    o ≔ Some(Secret::new(7u64));\n    ⎇ o.is_some() { v ≔ o.unwrap(); }\n    i ← i + 1u64;\n  }\n  0u64\n}\n",
            12,
        ),
        (
            "tuple_payload",
            "ƒ main() → u64 ! ∅ {\n  o ≔ Some((1u8, Secret::new(9u64)));\n  ⎇ o.is_some() { t ≔ o.unwrap(); }\n  0u64\n}\n",
            5,
        ),
        (
            "plain_option_in_secret_module",
            "ƒ main() → u64 ! ∅ {\n  s ≔ Secret::new(5u64);\n  x ≔ Some(3u64);\n  ⎇ x.is_some() { y ≔ x.unwrap(); }\n  0u64\n}\n",
            1,
        ),
    ];
    let mut bad = Vec::new();
    for (name, src, wipes) in cases {
        for (backend, got, w) in run(src, &format!("optunwrap-{name}")) {
            assert_eq!(got, Some(0), "{name} ({backend})\n{src}");
            if w != wipes {
                bad.push(format!("{name} ({backend}): xoá {w}, kỳ vọng {wipes}"));
            }
        }
    }
    assert!(bad.is_empty(), "số lần xoá lệch kỳ vọng tính tay: {bad:#?}");
}

/// FB-C41 (Gemini G-04, kiểm chéo khác họ): bản sao `Secret` nằm trong khối heap của `Owned::into_inner` và trong hộp heap của `spawn` cũng phải bị xoá.
/// Trước sửa: `into_inner` trả khối cho allocator KHÔNG xoá; bước đệm của `spawn` không xoá hộp (rò tới cuối tiến trình). Mọi backend phải khớp nhau
/// VÀ khớp số lần xoá tính tay (ghi ở từng ca).
#[test]
fn owned_into_inner_and_spawn_wipe_their_heap_copies() {
    // (thân main, tổng, số lần xoá kỳ vọng)
    //  A: `Secret::new(5)` move vào `Owned::new` (tạm nguồn: 1) + `into_inner` xoá khối heap (1) + `s` hết phạm vi (1) = 3
    //  B: `spawn(w, Secret::new(7))`: tạm nguồn sau move (1) + bước đệm xoá hộp sau khi nạp (1) + `w` nhận `k` tham số theo giá trị, chết khi trả về (1) = 3
    let cases: [(&str, &str, u64, u64); 2] = [
        (
            "ƒ main() → u64 ! {mem} {\n  a ≔ root_alloc();\n  {\n    o ≔ Owned::new(&a, Secret::new(5u64));\n    s ≔ Owned::into_inner(o);\n  };\n  0u64\n}\n",
            "",
            0,
            3,
        ),
        (
            "ƒ main() → u64 ! ∅ {\n  spawn(w, Secret::new(7u64));\n  0u64\n}\n",
            "ƒ w(k: Secret<u64>) ! ∅ { }\n",
            0,
            3,
        ),
    ];
    for (i, (main, pre, sum, wipes)) in cases.iter().enumerate() {
        let src = format!("{pre}{main}");
        // `spawn` không có `join` (ngữ nghĩa M8): ở ca có `spawn`, luồng con có thể chưa chạy xong khi `main` thoát ⇒ số lần xoá quan sát được CHẠY ĐUA
        // (đo 2/30 lần ở ca 1). Ca đó chạy lại tối đa 8 lần: KHÔNG lần nào được vượt số kỳ vọng, và ít nhất một lần phải đạt ĐỦ (tắt bản sửa ⇒ không bao giờ đủ).
        let attempts = if main.contains("spawn(") { 8 } else { 1 };
        let mut reached: std::collections::BTreeMap<String, bool> = Default::default();
        for _ in 0..attempts {
            for (backend, got, w) in &run(&src, &format!("heapwipe{i}")) {
                assert_eq!(*got, Some(*sum), "ca {i} ({backend})\n{src}");
                if attempts == 1 {
                    assert_eq!(*w, *wipes, "ca {i} ({backend}): số lần xoá\n{src}");
                } else {
                    assert!(
                        *w <= *wipes,
                        "ca {i} ({backend}): xoá nhiều hơn kỳ vọng\n{src}"
                    );
                }
                *reached.entry(backend.to_string()).or_insert(false) |= *w == *wipes;
            }
            if reached.values().all(|r| *r) {
                break;
            }
        }
        for (backend, ok) in &reached {
            assert!(
                *ok,
                "ca {i} ({backend}): chưa lần nào đạt đủ {wipes} lần xoá\n{src}"
            );
        }
    }
}

/// B6 (2026-12-22, `docs/PHASE2_ADR_DRAFTS.md` §30): `Secret<T>` với `T` giữ `Owned` phải xoá KHỐI HEAP trước khi trả nó. Mỗi khối heap trong Secret đang chết = 1 lần xoá,
/// cộng 1 lần cho chính ô `Secret`; `Owned` ngoài Secret không bị xoá. Số đếm tính tay.
#[test]
fn heap_blocks_inside_a_dying_secret_are_wiped_b6() {
    let cases: [(&str, u64); 8] = [
        ("s ≔ Secret::new(Owned::new(&a, 7u64));", 2),
        ("s ≔ Secret::new(Owned::new(&a, Owned::new(&a, 7u64)));", 3),
        (
            "s ≔ Secret::new((Owned::new(&a, 7u64), 1u8, Owned::new(&a, 8u64)));",
            3,
        ),
        (
            "s ≔ Secret::new([Owned::new(&a, 7u64), Owned::new(&a, 8u64)]);",
            3,
        ),
        ("s ≔ Secret::new(Some(Owned::new(&a, 7u64)));", 2),
        (
            "s ≔ Secret::new(P { k: Owned::new(&a, [1u8, 2u8]), n: 3u64 });",
            2,
        ),
        ("s ≔ Secret::new(1u8); o ≔ Owned::new(&a, 7u64);", 1),
        (
            "s ≔ Secret::new(Owned::new(&a, 7u64)); o ≔ s.declassify();",
            1,
        ),
    ];
    let mut bad = Vec::new();
    for (i, (body, wipes)) in cases.iter().enumerate() {
        let src = format!(
            "▢ P {{ k: Owned<[u8; 2]>, n: u64 }}\nƒ main() → u64 ! {{mem}} {{\n  a ≔ root_alloc();\n  {{ {body} }};\n  0u64\n}}\n"
        );
        for (backend, got, w) in run(&src, &format!("b6-{i}")) {
            assert_eq!(got, Some(0), "ca {i} ({backend})\n{src}");
            if w != *wipes {
                bad.push(format!(
                    "ca {i} ({backend}): xoá {w}, kỳ vọng {wipes}: {body}"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// B6 §30.6: `Text`/`Vec` trong `Secret`: chết thì ghi 0 cả bộ đệm `[ptr, cap)` trong Arena rồi ô chứa tay cầm; mỗi lần nới dung lượng ghi 0 bộ đệm cũ.
/// Số lần và SỐ BYTE tính tay: tay cầm Vec/Text = 32 byte; dung lượng Text `max(16, 2·cap, cần)`, Vec `max(4, 2·cap)`.
#[test]
fn arena_buffers_inside_a_secret_are_wiped_b6() {
    let push5 = "v.push(1u64); v.push(2u64); v.push(3u64); v.push(4u64); v.push(5u64);";
    let cases: [(String, u64, u64); 14] = [
        ("s ≔ Secret::new(Text::new(&ar));".into(), 1, 32),
        (
            "μt ≔ Text::new(&ar); t.push_str(\"mk\"); s ≔ Secret::new(t);".into(),
            2,
            16 + 32,
        ),
        // 16 byte đầy rồi thêm 1: bộ đệm 16 cũ bị xoá, bộ đệm mới 32
        (
            "μt ≔ Text::new(&ar); t.push_str(\"0123456789abcdef\"); t.push_char('x'); s ≔ Secret::new(t);"
                .into(),
            3,
            16 + 32 + 32,
        ),
        // 4 → 8 phần tử u64
        (
            format!("μv: Vec<u64> ≔ Vec::new(&ar); {push5} s ≔ Secret::new(v);"),
            3,
            4 * 8 + 8 * 8 + 32,
        ),
        // truncate không giảm dung lượng: vẫn xoá cả 8 ô
        (
            format!("μv: Vec<u64> ≔ Vec::new(&ar); {push5} v.truncate(0usize); s ≔ Secret::new(v);"),
            3,
            4 * 8 + 8 * 8 + 32,
        ),
        (
            "μv: Vec<u16> ≔ Vec::new(&ar); v.reserve(3usize); v.reserve(2usize); v.reserve(10usize); s ≔ Secret::new(v);"
                .into(),
            3,
            3 * 2 + 10 * 2 + 32,
        ),
        // (Vec, Text) = 64 byte
        (
            "μv: Vec<u8> ≔ Vec::new(&ar); v.push(1u8); μt ≔ Text::new(&ar); t.push_str(\"a\"); s ≔ Secret::new((v, t));"
                .into(),
            3,
            4 + 16 + 64,
        ),
        // Owned<Text>: bộ đệm, khối heap 32, ô con trỏ 8
        (
            "μt ≔ Text::new(&ar); t.push_str(\"a\"); s ≔ Secret::new(Owned::new(&a, t));".into(),
            3,
            16 + 32 + 8,
        ),
        // Option<Text> = 40 byte
        (
            "s ≔ Secret::new(Text::from_utf8(&ar, \"0123456789abcdefg\".as_bytes()));".into(),
            2,
            17 + 40,
        ),
        ("s ≔ Secret::new(Text::from_utf8(&ar, \"\".as_bytes()));".into(), 1, 40),
        // đã ra khỏi lớp bí mật: chỉ xoá ô nguồn
        (
            "μt ≔ Text::new(&ar); t.push_str(\"a\"); s ≔ Secret::new(t); o ≔ s.declassify();".into(),
            1,
            32,
        ),
        // chương trình có dùng Secret: bộ đệm cũ của mọi Vec bị xoá khi nới
        (
            format!("x ≔ Secret::new(1u8); μv: Vec<u64> ≔ Vec::new(&ar); {push5}"),
            2,
            4 * 8 + 1,
        ),
        // gán đè: bộ đệm của giá trị cũ bị xoá trước khi ghi giá trị mới. Move `t2` vào `Secret::new` xong: tạm kết quả (1), glue cũ (2), tạm giữ (1), `s` chết (2)
        (
            "μt ≔ Text::new(&ar); t.push_str(\"a\"); μs ≔ Secret::new(t); μt2 ≔ Text::new(&ar); t2.push_str(\"b\"); s ← Secret::new(t2);"
                .into(),
            6,
            32 + (16 + 32) + 32 + (16 + 32),
        ),
        // phần tử 0 byte: vẫn gọi xoá một lần khi nới (4 → 8) và một lần khi chết, đều 0 byte
        (
            "μv: Vec<()> ≔ Vec::new(&ar); v.push(()); v.push(()); v.push(()); v.push(()); v.push(()); s ≔ Secret::new(v);"
                .into(),
            3,
            32,
        ),
    ];
    let mut bad = Vec::new();
    for (i, (body, wipes, bytes)) in cases.iter().enumerate() {
        let src = format!(
            "ƒ main() → u64 ! {{mem}} {{\n  a ≔ root_alloc();\n  μar ≔ a.arena();\n  {{ {body} }};\n  0u64\n}}\n"
        );
        for (backend, got, w, n) in run_bytes(&src, &format!("b6buf-{i}")) {
            assert_eq!(got, Some(0), "ca {i} ({backend})\n{src}");
            if w != *wipes || n.is_some_and(|n| n != *bytes) {
                bad.push(format!(
                    "ca {i} ({backend}): xoá {w} lần/{n:?} byte, kỳ vọng {wipes}/{bytes}: {body}"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// V3-14c (QĐ-1 2026-12-02): Secret MOVE vào lời gọi PHÂN KỲ (`target: None`) — thông dịch MIR phải xoá chỗ nguồn sau khi đọc đối số, trước khi chuyển
/// điều khiển (như LLVM; số lần xoá hai đường bằng nhau). Tính tay: `sink`: `_used ≔ k` move (1) + `_used` hết phạm vi (1); `main`: `key` move vào lời gọi (1) = 3.
#[test]
fn secret_moved_into_a_divergent_call_is_wiped_in_the_interpreter_v3_14c() {
    let src = "ƒ sink(k: Secret<u32>) → ! ! {div} {\n  { _used ≔ k; };\n  core::abort(\"stop\")\n}\nƒ main() → u32 ! {div} {\n  key ≔ Secret::new(12345u32);\n  sink(key)\n}\n";
    let mut res = check(&inputs(src), &Options::default()).expect("đầu vào hợp lệ");
    assert!(res.verdict.allows_output(), "{:?}", res.report.diagnostics);
    let art = res.take_gated().expect("cổng mở");
    let (r, stats) = gt_driver::runner::run_main_stats(art, 10_000_000);
    assert!(matches!(r.end, RunEnd::Aborted(_)), "{:?}", r.end);
    assert_eq!(
        stats.secret_wipes, 3,
        "số lần xoá (key phải bị xoá khi move vào lời gọi phân kỳ)"
    );
}

/// V4-04 (Gemini V4): `h.t.0(h)` — callee là con trỏ hàm nằm TRONG `h` (chứa `Secret`), `h` MOVE vào lời gọi phân kỳ. Thông dịch MIR phải đọc callee TRƯỚC khi xoá `h`
/// (trước sửa: ICE "đọc _1 chưa gán / đã chết"). Tính tay (khớp IR LLVM: 3 `gritrt_secret_wipe` trong `main`): `Secret::new` move vào tuple (1), tuple move vào `Holder` (1), `h` move vào lời gọi phân kỳ (1); `sink` thoát qua `core::exit`
/// khi `h` còn sống (không drop: giới hạn đã ghi ở FB-V3-14c "Secret CÒN SỐNG tại lời gọi phân kỳ") ⇒ tổng 3; kết thúc `ProgramExit(7)`.
#[test]
fn divergent_call_through_fn_pointer_inside_moved_secret_aggregate_v4_04() {
    let src = "▢ Holder { t: (ƒ(Holder) → ! ! {div}, Secret<u64>) }\nƒ sink(h: Holder) → ! ! {div} { core::exit(7u32) }\nƒ main() → u32 ! {div} {\n  h ≔ Holder { t: (sink, Secret::new(42u64)) };\n  h.t.0(h)\n}\n";
    let mut res = check(&inputs(src), &Options::default()).expect("đầu vào hợp lệ");
    assert!(res.verdict.allows_output(), "{:?}", res.report.diagnostics);
    let art = res.take_gated().expect("cổng mở");
    let (r, stats) = gt_driver::runner::run_main_stats(art, 10_000_000);
    assert!(matches!(r.end, RunEnd::ProgramExit(7)), "{:?}", r.end);
    assert_eq!(stats.secret_wipes, 3, "số lần xoá");
}

/// V3-14c, đột biến `if self.is_secret_place(..)` → `true` (sổ `docs/MUT_V3_14C.jsonl`): chỗ bị move vào lời gọi phân kỳ có kiểu `T` CÓ THỂ chứa Secret
/// (`moved_secret_args` lọc theo kiểu chưa thế) nhưng ở lần chạy này `T = u32` ⇒ KHÔNG được đếm/xoá. Tính tay: `{ _s ≔ Secret::new(5u32); }` hết phạm vi = 1 xoá;
/// `fwd(7u32)` không thêm xoá nào ⇒ 1.
#[test]
fn generic_non_secret_moved_into_a_divergent_call_is_not_counted_v3_14c() {
    let src = "ƒ sink<T>(x: T) → ! ! {div} {\n  core::abort(\"stop\")\n}\nƒ fwd<T>(x: T) → ! ! {div} {\n  sink(x)\n}\nƒ main() → u32 ! {div} {\n  { _s ≔ Secret::new(5u32); };\n  fwd(7u32)\n}\n";
    let mut res = check(&inputs(src), &Options::default()).expect("đầu vào hợp lệ");
    assert!(res.verdict.allows_output(), "{:?}", res.report.diagnostics);
    let art = res.take_gated().expect("cổng mở");
    let (r, stats) = gt_driver::runner::run_main_stats(art, 10_000_000);
    assert!(matches!(r.end, RunEnd::Aborted(_)), "{:?}", r.end);
    assert_eq!(
        stats.secret_wipes, 1,
        "T = u32 không phải Secret: move vào lời gọi phân kỳ không được đếm xoá"
    );
}

/// V3-14a/c tổng quát hoá (QĐ-1 2026-12-02, việc 2): ORACLE CẤU TRÚC trên IR LLVM của MIR→LLVM. Mọi `alloca` kiểu có thể chứa `Secret` mà nhận `store`
/// (trực tiếp hoặc qua `getelementptr`) phải được đưa cho `gritrt_secret_wipe` trên MỌI đường tới `ret`; và chỗ đã nạp làm đối số của lời gọi
/// PHÂN KỲ (khối kế là bẫy `unreachable` loại 5) phải sạch TRƯỚC lời gọi. Là TEST (không phải luật Guard).
/// Nhận diện kiểu từ văn bản IR: chương trình thử chỉ dùng `Secret<u64>` (`{ i64 }`) và `Option<Secret<u64>>` (`{ i64, [1 x i64] }`); KHÔNG dùng `Option<u64>`,
/// struct một trường `u64` hay kiểu khác trùng dạng IR (bảo vệ khỏi dương tính giả).
#[cfg(feature = "llvm")]
mod ir_oracle {
    use std::collections::{BTreeMap, BTreeSet};

    fn is_secret_ty(t: &str) -> bool {
        t.contains("{ i64 }") || t == "{ i64, [1 x i64] }"
    }

    type Cond = (String, Vec<(String, String)>, String);

    #[derive(Default)]
    struct Block {
        insts: Vec<String>,
        /// tất cả nhãn đích (theo thứ tự xuất hiện)
        succ: Vec<String>,
        /// rẽ nhánh theo cờ: (tên giá trị điều kiện, [(giá trị i1 "true"/"false", nhãn)], nhãn mặc định/else)
        cond: Option<Cond>,
        is_ret: bool,
    }

    fn ptr_operand(line: &str) -> Option<String> {
        let i = line.rfind(", ptr %")? + ", ptr %".len();
        let rest = &line[i..];
        let end = rest.find([',', ' ', ')']).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }

    fn first_ptr(line: &str, key: &str) -> Option<String> {
        let i = line.find(key)? + key.len();
        let rest = &line[i..];
        let end = rest.find([',', ' ', ')', ']']).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }

    /// Trạng thái ở đầu khối: tập alloca Secret "bẩn" (đã `store`, chưa xoá) + giá trị ĐÃ BIẾT của cờ drop (alloca `i1` gán hằng) — cờ giúp loại
    /// đường KHÔNG KHẢ THI (xoá có điều kiện theo cờ drop là mẫu hợp lệ của elaborate: move ⇒ cờ = false ⇒ chỗ đã được `Wipe` sau move).
    #[derive(Clone, Default, PartialEq)]
    struct St {
        dirty: BTreeSet<String>,
        flags: BTreeMap<String, String>,
    }

    /// Vi phạm của MỘT hàm IR (văn bản từ `define` tới `}`), dạng "mô tả".
    fn check_fn(text: &str) -> (usize, Vec<String>) {
        let name = text.lines().next().unwrap_or("").to_string();
        let mut allocas: BTreeMap<String, String> = BTreeMap::new();
        let mut root: BTreeMap<String, String> = BTreeMap::new();
        let mut loaded_from: BTreeMap<String, String> = BTreeMap::new();
        // ptr -> ô theo dõi giá trị hằng: alloca `x` hoặc trường `x#K` (getelementptr i32 0, i32 K) — cờ drop `i1` và thẻ enum
        let mut slot: BTreeMap<String, String> = BTreeMap::new();
        let mut loaded_slot: BTreeMap<String, String> = BTreeMap::new();
        let mut blocks: BTreeMap<String, Block> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut switch_cond: Option<(String, String)> = None;
        let mut cases: Vec<(String, String)> = Vec::new();
        for l in text.lines().skip(1) {
            if l == "}" {
                break;
            }
            if !l.starts_with(' ') && l.contains(':') && !l.starts_with(';') {
                cur = l.split(':').next().unwrap_or("").to_string();
                order.push(cur.clone());
                blocks.entry(cur.clone()).or_default();
                continue;
            }
            let t = l.trim();
            if t.is_empty() || t.starts_with(';') {
                continue;
            }
            let b = blocks.entry(cur.clone()).or_default();
            if let Some((c, d)) = switch_cond.clone() {
                // thân `switch` nhiều dòng: `i1 false, label %x` … `]`
                if t.starts_with(']') {
                    b.cond = Some((c, std::mem::take(&mut cases), d));
                    switch_cond = None;
                } else if let (Some(lab), Some(val)) =
                    (first_ptr(t, "label %"), t.split(',').next())
                {
                    b.succ.push(lab.clone());
                    cases.push((val.rsplit(' ').next().unwrap_or("").to_string(), lab));
                }
                continue;
            }
            if let Some((d, rhs)) = t.split_once(" = ") {
                let d = d.trim_start_matches('%').to_string();
                if let Some(a) = rhs.strip_prefix("alloca ") {
                    let ty = a.split(", align").next().unwrap_or(a).to_string();
                    allocas.insert(d.clone(), ty);
                    slot.insert(d.clone(), d.clone());
                    root.insert(d.clone(), d);
                } else if rhs.starts_with("getelementptr") {
                    if let Some(base) = first_ptr(rhs, ", ptr %") {
                        let r = root.get(&base).cloned().unwrap_or(base.clone());
                        // trường cấp 1 của alloca: `, i32 0, i32 K`
                        if base == r
                            && let Some(k) = rhs.rsplit_once(", i32 0, i32 ").map(|x| x.1)
                            && k.chars().all(|c| c.is_ascii_digit())
                        {
                            slot.insert(d.clone(), format!("{r}#{k}"));
                        }
                        root.insert(d, r);
                    }
                } else if rhs.starts_with("load ")
                    && let Some(p) = ptr_operand(rhs)
                {
                    if let Some(sl) = slot.get(&p) {
                        loaded_slot.insert(d.clone(), sl.clone());
                    }
                    loaded_from.insert(d, root.get(&p).cloned().unwrap_or(p));
                }
            }
            if t.starts_with("switch ") {
                // `switch i1 %ld, label %default [`
                let cond = first_ptr(t, "switch i1 %")
                    .or_else(|| first_ptr(t, "switch i64 %"))
                    .unwrap_or_default();
                let def = first_ptr(t, "label %").unwrap_or_default();
                b.succ.push(def.clone());
                if t.ends_with('[') {
                    switch_cond = Some((cond, def));
                }
            } else if t.starts_with("br i1 ") {
                // `br i1 %c, label %a, label %b`
                let cond = first_ptr(t, "br i1 %").unwrap_or_default();
                let mut labs = t
                    .split("label %")
                    .skip(1)
                    .map(|x| x.split([',', ' ']).next().unwrap_or("").to_string());
                let (ta, fb) = (
                    labs.next().unwrap_or_default(),
                    labs.next().unwrap_or_default(),
                );
                b.succ.push(ta.clone());
                b.succ.push(fb.clone());
                b.cond = Some((cond, vec![("true".to_string(), ta)], fb));
            } else if t.starts_with("br ")
                && let Some(x) = first_ptr(t, "label %")
            {
                b.succ.push(x);
            }
            if t.starts_with("ret ") || t == "ret void" {
                b.is_ret = true;
            }
            b.insts.push(t.to_string());
        }
        let secret: BTreeSet<&String> = allocas
            .iter()
            .filter(|(_, t)| is_secret_ty(t))
            .map(|(k, _)| k)
            .collect();
        let trap5 = |n: &str| {
            blocks.get(n).is_some_and(|b| {
                b.insts
                    .first()
                    .is_some_and(|i| i.contains("@gritrt_abort(i32 5)"))
            })
        };
        // nhạy đường theo cờ: mỗi (khối, giá trị cờ đã biết) có tập bẩn riêng (hội trên các đường cùng cờ) — không trộn cờ khác nhau
        type Key = (String, Vec<(String, String)>);
        let key = |n: &str, st: &St| -> Key {
            (
                n.to_string(),
                st.flags
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            )
        };
        let mut input: BTreeMap<Key, BTreeSet<String>> = BTreeMap::new();
        let first = order.first().cloned().unwrap_or_default();
        input.insert(key(&first, &St::default()), BTreeSet::new());
        let mut work: Vec<Key> = vec![key(&first, &St::default())];
        let mut viol: Vec<String> = Vec::new();
        let mut stores_seen: BTreeSet<String> = BTreeSet::new();
        let mut guard = 0;
        while let Some(k) = work.pop() {
            guard += 1;
            assert!(guard < 200_000, "dataflow không hội tụ: {name}");
            let n = k.0.clone();
            let mut st = St {
                dirty: input.get(&k).cloned().unwrap_or_default(),
                flags: k.1.iter().cloned().collect(),
            };
            let b = &blocks[&n];
            let divergent = b.succ.len() == 1 && trap5(&b.succ[0]);
            // giá trị hằng ĐÃ BIẾT của các SSA trong khối (nạp từ ô theo dõi có giá trị biết trước) — để theo dõi sao chép thẻ/cờ qua ô trung gian
            let mut ssa_val: BTreeMap<String, String> = BTreeMap::new();
            for i in &b.insts {
                if let Some((d, rhs)) = i.split_once(" = ")
                    && rhs.starts_with("load ")
                    && let Some(sl) = loaded_slot.get(d.trim_start_matches('%'))
                    && let Some(v) = st.flags.get(sl)
                {
                    ssa_val.insert(d.trim_start_matches('%').to_string(), v.clone());
                }
                if i.starts_with("store ") {
                    if let Some(p) = ptr_operand(i) {
                        let r = root.get(&p).cloned().unwrap_or(p.clone());
                        let sl = slot.get(&p).cloned();
                        // giá trị hằng nguyên/i1 ghi vào ô theo dõi (cờ drop, thẻ enum)
                        if let Some(sl) = &sl {
                            let v = i
                                .split_once(' ')
                                .and_then(|(_, rest)| rest.split_once(' '))
                                .and_then(|(_, rest)| rest.split(',').next())
                                .map(str::trim)
                                .unwrap_or("");
                            let known = v
                                .strip_prefix('%')
                                .and_then(|x| ssa_val.get(x))
                                .map(String::as_str)
                                .or(Some(v).filter(|v| {
                                    *v == "true" || *v == "false" || v.parse::<i64>().is_ok()
                                }));
                            if let Some(kv) = known {
                                st.flags.insert(sl.clone(), kv.to_string());
                            } else {
                                st.flags.remove(sl);
                            }
                        }
                        // ghi THẺ của `Option<Secret>` (trường 0) không đặt dữ liệu Secret
                        let is_tag = sl.as_ref().is_some_and(|x| x.ends_with("#0"))
                            && allocas.get(&r).is_some_and(|t| t == "{ i64, [1 x i64] }");
                        if secret.contains(&r) && !is_tag {
                            st.dirty.insert(r.clone());
                            stores_seen.insert(r);
                        }
                    }
                } else if i.contains("@llvm.memmove.") || i.contains("@llvm.memcpy.") {
                    // chép khối từ một chỗ Secret: đích thành bản sao phải xoá (FB-SEC-2)
                    let at = |k: &str| {
                        first_ptr(i, k).map(|p| root.get(&p).cloned().unwrap_or(p.clone()))
                    };
                    if let (Some(d), Some(s)) = (at("(ptr align 1 %"), at(", ptr align 1 %"))
                        && secret.contains(&d)
                        && secret.contains(&s)
                    {
                        st.dirty.insert(d.clone());
                        stores_seen.insert(d);
                    }
                } else if i.contains("@gritrt_secret_wipe(") {
                    if let Some(p) = first_ptr(i, "@gritrt_secret_wipe(ptr %") {
                        let r = root.get(&p).cloned().unwrap_or(p);
                        st.dirty.remove(&r);
                    }
                } else if divergent && (i.contains("= call ") || i.starts_with("call ")) {
                    // đối số nạp từ chỗ Secret còn bẩn ⇒ bản sao trên khung người gọi tồn tại vĩnh viễn (V3-14c)
                    for (v, from) in &loaded_from {
                        if i.contains(&format!("%{v}")) && st.dirty.contains(from) {
                            viol.push(format!(
                                "{name}: lời gọi PHÂN KỲ nhận bản nạp của `%{from}` chưa được xoá ({i})"
                            ));
                        }
                    }
                }
            }
            if b.is_ret {
                for d in &st.dirty {
                    viol.push(format!(
                        "{name}: `%{d}` có `store` nhưng chưa xoá trên đường tới `ret` (khối `{n}`)"
                    ));
                }
            }
            // đích khả thi: rẽ nhánh theo cờ đã biết chỉ đi một đường
            let known = b.cond.as_ref().and_then(|(c, cs, d)| {
                let sl = loaded_slot.get(c)?;
                let v = st.flags.get(sl)?;
                Some(
                    cs.iter()
                        .find(|(val, _)| val == v)
                        .map_or_else(|| d.clone(), |(_, l)| l.clone()),
                )
            });
            let targets: Vec<String> = match known {
                Some(ref t) => vec![t.clone()],
                None => b.succ.clone(),
            };
            // rẽ nhánh theo THẺ của `Option<Secret>` chưa biết: đường MẶC ĐỊNH (thẻ ≠ biến thể có dữ liệu) không còn dữ liệu Secret ở chỗ đó
            let none_of: Option<(String, String)> = b.cond.as_ref().and_then(|(c, cs, d)| {
                let sl = loaded_slot.get(c)?;
                let x = sl.strip_suffix("#0")?;
                allocas
                    .get(x)
                    .filter(|t| *t == "{ i64, [1 x i64] }")
                    .map(|_| (x.to_string(), d.clone()))
                    .filter(|_| cs.iter().all(|(_, l)| l != d))
            });
            for s in &targets {
                let nk = key(s, &st);
                let fresh = !input.contains_key(&nk);
                let e = input.entry(nk.clone()).or_default();
                let before = e.len();
                let mut edge_dirty = st.dirty.clone();
                if known.is_none()
                    && let Some((x, d)) = &none_of
                    && s == d
                {
                    edge_dirty.remove(x);
                }
                e.extend(edge_dirty);
                if fresh || e.len() != before {
                    work.push(nk);
                }
            }
        }
        viol.sort();
        viol.dedup();
        (stores_seen.len(), viol)
    }

    /// (số alloca Secret có `store` đã xét, vi phạm) cho toàn IR
    pub fn check_ir(ir: &str) -> (usize, Vec<String>) {
        let mut n = 0;
        let mut v = Vec::new();
        let mut rest = ir;
        while let Some(i) = rest.find("\ndefine ") {
            rest = &rest[i + 1..];
            let end = rest.find("\n}\n").map_or(rest.len(), |e| e + 3);
            let (k, vi) = check_fn(&rest[..end]);
            n += k;
            v.extend(vi);
            rest = &rest[end..];
        }
        (n, v)
    }
}

/// Tự kiểm oracle trên IR tổng hợp: thiếu xoá ở MỘT đường, ô tạm `opt.tmp` không xoá (V3-14a), lời gọi phân kỳ (V3-14c) ⇒ phải bị bắt; bản đúng ⇒ sạch.
#[cfg(feature = "llvm")]
#[test]
fn ir_oracle_catches_unwiped_secret_slots_on_synthetic_ir() {
    let good = "\ndefine i32 @f() {\nalloca:\n  %l1 = alloca { i64 }, align 8\n  br label %bb0\n\nbb0:\n  store { i64 } { i64 1 }, ptr %l1, align 4\n  call void @gritrt_secret_wipe(ptr %l1, i64 8), !gt.obl !2\n  ret i32 0\n}\n";
    assert_eq!(ir_oracle::check_ir(good), (1, vec![]));
    // V3-14a: ô tạm Option<Secret> có store, không xoá
    let tmp = "\ndefine i32 @f() {\nalloca:\n  %opt.tmp = alloca { i64, [1 x i64] }, align 8\n  br label %bb0\n\nbb0:\n  store { i64, [1 x i64] } zeroinitializer, ptr %opt.tmp, align 8\n  ret i32 0\n}\n";
    assert_eq!(
        ir_oracle::check_ir(tmp).1.len(),
        1,
        "{:?}",
        ir_oracle::check_ir(tmp)
    );
    // chỉ xoá trên MỘT nhánh
    let one = "\ndefine i32 @f(i1 %c) {\nalloca:\n  %l1 = alloca { i64 }, align 8\n  br label %bb0\n\nbb0:\n  store { i64 } { i64 1 }, ptr %l1, align 4\n  br i1 %c, label %bb1, label %bb2\n\nbb1:\n  call void @gritrt_secret_wipe(ptr %l1, i64 8)\n  br label %bb3\n\nbb2:\n  br label %bb3\n\nbb3:\n  ret i32 0\n}\n";
    assert_eq!(
        ir_oracle::check_ir(one).1.len(),
        1,
        "{:?}",
        ir_oracle::check_ir(one)
    );
    // V3-14c: bản nạp của %l1 làm đối số lời gọi phân kỳ, chưa xoá
    let div = "\ndefine i32 @main() {\nalloca:\n  %l1 = alloca { i64 }, align 8\n  br label %bb0\n\nbb0:\n  store { i64 } { i64 1 }, ptr %l1, align 4\n  %ld = load { i64 }, ptr %l1, align 4\n  %call = call {} @sink({ i64 } %ld)\n  br label %trap.0\n\ntrap.0:\n  call void @gritrt_abort(i32 5) #0\n  unreachable\n}\n";
    let (_, v) = ir_oracle::check_ir(div);
    assert_eq!(v.len(), 1, "{v:?}");
    let div_ok = div.replace(
        "  %call = call {} @sink",
        "  call void @gritrt_secret_wipe(ptr %l1, i64 8)\n  %call = call {} @sink",
    );
    assert_eq!(ir_oracle::check_ir(&div_ok).1, Vec::<String>::new());
}

/// Chạy oracle IR trên MỌI chương trình sinh (`program(seed)`) và một bộ viết tay phủ: move vào hàm, trả về, `Option::unwrap`, `declassify` có điều kiện,
/// drop khi gán đè, move vào lời gọi phân kỳ. Đòi: 0 vi phạm VÀ số alloca Secret có `store` đã xét ≥ ngưỡng (không rỗng-vô-nghĩa).
#[cfg(feature = "llvm")]
#[test]
fn every_secret_alloca_with_a_store_is_wiped_on_every_path_in_mir_to_llvm_ir() {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!("gt-secret-ir-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let ir_of = |tag: &str, src: &str| -> String {
        let f = dir.join(format!("{tag}.gt"));
        let ir = dir.join(format!("{tag}.ll"));
        std::fs::write(&f, src).expect("ghi");
        let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
            .env("GRITC_DUMP_IR", &ir)
            .args(["build", "--backend=llvm", "--profile=dev"])
            .arg(&f)
            .arg("-o")
            .arg(dir.join(format!("{tag}.exe")))
            .output()
            .expect("chạy gritc");
        assert!(
            o.status.success(),
            "{tag}: build lỗi\n{}{}\n{src}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        let t = std::fs::read_to_string(&ir).expect("đọc IR");
        let _ = std::fs::remove_file(dir.join(format!("{tag}.exe")));
        t
    };
    let hand: [(&str, &str); 16] = [
        // FB-SEC-2: giá trị > 1 024 ô chứa Secret lồng vào struct / enum / tuple
        (
            "big_struct",
            "▢ B { s: Secret<u64>, p: [u64; 512], q: [u64; 512] }\n▢ W { b: B }\nƒ main() → u64 ! ∅ {\n  b ≔ B { s: Secret::new(3u64), p: [0u64; 512], q: [0u64; 512] };\n  w ≔ W { b: b };\n  w.b.s.declassify()\n}\n",
        ),
        (
            "big_option",
            "▢ B { s: Secret<u64>, p: [u64; 512], q: [u64; 512] }\nƒ main() → u32 ! ∅ {\n  b ≔ B { s: Secret::new(3u64), p: [0u64; 512], q: [0u64; 512] };\n  o ≔ Some(b);\n  ⎇ o.is_some() { 1u32 } ⇝ { 0u32 }\n}\n",
        ),
        (
            "big_swap",
            "▢ B { s: Secret<u64>, p: [u64; 512], q: [u64; 512] }\nƒ main() → u32 ! ∅ {\n  a ≔ B { s: Secret::new(3u64), p: [0u64; 512], q: [0u64; 512] };\n  b ≔ B { s: Secret::new(4u64), p: [0u64; 512], q: [0u64; 512] };\n  μt ≔ (a, b);\n  t ← (t.1, t.0);\n  0u32\n}\n",
        ),
        (
            "keep",
            "ƒ keep(k: Secret<u64>) → Secret<u64> ! ∅ { k }\nƒ main() → u64 ! ∅ {\n  s ≔ keep(Secret::new(1u64));\n  s.declassify()\n}\n",
        ),
        (
            "eat",
            "ƒ eat(x: Secret<u64>) ! ∅ { }\nƒ main() → u64 ! ∅ {\n  eat(Secret::new(5u64));\n  0u64\n}\n",
        ),
        (
            "unwrap",
            "ƒ main() → u32 ! ∅ {\n  o: Option<Secret<u64>> ≔ Some(Secret::new(987654321u64));\n  ⎇ o.is_some() {\n    _s ≔ o.unwrap();\n    1u32\n  } ⇝ { 0u32 }\n}\n",
        ),
        (
            "overwrite",
            "ƒ main() → u64 ! ∅ {\n  μs ≔ Secret::new(5u64);\n  s ← Secret::new(7u64);\n  s.declassify()\n}\n",
        ),
        (
            "cond",
            "ƒ opq(x: bool) → bool ! ∅ { x }\nƒ main() → u64 ! ∅ {\n  s ≔ Secret::new(5u64);\n  μacc ≔ 0u64;\n  ⎇ opq(true) { acc ← acc +% s.declassify(); } ⇝ { }\n  acc\n}\n",
        ),
        (
            "tuple",
            "ƒ main() → u64 ! ∅ {\n  t ≔ (Secret::new(3u64), 4u64);\n  t.0.declassify() +% t.1\n}\n",
        ),
        (
            "opt_none",
            "ƒ main() → u32 ! ∅ {\n  o: Option<Secret<u64>> ≔ None;\n  ⎇ o.is_some() { 1u32 } ⇝ { 0u32 }\n}\n",
        ),
        (
            "strukt",
            "▢ Box2 { s: Secret<u64>, n: u64 }\nƒ take(b: Box2) → u64 ! ∅ { b.s.declassify() +% b.n }\nƒ main() → u64 ! ∅ {\n  take(Box2 { s: Secret::new(9u64), n: 1u64 })\n}\n",
        ),
        (
            "generic",
            "ƒ eat<T>(x: T) ! ∅ { }\nƒ main() → u32 ! ∅ {\n  eat(Secret::new(5u64));\n  eat(Some(Secret::new(6u64)));\n  0u32\n}\n",
        ),
        (
            "match_opt",
            "ƒ main() → u64 ! ∅ {\n  o: Option<Secret<u64>> ≔ Some(Secret::new(4u64));\n  ⌥ o { Some(s) ↦ s.declassify(), None ↦ 0u64 }\n}\n",
        ),
        (
            "loop",
            "ƒ main() → u64 ! ∅ {\n  μacc ≔ 0u64;\n  ⟳ i in 0u32..3u32 {\n    s ≔ Secret::new(2u64);\n    acc ← acc +% s.declassify();\n  }\n  acc\n}\n",
        ),
        (
            "div_spin",
            "ƒ sink(k: Secret<u64>) → ! ! {div} {\n  { _used ≔ k; };\n  ⟳ { }\n}\nƒ main() → u32 ! {div} {\n  key ≔ Secret::new(12345u64);\n  sink(key)\n}\n",
        ),
        (
            "div_exit",
            "ƒ sink(k: Secret<u64>) → ! ! {div} {\n  { _used ≔ k; };\n  core::exit(0u32)\n}\nƒ main() → u32 ! {div} {\n  key ≔ Secret::new(12345u64);\n  sink(key)\n}\n",
        ),
    ];
    let mut progs: Vec<(String, String)> = hand
        .iter()
        .map(|(t, s)| ((*t).to_string(), (*s).to_string()))
        .collect();
    for seed in 0..40u64 {
        progs.push((format!("gen{seed}"), program(seed).0));
    }
    let (mut stores, mut viol) = (0usize, Vec::new());
    for (tag, src) in &progs {
        let ir = ir_of(tag, src);
        let (n, v) = ir_oracle::check_ir(&ir);
        stores += n;
        viol.extend(v.into_iter().map(|x| format!("[{tag}] {x}")));
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        stores >= 100,
        "oracle gần như rỗng: chỉ xét {stores} alloca Secret có store"
    );
    assert!(
        viol.is_empty(),
        "{} vi phạm (đã xét {stores} alloca):\n{}",
        viol.len(),
        viol.join("\n")
    );
}

// Hàm tổng quát move một `T` ra khỏi chỗ của nó phải xoá chỗ nguồn như bản viết kiểu cụ thể khi `T` là `Secret` (`may_contain_secret` coi tham số kiểu là có thể chứa).
#[test]
fn a_generic_move_out_wipes_its_source_like_the_concrete_one() {
    let program = |decl: &str| {
        format!(
            "▢ W<T> {{ v: T }}\n{decl}\nƒ main() → u64 ! ∅ {{\n  s ≔ open(W {{ v: Secret::new(3u64) }});\n  s.declassify()\n}}\n"
        )
    };
    let generic = run(&program("ƒ open<T>(w: W<T>) → T ! ∅ { w.v }"), "generic");
    let concrete = run(
        &program("ƒ open(w: W<Secret<u64>>) → Secret<u64> ! ∅ { w.v }"),
        "concrete",
    );
    assert_eq!(generic, concrete);
}
