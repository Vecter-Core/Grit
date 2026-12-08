//! G2.5/P1.d — `std::HashMap` với TOÀN BỘ khoá va chạm băm (`Hash::hash` hằng ⇒ mọi khoá cùng một chuỗi dò): mô hình Rust (`BTreeMap`) ≡ exe LLVM trên ≥ 30 chương trình
//! ngẫu nhiên MỖI hàm API (`new`, `insert` kể cả ghi đè, `get`, `contains_key`, `remove`, `len`, `entry_count`/`entry_at`), cả sau nhiều lần xoá/chèn (bia mộ + dựng lại bảng).
//! Thông dịch MIR không mô phỏng Arena ⇒ cột thông dịch không có (cùng quy ước `std2_lib.rs`). Hồ sơ: `GT_PROFILE=dev|release|release-o2`.
//! Kết quả: `HASHMAP_COLLIDE_OUT=<đường dẫn tuyệt đối .jsonl>` ghi nối một dòng.
#![cfg(feature = "llvm")]
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;

use progen::Rng;
use std::collections::BTreeMap;
use std::io::Write;
use std::process::Command;

const STD: &str = include_str!("../../../lib/std/src/std.gt");
const STD_ORD: &str = include_str!("../../../lib/std/src/std_ord.gt");
const STD_ORD_INT: &str = include_str!("../../../lib/std/src/std_ord_int.gt");
const N: u64 = 32;

const DEFS: &str = "ƒ bn(b: bool) → u64 ! ∅ { ⎇ b { 1u64 } ⇝ { 0u64 } }
ƒ ou(o: Option<u64>) → u64 ! ∅ { ⌥ o { Some(v) ↦ v +% 1u64, None ↦ 0u64 } }
▢ Cl { v: u64 }
⊐ Copy for Cl { }
⊐ Ord for Cl {
  ƒ cmp(&self, o: &Cl) → Ordering ! ∅ {
    ⎇ self.v < o.v { Ordering::Less } ⇝ { ⎇ self.v > o.v { Ordering::Greater } ⇝ { Ordering::Equal } }
  }
}
⊐ std::Hash for Cl { ƒ hash(&self) → u64 ! ∅ { 3u64 } }
";

/// băm PHÂN TÁN (không va chạm) cho chế độ `spread`: ép bảng tăng dung lượng nhiều lần
const SPREAD_HASH_OLD: &str = "{ 3u64 }";
const SPREAD_HASH_NEW: &str = "{ self.v *% 11400714819323198485u64 }";

fn fold(acc: u64, v: u64) -> u64 {
    acc.wrapping_mul(31).wrapping_add(v)
}

struct Prog {
    src: String,
    want: u64,
    used: BTreeMap<&'static str, u64>,
}

fn prog(seed: u64, spread: bool) -> Prog {
    prog_x(seed, spread, false)
}

