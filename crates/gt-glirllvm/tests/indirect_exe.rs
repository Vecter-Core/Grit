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
