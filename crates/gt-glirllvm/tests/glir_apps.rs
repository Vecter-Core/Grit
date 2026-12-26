//! ADR-P2-13 S6 (bước 6 của §5): bộ khung `apps/` + `examples/` — mỗi dự án (10: 3 ứng dụng + 7 ví dụ) được nạp bằng `rig::project::load(..).sources(..)`
//! (CÙNG nguồn mà `rig build` đưa cho trình biên dịch), qua cổng, rồi hạ hai đường (MIR→LLVM trực tiếp, MIR→GLIR→LLVM) và chạy ≥ 3 ca VIẾT TAY trong hộp cát
//! (argv, stdin, tệp có sẵn). Mỗi ca đòi BA đường `Obs` ≡ (exe trực tiếp là tham chiếu; exe qua GLIR; thông dịch GLIR với bộ cố định cùng ca). Thông dịch MIR
//! không có I/O (§1.3) nên không phải đường thứ tư ở đây. Bảng in (`--nocapture`): dự án × {hạ được? lý do gốc đầu tiên; số ca ≡}. Ngưỡng số dự án hạ được và
//! số dự án mà MỌI ca ≡ CHỈ-ĐƯỢC-TĂNG; MỌI lệch là lỗi (⇒ FB), không bao giờ được nới. Nhiên liệu thông dịch GLIR do `support::glir_obs` đặt (hết ⇒ Unmodeled, ĐẾM và
//! không phải khớp — ngưỡng 0).
#[path = "../../gt-driver/tests/support/test_dir.rs"]
mod test_dir;
use test_dir::TestDir;

mod support;
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use support::{
    Built, MAIN_UNLOWERED, UNMODELED, build_both, glir_obs, obs_eq, run_obs, sandbox_with,
};

/// Một ca viết tay: đối số (không kể `argv[0]` = "prog"), stdin, tệp có sẵn trong `root`.
struct Case {
    name: &'static str,
    args: &'static [&'static str],
    stdin: &'static [u8],
    files: &'static [(&'static str, &'static [u8])],
}

const fn case(
    name: &'static str,
    args: &'static [&'static str],
    files: &'static [(&'static str, &'static [u8])],
) -> Case {
    Case {
        name,
        args,
        stdin: b"",
        files,
    }
}

