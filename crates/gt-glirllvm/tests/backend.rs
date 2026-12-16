//! gt-glirllvm: mọi mẫu `tests/glir/pass` hạ được sang LLVM (verifier LLVM + chốt (d)-tương đương sạch); bảng abort khớp codegen; ca âm của
//! bộ hạ (fail-closed) và của chốt (d)-tương đương.
use gt_llvm::inkwell::context::Context;

fn samples() -> Vec<(String, gt_glir::Module)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/glir/pass");
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .expect("tests/glir/pass")
        .map(|e| e.expect("mục").path())
        .filter(|p| p.extension().is_some_and(|x| x == "glir"))
        .collect();
    v.sort();
    v.into_iter()
        .map(|p| {
            let t = std::fs::read_to_string(&p).expect("đọc");
            let m = gt_glir::parse(&t).expect("mẫu pass phải đọc được");
            (p.display().to_string(), m)
        })
        .collect()
}

fn lower_ir(m: &gt_glir::Module) -> Result<String, String> {
    let tm = gt_glirllvm::target_machine()?;
    let ctx = Context::create();
    let lm = gt_glirllvm::lower(&ctx, &tm, m, &gt_glirllvm::Opts::default())?;
    let cover = gt_glirllvm::check_abort_cover(m, &lm, &|g| g.to_string(), false);
    if !cover.is_empty() {
        return Err(format!("chốt (d): {cover:?}"));
    }
    Ok(lm.print_to_string().to_string())
}

#[test]
fn every_glir_sample_lowers_to_llvm_ir_that_passes_the_verifier_and_the_abort_cover() {
    let s = samples();
    assert!(s.len() >= 12, "thiếu mẫu: {}", s.len());
    let mut lowered = 0;
    for (p, m) in &s {
        // `declare @gritrt_abort` trong GLIR (mẫu tay cũ `add_loop`): abort CHỈ là terminator `Abort(loại)`; lời gọi trực tiếp tới
        // `gritrt_abort` sẽ thiếu `noreturn`/`unreachable` ⇒ bộ hạ TỪ CHỐI (fail-closed), không chép
        if m.decls.iter().any(|d| d.name == "gritrt_abort") {
            assert!(
                lower_ir(m).is_err_and(|e| e.contains("ngoài bảng")),
                "{p}: phải bị từ chối"
            );
            continue;
        }
        if let Err(e) = lower_ir(m) {
            panic!("{p}: {e}");
        }
        lowered += 1;
    }
    // S11: mẫu `spawn_box`/`spawn_counter` (có `fn @…`/`gritrt_spawn`) nay CŨNG hạ được (trước S11 bị từ chối rõ ràng)
    assert!(lowered >= 13, "chỉ hạ được {lowered} mẫu");
}

#[test]
fn abort_kinds_match_codegen() {
    use gt_codegen_llvm::abort_kind as k;
    let pairs = [
        ("unknown", k::UNKNOWN),
        ("overflow", k::OVERFLOW),
        ("index_out_of_bounds", k::BOUNDS),
        ("div_by_zero", k::DIV_ZERO),
        ("assertion", k::ASSERTION),
        ("unreachable", k::UNREACHABLE),
        ("cast_lossy", k::CAST_LOSSY),
        ("precondition", k::PRECONDITION),
        ("postcondition", k::POSTCONDITION),
        ("invariant", k::INVARIANT),
        ("abort", k::EXPLICIT),
        ("overflow_neg", k::OVERFLOW_NEG),
        ("rem_by_zero", k::REM_ZERO),
        ("slice_range", k::SLICE_RANGE),
        ("io_error", k::IO_ERROR),
        ("arg_out_of_range", k::ARG_OOR),
        ("fuel_exhausted", k::FUEL),
        ("arena_exhausted", k::ARENA_EXHAUSTED),
    ];
    for (n, c) in pairs {
        assert_eq!(gt_glirllvm::abort_code(n), Some(c), "{n}");
    }
    assert_eq!(gt_glirllvm::abort_code("không_có"), None);
}

