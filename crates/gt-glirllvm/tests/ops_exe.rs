//! Từng LỆNH GLIR (số nguyên mọi độ rộng có trong Grit, so sánh, select, ép kiểu, f64) qua bộ hạ GLIR→LLVM ra EXE THẬT, so với thông dịch GLIR
//! trên đầu vào biên. Mỗi phép một exe: `@op(%a, %b)` là hàm riêng (máy chạy thật, không gập hằng), `main` gọi nó với mọi cặp đầu vào mà
//! thông dịch GLIR KHÔNG báo `Ub` (chia 0, dịch ≥ độ rộng, `fptosi` ngoài miền… — những đầu vào đó bước hạ phải chặn TRƯỚC, không thuộc phép),
//! gộp kết quả thành một `i64` (NaN f64 chuẩn hoá trong GLIR trước khi gộp, như quy tắc so của ADR-P2-02 Q1). Cùng `i64` ⇔ khớp.
mod support;
use gt_glir::interp::{Outcome, run_module};
use gt_glir::{
    BinOp, Block, CastOp, CmpPred, FBinOp, FCmpPred, FUnOp, Func, Inst, Module, Opd, Term, Ty,
};
use gt_llvm::inkwell::context::Context;

#[derive(Clone)]
enum Op {
    Bin(BinOp, Ty),
    Cmp(CmpPred, Ty),
    Sel(Ty),
    Cast(CastOp, Ty, Ty),
    FBin(FBinOp),
    FUn(FUnOp),
    FCmp(FCmpPred),
}

fn val(s: &str) -> Opd {
    Opd::Val(s.into())
}

fn int_edges(t: &Ty) -> Vec<i128> {
    let w = t.bits().expect("nguyên");
    let max = if w == 128 {
        i128::MAX
    } else {
        (1i128 << (w - 1)) - 1
    };
    let min = if w == 128 {
        i128::MIN
    } else {
        -(1i128 << (w - 1))
    };
    let mut v = vec![
        0,
        1,
        -1,
        2,
        -2,
        3,
        7,
        -7,
        31,
        33,
        max,
        min,
        max - 1,
        min + 1,
        100,
        -100,
    ];
    if w == 128 {
        // vượt 64 bit: biên chia dài 128 bit (số chia/bị chia nằm ở nửa cao, bit 63/64, âm lớn)
        v.extend([
            1i128 << 64,
            (1i128 << 64) - 1,
            -(1i128 << 64),
            (1i128 << 64) + 1,
            1i128 << 100,
            0x1234_5678_9abc_def0_1357_9bdf_0246_8aceu128 as i128,
            -0x0fed_cba9_8765_4321_0123_4567_89ab_cdefi128,
        ]);
    }
    if w >= 32 {
        v.extend([65_537, -1_000_003, 0x7fff_0000]);
    }
    if w == 1 {
        v = vec![0, 1];
    }
    v
}

fn f64_edges() -> Vec<u64> {
    [
        0.0f64,
        -0.0,
        1.5,
        -2.25,
        3.0,
        1e300,
        -1e-300,
        9.2e18,
        -9.3e18,
        4.5e15,
        0.1,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        5e-324,
        2147483647.9,
        -2147483648.5,
    ]
    .iter()
    .map(|x| x.to_bits())
    .collect()
}

