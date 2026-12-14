//! V4-38d (ADR §26.6(2)): oracle vi sai cho đường D1 (`[v; n]` với `v` lớn) và D2 (tham số/trả về/`□` lớn qua quy ước gián tiếp). Bộ sinh ngẫu nhiên (hạt giống cố định)
//! dựng chương trình có 3 mảng `[u8; N]` với `N` ∈ 1 025 … 70 000 (kèm `N = 8` làm ĐỐI CHỨNG: đường cũ, cùng văn bản chương trình). Mô hình độc lập (chỉ 3 ô đóng dấu mỗi mảng +
//! giá trị điền) cho GIÁ TRỊ cuối; thông dịch MIR ở `N` lớn VÀ exe dev/release/release-o2 đều phải bằng mô hình VÀ bằng nhau (vi sai thông dịch ≡ exe); SỐ LẦN XOÁ Secret
//! (`GRITRT_SECRET_REPORT`) của chương trình có Secret NHỎ cùng tham số lớn phải bằng đối chứng `N = 8` (đường cũ đã duyệt).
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
impl Arr {
    /// ô giữa (chỉ số h) — `c[1]`
    fn fill_mid(&self) -> u8 {
        self.c[1]
    }
}

struct Prog {
    src: String,
    value: u64,
    /// số lần mỗi dạng thao tác được sinh (xem `NAMES`)
    stats: [u32; NOPS],
}

const NOPS: usize = 12;
const NAMES: [&str; NOPS] = [
    "gán chỗ→chỗ",
    "ghi ô",
    "[a; 3] rồi ghi một bản sao rồi lấy bản sao",
    "[r[k]; 3] đích chứa nguồn",
    "[[a; 2]; 2] lồng",
    "x ← id(y) (tham số + trả về, kể cả x ← g(x))",
    "x ← stamp(y, c) (callee ghi bản sao tham số)",
    "x ← rev(&y) (trả về, kể cả x ← f(&x))",
    "x ← stamp(stamp(y, c1), c2) (lời gọi lồng)",
    "□ lớn: dùng trực tiếp / ghi bản sao",
    "generic id<T> với T lớn + có điều kiện",
    "tham số lớn + Secret nhỏ move có điều kiện (số lần xoá = đối chứng N=8)",
];

