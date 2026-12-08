//! FB-V4-10 (Gemini V4-10; mở rộng V3-21d): ràng buộc generic của ADT (`▢ W<T: Copy>`, `⊔ E<T: Copy>`) phải được thoả ở MỌI chỗ dựng giá trị: struct literal, biến thể có
//! trường `E::A(x)`, biến thể KHÔNG trường `E::B` (tham số kiểu suy ra từ chú thích), và trong hàm generic không khai báo ràng buộc. Bộ sinh: (ADT có/không ràng buộc `Copy`) ×
//! (cách dựng) × (đối số `Copy`: `u32`; không `Copy`: struct `N`). Mô hình ĐỘC LẬP: E0309 ⇔ ADT có ràng buộc `Copy` VÀ kiểu tham số không `Copy`; ngược lại XANH (không mã E).
//! Trước sửa: biến thể (có/không trường) lọt cả khi vi phạm (chỉ struct literal được kiểm).
use gt_driver::{Options, check};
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

fn codes(src: &str) -> Vec<String> {
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options::default(),
    )
    .expect("đầu vào hợp lệ");
    let mut v: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

const HEAD: &str = "▢ N { v: u32 }\n▢ W<T: Copy> { v: T }\n▢ Wf<T> { v: T }\n⊔ E<T: Copy> { A(T), B }\n⊔ Ef<T> { Af(T), Bf }\n";

#[test]
fn adt_generic_bounds_are_enforced_at_struct_literals_variant_calls_and_unit_variants_fb_v4_10() {
    let mut r = Rng(0x5EED_0010_ADB0);
    // [vi phạm, hợp lệ, struct literal, biến thể có trường, biến thể không trường, hàm generic]
    let mut tally = [0u32; 6];
    for case in 0..240 {
        let bounded = r.below(2) == 0;
        let copy_arg = r.below(2) == 0;
        let kind = case % 4;
        let (w, e, va, vb) = if bounded {
            ("W", "E", "A", "B")
        } else {
            ("Wf", "Ef", "Af", "Bf")
        };
        let (val, ty) = if copy_arg {
            ("1u32", "u32")
        } else {
            ("N { v: 1u32 }", "N")
        };
        let body = match kind {
            0 => format!("  x ≔ {w} {{ v: {val} }};\n"),
            1 => format!("  x ≔ {e}::{va}({val});\n"),
            2 => format!("  x: {e}<{ty}> ≔ {e}::{vb};\n"),
            // hàm generic `U` KHÔNG có ràng buộc: dựng `E<U>` luôn vi phạm nếu ADT có ràng buộc, bất kể đối số gọi
            _ => format!("  x: {e}<{ty}> ≔ mk();\n"),
        };
        let pre = if kind == 3 {
            format!("ƒ mk<U>() → {e}<U> ! ∅ {{ {e}::{vb} }}\n")
        } else {
            String::new()
        };
        let src = format!("{HEAD}{pre}ƒ main() → u32 ! ∅ {{\n{body}  0u32\n}}\n");
        let violation = bounded && (kind == 3 || !copy_arg);
        let got = codes(&src);
        let want: Vec<String> = if violation {
            vec!["E0309".to_string()]
        } else {
            Vec::new()
        };
        assert_eq!(
            got, want,
            "#{case}: ràng buộc generic của ADT (ràng buộc={bounded}, đối số Copy={copy_arg}, dạng={kind})\n{src}"
        );
        tally[usize::from(!violation)] += 1;
        tally[[2, 3, 4, 5][kind]] += 1;
    }
    for (k, n) in [
        "vi phạm",
        "hợp lệ",
        "struct literal",
        "biến thể có trường",
        "biến thể không trường",
        "hàm generic",
    ]
    .iter()
    .enumerate()
    {
        assert!(tally[k] >= 30, "bộ sinh quá ít ca `{n}`: {tally:?}");
    }
}