/// (kiểu a, kiểu b, kiểu kết quả, lệnh %r = … trên %a %b)
fn shape(op: &Op) -> (Ty, Option<Ty>, Ty, Inst) {
    let (a, b) = (val("a"), val("b"));
    match op {
        Op::Bin(o, t) => (
            t.clone(),
            Some(t.clone()),
            t.clone(),
            Inst::Bin {
                d: "r".into(),
                op: *o,
                ty: t.clone(),
                a,
                b,
            },
        ),
        Op::Cmp(p, t) => (
            t.clone(),
            Some(t.clone()),
            Ty::I1,
            Inst::ICmp {
                d: "r".into(),
                pred: *p,
                ty: t.clone(),
                a,
                b,
            },
        ),
        Op::Sel(t) => (
            Ty::I1,
            Some(t.clone()),
            t.clone(),
            Inst::Select {
                d: "r".into(),
                ty: t.clone(),
                c: a,
                a: b,
                b: Opd::Int(t.clone(), 5),
            },
        ),
        Op::Cast(o, f, to) => (
            f.clone(),
            None,
            to.clone(),
            Inst::Cast {
                d: "r".into(),
                op: *o,
                from: f.clone(),
                v: a,
                to: to.clone(),
            },
        ),
        Op::FBin(o) => (
            Ty::F64,
            Some(Ty::F64),
            Ty::F64,
            Inst::FBin {
                d: "r".into(),
                op: *o,
                ty: Ty::F64,
                a,
                b,
            },
        ),
        Op::FUn(o) => (
            Ty::F64,
            None,
            Ty::F64,
            Inst::FUn {
                d: "r".into(),
                op: *o,
                ty: Ty::F64,
                v: a,
            },
        ),
        Op::FCmp(p) => (
            Ty::F64,
            Some(Ty::F64),
            Ty::I1,
            Inst::FCmp {
                d: "r".into(),
                pred: *p,
                ty: Ty::F64,
                a,
                b,
            },
        ),
    }
}

fn opd_of(t: &Ty, x: u128) -> Opd {
    if *t == Ty::F64 {
        Opd::F64(x as u64)
    } else {
        Opd::Int(t.clone(), x as i128)
    }
}

fn inputs(t: &Ty) -> Vec<u128> {
    if *t == Ty::F64 {
        f64_edges().into_iter().map(u128::from).collect()
    } else {
        int_edges(t).into_iter().map(|v| v as u128).collect()
    }
}

