"""Kiểm tra tính tổng quát của vùng khi chọn impl qua trait."""
import subprocess
import sys
import tempfile
from pathlib import Path


def cases():
    hold = "▢ Hold<'s> { p: &'s i32 }"
    for trait, body in [
        ("Copy", ""), ("Eq", ""), ("Clone", ""), ("Drop", "ƒ drop(&!self) ! ∅ { }"),
        ("Ord", "ƒ cmp(&self, o: &Self) → Ordering ! ∅ { Ordering::Equal }"),
    ]:
        decl = "⊏ Clone { }" if trait == "Clone" else ""
        yield trait, False, f"{decl}\n{hold}\n⊐ {trait} for Hold<'static> {{ {body} }}"
    for name, params, ty, valid in [
        ("nested", "", "B<&'static i32>", False),
        ("repeat", "<'a>", "B<(&'a i32, &'a i32)>", False),
        ("distinct", "<'a, 'b>", "B<(&'a i32, &'b i32)>", True),
        ("generic", "<T>", "B<T>", True),
    ]:
        yield name, valid, f"""⊏ Tr {{ }}
▢ B<T> {{ x: T }}
⊐ {params} Tr for {ty} {{ }}
ƒ use_it<T: Tr>(t: T) ! ∅ {{ }}
ƒ probe(x: &i32) ! ∅ {{ use_it(B {{ x: x }}) }}
""" if name == "generic" else f"⊏ Tr {{ }}\n▢ B<T> {{ x: T }}\n⊐ {params} Tr for {ty} {{ }}"
    lts = ("", "'a ", "'static ")
    for t1 in lts:
        for t2 in lts:
            for i1 in lts:
                for i2 in lts:
                    if t1 == t2 == "'a " or i1 == i2 == "'a ":
                        continue
                    ok = all(i != "'static " or t == i for t, i in ((t1, i1), (t2, i2)))
                    yield f"static{t1}{t2}{i1}{i2}", ok, f"""⊏ Tr {{ ƒ two<'a>(&self, x: &{t1}i32, y: &{t2}i32) → i32 ! ∅; }}
▢ U {{ n: i32 }}
⊐ Tr for U {{ ƒ two<'a>(&self, x: &{i1}i32, y: &{i2}i32) → i32 ! ∅ {{ *x }} }}"""
    for result in ("Self", "Option<Self>", "(Self, i32)", "[Self; 1]"):
        for extra in ("", ", y: &i32", ", y: &!Self"):
            for lt in ("'s", "'a", "'static"):
                yield result + extra + lt, lt == "'a", f"""{hold}
⊏ Tr {{ ƒ make<'a>(x: &'a i32{extra}) → {result} ! {{div}}; }}
⊐ <'s> Tr for Hold<'s> {{
  ƒ make<'a>(x: &{lt} i32{extra}) → {result} ! {{div}} {{ core::exit(0u32) }}
}}"""


def check(gritc):
    failures = 0
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "probe.gt"
        for count, (name, valid, source) in enumerate(cases(), 1):
            path.write_text(source + "\nƒ main() → i32 ! ∅ { 0 }\n", encoding="utf8")
            run = subprocess.run([gritc, "check", path, "--json"], capture_output=True, text=True)
            log = run.stdout + run.stderr
            if run.returncode != int(not valid) or (not valid and "E0311" not in log):
                failures += 1
                print(name, run.returncode, log[:250])
    print(count, "cases,", failures, "failures")
    return int(bool(failures))


if __name__ == "__main__":
    sys.exit(check(sys.argv[1]))
