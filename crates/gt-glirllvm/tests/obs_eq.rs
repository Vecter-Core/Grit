//! Kiểm bộ so `Obs` (`support::obs_eq`, ADR-P2-13 §1.2 / S3) — công cụ ĐO của đường GLIR: ca âm (mỗi lệch PHẢI bị bắt) và ca dương (dạng
//! hợp lệ PHẢI qua). Bộ so lỏng làm mọi "khớp" của corpus/oracle vô nghĩa, nên mỗi chiều lỏng có một ca âm.
mod support;
use support::{Obs, Repeat, obs_eq, repeat_obs, stable_obs};

fn exe(status: u8, out: &str, err: &str) -> Obs {
    Obs {
        status: Ok(status),
        stdout: out.as_bytes().to_vec(),
        stderr: err.as_bytes().to_vec(),
        ..Obs::ok()
    }
}

fn model_abort(k: &str, err: &str) -> Obs {
    Obs {
        status: Ok(70),
        stderr: err.as_bytes().to_vec(),
        abort: Some(k.to_string()),
        ..Obs::ok()
    }
}

#[test]
fn equal_observations_match() {
    let a = Obs {
        value: Some("7".into()),
        ..exe(0, "hi\n", "warn\n")
    };
    assert!(obs_eq(&a, &a.clone()).is_ok());
    // byte không phải UTF-8 so được đúng (không bị nuốt thành rỗng)
    let raw = Obs {
        stdout: vec![0xff, 0xfe, 0],
        ..Obs::ok()
    };
    assert!(obs_eq(&raw, &raw.clone()).is_ok());
}

#[test]
fn any_single_difference_is_caught() {
    let base = Obs {
        value: Some("7".into()),
        ..exe(0, "hello", "")
    };
    let cases: Vec<(&str, Obs)> = vec![
        ("khác 1 byte stdout", exe(0, "hellp", "")),
        ("stdout cắt bớt", exe(0, "hell", "")),
        ("khác trạng thái", exe(1, "hello", "")),
        ("stderr thừa khi không abort", exe(0, "hello", "x")),
        (
            "giá trị báo khác",
            Obs {
                value: Some("8".into()),
                ..exe(0, "hello", "")
            },
        ),
        (
            "thiếu giá trị báo",
            Obs {
                value: None,
                ..exe(0, "hello", "")
            },
        ),
        (
            "tệp thừa",
            Obs {
                value: Some("7".into()),
                files: [("a".to_string(), vec![1])].into(),
                ..exe(0, "hello", "")
            },
        ),
    ];
    for (what, other) in &cases {
        assert!(obs_eq(&base, other).is_err(), "bộ so bỏ lọt: {what}");
        assert!(obs_eq(other, &base).is_err(), "bộ so bỏ lọt (đảo): {what}");
    }
    let (a, b) = (
        Obs {
            files: [("a".to_string(), vec![1])].into(),
            ..Obs::ok()
        },
        Obs {
            files: [("a".to_string(), vec![2])].into(),
            ..Obs::ok()
        },
    );
    assert!(obs_eq(&a, &b).is_err(), "nội dung tệp khác phải bị bắt");
}

#[test]
fn a_status_that_is_not_a_status_never_matches() {
    let bad = Obs {
        status: Err("quá hạn".into()),
        ..Obs::ok()
    };
    assert!(obs_eq(&bad, &bad.clone()).is_err());
    assert!(obs_eq(&Obs::ok(), &bad).is_err());
    assert!(obs_eq(&bad, &Obs::ok()).is_err());
}

#[test]
fn abort_allows_exactly_the_runtime_diagnostic_line() {
    // mô hình (S = "out" ở stderr) ⇒ exe = S ++ X ++ "abort: k\n"
    let m = model_abort("overflow", "S");
    assert!(obs_eq(&m, &exe(70, "", "Sabort: overflow\n")).is_ok());
    // X khác rỗng chỉ với io_error / arg_out_of_range
    let io = model_abort("io_error", "S");
    assert!(
        obs_eq(
            &io,
            &exe(70, "", "SNo such file (os error 2)\nabort: io_error\n")
        )
        .is_ok()
    );
    let ar = model_abort("arg_out_of_range", "");
    assert!(
        obs_eq(
            &ar,
            &exe(70, "", "chỉ số 1 ngoài 1\nabort: arg_out_of_range\n")
        )
        .is_ok()
    );
    // ca âm
    assert!(
        obs_eq(&m, &exe(70, "", "Sjunk\nabort: overflow\n")).is_err(),
        "X khác rỗng với k ∉ {{io_error, arg_out_of_range}}"
    );
    assert!(
        obs_eq(&io, &exe(70, "", "Sxabort: yy\nabort: io_error\n")).is_err(),
        "X chứa `abort: `"
    );
    assert!(
        obs_eq(&m, &exe(70, "", "Sabort: other\n")).is_err(),
        "loại abort khác"
    );
    assert!(
        obs_eq(&m, &exe(70, "", "abort: overflow\n")).is_err(),
        "thiếu S (stderr của chương trình) ở đầu"
    );
    assert!(
        obs_eq(&m, &exe(70, "", "Sabort: overflow\ntrailing")).is_err(),
        "byte sau dòng abort"
    );
    assert!(
        obs_eq(&m, &exe(70, "", "Sabort: overflow")).is_err(),
        "thiếu xuống dòng cuối"
    );
    assert!(
        obs_eq(&m, &exe(0, "", "Sabort: overflow\n")).is_err(),
        "trạng thái exe không phải 70"
    );
    assert!(
        obs_eq(&m, &exe(70, "x", "Sabort: overflow\n")).is_err(),
        "stdout vẫn so bằng đúng khi abort"
    );
    assert!(
        obs_eq(&m, &exe(70, "", "")).is_err(),
        "exe abort mà không có dòng chẩn đoán"
    );
    // mô hình báo abort nhưng trạng thái ≠ 70 (mô hình hỏng) ⇒ bắt
    let broken = Obs {
        status: Ok(3),
        ..model_abort("overflow", "")
    };
    assert!(obs_eq(&broken, &exe(3, "", "abort: overflow\n")).is_err());
}