#[test]
fn f64_constants_keep_their_bits_including_nan_payloads() {
    let src = "glir 1\nfn @f() -> f64 {\nentry:\n  ret f64 f64 0x7ff4000000000123\n}\n";
    let m = gt_glir::parse(src).expect("đọc");
    let ir = lower_ir(&m).expect("hạ");
    assert!(ir.contains("0x7FF4000000000123"), "{ir}");
}

#[test]
fn lowering_refuses_what_it_cannot_copy_one_to_one() {
    // `declare` ngoài bảng runtime của bộ hạ
    let m = gt_glir::parse("glir 1\ndeclare @gritrt_exec() -> void\nfn @f() -> void {\nentry:\n  call void @gritrt_exec()\n  ret void\n}\n")
        .expect("đọc");
    assert!(lower_ir(&m).is_err_and(|e| e.contains("ngoài bảng")));
    // loại abort không có trong bảng runtime: từ GL4 (V4-42a) verifier bác trước (G0115); nhánh "loại abort lạ" của bộ hạ chỉ còn là lớp phòng thủ chiều sâu
    let m =
        gt_glir::parse("glir 1\nfn @f() -> void {\nentry:\n  abort khong_co\n}\n").expect("đọc");
    assert!(lower_ir(&m).is_err_and(|e| e.contains("verifier") && e.contains("G0115")));
    // GLIR không qua verifier
    let m = gt_glir::parse("glir 1\nfn @f() -> i32 {\nentry:\n  ret i32 %x\n}\n").expect("đọc");
    assert!(lower_ir(&m).is_err_and(|e| e.contains("verifier")));
    // có `GuardMeta` mà thiếu symbol của một hàm
    let m = gt_glir::parse("glir 1\nfn @f() -> void {\nentry:\n  ret void\n}\n").expect("đọc");
    let tm = gt_glirllvm::target_machine().expect("tm");
    let ctx = Context::create();
    let opts = gt_glirllvm::Opts {
        entry: None,
        guard: Some(gt_glirllvm::GuardMeta::default()),
    };
    assert!(gt_glirllvm::lower(&ctx, &tm, &m, &opts).is_err_and(|e| e.contains("symbol")));
    // tên dành riêng: `gritrt_*` luôn; `main`/`gt_entry` khi có hàm vào
    let m =
        gt_glir::parse("glir 1\nfn @gritrt_x() -> void {\nentry:\n  ret void\n}\n").expect("đọc");
    assert!(lower_ir(&m).is_err_and(|e| e.contains("dành riêng")));
    for n in ["main", "gt_entry"] {
        let m = gt_glir::parse(&format!(
            "glir 1\nfn @{n}() -> i32 {{\nentry:\n  ret i32 i32 0\n}}\n"
        ))
        .expect("đọc");
        let ctx = Context::create();
        let opts = gt_glirllvm::Opts {
            entry: Some(gt_glirllvm::Entry {
                main: n.into(),
                report: Some(true),
                dev_checks: false,
            }),
            guard: None,
        };
        assert!(
            gt_glirllvm::lower(&ctx, &tm, &m, &opts).is_err_and(|e| e.contains("dành riêng")),
            "{n}"
        );
    }
}