/// (đường dẫn dự án tính từ gốc kho, các ca)
const PROJECTS: &[(&str, &[Case])] = &[
    (
        "apps/mdhtml",
        &[
            case("title", &["m"], &[("m", b"# **a**\n")]),
            case("nested", &["m"], &[("m", b"- a\n  - b")]),
            case("unclosed", &["m"], &[("m", b"```\nx")]),
        ],
    ),
    (
        "apps/sheet",
        &[
            case("formula", &["s"], &[("s", b"A1=B1+2\nB1=3")]),
            case("cycle", &["s"], &[("s", b"A1=A1")]),
            case("invalid", &["s"], &[("s", b"A0=4")]),
        ],
    ),
    (
        "apps/huff",
        &[
            case("compress", &["c", "x", "y"], &[("x", b"ababa")]),
            case("empty", &["c", "x", "y"], &[("x", b"")]),
            case("cut", &["d", "x", "y"], &[("x", b"x")]),
        ],
    ),
    (
        "apps/gvm",
        &[
            case("fold", &["x"], &[("x", b"push 1\npop\njmp end\nret\nend:")]),
            case(
                "call",
                &["x", "--raw"],
                &[("x", b"call f\nprint\njmp e\nf:\npush 4\nret\ne:")],
            ),
            case("zero", &["x"], &[("x", b"push 2\npush 0\ndiv")]),
        ],
    ),
    (
        "apps/glex",
        &[
            case("alias", &["x"], &[("x", br"n f")]),
            case("edition", &["x", "2"], &[("x", b"? |")]),
            case("comment", &["x"], &[("x", b"/* /* */ */")]),
        ],
    ),
    (
        "apps/gexpr",
        &[
            case("mul", &["x"], &[("x", b"a+b*c")]),
            case("call", &["x"], &[("x", b"f(x)[i]")]),
            case("group", &["x"], &[("x", b"-(a+b)")]),
        ],
    ),
    (
        "apps/graphq",
        &[
            case("dist", &["g", "dist"], &[("g", b"3 0 1 2")]),
            case("mst", &["g", "mst"], &[("g", b"2 1 0 3")]),
            case("scc", &["g", "scc"], &[("g", b"2 0 1 1 1 0 2")]),
            case("cycle", &["g", "topo"], &[("g", b"1 0 0 1")]),
        ],
    ),
    (
        "apps/tomlq",
        &[
            case("normal", &["t"], &[("t", b"x=true # ok")]),
            case("path", &["t", "a.b[1]"], &[("t", b"[a]\nb=[1,2]")]),
            case("syntax", &["t"], &[("t", b"x=]")]),
        ],
    ),
    (
        "apps/minisql",
        &[
            case("filter", &["f", "SELECT n WHERE n>1"], &[("f", b"n\n2")]),
            case("sum", &["f", "SELECT SUM(n)"], &[("f", b"n\n2\n3")]),
            case("unknown", &["f", "SELECT x"], &[("f", b"n\n2")]),
        ],
    ),
    (
        "apps/todo",
        &[
            case("list_khong_co_tep", &["t.txt", "list"], &[]),
            case(
                "list_co_tep",
                &["t.txt", "list"],
                &[("t.txt", b"[ ] mua sua\n[x] hoc grit\n")],
            ),
            case("add_vao_tep_moi", &["t.txt", "add", "viec moi"], &[]),
            case("thieu_doi_so", &["t.txt"], &[]),
        ],
    ),
    (
        "apps/csv2json",
        &[
            case("hai_dong", &["d.csv"], &[("d.csv", b"a,b\n1,2\n3,4\n")]),
            case("tep_rong", &["d.csv"], &[("d.csv", b"")]),
            case(
                "co_ngoac_kep",
                &["d.csv"],
                &[("d.csv", b"ten,ghi chu\n\"A, B\",\"x\"\"y\"\n")],
            ),
            case("khong_co_tep", &["khong_co.csv"], &[]),
        ],
    ),
    (
        "apps/difflite",
        &[
            case(
                "giong_nhau",
                &["a.txt", "b.txt"],
                &[("a.txt", b"x\ny\n"), ("b.txt", b"x\ny\n")],
            ),
            case(
                "khac_mot_dong",
                &["a.txt", "b.txt"],
                &[("a.txt", b"x\ny\nz\n"), ("b.txt", b"x\nq\nz\n")],
            ),
            case(
                "them_dong",
                &["a.txt", "b.txt"],
                &[("a.txt", b""), ("b.txt", b"moi\n")],
            ),
            case(
                "thieu_tep",
                &["a.txt", "khong_co.txt"],
                &[("a.txt", b"x\n")],
            ),
        ],
    ),
    (
        "examples/json",
        &[
            case(
                "hop_le",
                &["d.json"],
                &[("d.json", b"{\"a\":[1,2,true,null],\"b\":\"x\"}")],
            ),
            case("hong", &["d.json"], &[("d.json", b"{\"a\":")]),
            case("rong", &["d.json"], &[("d.json", b"")]),
            case("khong_co_tep", &["khong_co.json"], &[]),
        ],
    ),
    (
        "examples/rpn",
        &[
            case("cong", &["3 4 +"], &[]),
            case("chia_khong", &["1 0 /"], &[]),
            case("rong", &[""], &[]),
            case("thieu_doi_so", &[], &[]),
        ],
    ),
    (
        "examples/sha256",
        &[
            case("abc", &["d.bin"], &[("d.bin", b"abc")]),
            case("rong", &["d.bin"], &[("d.bin", b"")]),
            case(
                "dai_hon_mot_khoi",
                &["d.bin"],
                &[(
                    "d.bin",
                    b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                )],
            ),
            case("khong_co_tep", &["khong_co.bin"], &[]),
        ],
    ),
    (
        "examples/sortlines",
        &[
            case("ba_dong", &["d.txt"], &[("d.txt", b"b\na\nc\n")]),
            case("khong_xuong_dong_cuoi", &["d.txt"], &[("d.txt", b"z\ny")]),
            case("rong", &["d.txt"], &[("d.txt", b"")]),
            case("khong_co_tep", &["khong_co.txt"], &[]),
        ],
    ),
    (
        "examples/stats",
        &[
            case("ba_so", &["d.txt"], &[("d.txt", b"1\n2\n3\n")]),
            case("khong_phai_so", &["d.txt"], &[("d.txt", b"x\n")]),
            case("rong", &["d.txt"], &[("d.txt", b"")]),
            case("khong_co_tep", &["khong_co.txt"], &[]),
        ],
    ),
    (
        "examples/wc",
        &[
            case(
                "hai_dong",
                &["d.txt"],
                &[("d.txt", b"hello world\nxin chao\n")],
            ),
            case("rong", &["d.txt"], &[("d.txt", b"")]),
            case(
                "utf8",
                &["d.txt"],
                &[("d.txt", "Nguyễn 日本語\n".as_bytes())],
            ),
            case("khong_co_tep", &["khong_co.txt"], &[]),
        ],
    ),
    (
        "examples/wordfreq",
        &[
            case("lap_tu", &["d.txt"], &[("d.txt", b"a b a\nc a b\n")]),
            case("hoa_thuong", &["d.txt"], &[("d.txt", b"A a\n")]),
            case("rong", &["d.txt"], &[("d.txt", b"")]),
            case("khong_co_tep", &["khong_co.txt"], &[]),
        ],
    ),
];

