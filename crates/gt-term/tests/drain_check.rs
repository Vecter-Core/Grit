//! ADR-M8-45: bộ soát độc lập của luật rút `Vec`. Mọi thân ghép từ các phép dưới đây được thử: chương trình được NHẬN thì thông dịch MIR phải
//! dừng. Phép chạy không chung giả định nào với luật hay bộ soát.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_mir::interp::{Interp, Outcome};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

const ITEMS: &str = "▢ H<'a> { r: &!'a Vec<'a, u64> }
⊐ <'a> Vec<'a, u64> {
    ƒ pop(&!self) → bool ! ∅ { n ≔ self.len(); ⎇ n == 0usize { false } ⇝ { self.truncate(n - 1usize); true } }
    ƒ put_back(&!self) ! {mem} { n ≔ self.len(); ⎇ n > 0usize { self.truncate(n - 1usize); self.push(1u64); } }
    ƒ move_one(&!self, w: &!Vec<'a, u64>) ! {mem} { n ≔ self.len(); ⎇ n > 0usize { self.truncate(n - 1usize); w.push(1u64); } }
    ƒ maybe(&!self, k: bool) ! ∅ { n ≔ self.len(); ⎇ k ∧ n > 0usize { self.truncate(n - 1usize); } }
}
ƒ full<'a>(ar: &'a Arena) → Vec<'a, u64> ! {mem} { μt ≔ Vec::new(ar); t.push(1u64); t.push(2u64); t }
ƒ refill<'a>(v: &!Vec<'a, u64>) ! {mem} { v.push(1u64); }
ƒ shrink<'a>(v: &!Vec<'a, u64>) ! ∅ { v.pop(); }
";

const OPS: &[&str] = &[
    "v.pop();",
    "v.push(3u64);",
    "v.put_back();",
    "v.maybe(c);",
    "v.pop(); ⊡;",
    "v.move_one(&!*w);",
    "v.move_one(&!u);",
    "refill(&!*v);",
    "shrink(&!*v);",
    "w.push(4u64);",
    "n ≔ v.len(); ⎇ n > 0usize { v.truncate(n - 1usize); }",
    "*v ← full(ar);",
    "r ≔ &!*v; r.push(5u64);",
    "μh ≔ H { r: &!*v }; h.r.push(6u64);",
];

fn program(body: &str) -> String {
    format!(
        "{ITEMS}ƒ f<'a>(ar: &'a Arena, v: &!Vec<'a, u64>, w: &!Vec<'a, u64>, c: bool) ! {{mem}} {{ μu ≔ full(ar); ⟳ v.len() > 0usize {{ {body} }} }}\n\
         ƒ main() ! {{mem}} {{ μar ≔ Arena::new(); μa ≔ full(&ar); μb ≔ full(&ar); f(&ar, &!a, &!b, true); μd ≔ full(&ar); f(&ar, &!d, &!b, false); }}\n"
    )
}

/// `None`: sai kiểu hay bộ kiểm mượn bác.
fn verdict(body: &str) -> Option<(bool, Outcome)> {
    let src = program(body);
    let (t, m) = std::panic::catch_unwind(|| common::mir(&src)).ok()?;
    if !m.report.diagnostics.is_empty() {
        return None;
    }
    let info = build_prog_info(&t, &m);
    let mut prover = CertifiedProver::new(ZoneProver::new(24));
    prover.require_kernel = true;
    let accepted = check_termination(&t, &m, &info, &mut prover)
        .report
        .diagnostics
        .is_empty();
    let out = Interp::new(&m, 20_000).call_key("main::main", Vec::new());
    Some((accepted, out))
}

#[test]
fn every_accepted_drain_loop_terminates_adr_m8_45() {
    let mut steps: Vec<String> = Vec::new();
    for op in OPS {
        steps.push((*op).to_string());
        steps.push(format!("⎇ c {{ {op} }}"));
        steps.push(format!("⎇ c {{ }} ⇝ {{ {op} }}"));
    }
    let mut bodies = steps.clone();
    for a in &steps {
        for b in &steps {
            bodies.push(format!("{a} {b}"));
        }
    }
    let (mut accepted, mut endless) = (0usize, 0usize);
    let mut bad = Vec::new();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for body in &bodies {
        let Some((ok, out)) = verdict(body) else {
            continue;
        };
        let stuck = matches!(out, Outcome::OutOfFuel);
        accepted += usize::from(ok);
        endless += usize::from(stuck);
        if ok && stuck {
            bad.push(body.clone());
        }
    }
    std::panic::set_hook(hook);
    eprintln!("nhận {accepted}, chạy mãi {endless}, tổng {}", bodies.len());
    assert!(
        bad.is_empty(),
        "{} vòng ĐƯỢC NHẬN mà chạy mãi:\n{}",
        bad.len(),
        bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
    // mất phủ
    assert!(
        accepted >= 20 && endless >= 100,
        "nhận {accepted}, chạy mãi {endless}"
    );
}

/// Bộ soát tin năm hàm này không làm `Vec` dài ra.
#[test]
fn prelude_methods_trusted_by_the_drain_checker_never_grow() {
    let src = "ƒ f() → bool ! {mem} { μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(1u64); v.push(2u64); μok ≔ v.len() == 2usize; \
               v.reserve(64usize); ok ← ok ∧ v.len() == 2usize; s ≔ v.as_mut_slice(); s[0usize] ← 9u64; ok ← ok ∧ v.len() == 2usize; \
               t ≔ v.as_slice(); ok ← ok ∧ t.len() == 2usize ∧ v.len() == 2usize; v.truncate(100usize); ok ← ok ∧ v.len() == 2usize; \
               v.truncate(1usize); ok ∧ v.len() == 1usize }\nƒ main() ! ∅ { }\n";
    let (_, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}",
        common::mir_codes(&m)
    );
    let out = Interp::new(&m, 20_000).call_key("main::f", Vec::new());
    assert!(
        matches!(out, Outcome::Value(gt_mir::interp::V::Bool(true))),
        "{out:?}"
    );
}