/// ADR-P2-13 §11 điểm 1(b): bước đệm được miễn khỏi bảng instance THEO TÊN (`gt.tramp.<số>`) nên một INSTANCE mang tên hàm hỗ trợ (`gt.tramp.<số>`,
/// `gt_entry`, `main`) sẽ lọt khỏi `!gt.instances` — bộ hạ PHẢI từ chối symbol như vậy trong `GuardMeta.names` (fail-closed), kể cả khi không có hàm vào.
#[test]
fn an_instance_symbol_named_like_a_support_function_is_refused_in_guard_mode() {
    let tm = gt_glirllvm::target_machine().expect("tm");
    let m = gt_glir::parse("glir 1\nfn @f() -> void {\nentry:\n  ret void\n}\n").expect("đọc");
    for sym in ["gt.tramp.0", "gt.tramp.17", "gt_entry", "main"] {
        let ctx = Context::create();
        let mut names = std::collections::BTreeMap::new();
        names.insert("f".to_string(), (sym.to_string(), "f".to_string()));
        let opts = gt_glirllvm::Opts {
            entry: None,
            guard: Some(gt_glirllvm::GuardMeta {
                attestation: "a".into(),
                names,
            }),
        };
        let r = gt_glirllvm::lower(&ctx, &tm, &m, &opts);
        assert!(
            r.as_ref().is_err_and(|e| e.contains("hàm hỗ trợ")),
            "symbol instance `{sym}` phải bị từ chối với lý do hàm hỗ trợ: {:?}",
            r.map(|_| ())
        );
    }
    // Kiến trúc sư 2026-12-16 giữ GL9(b). Ba tên gần giống bước đệm thuộc
    // tiền tố dành riêng, nhưng không được nhận nhầm là hàm hỗ trợ.
    for sym in ["f", "gt.tramp.x", "gt.tramp.", "gt.trampoline"] {
        let ctx = Context::create();
        let mut names = std::collections::BTreeMap::new();
        names.insert("f".to_string(), (sym.to_string(), "f".to_string()));
        let opts = gt_glirllvm::Opts {
            entry: None,
            guard: Some(gt_glirllvm::GuardMeta {
                attestation: "a".into(),
                names,
            }),
        };
        let result = gt_glirllvm::lower(&ctx, &tm, &m, &opts).map(|_| ());
        if sym == "f" {
            result.unwrap();
        } else {
            let err = result.unwrap_err();
            assert!(
                err.starts_with("GL9") && !err.contains("hàm hỗ trợ"),
                "{sym}: {err}"
            );
        }
    }
}

#[test]
fn the_abort_cover_rejects_llvm_that_lost_an_abort_or_a_function() {
    let a = gt_glir::parse(
        "glir 1\nfn @f(%x: i8) -> i8 {\nentry:\n  %c = icmp eq i8 %x, i8 0\n  condbr %c, bad, ok\nbad:\n  abort overflow\nok:\n  ret i8 %x\n}\n",
    )
    .expect("đọc");
    // module GLIR có THÊM một chốt bounds tới được: LLVM (hạ từ `a`) không có ⇒ vi phạm
    let b = gt_glir::parse(
        "glir 1\nfn @f(%x: i8) -> i8 {\nentry:\n  %c = icmp eq i8 %x, i8 0\n  condbr %c, bad, ok\nbad:\n  abort overflow\nok:\n  %d = icmp eq i8 %x, i8 1\n  condbr %d, bad2, ok2\nbad2:\n  abort index_out_of_bounds\nok2:\n  ret i8 %x\n}\nfn @g() -> void {\nentry:\n  ret void\n}\n",
    )
    .expect("đọc");
    let tm = gt_glirllvm::target_machine().expect("tm");
    let ctx = Context::create();
    let lm = gt_glirllvm::lower(&ctx, &tm, &a, &gt_glirllvm::Opts::default()).expect("hạ");
    assert!(gt_glirllvm::check_abort_cover(&a, &lm, &|g| g.to_string(), false).is_empty());
    let v = gt_glirllvm::check_abort_cover(&b, &lm, &|g| g.to_string(), false);
    assert!(v.iter().any(|x| x.contains("gritrt_abort(2)")), "{v:?}");
    assert!(v.iter().any(|x| x.contains("tập hàm")), "{v:?}");
    // khối Abort KHÔNG tới được không bị đòi
    let c = gt_glir::parse(
        "glir 1\nfn @f(%x: i8) -> i8 {\nentry:\n  %c = icmp eq i8 %x, i8 0\n  condbr %c, bad, ok\nbad:\n  abort overflow\nok:\n  ret i8 %x\ndead:\n  abort index_out_of_bounds\n}\n",
    )
    .expect("đọc");
    assert!(gt_glirllvm::check_abort_cover(&c, &lm, &|g| g.to_string(), false).is_empty());
}

