use gt_glir::{
    interp::{Outcome, run_module},
    parse, print, verify,
};
const ID: &str = "fn @id(%x: i32) -> i32 {
entry:
  ret i32 %x
}
";
fn module(body: &str) -> String {
    format!("glir 1\n{ID}fn @main() -> i32 {{\nentry:\n  {body}\n  ret i32 i32 0\n}}\n")
}
fn run(s: &str) -> Outcome {
    let m = parse(s).unwrap();
    assert_eq!(parse(&print(&m)).unwrap(), m);
    assert_eq!(verify(&m), Vec::<String>::new(), "{s}");
    run_module(&m, "main", &[], 1000)
}
fn reject(s: &str, code: &str) {
    let e = verify(&parse(s).unwrap());
    assert!(e.iter().any(|x| x.starts_with(code)), "{s} {e:?}");
}
#[test]
fn function_roundtrip_and_parameter() {
    let s = format!(
        "glir 1
{ID}fn @get() -> ptr {{
entry:
  ret ptr fn @id
}}
fn @apply(%p: ptr) -> i32 {{
entry:
  %r = icall i32 (i32)(%p, i32 7)
  ret i32 %r
}}
fn @main() -> i32 {{
entry:
  %f = call ptr @get()
  %r = call i32 @apply(%f)
  ret i32 %r
}}
"
    );
    assert_eq!(run(&s), Outcome::Value(Some(7)));
    assert_eq!(
        run(&module("icall i32 (i32)(fn @id, i32 1)")),
        Outcome::Value(Some(0))
    );
}
#[test]
fn static_indirect_errors() {
    for c in [
        "i32 (i32)(null, i32 1)",
        "i32 (i32)(i32 1, i32 1)",
        "i32 (i32)(fn @id)",
        "i32 (i32)(fn @id, i8 1)",
        "i32 (i8)(fn @id, i8 1)",
        "i8 (i32)(fn @id, i32 1)",
        "void ()()",
    ] {
        reject(&module(&format!("icall {c}")), "G0117");
    }
}
#[test]
fn reserved_function_values() {
    for (name, def) in [
        ("missing", ""),
        ("ext", "declare @ext() -> void\n"),
        (
            "gritrt_fake",
            "fn @gritrt_fake() -> void {\nentry:\n  ret void\n}\n",
        ),
    ] {
        let s = module(&format!("icall void ()(fn @{name})"))
            .replace("glir 1\n", &format!("glir 1\n{def}"));
        reject(&s, "G0116");
        assert!(matches!(
            run_module(&parse(&s).unwrap(), "main", &[], 100),
            Outcome::Ub(_)
        ));
    }
    let mut m = parse(&module("icall i32 (i32)(fn @id, i32 1)")).unwrap();
    m.funcs[1].name = "(i32)".into();
    assert!(verify(&m).iter().any(|e| e.starts_with("G0116")));
}
#[test]
fn function_is_not_data() {
    assert!(
        matches!(run(&module("%v = load i32 fn @id")),Outcome::Ub(msg) if msg.contains("địa chỉ hàm"))
    );
    for op in [
        "%x = load i8 fn @id",
        "store i8 i8 1, fn @id",
        "%x = indexptr i8 fn @id, i64 0",
        "%x = fieldptr {i8} fn @id, 0",
    ] {
        assert!(matches!(run(&module(op)), Outcome::Ub(_)), "{op}");
    }
}
#[test]
fn spawn_preserves_boxed_function() {
    let s = "glir 1
declare @gritrt_alloc(i64) -> ptr
declare @gritrt_spawn(ptr, ptr) -> void
declare @gritrt_exit(i32) -> void
fn @worker(%b: ptr) -> void {
entry:
  call void @gritrt_exit(i32 7)
  ret void
}
fn @gt.tramp.0(%b: ptr) -> void {
entry:
  %p = load ptr %b
  icall void (ptr)(%p, %b)
  ret void
}
fn @main() -> void {
entry:
  %b = call ptr @gritrt_alloc(i64 8)
  store ptr fn @worker, %b
  call void @gritrt_spawn(fn @gt.tramp.0, %b)
  ret void
}
";
    assert_eq!(run(s), Outcome::Exit(7));
    reject(&s.replace("fn @gt.tramp.0,", "fn @worker,"), "G0114");
    reject(
        &s.replace(", %b)\n  ret void\n}\n", ", fn @worker)\n  ret void\n}\n"),
        "G0113",
    );
    reject(
        &s.replace("store ptr fn @worker", "store ptr fn @gt.tramp.0"),
        "G0113",
    );
}
#[test]
fn indirect_static_dependencies() {
    let s = "glir 1
static @s = i32 init @init
fn @init() -> i32 {
entry:
  %r = icall i32 ()(fn @good)
  ret i32 %r
}
fn @good() -> i32 {
entry:
  ret i32 i32 1
}
fn @bad() -> i32 {
entry:
  %v = load i32 @s
  ret i32 %v
}
";
    assert!(verify(&parse(s).unwrap()).is_empty());
    reject(&s.replace("fn @good)", "fn @bad)"), "G0112");
    reject(
        &s.replace(
            "  %r = icall i32 ()(fn @good)",
            "  %p = select ptr i1 1, fn @good, null\n  %r = icall i32 ()(%p)",
        ),
        "G0112",
    );
}
#[test]
fn dynamic_signature_and_target() {
    for call in ["i8 (i32)(%p, i32 1)", "i32 (i8)(%p, i8 1)", "i32 ()(%p)"] {
        assert!(matches!(
            run(&module(&format!(
                "%p = select ptr i1 1, fn @id, null\n  icall {call}"
            ))),
            Outcome::Ub(_)
        ));
    }
    assert!(matches!(
        run(&module(
            "%p = select ptr i1 0, fn @id, null\n  icall i32 (i32)(%p, i32 1)"
        )),
        Outcome::Ub(_)
    ));
}

