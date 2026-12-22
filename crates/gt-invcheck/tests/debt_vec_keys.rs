//! Phương thức `Vec` được mô hình hoá phải khớp CHÍNH XÁC khoá prelude (như `len_fns`), không theo tiền tố + hậu tố.
//! Một `#[test]` duy nhất vì cờ `set_vec_len` là biến tĩnh dùng chung trong tiến trình.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_invcheck::{VecFn, options_for};
use gt_oblig::driver::build_prog_info;

#[test]
fn only_exact_vec_method_keys_are_modelled() {
    let (t, m) = common::mir("ƒ f() → () ! ∅ { }");
    let mut info = build_prog_info(&t, &m);
    let body = m.body("main::f").unwrap();
    // khoá giả: cùng tiền tố và hậu tố với phương thức thật nhưng là hàm khác
    let impostors = [
        "$prelude::Vec<T0>::Other::new",
        "$prelude::Vec<T0>::{Trait}::push",
        "$prelude::Vec<T0>::inner::reserve",
        "$prelude::Vec<T0>Ext::len",
        "$prelude::Vec<&[T0]>::helper::as_slice",
        "$prelude::Vec<T0>::x::as_mut_slice",
    ];
    let file = body.node.file();
    for (i, k) in impostors.iter().enumerate() {
        info.keys.insert(
            gt_ast::NodeId::new(file, u32::MAX - i as u32),
            (*k).to_string(),
        );
    }
    gt_oblig::analysis::set_vec_len(true);
    let opts = options_for(body, &info);
    gt_oblig::analysis::set_vec_len(false);
    let mut got: Vec<(String, VecFn)> = opts
        .vec_fns
        .iter()
        .map(|(n, f)| (info.keys[n].clone(), *f))
        .collect();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    let want = [
        ("as_mut_slice", VecFn::Slice),
        ("as_slice", VecFn::Slice),
        ("len", VecFn::Len),
        ("new", VecFn::New),
        ("push", VecFn::Push),
        ("reserve", VecFn::Reserve),
    ]
    .map(|(n, f)| (format!("$prelude::Vec<T0>::{n}"), f));
    assert_eq!(got, want);
}