/// FB-P2-06: bộ hạ lỗi biến điều kiện chốt thành HẰNG (`br i1 false` vào khối abort — khối còn nhưng chết) phải bị chốt (d)-tương đương bắt;
/// chốt chết HỢP LỆ (điều kiện GLIR là `icmp` hai hằng, IRBuilder tự gấp) thì không bị đòi.
#[test]
fn the_abort_cover_rejects_an_abort_made_dead_by_a_constant_branch() {
    let want = gt_glir::parse(
        "glir 1\nfn @f(%x: i8) -> i8 {\nentry:\n  %c = icmp eq i8 %x, i8 0\n  condbr %c, bad, ok\nbad:\n  abort overflow\nok:\n  ret i8 %x\n}\n",
    )
    .expect("đọc");
    // "bộ hạ lỗi": cùng hình dạng nhưng điều kiện thành hằng false ⇒ khối `bad` còn trong LLVM nhưng không tới được
    let lost = gt_glir::parse(
        "glir 1\nfn @f(%x: i8) -> i8 {\nentry:\n  %c = icmp eq i8 %x, i8 0\n  condbr i1 0, bad, ok\nbad:\n  abort overflow\nok:\n  ret i8 %x\n}\n",
    )
    .expect("đọc");
    let tm = gt_glirllvm::target_machine().expect("tm");
    let ctx = Context::create();
    let lm = gt_glirllvm::lower(&ctx, &tm, &lost, &gt_glirllvm::Opts::default()).expect("hạ");
    let v = gt_glirllvm::check_abort_cover(&want, &lm, &|g| g.to_string(), false);
    assert!(v.iter().any(|x| x.contains("gritrt_abort(1)")), "{v:?}");
    // chốt chết hợp lệ: `icmp ule i64 0, 1` gấp thành true ở CẢ HAI phía ⇒ không đòi
    let folded = gt_glir::parse(
        "glir 1\nfn @f() -> i64 {\nentry:\n  %c = icmp ule i64 i64 0, i64 1\n  condbr %c, ok, bad\nbad:\n  abort slice_range\nok:\n  ret i64 i64 0\n}\n",
    )
    .expect("đọc");
    let lf = gt_glirllvm::lower(&ctx, &tm, &folded, &gt_glirllvm::Opts::default()).expect("hạ");
    let v = gt_glirllvm::check_abort_cover(&folded, &lf, &|g| g.to_string(), false);
    assert!(v.is_empty(), "{v:?}");
}