#[test]
fn generated_indirect_calls() {
    let mut seed = 0x51a7_u32;
    for _ in 0..128 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let widths = ["i8", "i16", "i32", "i64"];
        let i = (seed >> 28) as usize % widths.len();
        let t = widths[i];
        let wrong = widths[(i + 1) % widths.len()];
        let value = (seed >> 8) % 127;
        let target = if seed & 1 == 0 { "fn @pick" } else { "%p" };
        let s = format!(
            "glir 1
fn @pick(%a: i32, %x: {t}) -> {t} {{
entry:
  ret {t} %x
}}
fn @other(%a: i32, %x: {wrong}) -> {t} {{
entry:
  ret {t} {t} 0
}}
fn @main() -> {t} {{
entry:
  %p = select ptr i1 1, fn @pick, null
  %r = icall {t} (i32, {t})({target}, i32 33, {t} {value})
  ret {t} %r
}}
"
        );
        assert_eq!(run(&s), Outcome::Value(Some(value.into())));
        if target == "%p" {
            for (bad, code) in [
                ("{void}", "G0308"),
                ("[4294967295 x [4294967295 x i64]]", "G0309"),
            ] {
                let mutant = s
                    .replace(&format!("%r = icall {t}"), &format!("icall {bad}"))
                    .replace(" %r\n", &format!(" {t} 0\n"));
                reject(&mutant, code);
            }
        }
        let data = "global @g = ff\n";
        let with_data = s.replace("glir 1\n", &format!("glir 1\n{data}")).replace(
            &format!("fn @main() -> {t} {{"),
            &format!("fn @main() -> {t} {{\nslot $s: ptr"),
        );
        for ptr in ["@g", "$s"] {
            reject(
                &with_data.replace(&format!(")({target},"), &format!(")({ptr},")),
                "G0117",
            );
        }
        reject(&with_data.replace("global @g", "global @pick"), "G0107");
        for mutant in [
            s.replace("fn @pick,", "fn @other,"),
            s.replace(
                &format!("icall {t} (i32, {t})"),
                &format!("icall {t} (i32, {wrong})"),
            )
            .replace(&format!(", {t} {value})"), &format!(", {wrong} {value})")),
        ] {
            if target == "%p" {
                assert!(matches!(run(&mutant), Outcome::Ub(_)), "{mutant}");
            } else {
                reject(&mutant, "G0117");
            }
        }
    }
}

