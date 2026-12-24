#![cfg(feature = "llvm")]
#[path = "support/libo.rs"]
mod libo;
#[test]
fn bigint_matches_python() {
    let script = r#"
import random
rng=random.Random(40)
B=1<<32
edges=[0,1,B-1,B,B+1,B*B-1,B*B,B*B+1,2**512-1]
pairs=[(x,y) for x in edges for y in edges]
# High limbs predict 2 but the true quotient is 1.
for low in [1,B//2,B-1]:
    y=B*B//2+low
    pairs.append((2*y-1,y))
for i in range(3000):
    x=rng.getrandbits(rng.randrange(1,193))
    y=rng.getrandbits(rng.randrange(1,129))
    pairs.append((x,y))
for x,y in pairs:
    print(x,y)
    print(x+y,x-y if x>=y else '-',x*y,x//y if y else '-',x%y if y else '-',x**3,pow(x,3,y) if y else '-',1+(x>y)-(x<y),x if x<B*B else '-')
"#;
    let r = std::process::Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args(["-c", script])
        .output()
        .unwrap();
    assert!(r.status.success());
    let data = String::from_utf8(r.stdout).unwrap();
    let mut input = String::new();
    let mut lines = data.lines();
    let mut expected = vec![];
    while let Some(pair) = lines.next() {
        input += pair;
        input.push('\n');
        expected.push(lines.next().unwrap());
    }
    assert_eq!(expected.len(), 3084);
    let got = libo::run(
        "bigint",
        r#"
ƒ emit<'a>(a:&'a Arena,out:&Cap<Out>,v:&bigint::Nat<'a>) ! {mem,io} {
 μbuf_ ≔ Vec::new(a); bigint::decimal_into(a,&!buf_,v); out.write_bytes(buf_.as_slice()); out.write_str(" ");
}
ƒ row(a:&Arena,out:&Cap<Out>,s:&str,t:&str) ! {io,mem,div} {
 x ≔ ⌥ bigint::parse(a,s) { Ok(v) ↦ v, Err(_) ↦ core::abort("x") };
 y ≔ ⌥ bigint::parse(a,t) { Ok(v) ↦ v, Err(_) ↦ core::abort("y") };
 sum_ ≔ bigint::add(a,&x,&y); emit(a,out,&sum_);
 ⌥ bigint::sub(a,&x,&y) { Some(v) ↦ emit(a,out,&v), None ↦ out.write_str("- ") }
 product ≔ bigint::mul(a,&x,&y); emit(a,out,&product);
 ⌥ bigint::div_rem(a,&x,&y) { Some(d) ↦ { emit(a,out,&d.quotient); emit(a,out,&d.remainder); }, None ↦ out.write_str("- - ") }
 cube ≔ bigint::pow(a,&x,3u32); emit(a,out,&cube);
 ⌥ bigint::mod_pow(a,&x,3u32,&y) { Some(v) ↦ emit(a,out,&v), None ↦ out.write_str("- ") }
 out.write_u64((1i32 + bigint::compare(&x,&y)) as u64); out.write_str(" ");
 ⌥ bigint::to_u64(&x) { Some(v) ↦ out.write_u64(v), None ↦ out.write_str("-") }
 out.write_str("\n");
}
"#,
        &input,
    );
    let got = String::from_utf8(got).unwrap();
    assert_eq!(got.lines().count(), expected.len());
    for (i, (x, y)) in got.lines().zip(expected).enumerate() {
        assert_eq!(x, y, "{}", input.lines().nth(i).unwrap());
    }
}
