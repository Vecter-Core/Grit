//! V4-38c (ADR §23.5(7)(c)): oracle vi sai cho đường hạ `llvm.memmove` của aggregate > 1 024 ô. Bộ sinh ngẫu nhiên (hạt giống cố định) dựng chương trình có 3 mảng
//! `[u8; N]` và 2 struct `S { k: Secret<u64>, b: [u8; N] }` với `N` ∈ 1 025 … 70 000 (kèm `N = 8` làm ĐỐI CHỨNG: đường cũ load/store, cùng văn bản chương trình),
//! gồm: gán chỗ→chỗ, ghi từng ô, gán CÓ ĐIỀU KIỆN, hoán vị tuple cục bộ (`p ← (p.1, p.0)`) và QUA `Deref` (`*p ← (p.1, p.0)`), vòng qua payload `Some(..)`,
//! struct có Secret bị move CÓ ĐIỀU KIỆN / gán lại / ghi trường `b`. Mô hình độc lập (chỉ 5 ô mỗi mảng + giá trị điền) cho GIÁ TRỊ cuối;
//! SỐ LẦN XOÁ Secret của đối chứng `N = 8` (thông dịch MIR, đường cũ đã duyệt) là mô hình cho `N` lớn: thông dịch `N` lớn VÀ exe dev/release/release-o2
//! (`GRITRT_SECRET_REPORT`) đều phải khớp CẢ giá trị lẫn số lần xoá (đơn vị đếm không phụ thuộc cỡ).
//! Chương trình bị `check` từ chối (bộ sinh có thể sai luật tĩnh) bị bỏ qua; đòi ≥ 75 % hạt giống được nhận và ngưỡng phủ từng dạng.
#![cfg(feature = "llvm")]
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

/// mô hình một mảng: giá trị điền + ba ô đóng dấu (chỉ số 0, h, l)
#[derive(Clone, Copy)]
struct Arr {
    fill: u8,
    c: [u8; 3],
}

struct Prog {
    src: String,
    value: u64,
    /// số lần mỗi dạng thao tác được sinh: copy, stamp, cond, swap-local, swap-deref, some, secret-move, secret-assign, field-write
    stats: [u32; 9],
}

