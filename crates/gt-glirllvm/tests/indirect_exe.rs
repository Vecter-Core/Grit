mod support;
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

const CASES: &[&str] = &[
    "206_fn_value_with_cap_param",
    "208_bc_fn_value_ref_param",
    "E0901_ok_fn_without_pre_as_value",
    "E0901_ok_pre_fn_wrapped_as_value",
    "fnty_effects_div",
    "fnty_effects_io",
    "fnty_effects_mem",
    "glir_fn_choose",
    "glir_fn_generic",
    "glir_fn_secret",
];
fn source(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/../../tests/pass/{name}.gt",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}
#[test]
fn indirect_programs_lower_and_verify() {
    let mut failed = vec![];
    for name in CASES {
        let res = check(
            &[SourceInput {
                name: "main.gt".into(),
                text: source(name),
            }],
            &Options::default(),
        )
        .expect("check");
        let art = res.open_gate().expect(name);
        let main = gt_driver::runner::find_main(&art.obl.bodies).unwrap();
        let lo = gt_glirgen::lower_module(&art.types, &support::glir_input_mir(art));
        assert_eq!(gt_glir::verify(&lo.module), Vec::<String>::new(), "{name}");
        if !lo.funcs.values().any(|i| i.node == main.node) {
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;

fn compare(name: &str, text: String) {
    use support::*;
    let res = check(
        &[SourceInput {
            name: "main.gt".into(),
            text,
        }],
        &Options::default(),
    )
    .expect("check");
    let art = res.open_gate().expect(name);
    let dir = std::env::temp_dir().join(format!("gt-fn-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let b = match build_both(&res, art, &dir, "case") {
        Built::Ok(b) => b,
        Built::Skip(e) | Built::Bad(e) => panic!("{name}: {e}"),
    };
    assert!(b.guard.is_empty(), "{name}: {:?}", b.guard);
    let mut sbx = default_sandbox(&dir, "case");
    sbx.fix
        .env
        .push((b"GRITRT_SECRET_REPORT".to_vec(), b"1".to_vec()));
    let main = gt_driver::runner::find_main(&art.obl.bodies).unwrap();
    let gt_types::Ty::Int(t) = main.return_ty() else {
        panic!("{name}")
    };
    let gl = glir_obs(&b, Some(t.signed()), &sbx.fix).expect(name);
    let (_, stats, _) = gt_glir::interp::run_module_io(&b.glir, &b.main, &[], 2_000_000, &sbx.fix);
    let wipes = stats.secret_wipes;
    let exe = |which| {
        let mut obs = run_obs(&dir, "case", which, &sbx);
        let report = std::str::from_utf8(&obs.stderr)
            .unwrap()
            .strip_prefix("gritrt_secret_wipes=")
            .expect(name);
        let (count, bytes) = report.split_once(" bytes=").expect(name);
        assert_eq!(count.parse::<u64>().unwrap(), wipes, "{name} {which}");
        bytes.trim_end().parse::<u64>().unwrap();
        obs.stderr.clear();
        obs
    };
    let d = exe("d");
    obs_eq(&d, &exe("g")).expect(name);
    obs_eq(&d, &gl).expect(name);
    if name == "206_fn_value_with_cap_param" {
        assert_eq!(d.stdout, b"1");
    } else {
        let MirRef::Run(m) = mir_obs(art, 5_000_000) else {
            panic!("{name}: thiếu tham chiếu MIR")
        };
        obs_eq(&m, &d).expect(name);
        let mir = glir_input_mir(art);
        let mut it = gt_mir::interp::Interp::new(&mir, 5_000_000).with_types(&art.types);
        assert!(matches!(
            it.call_key(&main.key, vec![]),
            gt_mir::interp::Outcome::Value(_)
        ));
        assert_eq!(it.secret_wipes(), wipes, "{name}");
    }
    assert_eq!(wipes > 0, name == "glir_fn_secret");
    if CASES.contains(&name) {
        println!("{name} {:?} wipes={wipes}", d.value);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn indirect_observations_and_wipes() {
    for name in CASES {
        compare(name, source(name));
    }
}

#[test]
fn generated_indirect_calls() {
    for seed in 1..=200 {
        let mut rng = progen::Rng(seed ^ 0x971ba503);
        let (a, b, x, c) = (
            rng.below(100) + 1,
            rng.below(100) + 1,
            rng.below(1000),
            rng.chance(50),
        );
        let body = match rng.below(3) {
            0 => "f ≔ pick; f(x)",
            1 => "h ≔ Handler { run: pick }; f ≔ h.run; f(x)",
            _ => "f ≔ ⎇ c { pick } ⇝ { up }; f(x)",
        };
        compare(
            &format!("seed{seed}"),
            format!(
                "▢ Handler {{ run: ƒ(i32) → i32 ! ∅ }}
ƒ up(x:i32) → i32 ! ∅ {{ x +% {a} }}
ƒ down(x:i32) → i32 ! ∅ {{ x -% {b} }}
ƒ go(x:i32,c:bool) → i32 ! ∅ {{ pick ≔ ⎇ c {{ up }} ⇝ {{ down }}; {body} }}
ƒ main() → i32 ! ∅ {{ go({x},{c}) }}"
            ),
        );
    }
}