fn program(seed: u64, n: u64) -> Prog {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let (h, l) = (n / 2, n - 1);
    let mut a = [Arr { fill: 0, c: [0; 3] }; 3];
    let kfill = 1 + r.below(200) as u8;
    let mut src = format!(
        "□ K: [u8; {n}] ≔ [{kfill}u8; {n}];\nƒ opq(x: bool) → bool ! ∅ {{ x }}\nƒ id1(a: [u8; {n}]) → [u8; {n}] ! ∅ {{ a }}\nƒ gid<T: Copy>(x: T) → T ! ∅ {{ x }}\nƒ stamp(a: [u8; {n}], c: u8) → [u8; {n}] ! ∅ {{ μb ≔ a; b[{h}] ← c; b }}\nƒ mix(a: [u8; {n}], k: Secret<u64>) → [u8; {n}] ! ∅ {{ a }}\nƒ rev(p: &[u8; {n}]) → [u8; {n}] ! ∅ {{ μb ≔ [0u8; {n}]; b[0] ← p[{l}]; b[{l}] ← p[0]; b[{h}] ← p[{h}]; b }}\nƒ main() → u64 ! ∅ {{\n"
    );
    let mut stats = [0u32; NOPS];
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
    for _ in 0..4 + r.below(10) {
        let (i, j) = (r.below(3) as usize, r.below(3) as usize);
        match r.below(18) {
            0 => {
                src.push_str(&format!("  a{i} ← a{j};\n"));
                a[i] = a[j];
                stats[0] += 1;
            }
            1 => {
                let k = r.below(3) as usize;
                let c = 1 + r.below(200) as u8;
                src.push_str(&format!("  a{i}[{}] ← {c}u8;\n", idx(k)));
                a[i].c[k] = c;
                stats[1] += 1;
            }
            2 | 3 => {
                // 3 bản sao độc lập của a_j; ghi vào bản sao k; lấy bản sao m
                let (k, m, c, kk) = (
                    r.below(3) as usize,
                    r.below(3) as usize,
                    1 + r.below(200) as u8,
                    r.below(3) as usize,
                );
                src.push_str(&format!(
                    "  {{\n    μr ≔ [a{j}; 3usize];\n    r[{k}usize][{}] ← {c}u8;\n    a{i} ← r[{m}usize];\n  }};\n",
                    idx(kk)
                ));
                let mut copies = [a[j]; 3];
                copies[k].c[kk] = c;
                a[i] = copies[m];
                stats[2] += 1;
            }
            4 | 5 => {
                // đích chứa nguồn: r ← [r[k]; 3] rồi lấy phần tử m (= phần tử k cũ)
                let (k, m) = (r.below(3) as usize, r.below(3) as usize);
                src.push_str(&format!(
                    "  {{\n    μr ≔ [a0, a1, a2];\n    r ← [r[{k}usize]; 3usize];\n    a{i} ← r[{m}usize];\n  }};\n"
                ));
                a[i] = a[k];
                stats[3] += 1;
            }
            6 => {
                src.push_str(&format!("  a{i} ← id1(a{j});\n"));
                a[i] = a[j];
                stats[5] += 1;
            }
            7 => {
                let c = 1 + r.below(200) as u8;
                src.push_str(&format!("  a{i} ← stamp(a{j}, {c}u8);\n"));
                let mut t = a[j];
                t.c[1] = c;
                a[i] = t;
                stats[6] += 1;
            }
            8 => {
                // các ô khác của kết quả đều 0 (b khởi tạo bằng 0): mô hình `fill = 0`
                src.push_str(&format!("  a{i} ← rev(&a{j});\n"));
                let p = a[j];
                a[i] = Arr {
                    fill: 0,
                    c: [p.c[2], p.fill_mid(), p.c[0]],
                };
                stats[7] += 1;
            }
            9 | 16 => {
                let (c1, c2) = (1 + r.below(200) as u8, 1 + r.below(200) as u8);
                src.push_str(&format!("  a{i} ← stamp(stamp(a{j}, {c1}u8), {c2}u8);\n"));
                let mut t = a[j];
                t.c[1] = c2;
                a[i] = t;
                stats[8] += 1;
            }
            10 | 11 => {
                if r.below(2) == 0 {
                    let c = 1 + r.below(200) as u8;
                    src.push_str(&format!(
                        "  {{\n    μk ≔ K;\n    k[0] ← {c}u8;\n    a{i} ← k;\n  }};\n"
                    ));
                    a[i] = Arr {
                        fill: kfill,
                        c: [c, kfill, kfill],
                    };
                } else {
                    src.push_str(&format!("  a{i} ← K;\n"));
                    a[i] = Arr {
                        fill: kfill,
                        c: [kfill; 3],
                    };
                }
                stats[9] += 1;
            }
            12 | 13 => {
                let t = r.below(2) == 0;
                let c = 1 + r.below(200) as u8;
                src.push_str(&format!(
                    "  ⎇ opq({t}) {{ a{i} ← gid(a{j}); }} ⇝ {{ a{i}[0] ← {c}u8; }}\n"
                ));
                if t {
                    a[i] = a[j];
                } else {
                    a[i].c[0] = c;
                }
                stats[10] += 1;
            }
            14 | 15 => {
                let t = r.below(2) == 0;
                src.push_str(&format!(
                    "  {{\n    μk ≔ Secret::new(7u64);\n    ⎇ opq({t}) {{ a{i} ← mix(a{j}, k); }} ⇝ {{ }}\n  }};\n"
                ));
                if t {
                    a[i] = a[j];
                }
                stats[11] += 1;
            }
            _ => {
                let (k, m) = (r.below(2) as usize, r.below(2) as usize);
                src.push_str(&format!(
                    "  {{\n    μq ≔ [[a{j}; 2usize]; 2usize];\n    q[{k}usize][{m}usize][0] ← 77u8;\n    a{i} ← q[1usize][1usize];\n  }};\n"
                ));
                // bản sao q[1][1] chỉ bị ghi dấu khi (k, m) = (1, 1)
                let mut t = a[j];
                if (k, m) == (1, 1) {
                    t.c[0] = 77;
                }
                a[i] = t;
                stats[4] += 1;
            }
        }
    }
    // hàm băm có thứ tự trên 5 ô mỗi mảng (0, 1, h, l−1, l)
    let cells = [0, 1, h, l - 1, l];
    let mut acc: u64 = 1;
    src.push_str("  μacc ≔ 1u64;\n");
    for (i, m) in a.iter().enumerate() {
        for (k, ix) in cells.iter().enumerate() {
            src.push_str(&format!("  acc ← acc *% 31u64 +% (a{i}[{ix}] as u64);\n"));
            let v = match k {
                0 => m.c[0],
                2 => m.c[1],
                4 => m.c[2],
                _ => m.fill,
            };
            acc = acc.wrapping_mul(31).wrapping_add(u64::from(v));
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
        let dir = std::env::temp_dir().join(format!("gt-v4-38d-{}", std::process::id()));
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
fn big_calls_and_repeat_match_model_and_interpreter_v4_38d() {
    const SIZES: [u64; 5] = [1025, 3000, 8192, 20000, 70000];
    let (mut accepted, mut total) = (0u32, 0u32);
    let mut tally = [0u32; NOPS];
    for seed in 1..=24u64 {
        total += 1;
        let n = SIZES[(seed % 5) as usize];
        let small = program(seed, 8);
        let Some(base) = run(&small.src, &format!("d{seed}s"), false) else {
            continue;
        };
        // đối chứng N = 8: thông dịch khớp mô hình giá trị (kiểm chính bộ sinh)
        assert_eq!(
            base[0].1,
            Some(small.value),
            "#{seed} N=8: mô hình sai\n{}",
            small.src
        );
        let wipes = base[0].2;
        let big = program(seed, n);
        assert_eq!(big.value, small.value, "#{seed}: mô hình phụ thuộc N");
        let Some(res) = run(&big.src, &format!("d{seed}b"), true) else {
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
                w, wipes,
                "#{seed} N={n} ({backend}): số lần xoá Secret {w} ≠ đối chứng N=8 ({wipes})\n{}",
                big.src
            );
        }
    }
    assert!(
        accepted * 4 >= total * 3,
        "chỉ {accepted}/{total} hạt giống được nhận"
    );
    for (k, name) in NAMES.iter().enumerate() {
        assert!(tally[k] >= 3, "bộ sinh quá ít ca `{name}`: {tally:?}");
    }
}
