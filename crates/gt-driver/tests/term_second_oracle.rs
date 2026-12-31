//! Oracle thứ hai cho M8 (lệnh coordinator 2026-12-31): vòng mà M8 nhận được hỏi lại bộ chứng từ xếp hạng của `--term=ranking` (gt-invcheck + kernel
//! Farkas, mã độc lập với gt-term). Bộ ấy chỉ biết "chứng nhận được" hoặc "không", nên một vòng không được chứng nhận KHÔNG phải là vòng sai: chương
//! trình đó được chạy thật để tìm vòng treo.
//!
//! Mặc định chỉ chạy vài chục chương trình sinh. Chạy sâu bằng tay:
//! `GRIT_TERM_ORACLE_SEEDS=5000 cargo test -p gt-driver --test term_second_oracle -- --nocapture`.
//! `GRIT_TERM_ORACLE_CORPUS=1` hỏi thêm mọi `tests/pass/*.gt` M8 nhận và in các thân không được chứng nhận để xem từng ca.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;

use gt_mir::BodyKind;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Trần thời gian của oracle cho mỗi thân.
const PER_BODY: Duration = Duration::from_secs(5);
/// Trần thời gian chạy một chương trình sinh (chương trình dừng thì xong trong vài mili giây).
const PER_RUN: Duration = Duration::from_secs(10);

#[derive(Default, Debug)]
struct Tally {
    accepted: usize,
    loops: usize,
    certified: usize,
    timed_out: usize,
    uncertified: Vec<String>,
}

/// M8 nhận cả chương trình ⇒ hỏi oracle từng thân có vòng; `false` khi M8 từ chối hoặc nguồn không dịch được một mình.
fn ask(name: &str, src: &str, tally: &mut Tally) -> bool {
    let (t, m) = common::mir(src);
    if !m.report.diagnostics.is_empty() {
        return false;
    }
    let info = build_prog_info(&t, &m);
    let term = gt_term::check_termination(&t, &m, &info, &mut ZoneProver::new(24));
    if !term.report.diagnostics.is_empty() {
        return false;
    }
    tally.accepted += 1;
    for body in m.bodies.iter().filter(|b| b.kind == BodyKind::Fn) {
        if body.loops.is_empty() {
            continue;
        }
        let (tx, rx) = mpsc::channel();
        let (b, i) = (body.clone(), info.clone());
        // luồng quá hạn bị bỏ lại; nó chết cùng tiến trình test
        std::thread::spawn(move || {
            let heads =
                gt_driver::ranking::proven_heads_with(&b, &i, &gt_invcheck::check_body_term);
            let _ = tx.send(heads);
        });
        tally.loops += body.loops.len();
        let Ok(heads) = rx.recv_timeout(PER_BODY) else {
            tally.timed_out += 1;
            tally
                .uncertified
                .push(format!("{name} {} (quá hạn)", body.key));
            continue;
        };
        let ok = body
            .loops
            .iter()
            .filter(|l| heads.contains_key(&(l.head.index() as u32)))
            .count();
        tally.certified += ok;
        if ok < body.loops.len() {
            tally
                .uncertified
                .push(format!("{name} {} ({ok}/{})", body.key, body.loops.len()));
        }
    }
    true
}

/// Sinh vòng lặp có cờ, vòng `∨`, vòng lồng (hạt chẵn) và vòng trong có cờ (hạt lẻ); hàm được gọi với vài bộ đầu vào nhỏ.
struct Gen(u64);

impl Gen {
    fn pick(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn of<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.pick(xs.len() as u64) as usize]
    }

    fn cond(&mut self) -> String {
        let v = self.of(&["i", "j", "k"]);
        match self.pick(5) {
            0 => format!("{v} < n"),
            1 => format!("{v} < m"),
            2 => format!("{v} <= n"),
            3 => "¬done".into(),
            _ => format!("{v} ≠ n"),
        }
    }

    fn stmt(&mut self, depth: u32) -> String {
        match self.pick(10) {
            0 if depth < 2 => {
                let (c, a, b) = (self.cond(), self.stmt(depth + 1), self.stmt(depth + 1));
                format!("⎇ {c} {{ {a} }} ⇝ {{ {b} }}")
            }
            1 if depth < 2 => {
                let v = self.of(&["i", "j", "k"]);
                let (c, a) = (self.cond(), self.stmt(depth + 1));
                format!("⟳ {v} < n ∧ {c} {{ {a} {v} ← {v} + 1u64; }}")
            }
            2 => format!("done ← {};", self.of(&["true", "false", "true"])),
            3 => "⊡;".into(),
            4 => "⊠;".into(),
            _ => {
                let v = self.of(&["i", "j", "k"]);
                format!("{v} ← {v} + 1u64;")
            }
        }
    }

    /// Vòng trong có cờ riêng `d`, cờ ngoài `done` được gán cả hằng lẫn giá trị không biết, nhiều đường `⊡` (dạng của FB-FLAGEXIT-2).
    fn nested(&mut self) -> String {
        // khung cố định (mất giá trị cờ ở đầu thân, đặt lại ở cuối), phần giữa ngẫu nhiên
        let middle: String = (0..2 + self.pick(2))
            .map(|_| {
                self.of(&[
                    "⎇ m == 77u64 { k ← k + 1u64; ⊡; }",
                    "⎇ m == 88u64 { d ← true; ⊡; }",
                    "⎇ m == 88u64 { d ← true; }",
                    "⎇ d { ⊠; }",
                    "done ← true;",
                    "k ← k + 1u64;",
                ])
            })
            .collect::<Vec<_>>()
            .join(" ");
        let body = format!("done ← j < n; {middle} done ← true;");
        let cond = self.of(&["k < n ∧ ¬d", "¬d ∧ k < n", "k < n"]);
        format!(
            "ƒ f(n: u64, m: u64) → u64 ! ∅ {{ μi ≔ 0u64; μj ≔ 0u64; μk ≔ 0u64; μdone ≔ false; ⟳ i < n ∧ ¬done {{ μd ≔ false; ⟳ {cond} {{ {body} }} i ← i + 1u64; }} i }}\nƒ main() ! ∅ {{ r0 ≔ f(3u64, 0u64); r1 ≔ f(4u64, 2u64); }}\n"
        )
    }

    fn program(seed: u64) -> String {
        let mut g = Gen(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        if seed % 2 == 1 {
            // vài lượt đầu của xorshift còn gần hạt giống
            (0..8).for_each(|_| {
                g.pick(2);
            });
            return g.nested();
        }
        let top = g.of(&["i < n ∨ j < m", "¬done ∧ i < n", "i < n", "j < m ∧ ¬done"]);
        let body: String = (0..1 + g.pick(3))
            .map(|_| g.stmt(0))
            .collect::<Vec<_>>()
            .join(" ");
        let calls: String = [(0, 0), (1, 3), (4, 2), (7, 7), (9, 0)]
            .iter()
            .enumerate()
            .map(|(k, (a, b))| format!("r{k} ≔ f({a}u64, {b}u64); "))
            .collect();
        format!(
            "ƒ f(n: u64, m: u64) → u64 ! ∅ {{ μi ≔ 0u64; μj ≔ 0u64; μk ≔ 0u64; μdone ≔ false; ⟳ {top} {{ {body} }} i }}\nƒ main() ! ∅ {{ {calls}}}\n"
        )
    }
}

