//! R9 §6 (nghiên cứu, cờ `gt_oblig::analysis::set_vec_len` + `set_join_iv`, MẶC ĐỊNH TẮT): hai `Vec` được `push` song song trong một vòng
//! lặp có độ dài bằng nhau, nên `need(x.as_mut_slice(), y.as_mut_slice())` với `⊳ a.len() = b.len()` chứng minh được. Tắt cờ: `Vec` luôn
//! bị mượn `&!` khi `push` nên độ dài không được theo dõi, nghĩa vụ không chứng minh được và đối số lát `&!` không sao chép được ⇒ E0902.
//! Đối chứng (bật cờ, vẫn E0902): `x` được `push` nhiều hơn `y`; chỉ `x` được `push`; `x` đi qua một hàm khác (`grow(&!x)`), ngoài mẫu
//! cú pháp mà R9 §6 mô hình hoá. Một `#[test]` duy nhất vì cờ là biến tĩnh dùng chung trong tiến trình.
use gt_driver::{Options, check};
use gt_oblig::driver::Checks;
use gt_resolve::SourceInput;

fn codes(src: &str, on: bool) -> Vec<String> {
    gt_oblig::analysis::set_vec_len(on);
    gt_oblig::analysis::set_join_iv(on);
    let opts = Options {
        checks: Checks::Proven,
        ..Options::default()
    };
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &opts,
    );
    gt_oblig::analysis::set_vec_len(false);
    gt_oblig::analysis::set_join_iv(false);
    res.expect("đầu vào hợp lệ")
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

fn n(v: &[String], c: &str) -> usize {
    v.iter().filter(|x| x.as_str() == c).count()
}

/// `body` là thân của nhánh `i < 5` trong vòng lặp; `after` chạy sau vòng, trước lời gọi `need`.
fn prog(body: &str, after: &str) -> String {
    format!(
        "ƒ need<T>(a: &![T], b: &![T]) ! ∅ ⊳ a.len() <= b.len() ∧ b.len() <= a.len() {{ }}
ƒ grow(v: &!Vec<usize>) ! {{mem}} {{ v.push(1usize); }}
ƒ main() → i32 ! {{mem}} {{
  al ≔ root_alloc();
  μar ≔ al.arena();
  μx ≔ Vec::new(&ar);
  μy ≔ Vec::new(&ar);
  μi ≔ 0usize;
  ⟳ i < 10usize ↓ 10usize - i {{
    ⎇ i < 5usize {{
{body}
    }} ⇝ {{ }}
    i ← i + 1usize;
  }}
{after}
  need(x.as_mut_slice(), y.as_mut_slice());
  0
}}
"
    )
}

#[test]
fn lockstep_vec_pushes_prove_equal_lengths_only_with_the_flags() {
    let lockstep = prog("      x.push(i);\n      y.push(i);", "");
    let (off, on) = (codes(&lockstep, false), codes(&lockstep, true));
    assert_eq!(n(&off, "E0902"), 1, "đối chứng tắt cờ: {off:?}");
    assert_eq!(n(&on, "E0902") + n(&on, "N0901"), 0, "bật cờ: {on:?}");

    let more_x = prog("      x.push(i);\n      y.push(i);\n      x.push(i);", "");
    let on = codes(&more_x, true);
    assert_eq!(n(&on, "E0902"), 1, "x nhiều hơn y: {on:?}");

    let only_x = prog("      x.push(i);", "");
    let on = codes(&only_x, true);
    assert_eq!(n(&on, "E0902"), 1, "chỉ x: {on:?}");

    let escaped = prog("      x.push(i);\n      y.push(i);", "  grow(&!x);");
    let on = codes(&escaped, true);
    assert_eq!(n(&on, "E0902"), 1, "x đi qua hàm khác: {on:?}");
}