/// Giết đột biến tự động còn sống ở `check_abort_cover` (docs/MUT_GLIRLLVM_AUTO.jsonl, 2026-12-01): hằng `i1` đi đúng phía (L1073), `icmp` hằng 128 bit
/// không tràn dịch bit (L1082), mọi hàm GLIR thiếu trong LLVM đều được báo (L1034/L1035: không `break` sau hàm đầu), và hàm vào `gt_entry`/`main`
/// không bị coi là hàm LẠ (L1005).
#[test]
fn the_abort_cover_constant_branches_missing_functions_and_entry() {
    let tm = gt_glirllvm::target_machine().expect("tm");
    let ctx = Context::create();
    let opts = gt_glirllvm::Opts::default();
    // hằng `i1 1`: nhánh `bad` chết ở CẢ HAI phía ⇒ không đòi chốt (đột biến `v & 1 == 1 → != 1` làm GLIR coi `bad` tới được)
    let c1 = gt_glir::parse(
        "glir 1\nfn @f() -> i64 {\nentry:\n  condbr i1 1, ok, bad\nbad:\n  abort slice_range\nok:\n  ret i64 i64 0\n}\n",
    )
    .expect("đọc");
    let l1 = gt_glirllvm::lower(&ctx, &tm, &c1, &opts).expect("hạ");
    let v = gt_glirllvm::check_abort_cover(&c1, &l1, &|g| g.to_string(), false);
    assert!(v.is_empty(), "{v:?}");
    // `icmp` hai hằng i128 (độ rộng 128: `1u128 << 128` sẽ tràn nếu ranh giới `w >= 128` bị đổi)
    let c2 = gt_glir::parse(
        "glir 1\nfn @f() -> i64 {\nentry:\n  %c = icmp ule i128 i128 0, i128 1\n  condbr %c, ok, bad\nbad:\n  abort slice_range\nok:\n  ret i64 i64 0\n}\n",
    )
    .expect("đọc");
    let l2 = gt_glirllvm::lower(&ctx, &tm, &c2, &opts).expect("hạ");
    let v = gt_glirllvm::check_abort_cover(&c2, &l2, &|g| g.to_string(), false);
    assert!(v.is_empty(), "{v:?}");
    // `icmp slt` hai hằng ÂM/DƯƠNG: mở rộng dấu của hằng hẹp (L1089) — `-1 < 0` đúng ⇒ `bad` chết ở cả hai phía
    let c3 = gt_glir::parse(
        "glir 1\nfn @f() -> i64 {\nentry:\n  %c = icmp slt i8 i8 -1, i8 0\n  condbr %c, ok, bad\nbad:\n  abort slice_range\nok:\n  ret i64 i64 0\n}\n",
    )
    .expect("đọc");
    let l3 = gt_glirllvm::lower(&ctx, &tm, &c3, &opts).expect("hạ");
    let v = gt_glirllvm::check_abort_cover(&c3, &l3, &|g| g.to_string(), false);
    assert!(v.is_empty(), "{v:?}");
    // cùng với i128 âm (ranh giới `w < 128` của mở rộng dấu)
    let c4 = gt_glir::parse(
        "glir 1\nfn @f() -> i64 {\nentry:\n  %c = icmp slt i128 i128 -1, i128 0\n  condbr %c, ok, bad\nbad:\n  abort slice_range\nok:\n  ret i64 i64 0\n}\n",
    )
    .expect("đọc");
    let l4 = gt_glirllvm::lower(&ctx, &tm, &c4, &opts).expect("hạ");
    let v = gt_glirllvm::check_abort_cover(&c4, &l4, &|g| g.to_string(), false);
    assert!(v.is_empty(), "{v:?}");
    // hai hàm GLIR đều thiếu trong LLVM ⇒ cả hai đều được báo "không có trong module LLVM"
    let two = gt_glir::parse(
        "glir 1\nfn @a() -> void {\nentry:\n  ret void\n}\nfn @b() -> void {\nentry:\n  ret void\n}\n",
    )
    .expect("đọc");
    let other = gt_glir::parse("glir 1\nfn @h() -> void {\nentry:\n  ret void\n}\n").expect("đọc");
    let lh = gt_glirllvm::lower(&ctx, &tm, &other, &opts).expect("hạ");
    let v = gt_glirllvm::check_abort_cover(&two, &lh, &|g| g.to_string(), false);
    for n in ["a", "b"] {
        assert!(
            v.iter()
                .any(|x| x.starts_with(n) && x.contains("không có trong module LLVM")),
            "{n}: {v:?}"
        );
    }
    // có hàm vào: `gt_entry`/`main` của C KHÔNG phải hàm lạ
    let mn = gt_glir::parse("glir 1\nfn @m() -> i64 {\nentry:\n  ret i64 i64 0\n}\n").expect("đọc");
    let with_entry = gt_glirllvm::Opts {
        entry: Some(gt_glirllvm::Entry {
            main: "m".into(),
            report: Some(true),
            dev_checks: false,
        }),
        ..gt_glirllvm::Opts::default()
    };
    let le = gt_glirllvm::lower(&ctx, &tm, &mn, &with_entry).expect("hạ");
    let v = gt_glirllvm::check_abort_cover(&mn, &le, &|g| g.to_string(), true);
    assert!(v.is_empty(), "{v:?}");
}