/// `@op` + `main` gộp mọi lời gọi hợp lệ; `None` nếu không còn cặp nào
fn module(op: &Op) -> Option<(Module, usize)> {
    let (ta, tb, tr, inst) = shape(op);
    let mut params = vec![("a".to_string(), ta.clone())];
    if let Some(tb) = &tb {
        params.push(("b".to_string(), tb.clone()));
    }
    let f = Func {
        name: "op".into(),
        params,
        ret: tr.clone(),
        slots: vec![],
        blocks: vec![Block {
            name: "entry".into(),
            insts: vec![inst],
            term: Term::Ret(Some((tr.clone(), val("r")))),
        }],
    };
    let single = Module {
        globals: vec![],
        statics: vec![],
        decls: vec![],
        funcs: vec![f.clone()],
    };
    let mut pairs: Vec<Vec<u128>> = Vec::new();
    for x in inputs(&ta) {
        match &tb {
            None => pairs.push(vec![x]),
            Some(tb) => {
                for y in inputs(tb) {
                    pairs.push(vec![x, y]);
                }
            }
        }
    }
    let mut insts = Vec::new();
    let mut acc = Opd::Int(Ty::I64, 0x1234_5678);
    let mut n = 0usize;
    for (k, p) in pairs.iter().enumerate() {
        if matches!(
            run_module(&single, "op", p, 1000),
            Outcome::Ub(_) | Outcome::OutOfFuel
        ) {
            continue;
        }
        n += 1;
        let tys: Vec<Ty> = std::iter::once(ta.clone()).chain(tb.clone()).collect();
        let args: Vec<Opd> = p.iter().zip(&tys).map(|(x, t)| opd_of(t, *x)).collect();
        let r = format!("r{k}");
        insts.push(Inst::Call {
            d: Some(r.clone()),
            ret: tr.clone(),
            callee: "op".into(),
            args,
        });
        // kết quả → i64
        let x = format!("x{k}");
        match &tr {
            Ty::F64 => {
                let u = format!("u{k}");
                let c = format!("c{k}");
                insts.push(Inst::FCmp {
                    d: u.clone(),
                    pred: FCmpPred::Uno,
                    ty: Ty::F64,
                    a: val(&r),
                    b: val(&r),
                });
                insts.push(Inst::Select {
                    d: c.clone(),
                    ty: Ty::F64,
                    c: val(&u),
                    a: Opd::F64(0x7ff8_0000_0000_0000),
                    b: val(&r),
                });
                insts.push(Inst::Cast {
                    d: x.clone(),
                    op: CastOp::BitCast,
                    from: Ty::F64,
                    v: val(&c),
                    to: Ty::I64,
                });
            }
            Ty::I64 => insts.push(Inst::Bin {
                d: x.clone(),
                op: BinOp::Add,
                ty: Ty::I64,
                a: val(&r),
                b: Opd::Int(Ty::I64, 0),
            }),
            Ty::I128 => {
                let h = format!("h{k}");
                let lo = format!("lo{k}");
                let hi = format!("hi{k}");
                insts.push(Inst::Cast {
                    d: lo.clone(),
                    op: CastOp::Trunc,
                    from: Ty::I128,
                    v: val(&r),
                    to: Ty::I64,
                });
                insts.push(Inst::Bin {
                    d: h.clone(),
                    op: BinOp::LShr,
                    ty: Ty::I128,
                    a: val(&r),
                    b: Opd::Int(Ty::I128, 64),
                });
                insts.push(Inst::Cast {
                    d: hi.clone(),
                    op: CastOp::Trunc,
                    from: Ty::I128,
                    v: val(&h),
                    to: Ty::I64,
                });
                insts.push(Inst::Bin {
                    d: x.clone(),
                    op: BinOp::Xor,
                    ty: Ty::I64,
                    a: val(&lo),
                    b: val(&hi),
                });
            }
            t => insts.push(Inst::Cast {
                d: x.clone(),
                op: CastOp::ZExt,
                from: t.clone(),
                v: val(&r),
                to: Ty::I64,
            }),
        }
        let m = format!("m{k}");
        let s = format!("s{k}");
        insts.push(Inst::Bin {
            d: m.clone(),
            op: BinOp::Mul,
            ty: Ty::I64,
            a: acc,
            b: Opd::Int(Ty::I64, 1_000_003),
        });
        insts.push(Inst::Bin {
            d: s.clone(),
            op: BinOp::Add,
            ty: Ty::I64,
            a: val(&m),
            b: val(&x),
        });
        acc = val(&s);
    }
    if n == 0 {
        return None;
    }
    let main = Func {
        name: "gmain".into(),
        params: vec![],
        ret: Ty::I64,
        slots: vec![],
        blocks: vec![Block {
            name: "entry".into(),
            insts,
            term: Term::Ret(Some((Ty::I64, acc))),
        }],
    };
    Some((
        Module {
            globals: vec![],
            statics: vec![],
            decls: vec![],
            funcs: vec![f, main],
        },
        n,
    ))
}