/// `extra`: chèn thêm `m.place(0usize)` (chỉ khi mô hình có ≥ 1 khoá ⇒ `ents` không rỗng) và `m.rebuild(k)` (V4-24: hai hàm công khai phải TOÀN PHẦN và giữ bất biến)
fn prog_x(seed: u64, spread: bool, extra: bool) -> Prog {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let pool = if spread {
        [50u64, 300, 700][r.below(3) as usize]
    } else {
        [6u64, 30, 90][r.below(3) as usize]
    };
    let nops = if spread {
        150 + r.below(350)
    } else {
        40 + r.below(120)
    };
    let mut model: BTreeMap<u64, u64> = BTreeMap::new();
    let mut acc = 0u64;
    let mut used: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut body = String::new();
    let bump = |u: &mut BTreeMap<&'static str, u64>, n: &'static str| *u.entry(n).or_default() += 1;
    for _ in 0..nops {
        if extra && !model.is_empty() && r.chance(12) {
            // một chùm `place(0)` đủ dài để lấp đầy bảng nếu `place` không idempotent
            body += &"  m.place(0usize);\n".repeat(1 + r.below(90) as usize);
            bump(&mut used, "place");
            continue;
        }
        if extra && r.chance(4) {
            let cap = [0u64, 1, 5, 64][r.below(4) as usize];
            body += &format!("  m.rebuild({cap}usize);\n");
            bump(&mut used, "rebuild");
            continue;
        }
        let k = if r.chance(8) {
            [0u64, u64::MAX][r.below(2) as usize]
        } else {
            r.below(pool)
        };
        let w = r.below(100);
        if w < 45 {
            let v = r.next() >> r.below(64);
            body += &format!("  m.insert(Cl {{ v: {k}u64 }}, {v}u64);\n");
            model.insert(k, v);
            bump(&mut used, "insert");
        } else if w < 65 {
            let had = model.remove(&k).is_some();
            body += &format!("  acc ← acc *% 31u64 +% bn(m.remove(&Cl {{ v: {k}u64 }}));\n");
            acc = fold(acc, u64::from(had));
            bump(&mut used, "remove");
        } else if w < 85 {
            body += &format!("  acc ← acc *% 31u64 +% ou(m.get(&Cl {{ v: {k}u64 }}));\n");
            acc = fold(acc, model.get(&k).map_or(0, |v| v.wrapping_add(1)));
            bump(&mut used, "get");
        } else if w < 93 {
            body += &format!("  acc ← acc *% 31u64 +% bn(m.contains_key(&Cl {{ v: {k}u64 }}));\n");
            acc = fold(acc, u64::from(model.contains_key(&k)));
            bump(&mut used, "contains_key");
        } else {
            body += "  acc ← acc *% 31u64 +% (m.len() as u64);\n";
            acc = fold(acc, model.len() as u64);
            bump(&mut used, "len");
        }
    }
    // mỗi chương trình có ĐỦ mọi phép ít nhất một lần
    let k0 = r.below(pool);
    body += &format!("  m.insert(Cl {{ v: {k0}u64 }}, 5u64);\n");
    model.insert(k0, 5);
    body += &format!("  acc ← acc *% 31u64 +% ou(m.get(&Cl {{ v: {k0}u64 }}));\n");
    acc = fold(acc, 6);
    body += &format!("  acc ← acc *% 31u64 +% bn(m.contains_key(&Cl {{ v: {k0}u64 }}));\n");
    acc = fold(acc, 1);
    body += "  acc ← acc *% 31u64 +% (m.len() as u64);\n";
    acc = fold(acc, model.len() as u64);
    body += &format!("  acc ← acc *% 31u64 +% bn(m.remove(&Cl {{ v: {k0}u64 }}));\n");
    model.remove(&k0);
    acc = fold(acc, 1);
    body += &format!("  m.insert(Cl {{ v: {k0}u64 }}, 9u64);\n");
    model.insert(k0, 9);
    for n in ["insert", "get", "contains_key", "len", "remove"] {
        bump(&mut used, n);
    }
    // duyệt mục: tổng (khoá+1)·giá trị không phụ thuộc thứ tự
    body += "  nn ≔ m.entry_count();\n  μi ≔ 0usize;\n  ⟳ i < nn ↓ nn - i {\n    ⌥ m.entry_at(i) { Some(e) ↦ { acc ← acc +% (e.0.v +% 1u64) *% e.1; }, None ↦ { } }\n    i ← i + 1usize;\n  }\n";
    for (k, v) in &model {
        acc = acc.wrapping_add(k.wrapping_add(1).wrapping_mul(*v));
    }
    bump(&mut used, "entry_count/entry_at");
    bump(&mut used, "new");
    Prog {
        src: format!(
            "{defs}ƒ main() → u64 ! {{mem}} {{\n  μar ≔ Arena::new();\n  μm ≔ std::HashMap::new(&ar);\n  μacc ≔ 0u64;\n{body}  acc\n}}\n",
            defs = if spread {
                DEFS.replace(SPREAD_HASH_OLD, SPREAD_HASH_NEW)
            } else {
                DEFS.to_string()
            }
        ),
        want: acc,
        used,
    }
}

fn run(src: &str, profile: &str, seed: u64) -> Result<String, String> {
    let d = std::env::temp_dir().join(format!("gt-hmc-{}-{seed}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục");
    for (n, t) in [
        ("std.gt", STD),
        ("std_ord.gt", STD_ORD),
        ("std_ord_int.gt", STD_ORD_INT),
        ("main.gt", src),
    ] {
        std::fs::write(d.join(n), t).expect("ghi");
    }
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["run", "--json", "--backend=llvm"])
        .arg(format!("--profile={profile}"))
        .arg(&d)
        .output()
        .expect("chạy gritc");
    let _ = std::fs::remove_dir_all(&d);
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or("");
    let v: serde_json::Value = serde_json::from_str(line).map_err(|e| {
        format!(
            "JSON hỏng ({e}): {text}\nstderr: {}",
            String::from_utf8_lossy(&o.stderr)
        )
    })?;
    if v["run"]["aborted"].as_bool().unwrap_or(false) {
        return Err(format!("abort {}", v["run"]["abort_kind"]));
    }
    let val = v["run"]["value"].as_str().unwrap_or("").to_string();
    if val.is_empty() {
        return Err(format!(
            "không có kết quả chạy (gritc đỏ?): {}",
            text.chars().take(600).collect::<String>()
        ));
    }
    Ok(val)
}