/// Độ dài hay rỗng lấy qua hàm bọc (luồng khớp mẫu tìm ra khi đọc chéo): main nhận, bộ soát không được bác oan.
#[test]
fn wrappers_around_len_are_read_through() {
    const W: &str = "⊐ <'a> Vec<'a, u64> {
    ƒ count(&self) → usize ! ∅ { self.len() }
    ƒ is_empty(&self) → bool ! ∅ { self.len() == 0usize }
    ƒ p1(&!self) ! ∅ { ⎇ self.is_empty() { ⏎; } self.truncate(self.len() - 1usize); }
    ƒ p2(&!self) ! ∅ { ⎇ ¬self.is_empty() { self.truncate(self.len() - 1usize); } }
    ƒ p3(&!self) ! ∅ { n ≔ self.count(); ⎇ n > 0usize { self.truncate(n - 1usize); } }
}
";
    let accepted = |body: &str| {
        let src = format!(
            "{W}ƒ f<'a>(v: &!Vec<'a, u64>, c: bool) ! ∅ {{ ⟳ v.len() > 0usize {{ {body} }} }}\nƒ main() ! ∅ {{ }}\n"
        );
        let (t, m) = common::mir(&src);
        assert!(
            m.report.diagnostics.is_empty(),
            "{:?}",
            common::mir_codes(&m)
        );
        let info = build_prog_info(&t, &m);
        let mut prover = CertifiedProver::new(ZoneProver::new(24));
        prover.require_kernel = true;
        check_termination(&t, &m, &info, &mut prover)
            .report
            .diagnostics
            .is_empty()
    };
    for body in [
        "n ≔ v.count(); v.truncate(n - 1usize);",
        "v.p1();",
        "v.p2();",
        "v.p3();",
    ] {
        assert!(accepted(body), "PHẢI nhận: {body}");
    }
    for body in [
        "⎇ c { v.p1(); }",
        "μn ≔ v.count(); n ← 9usize; v.truncate(n - 1usize);",
    ] {
        assert!(!accepted(body), "PHẢI bác: {body}");
    }
}

/// Bộ soát đi theo đồ thị gọi: không nhớ kết quả thì một hàm tự gọi vài lần hay một chuỗi hàm gọi nhau nhiều lần làm `check` chạy 8^k.
#[test]
fn the_drain_checker_does_not_explode_on_branching_call_graphs_adr_m8_45() {
    let recursive = format!(
        "⊐ <'a> Vec<'a, u64> {{
    ƒ cnt(&self) → usize ! {{div}} {{ {} self.len() }}
    ƒ p(&!self) ! {{div}} {{ k ≔ self.cnt(); ⎇ k > 0usize {{ self.truncate(k - 1usize); }} }}
}}",
        (0..8).fold(String::new(), |s, i| format!("{s}x{i} ≔ self.cnt(); "))
    );
    let mut wide = "⊐ <'a> Vec<'a, u64> {\n".to_string();
    for i in 0..12 {
        let calls = format!("self.c{}(); ", i + 1).repeat(8);
        wide += &format!("    ƒ c{i}(&!self) ! ∅ {{ {calls} }}\n");
    }
    wide += "    ƒ c12(&!self) ! ∅ { k ≔ self.len(); ⎇ k > 0usize { self.truncate(k - 1usize); } }
    ƒ p(&!self) ! ∅ { self.c0(); }\n}";
    for items in [recursive, wide] {
        let src = format!(
            "{items}\nƒ f<'a>(v: &!Vec<'a, u64>) ! {{div}} {{ ⟳ v.len() > 0usize {{ v.p(); }} }}\nƒ main() ! ∅ {{ }}\n"
        );
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (t, m) = common::mir(&src);
            let info = build_prog_info(&t, &m);
            let mut prover = CertifiedProver::new(ZoneProver::new(24));
            prover.require_kernel = true;
            let n = check_termination(&t, &m, &info, &mut prover)
                .report
                .diagnostics
                .len();
            done.send(n).ok();
        });
        let n = wait.recv_timeout(std::time::Duration::from_secs(60));
        assert_eq!(n, Ok(0), "{items}");
    }
}

/// Đối số của `truncate` là `len − k` trên MỌI đường tới nó, kể cả khi biến được gán nhiều lần.
#[test]
fn a_truncate_argument_assigned_more_than_once_is_followed_adr_m8_45() {
    for helper in [
        "ƒ p(&!self) ! ∅ { μn ≔ self.len(); ⎇ n > 0usize { n ← n - 1usize; self.truncate(n); } }",
        "ƒ p(&!self) ! ∅ { μk ≔ 0usize; n ≔ self.len(); ⎇ n > 0usize { ⎇ n > 2usize { k ← n - 2usize; } ⇝ { k ← n - 1usize; } self.truncate(k); } }",
    ] {
        let src = format!(
            "⊐ <'a> Vec<'a, u64> {{ {helper} }}\nƒ f<'a>(v: &!Vec<'a, u64>) ! ∅ {{ ⟳ v.len() > 0usize {{ v.p(); }} }}\nƒ main() ! ∅ {{ }}\n"
        );
        let (t, m) = common::mir(&src);
        let info = build_prog_info(&t, &m);
        let mut prover = CertifiedProver::new(ZoneProver::new(24));
        prover.require_kernel = true;
        let found = check_termination(&t, &m, &info, &mut prover)
            .report
            .diagnostics;
        assert!(found.is_empty(), "{helper}: {found:?}");
    }
}