fn program(seed: u64, n: u64) -> Prog {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let (h, l) = (n / 2, n - 1);
    let mut a = [Arr { fill: 0, c: [0; 3] }; 3];
    // struct Secret: mô hình mảng `b` + còn dùng được để ĐỌC (không bị move / maybe-moved)
    let mut sb = [Arr { fill: 0, c: [0; 3] }; 2];
    let mut s_ok = [true; 2];
    let mut src = format!(
        "▢ S {{ k: Secret<u64>, b: [u8; {n}] }}\nƒ opq(x: bool) → bool ! ∅ {{ x }}\nƒ sw(p: &!([u8; {n}], [u8; {n}])) ! ∅ {{\n  *p ← (p.1, p.0);\n}}\nƒ main() → u64 ! ∅ {{\n"
    );
    let mut stats = [0u32; 9];
    let idx = |k: usize| [0, h, l][k];
    for (i, arr) in a.iter_mut().enumerate() {
        let v = 1 + r.below(200) as u8;
        arr.fill = v;
        arr.c = [v; 3];
        src.push_str(&format!("  μa{i} ≔ [{v}u8; {n}];\n"));
        for k in 0..3 {
            let c = 1 + r.below(200) as u8;
            arr.c[k] = c;
            src.push_str(&format!("  a{i}[{}] ← {c}u8;\n", idx(k)));
        }
    }
    for (i, slot) in sb.iter_mut().enumerate() {
        let j = r.below(3) as usize;
        *slot = a[j];
        src.push_str(&format!(
            "  μs{i} ≔ S {{ k: Secret::new({}u64), b: a{j} }};\n",
            70 + i
        ));
    }
    for _ in 0..4 + r.below(10) {
        let (i, j) = (r.below(3) as usize, r.below(3) as usize);
        match r.below(10) {
            0 | 1 => {
                src.push_str(&format!("  a{i} ← a{j};\n"));
                a[i] = a[j];
                stats[0] += 1;
            }
            2 => {
                let k = r.below(3) as usize;
                let c = 1 + r.below(200) as u8;
                src.push_str(&format!("  a{i}[{}] ← {c}u8;\n", idx(k)));
                a[i].c[k] = c;
                stats[1] += 1;
            }
            3 => {
                let t = r.below(2) == 0;
                let c = 1 + r.below(200) as u8;
                src.push_str(&format!(
                    "  ⎇ opq({t}) {{ a{i} ← a{j}; }} ⇝ {{ a{i}[0] ← {c}u8; }}\n"
                ));
                if t {
                    a[i] = a[j];
                } else {
                    a[i].c[0] = c;
                }
                stats[2] += 1;
            }
            4 => {
                src.push_str(&format!(
                    "  {{\n    μp ≔ (a{i}, a{j});\n    p ← (p.1, p.0);\n    a{i} ← p.0;\n    a{j} ← p.1;\n  }};\n"
                ));
                let (x, y) = (a[i], a[j]);
                a[i] = y;
                a[j] = x;
                stats[3] += 1;
            }
            5 => {
                src.push_str(&format!(
                    "  {{\n    μp ≔ (a{i}, a{j});\n    sw(&!p);\n    a{i} ← p.0;\n    a{j} ← p.1;\n  }};\n"
                ));
                let (x, y) = (a[i], a[j]);
                a[i] = y;
                a[j] = x;
                stats[4] += 1;
            }
            6 => {
                src.push_str(&format!(
                    "  {{\n    o ≔ Some(a{j});\n    a{i} ← ⌥ o {{ Some(t) ↦ t, None ↦ a{i} }};\n  }};\n"
                ));
                a[i] = a[j];
                stats[5] += 1;
            }
            7 => {
                // struct Secret movido (có điều kiện): chỉ khi cả hai đang dùng được; nguồn thành maybe-moved
                let (d, s) = (r.below(2) as usize, r.below(2) as usize);
                if d != s && s_ok[s] {
                    let t = r.below(2) == 0;
                    src.push_str(&format!("  ⎇ opq({t}) {{ s{d} ← s{s}; }} ⇝ {{ }}\n"));
                    if t {
                        sb[d] = sb[s];
                        s_ok[d] = true;
                    }
                    s_ok[s] = false;
                    stats[6] += 1;
                }
            }
            8 => {
                // gán lại struct Secret (drop giá trị cũ nếu còn sống) từ một mảng
                let d = r.below(2) as usize;
                src.push_str(&format!(
                    "  s{d} ← S {{ k: Secret::new({}u64), b: a{j} }};\n",
                    90 + d
                ));
                sb[d] = a[j];
                s_ok[d] = true;
                stats[7] += 1;
            }
            _ => {
                // ghi trường `b` của struct Secret (chỗ→chỗ vào trường) rồi đọc ngược ra mảng
                let d = r.below(2) as usize;
                if s_ok[d] {
                    src.push_str(&format!("  s{d}.b ← a{j};\n  a{i} ← s{d}.b;\n"));
                    sb[d] = a[j];
                    a[i] = a[j];
                    stats[8] += 1;
                }
            }
        }
    }
    // hàm băm có thứ tự trên 5 ô mỗi mảng (0, 1, h, l−1, l) của mọi mảng và của `s{i}.b` còn dùng được
    let cells = [0, 1, h, l - 1, l];
    let mut acc: u64 = 1;
    src.push_str("  μacc ≔ 1u64;\n");
    let mut read = |src: &mut String, name: &str, m: &Arr| {
        for (k, ix) in cells.iter().enumerate() {
            src.push_str(&format!("  acc ← acc *% 31u64 +% ({name}[{ix}] as u64);\n"));
            let v = match k {
                0 => m.c[0],
                2 => m.c[1],
                4 => m.c[2],
                _ => m.fill,
            };
            acc = acc.wrapping_mul(31).wrapping_add(u64::from(v));
        }
    };
    for (i, m) in a.iter().enumerate() {
        read(&mut src, &format!("a{i}"), m);
    }
    for i in 0..2 {
        if s_ok[i] {
            read(&mut src, &format!("s{i}.b"), &sb[i]);
        }
    }
    src.push_str("  acc\n}\n");
    Prog {
        src,
        value: acc,
        stats,
    }
}