/// FB-V3-36c (quyết định Opus 2026-12-01): chốt (d)-tương đương không được suy "có hàm vào" từ chính module LLVM nó kiểm — người gọi khai
/// `has_entry`. Bộ hạ quên `gt_entry`/`main` khi được yêu cầu, hoặc tự phát chúng khi không được yêu cầu, đều phải bị bắt.
#[test]
fn the_abort_cover_takes_the_entry_expectation_from_the_caller_v3_36c() {
    let mn = gt_glir::parse("glir 1\nfn @m() -> i64 {\nentry:\n  ret i64 i64 0\n}\n").expect("đọc");
    let tm = gt_glirllvm::target_machine().expect("tm");
    let ctx = Context::create();
    let with_entry = gt_glirllvm::Opts {
        entry: Some(gt_glirllvm::Entry {
            main: "m".into(),
            report: Some(true),
            dev_checks: false,
        }),
        ..gt_glirllvm::Opts::default()
    };
    let no_entry = gt_glirllvm::lower(&ctx, &tm, &mn, &gt_glirllvm::Opts::default()).expect("hạ");
    let entry = gt_glirllvm::lower(&ctx, &tm, &mn, &with_entry).expect("hạ");
    // được yêu cầu hàm vào nhưng module thiếu ⇒ vi phạm
    let v = gt_glirllvm::check_abort_cover(&mn, &no_entry, &|g| g.to_string(), true);
    assert!(v.iter().any(|x| x.contains("tập hàm")), "{v:?}");
    // không được yêu cầu mà module có `gt_entry`/`main` ⇒ vi phạm
    let v = gt_glirllvm::check_abort_cover(&mn, &entry, &|g| g.to_string(), false);
    assert!(v.iter().any(|x| x.contains("tập hàm")), "{v:?}");
    // khớp ⇒ chấp nhận
    assert!(gt_glirllvm::check_abort_cover(&mn, &entry, &|g| g.to_string(), true).is_empty());
    assert!(gt_glirllvm::check_abort_cover(&mn, &no_entry, &|g| g.to_string(), false).is_empty());
}

/// ADR-P2-13 §4.3 (S11): `spawn_box.glir` hạ được qua verifier LLVM + `gt_guard::check_module` + chốt (d); `Opd::Func(@t)` thành địa chỉ hàm `@gt.tramp.k`
/// CHỈ làm đối số 0 của `call @gritrt_spawn`, lời gọi mang `!gt.obl E0501`; bước đệm giữ NGUYÊN tên GLIR (Guard coi là hàm hỗ trợ, không phải instance).
#[test]
fn spawn_box_lowers_clean_through_the_verifier_the_guard_and_the_abort_cover() {
    let (p, m) = samples()
        .into_iter()
        .find(|(p, _)| p.ends_with("spawn_box.glir"))
        .expect("mẫu spawn_box.glir");
    let tm = gt_glirllvm::target_machine().expect("tm");
    let ctx = Context::create();
    let names: std::collections::BTreeMap<String, (String, String)> =
        [("work", ("w.work", "work")), ("main", ("w.main", "main"))]
            .into_iter()
            .map(|(g, (s, r))| (g.to_string(), (s.to_string(), r.to_string())))
            .collect();
    let opts = gt_glirllvm::Opts {
        entry: None,
        guard: Some(gt_glirllvm::GuardMeta {
            attestation: "att-spawn-box".into(),
            names,
        }),
    };
    let lm = gt_glirllvm::lower(&ctx, &tm, &m, &opts).unwrap_or_else(|e| panic!("{p}: {e}"));
    let instances = vec!["w.work".to_string(), "w.main".to_string()];
    let input = gt_guard::GuardInput {
        attestation: "att-spawn-box",
        instances: &instances,
    };
    // V4-38b (Guard G10): như `gritc` (`compile`), thêm probe-stack cho mọi hàm có thân trước Guard
    let probe = ctx.create_string_attribute("probe-stack", "inline-asm");
    for f in lm.get_functions() {
        if f.count_basic_blocks() > 0 {
            f.add_attribute(gt_llvm::inkwell::attributes::AttributeLoc::Function, probe);
        }
    }
    let mut v = gt_guard::check_module(&lm, &input);
    v.extend(gt_glirllvm::check_abort_cover(
        &m,
        &lm,
        &|g| match g {
            "work" => "w.work".to_string(),
            "main" => "w.main".to_string(),
            other => other.to_string(),
        },
        false,
    ));
    assert!(v.is_empty(), "{v:?}");
    let ir = lm.print_to_string().to_string();
    let spawn_calls: Vec<&str> = ir
        .lines()
        .filter(|l| l.contains("call void @gritrt_spawn("))
        .collect();
    assert_eq!(spawn_calls.len(), 1, "{ir}");
    assert!(
        spawn_calls[0].contains("(ptr @gt.tramp.0, ptr %") && spawn_calls[0].contains("!gt.obl"),
        "{}",
        spawn_calls[0]
    );
    assert!(ir.contains("define void @gt.tramp.0(ptr"), "{ir}");
    // địa chỉ hàm CHỈ xuất hiện làm đối số 0 của lời gọi spawn (không lưu/so/đọc qua)
    assert_eq!(ir.matches("@gt.tramp.0").count(), 2, "{ir}");
}