/// Nạp trực tiếp dự án trong kho theo đường dẫn khai trong rig.toml.
fn load_project(repo: &std::path::Path, proj: &str) -> rig::project::Project {
    rig::project::load(&repo.join(proj)).unwrap_or_else(|e| panic!("{proj}: {e}"))
}

/// số dự án hạ được qua GLIR — CHỈ-ĐƯỢC-TĂNG (đo 2026-12-03: 7/10; 3 dự án còn lại: `todo` "BinaryOp trên kiểu không nguyên", `json` "Call tới hàm ngoài tập con: main::value", `sha256` "Repeat lớn")
// S16 (ADR-P2-13 §13.2, 2026-12-04): `examples/sha256` hạ được (vòng `Repeat` n = 128) ⇒ 8/10, ca ≡ 32/32; còn `todo` và `json`
// S17 (ADR-P2-13 §13.2, 2026-12-04): `apps/todo` hạ được (`&str ==` qua `gritrt_bytes_eq`) ⇒ 9/10, ca ≡ 36/36; còn `json`
// S18 (ADR-P2-13 §13.2, 2026-12-04): `examples/json` hạ được (kiểu đệ quy qua `Ref`: `in_sub` điểm bất động lớn nhất) ⇒ 10/10, ca ≡ 40/40
const LOWERABLE_MIN: usize = 10;
/// số dự án mà MỌI ca ba đường ≡ — CHỈ-ĐƯỢC-TĂNG (đo 2026-12-03: 7/10, 28/28 ca)
const ALL_EQUAL_MIN: usize = 10;