fn ops() -> Vec<Op> {
    use BinOp as B;
    use CmpPred as P;
    let ints = [Ty::I8, Ty::I16, Ty::I32, Ty::I64];
    let mut v = Vec::new();
    for t in &ints {
        for o in [
            B::Add,
            B::Sub,
            B::Mul,
            B::UDiv,
            B::SDiv,
            B::URem,
            B::SRem,
            B::And,
            B::Or,
            B::Xor,
            B::Shl,
            B::LShr,
            B::AShr,
        ] {
            v.push(Op::Bin(o, t.clone()));
        }
        for p in [
            P::Eq,
            P::Ne,
            P::Ult,
            P::Ule,
            P::Ugt,
            P::Uge,
            P::Slt,
            P::Sle,
            P::Sgt,
            P::Sge,
        ] {
            v.push(Op::Cmp(p, t.clone()));
        }
        v.push(Op::Sel(t.clone()));
    }
    for o in [
        B::Add,
        B::Sub,
        B::Mul,
        B::UDiv,
        B::SDiv,
        B::URem,
        B::SRem,
        B::And,
        B::Or,
        B::Xor,
        B::Shl,
        B::LShr,
        B::AShr,
    ] {
        v.push(Op::Bin(o, Ty::I128));
    }
    v.push(Op::Cmp(P::Slt, Ty::I128));
    v.push(Op::Cmp(P::Ult, Ty::I128));
    for o in [B::And, B::Or, B::Xor] {
        v.push(Op::Bin(o, Ty::I1));
    }
    let all = [Ty::I1, Ty::I8, Ty::I16, Ty::I32, Ty::I64, Ty::I128];
    for f in &all {
        for t in &all {
            let (fb, tb) = (f.bits().unwrap_or(0), t.bits().unwrap_or(0));
            if tb > fb {
                v.push(Op::Cast(CastOp::ZExt, f.clone(), t.clone()));
                v.push(Op::Cast(CastOp::SExt, f.clone(), t.clone()));
            } else if tb < fb {
                v.push(Op::Cast(CastOp::Trunc, f.clone(), t.clone()));
            }
        }
    }
    for t in [Ty::I8, Ty::I32, Ty::I64] {
        v.push(Op::Cast(CastOp::SIToFP, t.clone(), Ty::F64));
        v.push(Op::Cast(CastOp::UIToFP, t.clone(), Ty::F64));
        v.push(Op::Cast(CastOp::FPToSI, Ty::F64, t.clone()));
    }
    v.push(Op::Cast(CastOp::BitCast, Ty::I64, Ty::F64));
    v.push(Op::Cast(CastOp::BitCast, Ty::F64, Ty::I64));
    for o in [FBinOp::Add, FBinOp::Sub, FBinOp::Mul, FBinOp::Div] {
        v.push(Op::FBin(o));
    }
    v.push(Op::FUn(FUnOp::Neg));
    v.push(Op::FUn(FUnOp::Sqrt));
    for p in [
        FCmpPred::Oeq,
        FCmpPred::Olt,
        FCmpPred::Ole,
        FCmpPred::Ogt,
        FCmpPred::Oge,
        FCmpPred::Une,
        FCmpPred::Uno,
    ] {
        v.push(Op::FCmp(p));
    }
    v
}

#[test]
fn every_scalar_instruction_runs_the_same_as_the_glir_interpreter() {
    let dir = std::env::temp_dir().join(format!("gt-glirllvm-ops-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    let tm = gt_glirllvm::target_machine().expect("tm");
    let (mut exes, mut calls) = (0usize, 0usize);
    let mut bad = Vec::new();
    for (i, op) in ops().iter().enumerate() {
        let Some((m, n)) = module(op) else { continue };
        let want = match run_module(&m, "gmain", &[], 10_000_000) {
            Outcome::Value(Some(x)) => (x as u64 as i64).to_string(),
            o => panic!("thông dịch main của phép #{i}: {o:?}"),
        };
        let ctx = Context::create();
        let opts = gt_glirllvm::Opts {
            entry: Some(gt_glirllvm::Entry {
                main: "gmain".into(),
                report: Some(true),
                dev_checks: false,
            }),
            guard: None,
        };
        let lm = gt_glirllvm::lower(&ctx, &tm, &m, &opts).expect("hạ");
        let obj = gt_glirllvm::emit_object(&tm, &lm).expect("object");
        let stem = format!("op{i}");
        gt_driver::native::link_object(&obj, &dir.join(format!("{stem}.g.exe"))).expect("liên kết");
        let r = support::run(&dir, &stem, "g");
        exes += 1;
        calls += n;
        if r.end != gt_driver::RunEnd::Normal || r.value.as_deref() != Some(want.as_str()) {
            bad.push(format!(
                "phép #{i}: exe {r:?}, thông dịch GLIR {want}\n{}",
                gt_glir::print(&m)
                    .lines()
                    .take(6)
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    println!("GLIR→LLVM từng lệnh: {exes} exe, {calls} lời gọi hợp lệ");
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
    assert!(exes >= 100, "{exes}");
}