#[test]
fn exe_against_exe_is_exact_even_for_the_diagnostic_line() {
    // hai exe (abort = None ở cả hai) ⇒ bằng đúng mọi trường, kể cả X
    let a = exe(70, "", "No such file\nabort: io_error\n");
    assert!(obs_eq(&a, &a.clone()).is_ok());
    assert!(obs_eq(&a, &exe(70, "", "Permission denied\nabort: io_error\n")).is_err());
    assert!(obs_eq(&a, &exe(70, "", "abort: io_error\n")).is_err());
}

// ---- ADR-P2-13 §5 S13: chạy lặp exe có `spawn` (R lần) và lớp "phụ thuộc lịch" — công cụ ĐO, cùng tiêu chuẩn như `obs_eq`: kết quả KHÁC giữa các lần
// chạy không bao giờ được coi là khớp (phải bị xếp lớp và đếm), lần chạy hỏng không bao giờ bị xếp vào "phụ thuộc lịch" (đó là LỖI).

fn valued(v: &str) -> Obs {
    Obs {
        value: Some(v.to_string()),
        ..exe(0, "", "")
    }
}

#[test]
fn identical_repeated_runs_are_stable() {
    let runs = vec![valued("7"); 5];
    assert_eq!(stable_obs(&runs), Repeat::Stable(valued("7")));
    // một lần chạy duy nhất cũng ổn định (R = 1 là suy biến, không phải lỗi của bộ phân loại)
    assert_eq!(stable_obs(&runs[..1]), Repeat::Stable(valued("7")));
}

#[test]
fn any_difference_between_runs_is_schedule_dependence_never_stable() {
    let base = valued("7");
    let variants = [
        ("giá trị", valued("8")),
        ("stdout", exe(0, "x", "")),
        ("stderr", exe(0, "", "x")),
        ("trạng thái", exe(3, "", "")),
        (
            "tệp ghi",
            Obs {
                files: std::iter::once(("f".to_string(), b"1".to_vec())).collect(),
                ..base.clone()
            },
        ),
    ];
    for (what, v) in variants {
        // khác ở lần chạy CUỐI, GIỮA và ĐẦU đều bị bắt (so mọi lần với lần đầu)
        for pos in [0usize, 2, 4] {
            let mut runs = vec![base.clone(); 5];
            runs[pos] = v.clone();
            let r = stable_obs(&runs);
            assert!(
                matches!(r, Repeat::ScheduleDependent { distinct: 2 }),
                "khác ở {what} (lần {pos}) phải là phụ thuộc lịch với 2 kết quả khác nhau, có {r:?}"
            );
        }
    }
    // đếm số kết quả KHÁC NHAU (không phải số lần lệch)
    let runs = [
        valued("1"),
        valued("2"),
        valued("1"),
        valued("3"),
        valued("2"),
    ];
    assert_eq!(stable_obs(&runs), Repeat::ScheduleDependent { distinct: 3 });
}

#[test]
fn interleaving_order_difference_is_classified_not_matched() {
    // hai worker in "a" và "b": thứ tự xen kẽ khác nhau giữa các lần chạy ⇒ lớp "phụ thuộc lịch", KHÔNG phải khớp với bất kỳ thứ tự nào
    let runs = [
        exe(0, "ab", ""),
        exe(0, "ab", ""),
        exe(0, "ba", ""),
        exe(0, "ab", ""),
        exe(0, "ba", ""),
    ];
    assert_eq!(stable_obs(&runs), Repeat::ScheduleDependent { distinct: 2 });
}

#[test]
fn a_failed_run_is_a_failure_not_a_schedule_dependence() {
    // quá hạn/tín hiệu/mã lạ (`status = Err`) ở BẤT KỲ lần nào ⇒ `Failed` (một lần treo không được "giải thích" bằng lịch luồng)
    let bad = Obs {
        status: Err("quá hạn".into()),
        ..Obs::ok()
    };
    let mut runs = vec![valued("7"); 5];
    runs[3] = bad.clone();
    assert!(matches!(stable_obs(&runs), Repeat::Failed(_)));
    assert!(matches!(stable_obs(&[bad.clone(), bad]), Repeat::Failed(_)));
    // không có lần chạy nào ⇒ không có bằng chứng ⇒ lỗi (fail-closed)
    assert!(matches!(stable_obs(&[]), Repeat::Failed(_)));
}

#[test]
fn repeat_obs_runs_exactly_r_times_in_order() {
    let mut calls = Vec::new();
    let runs = repeat_obs(5, |i| {
        calls.push(i);
        valued(&i.to_string())
    });
    assert_eq!(calls, vec![0, 1, 2, 3, 4]);
    assert_eq!(runs.len(), 5);
    assert_eq!(stable_obs(&runs), Repeat::ScheduleDependent { distinct: 5 });
}