#[test]
fn hashmap_with_all_colliding_keys_matches_the_rust_model() {
    let profile = std::env::var("GT_PROFILE").unwrap_or_else(|_| "dev".to_string());
    let mut per_fn: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut bad = Vec::new();
    for seed in 1..=N {
        let p = prog(seed, false);
        for k in p.used.keys() {
            *per_fn.entry(*k).or_default() += 1;
        }
        match run(&p.src, &profile, seed) {
            Ok(got) if got == p.want.to_string() => {}
            Ok(got) => bad.push(format!(
                "#{seed}: exe {got} ≠ mô hình {}\n{}",
                p.want, p.src
            )),
            Err(e) => bad.push(format!("#{seed}: {e}\n{}", p.src)),
        }
    }
    let line = format!(
        "{{\"kind\":\"hashmap_collide\",\"profile\":\"{profile}\",\"programs\":{N},\"mismatch\":{},\"per_fn\":{:?}}}",
        bad.len(),
        per_fn
    );
    eprintln!("{line}");
    if let Ok(path) = std::env::var("HASHMAP_COLLIDE_OUT") {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("mở sổ");
        writeln!(f, "{line}").expect("ghi");
    }
    assert!(
        bad.is_empty(),
        "{} bất đồng:\n{}",
        bad.len(),
        bad.join("\n----\n")
    );
    for f in [
        "new",
        "insert",
        "get",
        "contains_key",
        "remove",
        "len",
        "entry_count/entry_at",
    ] {
        assert!(
            per_fn.get(f).copied().unwrap_or(0) >= 30,
            "hàm {f}: chỉ {:?} chương trình (< 30)",
            per_fn.get(f)
        );
    }
}

