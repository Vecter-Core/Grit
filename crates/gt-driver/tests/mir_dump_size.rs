//! FB-MIRDUMP-1: bản đổ MIR (đầu vào băm attestation) không được in thụt lề, nếu không kiểu lồng sâu làm `build`/`run` LLVM chậm hàng giây.
use gt_driver::pipeline::{Options, check, mir_dump};
use gt_resolve::SourceInput;

fn dump_len(depth: usize) -> usize {
    let mut e = "1u64".to_string();
    for _ in 0..depth {
        e = format!("({e},)");
    }
    let text = format!("ƒ main() ! ∅ {{ x ≔ {e}; }}\n");
    let inputs = [SourceInput {
        name: "d.gt".to_string(),
        text,
    }];
    let mut res = check(&inputs, &Options::default()).expect("check");
    let art = res.open_gate().expect("cổng");
    mir_dump(art).len()
}

#[test]
fn mir_dump_of_nested_tuple_types_does_not_grow_cubically() {
    // gấp đôi độ sâu: kiểu in ra ở mỗi local cho ~4 lần; thụt lề thêm một bậc độ sâu nữa cho ~8 lần
    let (small, big) = (dump_len(40), dump_len(80));
    assert!(big < small * 5, "độ sâu 40: {small} byte, 80: {big} byte");
}