#[test]
fn indirect_and_direct_edges_in_one_initializer() {
    let s = "glir 1
static @s = i32 init @init
fn @init() -> i32 {
entry:
  icall i32 ()(fn @good)
  %r = call i32 @good()
  ret i32 %r
}
fn @good() -> i32 {
entry:
  ret i32 i32 1
}
fn @bad() -> i32 {
entry:
  %v = load i32 @s
  ret i32 %v
}
";
    assert!(verify(&parse(s).unwrap()).is_empty());
    reject(&s.replace("call i32 @good()", "call i32 @bad()"), "G0112");
    reject(
        &module("icall void ([4294967296 x i8])(null, null)"),
        "G0309",
    );
}

#[test]
fn verx_1_discarded_result() {
    use gt_glir::{Inst, Ty};
    let mut m =
        parse("glir 1\nfn @f(%p: ptr) -> void {\nentry:\n  icall void ()(%p)\n  ret void\n}\n")
            .unwrap();
    assert!(verify(&m).is_empty());
    for (ty, code) in [
        (Ty::Struct(vec![Ty::Void]), "G0308"),
        (Ty::Array(Box::new(Ty::Void), 0), "G0308"),
        (
            Ty::Array(
                Box::new(Ty::Array(Box::new(Ty::I8), u32::MAX.into())),
                u32::MAX.into(),
            ),
            "G0309",
        ),
        (
            Ty::Array(Box::new(Ty::Array(Box::new(Ty::I64), 1 << 31)), 1 << 31),
            "G0309",
        ),
    ] {
        let Inst::ICall { ret, .. } = &mut m.funcs[0].blocks[0].insts[0] else {
            panic!()
        };
        *ret = ty;
        assert!(verify(&m).iter().any(|e| e.starts_with(code)), "{code}");
    }
}

#[test]
fn verx_2_deep_parameter() {
    use gt_glir::{Inst, Ty};
    for depth in [10000, 500] {
        let mut m = parse(&module("icall void (i32)(fn @id, i32 1)")).unwrap();
        let Inst::ICall { params, .. } = &mut m.funcs[1].blocks[0].insts[0] else {
            panic!()
        };
        params[0] = (0..depth).fold(Ty::I8, |t, _| Ty::Array(Box::new(t), 1));
        let errors = verify(&m);
        std::mem::forget(m); // Drop cũng đệ quy trên cây sâu.
        assert!(
            errors
                .iter()
                .any(|e| e.starts_with("G0309") && e.contains("GL8"))
        );
    }
}

#[test]
fn verx_3_data_function_names() {
    for name in ["id", "ext"] {
        for data in [
            format!("global @{name} = ff"),
            format!("static @{name} = i32 init @init"),
        ] {
            let s = format!(
                "glir 1\n{data}\ndeclare @ext() -> void\n{ID}fn @init() -> i32 {{\nentry:\n  ret i32 i32 1\n}}\n"
            );
            assert!(
                verify(&parse(&s.replace(&data, &data.replace(name, "data"))).unwrap()).is_empty()
            );
            reject(&s, "G0107");
        }
    }
}

#[test]
fn verx_4_data_targets() {
    for target in ["@g", "$s"] {
        let s = format!(
            "glir 1\nglobal @g = ff\nfn @f() -> void {{\nslot $s: ptr\nentry:\n  icall void ()({target})\n  ret void\n}}\n"
        );
        reject(&s, "G0117");
    }
}