/// S4.f (GÓI 4 S2.c): ≥ 100 chuỗi thao tác NGẪU NHIÊN trên băm PHÂN TÁN (không va chạm), 50–700 khoá và 150–500 thao tác ⇒ bảng tăng dung lượng nhiều lần;
/// mô hình Rust (`BTreeMap`) ≡ exe LLVM. Hồ sơ: `GT_PROFILE`. Số chuỗi: `HASHMAP_RANDOM_N` (mặc định 100).
#[test]
fn hashmap_random_operation_chains_with_growth_match_the_rust_model() {
    let profile = std::env::var("GT_PROFILE").unwrap_or_else(|_| "dev".to_string());
    let n: u64 = std::env::var("HASHMAP_RANDOM_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let mut bad = Vec::new();
    for seed in 1..=n {
        let p = prog(1000 + seed, true);
        match run(&p.src, &profile, 1000 + seed) {
            Ok(got) if got == p.want.to_string() => {}
            Ok(got) => bad.push(format!("#{seed}: exe {got} ≠ mô hình {}", p.want)),
            Err(e) => bad.push(format!("#{seed}: {e}")),
        }
    }
    eprintln!(
        "{{\"kind\":\"hashmap_random_chains\",\"profile\":\"{profile}\",\"programs\":{n},\"mismatch\":{}}}",
        bad.len()
    );
    assert!(
        bad.is_empty(),
        "{} bất đồng:\n\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// V4-24 (Gemini V4-24, Opus §19.2): `place` và `rebuild` là hàm CÔNG KHAI nên phải toàn phần và giữ bất biến "mỗi chỉ số `ents` có ≤ 1 ô, bảng còn ô trống".
/// ≥ 40 chương trình ngẫu nhiên × ≥ 100 thao tác xen `place(0)`/`rebuild(k)`; mô hình `BTreeMap` độc lập. Trước sửa: `place` lặp lấp đầy bảng ⇒ `get` mất khoá.
#[test]
fn hashmap_public_place_and_rebuild_are_total_fb_v4_24() {
    let profile = std::env::var("GT_PROFILE").unwrap_or_else(|_| "dev".to_string());
    let mut bad = Vec::new();
    let (mut places, mut rebuilds) = (0u64, 0u64);
    for seed in 1..=40u64 {
        let p = prog_x(5000 + seed, seed % 2 == 0, true);
        places += p.used.get("place").copied().unwrap_or(0);
        rebuilds += p.used.get("rebuild").copied().unwrap_or(0);
        match run(&p.src, &profile, 5000 + seed) {
            Ok(got) if got == p.want.to_string() => {}
            Ok(got) => bad.push(format!("#{seed}: exe {got} ≠ mô hình {}", p.want)),
            Err(e) => bad.push(format!("#{seed}: {e}")),
        }
    }
    assert!(
        bad.is_empty(),
        "{} bất đồng:\n{}",
        bad.len(),
        bad.join("\n")
    );
    assert!(
        places >= 200 && rebuilds >= 60,
        "phủ yếu: place {places}, rebuild {rebuilds}"
    );
}

/// Mẫu Gemini V4-24: bảy lần `place(0)` rồi `insert(2, 20)`; `get(&2)` phải `Some(20)` (nay `None`).
#[test]
fn seven_place_calls_then_insert_keeps_the_key_fb_v4_24() {
    let profile = std::env::var("GT_PROFILE").unwrap_or_else(|_| "dev".to_string());
    let src = format!(
        "{DEFS}ƒ main() → u64 ! {{mem}} {{\n  μar ≔ Arena::new();\n  μm ≔ std::HashMap::new(&ar);\n  m.insert(Cl {{ v: 1u64 }}, 10u64);\n{}  m.insert(Cl {{ v: 2u64 }}, 20u64);\n  ou(m.get(&Cl {{ v: 2u64 }})) *% 100u64 +% (m.len() as u64)\n}}\n",
        "  m.place(0usize);\n".repeat(7)
    );
    assert_eq!(run(&src, &profile, 9001), Ok("2102".to_string()));
}

/// V4-30: `f64_put_exp` với `i64::MIN` không được tràn (độ lớn của số âm); `ci_rest_eq` với `p > len` ⇒ `false`. Cả hai nay abort `overflow` (mã 70).
#[test]
fn public_f64_helpers_are_total_on_extreme_inputs_v4_30() {
    let profile = std::env::var("GT_PROFILE").unwrap_or_else(|_| "dev".to_string());
    // "-9223372036854775808" = 20 byte; tổng byte (có trọng số vị trí) tính ở phía Rust
    let digits = b"-9223372036854775808";
    let mut want = 20u64;
    for (i, c) in digits.iter().enumerate() {
        want = want.wrapping_mul(31).wrapping_add(u64::from(*c) + i as u64);
    }
    let src = "ƒ main() → u64 ! ∅ {
  μb ≔ [0u8; 32];
  n ≔ std::f64_put_exp(&!b, 0usize, -9223372036854775807i64 - 1i64);
  μacc ≔ n as u64;
  μi ≔ 0usize;
  ⟳ i < 20usize ↓ 20usize - i { acc ← acc *% 31u64 +% ((b[i] as u64) +% (i as u64)); i ← i + 1usize; }
  acc
}
";
    assert_eq!(run(src, &profile, 9002), Ok(want.to_string()));
    let src2 = "ƒ main() → u64 ! ∅ {
  s ≔ \"a\".as_bytes();
  ⎇ std::ci_rest_eq(s, 5usize, s) { 1u64 } ⇝ { 0u64 }
}
";
    assert_eq!(run(src2, &profile, 9003), Ok("0".to_string()));
    // vị trí hợp lệ: khớp (hoa/thường), lệch độ dài, `p == len` với `lit` rỗng ⇒ khớp (khoá các nhánh còn lại của `ci_rest_eq`)
    let src3 = "ƒ main() → u64 ! ∅ {
  s ≔ \"aBc\".as_bytes();
  e ≔ \"\".as_bytes();
  μr ≔ 0u64;
  ⎇ std::ci_rest_eq(s, 1usize, \"bc\".as_bytes()) { r ← r + 1u64; } ⇝ { }
  ⎇ std::ci_rest_eq(s, 1usize, \"b\".as_bytes()) { r ← r + 10u64; } ⇝ { }
  ⎇ std::ci_rest_eq(s, 3usize, e) { r ← r + 100u64; } ⇝ { }
  ⎇ std::ci_rest_eq(s, 1usize, \"bd\".as_bytes()) { r ← r + 1000u64; } ⇝ { }
  r
}
";
    assert_eq!(run(src3, &profile, 9004), Ok("101".to_string()));
}