#[test]
fn apps_and_examples_behave_the_same_through_glir_and_directly() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = TestDir::new("gt-glirllvm-apps");
    let mut rows: Vec<String> = Vec::new();
    let (mut lowerable, mut all_equal, mut cases_equal, mut cases_total) =
        (0usize, 0usize, 0usize, 0usize);
    let mut bad: Vec<String> = Vec::new();
    let mut unmodeled: Vec<String> = Vec::new();
    for (k, (proj, cases)) in PROJECTS.iter().enumerate() {
        assert!(cases.len() >= 3, "{proj}: cần ≥ 3 ca");
        let project = load_project(&repo, proj);
        let inputs: Vec<SourceInput> = project
            .sources(false)
            .into_iter()
            .map(|(name, text)| SourceInput { name, text })
            .collect();
        let Ok(res) = check(
            &inputs,
            &Options {
                edition: project.root().edition,
                ..Options::default()
            },
        ) else {
            rows.push(format!("{proj:22} check lỗi"));
            continue;
        };
        let Some(art) = res.open_gate() else {
            rows.push(format!("{proj:22} cổng đóng"));
            continue;
        };
        let stem = format!("a{k}");
        let both = match build_both(&res, art, &dir, &stem) {
            Built::Ok(b) => b,
            Built::Skip(why) => {
                let root = why.strip_prefix(MAIN_UNLOWERED).unwrap_or(&why);
                rows.push(format!("{proj:22} KHÔNG hạ được: {root}"));
                continue;
            }
            Built::Bad(e) => {
                bad.push(format!("{proj}: lỗi đường GLIR→LLVM: {e}"));
                continue;
            }
        };
        lowerable += 1;
        for w in ["d", "g"] {
            support::link_exe(
                &dir.join(format!("{stem}.{w}.exe")),
                &dir.join(format!("{stem}.{w}.keep")),
            );
        }
        if !both.guard.is_empty() {
            bad.push(format!(
                "{proj}: Guard/chốt (d) từ chối IR GLIR→LLVM: {:?}",
                both.guard
            ));
        }
        let signed = gt_driver::runner::find_main(&art.obl.bodies)
            .ok()
            .and_then(|b| match b.return_ty() {
                gt_types::Ty::Int(it) => Some(it.signed()),
                gt_types::Ty::Bool => Some(false),
                _ => None,
            });
        let mut equal = 0usize;
        for c in *cases {
            cases_total += 1;
            let mut argv = vec!["prog"];
            argv.extend_from_slice(c.args);
            // `run_obs` xoá exe sau khi chạy (một lần mỗi exe): khôi phục từ bản giữ lại trước MỖI lượt
            for w in ["d", "g"] {
                support::link_exe(
                    &dir.join(format!("{stem}.{w}.keep")),
                    &dir.join(format!("{stem}.{w}.exe")),
                );
            }
            let sbx = sandbox_with(&dir, &stem, &argv, c.stdin, c.files, &[]);
            let d = run_obs(&dir, &stem, "d", &sbx);
            let g = run_obs(&dir, &stem, "g", &sbx);
            if let Err(e) = obs_eq(&d, &g) {
                bad.push(format!(
                    "{proj}/{}: trực tiếp {d:?} ≠ qua GLIR {g:?}: {e}",
                    c.name
                ));
                continue;
            }
            match glir_obs(&both, signed, &sbx.fix) {
                Some(i) if i.status.as_ref().is_err_and(|e| e.starts_with(UNMODELED)) => {
                    unmodeled.push(format!("{proj}/{}: {:?}", c.name, i.status));
                    continue;
                }
                Some(i) => {
                    if let Err(e) = obs_eq(&i, &g) {
                        bad.push(format!(
                            "{proj}/{}: thông dịch GLIR {i:?} ≠ exe qua GLIR {g:?}: {e}",
                            c.name
                        ));
                        continue;
                    }
                }
                None => {
                    bad.push(format!(
                        "{proj}/{}: không chạy được thông dịch GLIR",
                        c.name
                    ));
                    continue;
                }
            }
            equal += 1;
            cases_equal += 1;
        }
        if equal == cases.len() {
            all_equal += 1;
        }
        rows.push(format!("{proj:22} hạ được; ca ≡ {equal}/{}", cases.len()));
    }
    println!("GLIR_APPS bảng dự án (10) × {{hạ được? lý do gốc đầu tiên; ca ≡}}:");
    for r in &rows {
        println!("  {r}");
    }
    println!(
        "GLIR_APPS hạ được {lowerable}/{}; mọi ca ≡ {all_equal}/{}; ca ≡ {cases_equal}/{cases_total}; Unmodeled {}",
        PROJECTS.len(),
        PROJECTS.len(),
        unmodeled.len()
    );
    assert!(
        bad.is_empty(),
        "{} lệch/lỗi (⇒ FB, không nới):\n{}",
        bad.len(),
        bad.join("\n")
    );
    assert!(unmodeled.is_empty(), "Unmodeled (ngưỡng 0): {unmodeled:?}");
    assert!(
        lowerable >= LOWERABLE_MIN,
        "số dự án hạ được giảm/chưa đạt: {lowerable} < {LOWERABLE_MIN}"
    );
    assert!(
        all_equal >= ALL_EQUAL_MIN,
        "số dự án mọi ca ≡ giảm/chưa đạt: {all_equal} < {ALL_EQUAL_MIN}"
    );
}