/// Chạy bằng interpreter; `true` khi không dừng trong hạn (quá giờ hoặc chạm trần bước).
fn hangs(src: &str, tag: u64) -> bool {
    let file = std::env::temp_dir().join(format!("grit_oracle_{}_{tag}.gt", std::process::id()));
    std::fs::write(&file, src).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["run", "--backend=interpreter"])
        .arg(&file)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let out = loop {
        if child.try_wait().unwrap().is_some() {
            break Some(child.wait_with_output().unwrap());
        }
        if start.elapsed() > PER_RUN {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let _ = std::fs::remove_file(&file);
    let Some(o) = out else { return true };
    match o.status.code() {
        // 71: hết giới hạn bộ chạy
        Some(71) => true,
        // chạy xong, hoặc abort lúc chạy (tràn số…)
        Some(0 | 70) => false,
        // đỏ, ICE hay chết vì tín hiệu: chương trình không chạy, không được coi là "dừng"
        _ => panic!(
            "không chạy được chương trình để xét dừng ({}):\n{}\n{src}",
            o.status,
            String::from_utf8_lossy(&o.stderr)
        ),
    }
}

// Không có test này thì một chương trình bị trình biên dịch từ chối được đếm là "dừng" mà không ai biết.
#[test]
fn a_program_that_does_not_run_is_not_counted_as_stopping() {
    assert!(!hangs("ƒ main() ! ∅ { }\n", u64::MAX));
    assert!(hangs("ƒ main() ! {div} { ⟳ { } }\n", u64::MAX - 1));
    let broken = std::panic::catch_unwind(|| hangs("ƒ main() ! ∅ { x }\n", u64::MAX - 2));
    assert!(broken.is_err());
}

#[test]
fn loops_m8_accepts_are_certified_by_the_ranking_checker_or_really_stop() {
    let seeds: u64 = std::env::var("GRIT_TERM_ORACLE_SEEDS").map_or(150, |s| {
        s.parse().expect("GRIT_TERM_ORACLE_SEEDS là một số")
    });
    let mut tally = Tally::default();
    for seed in 0..seeds {
        let src = Gen::program(seed);
        let before = tally.uncertified.len();
        if ask(&format!("seed {seed}"), &src, &mut tally) && tally.uncertified.len() > before {
            assert!(!hangs(&src, seed), "M8 nhận chương trình treo:\n{src}");
        }
    }
    println!(
        "{seeds} chương trình, M8 nhận {}, {} vòng, oracle chứng nhận {}, quá hạn {}",
        tally.accepted, tally.loops, tally.certified, tally.timed_out
    );
    // sàn: nếu bộ sinh hay oracle hỏng thì test không được xanh trong im lặng
    assert!(tally.accepted > 0 && tally.certified > 0, "{tally:?}");
}

fn gt_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            gt_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "gt") {
            out.push(p);
        }
    }
}

#[test]
fn corpus_loops_the_ranking_checker_cannot_certify_are_listed() {
    if std::env::var_os("GRIT_TERM_ORACLE_CORPUS").is_none() {
        return;
    }
    let mut files = Vec::new();
    gt_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/pass"),
        &mut files,
    );
    files.sort();
    let mut tally = Tally::default();
    let mut skipped = 0;
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        // tệp cần nhiều module hoặc std không dịch được một mình bằng fixture này
        let asked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ask(&name, &src, &mut tally)
        }));
        skipped += usize::from(!matches!(asked, Ok(true)));
    }
    println!(
        "{} tệp, bỏ {skipped}, M8 nhận {}, {} vòng, oracle chứng nhận {}, quá hạn {}",
        files.len(),
        tally.accepted,
        tally.loops,
        tally.certified,
        tally.timed_out
    );
    for u in &tally.uncertified {
        println!("  chưa chứng nhận: {u}");
    }
    assert!(tally.certified > 0, "{tally:?}");
}