/// §4.3: bảng ĐÓNG — `gritrt_spawn`/`gritrt_alloc` khai sai chữ ký vẫn bị từ chối (không nới thành "lỗi gì cũng được": đòi ĐÚNG lý do).
#[test]
fn spawn_and_alloc_declared_with_the_wrong_signature_are_refused_by_the_table() {
    let m = gt_glir::parse(
        "glir 1\ndeclare @gritrt_alloc(i32) -> ptr\nfn @f() -> void {\nentry:\n  ret void\n}\n",
    )
    .expect("đọc");
    assert!(lower_ir(&m).is_err_and(|e| e.contains("sai chữ ký")));
    let m = gt_glir::parse(
        "glir 1\ndeclare @gritrt_spawn(ptr, i64) -> void\nfn @f() -> void {\nentry:\n  ret void\n}\n",
    )
    .expect("đọc");
    assert!(lower_ir(&m).is_err_and(|e| e.contains("sai chữ ký")));
}

/// Vị trí sai của `fn @…` KHÔNG tới được bộ hạ: verifier GLIR (G0113) chặn trước, bộ hạ báo lỗi verifier (không phát mã).
#[test]
fn a_function_constant_outside_the_spawn_argument_never_reaches_the_lowering() {
    let m = gt_glir::parse(
        "glir 1\ndeclare @gritrt_alloc(i64) -> ptr\ndeclare @gritrt_spawn(ptr, ptr) -> void\nfn @gt.tramp.0(%b: ptr) -> void {\nentry:\n  ret void\n}\nfn @main() -> void {\nslot $s: {ptr}\nentry:\n  store ptr fn @gt.tramp.0, $s\n  ret void\n}\n",
    )
    .expect("đọc");
    assert!(lower_ir(&m).is_err_and(|e| e.contains("verifier") && e.contains("G0113")));
}

/// V4-36 (KHOÁ, không sửa mã): IRBuilder của LLVM còn gấp `fcmp` hai hằng và chuỗi `bin` hằng → `icmp`; `reachable`/`const_cond` của chốt (d)-tương đương
/// CHỈ gấp `i1` hằng và `icmp` hai hằng. Với GLIR dựng tay có điều kiện chốt thuộc các dạng kia, chốt (d) báo OAN (chặt hơn LLVM) — FAIL-CLOSED (từ chối, không
/// bao giờ chấp nhận thiếu abort). `gt-glirgen` không sinh các dạng này (điều kiện đi qua ô nhớ; 538 mẫu corpus + 3 mẫu nguồn thử riêng: 0 báo oan), nên không có hệ
/// quả quan sát được từ nguồn Grit. Nới phải bằng quyết định riêng (cần khớp CHÍNH XÁC luật gấp của IRBuilder, nếu gấp mạnh hơn LLVM thì chốt hụt).
#[test]
fn the_abort_cover_stays_fail_closed_on_constant_chains_it_does_not_fold_v4_36() {
    let tm = gt_glirllvm::target_machine().expect("tm");
    for (name, cond) in [
        (
            "fcmp",
            "  %c = fcmp olt f64 f64 0x3ff0000000000000, f64 0x4000000000000000\n",
        ),
        (
            "bin+icmp",
            "  %s = bin add i32 i32 1, i32 2\n  %c = icmp ult i32 %s, i32 5\n",
        ),
    ] {
        let g = gt_glir::parse(&format!(
            "glir 1\nfn @f() -> i8 {{\nentry:\n{cond}  condbr %c, ok, bad\nbad:\n  abort overflow\nok:\n  ret i8 i8 1\n}}\n"
        ))
        .expect("đọc");
        let ctx = Context::create();
        let lm = gt_glirllvm::lower(&ctx, &tm, &g, &gt_glirllvm::Opts::default()).expect("hạ");
        let v = gt_glirllvm::check_abort_cover(&g, &lm, &|g| g.to_string(), false);
        assert!(
            v.iter().any(|x| x.contains("gritrt_abort(1)")),
            "{name}: chốt (d) phải từ chối (chặt hơn IRBuilder), không được chấp nhận: {v:?}"
        );
    }
    // đối chứng: `icmp` hai hằng LÀ dạng được gấp (FB-P2-06) ⇒ chốt chết hợp lệ, không báo
    let g = gt_glir::parse(
        "glir 1\nfn @f() -> i8 {\nentry:\n  %c = icmp ult i32 i32 1, i32 2\n  condbr %c, ok, bad\nbad:\n  abort overflow\nok:\n  ret i8 i8 1\n}\n",
    )
    .expect("đọc");
    let ctx = Context::create();
    let lm = gt_glirllvm::lower(&ctx, &tm, &g, &gt_glirllvm::Opts::default()).expect("hạ");
    assert!(gt_glirllvm::check_abort_cover(&g, &lm, &|g| g.to_string(), false).is_empty());
}