fn inputs(main: &str) -> Vec<SourceInput> {
    vec![SourceInput {
        name: "main.gt".to_string(),
        text: main.to_string(),
    }]
}

/// (backend, giá trị main, số lần xoá Secret); `None` nếu `check` từ chối. `exes` = có dựng/chạy exe LLVM 3 hồ sơ không.
fn run(src: &str, tag: &str, exes: bool) -> Option<Vec<(String, Option<u64>, u64)>> {
    let mut res = check(&inputs(src), &Options::default()).expect("đầu vào hợp lệ");
    let errs: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| format!("{}: {}", d.code.as_str(), d.message))
        .collect();
    if !errs.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    if exes {
        use gt_driver::pipeline::{attestation, mir_dump};
        let att = {
            let art = res.open_gate().expect("cổng mở");
            attestation(&res, &mir_dump(art))
        };
        let dir = std::env::temp_dir().join(format!("gt-v4-38c-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tạo thư mục");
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
            let val = std::fs::read_to_string(&result)
                .ok()
                .and_then(|v| v.trim().parse().ok());
            let _ = std::fs::remove_file(&exe);
            let _ = std::fs::remove_file(&result);
            out.push((format!("llvm-{pname}"), val, wipes));
        }
    }
    let art = res.take_gated().expect("cổng mở");
    let (r, stats) = gt_driver::runner::run_main_stats(art, 50_000_000);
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
    out.push(("interp".to_string(), val, stats.secret_wipes));
    Some(out)
}

#[test]
fn big_aggregate_copies_match_model_interpreter_and_secret_wipe_counts_v4_38c() {
    const SIZES: [u64; 5] = [1025, 3000, 8192, 20000, 70000];
    let (mut accepted, mut total) = (0u32, 0u32);
    let mut tally = [0u32; 9];
    for seed in 1..=16u64 {
        total += 1;
        let n = SIZES[(seed % 5) as usize];
        let small = program(seed, 8);
        let Some(base) = run(&small.src, &format!("c{seed}s"), false) else {
            continue;
        };
        // đối chứng N = 8: thông dịch khớp mô hình giá trị (kiểm chính bộ sinh) và cho số lần xoá chuẩn
        let (_, v8, wipes) = &base[0];
        assert_eq!(
            *v8,
            Some(small.value),
            "#{seed} N=8: mô hình sai\n{}",
            small.src
        );
        let big = program(seed, n);
        assert_eq!(big.value, small.value, "#{seed}: mô hình phụ thuộc N");
        let Some(res) = run(&big.src, &format!("c{seed}b"), true) else {
            panic!(
                "#{seed}: N={n} bị check từ chối nhưng N=8 được nhận\n{}",
                big.src
            );
        };
        accepted += 1;
        for (k, v) in big.stats.iter().enumerate() {
            tally[k] += v;
        }
        for (backend, got, w) in res {
            assert_eq!(
                got,
                Some(big.value),
                "#{seed} N={n} ({backend}): giá trị sai\n{}",
                big.src
            );
            assert_eq!(
                w, *wipes,
                "#{seed} N={n} ({backend}): số lần xoá Secret {w} ≠ đối chứng N=8 ({wipes})\n{}",
                big.src
            );
        }
    }
    assert!(
        accepted * 4 >= total * 3,
        "chỉ {accepted}/{total} hạt giống được nhận"
    );
    for (k, name) in [
        "gán chỗ→chỗ",
        "ghi ô",
        "gán có điều kiện",
        "hoán vị tuple cục bộ",
        "hoán vị qua Deref",
        "vòng Some(..)",
        "move struct Secret có điều kiện",
        "gán lại struct Secret",
        "ghi trường b",
    ]
    .iter()
    .enumerate()
    {
        assert!(tally[k] >= 3, "bộ sinh quá ít ca `{name}`: {tally:?}");
    }
}