#[test]
fn gl9_reserved_symbols() {
    let tm = gt_glirllvm::target_machine().unwrap();
    let mut accepted = Vec::new();
    for (sym, data) in [
        ("glir.g.s0", "global @s0 = 61\n"),
        (
            "glir.s.x",
            "static @x = i32 init @init\nfn @init() -> i32 {\nentry:\n  ret i32 i32 1\n}\n",
        ),
        ("gt.attestation", ""),
        ("gt.foo", ""),
        ("glir.g.outside", "global @outside = 2f6574632f78\n"),
        ("glir.free", ""),
    ] {
        let m = gt_glir::parse(&format!(
            "glir 1\n{data}fn @{sym}() -> void {{\nentry:\n  ret void\n}}\n"
        ))
        .unwrap();
        let mut opts = gt_glirllvm::Opts::default();
        if sym == "gt.attestation" {
            opts.guard = Some(gt_glirllvm::GuardMeta {
                attestation: "a".into(),
                names: [(sym.into(), (sym.into(), "f".into()))].into(),
            });
        }
        let ctx = Context::create();
        match gt_glirllvm::lower(&ctx, &tm, &m, &opts) {
            Ok(_) => accepted.push(sym),
            Err(e) => assert!(e.starts_with("GL9"), "{sym}: {e}"),
        }
    }
    assert!(accepted.is_empty(), "lọt {accepted:?}");
}

#[test]
fn gl9_trampoline_and_separate_namespaces() {
    let m = gt_glir::parse("glir 1\nglobal @x = 61\nfn @x() -> void {\nentry:\n  ret void\n}\nfn @gt.tramp.0(%b: ptr) -> void {\nentry:\n  ret void\n}\n").unwrap();
    let ctx = Context::create();
    let tm = gt_glirllvm::target_machine().unwrap();
    let lm = gt_glirllvm::lower(&ctx, &tm, &m, &Default::default()).unwrap();
    assert!(lm.get_function("x").is_some());
    assert!(lm.get_global("glir.g.x").is_some());
    assert!(lm.get_function("gt.tramp.0").is_some());
}

#[test]
fn gl9_guard_rejects_duplicate_and_truncated_symbols() {
    let m = gt_glir::parse(
        "glir 1\nfn @f() -> void {\nentry:\n  ret void\n}\nfn @g() -> void {\nentry:\n  ret void\n}\n",
    )
    .unwrap();
    let tm = gt_glirllvm::target_machine().unwrap();
    // Trùng phải bị chặn trước khi tạo hàm. Tên bị C cắt tại NUL chỉ lộ ở hậu điều kiện.
    for (sym, reason) in [("x", "GL9 symbol"), ("y\0z", "GL9 LLVM đổi tên")] {
        let ctx = Context::create();
        let opts = gt_glirllvm::Opts {
            entry: None,
            guard: Some(gt_glirllvm::GuardMeta {
                attestation: "a".into(),
                names: [
                    ("f".into(), ("x".into(), "f".into())),
                    ("g".into(), (sym.into(), "g".into())),
                ]
                .into(),
            }),
        };
        let result = gt_glirllvm::lower(&ctx, &tm, &m, &opts).map(|_| ());
        assert!(result.unwrap_err().starts_with(reason));
    }
}
