//! Chuẩn hoá BẬC 1 cho phép đo "IR trùng" giữa hai đường hạ (ADR-P2-02 điều kiện (i), Q6). Bậc 0 (`normalized_functions` ở `mod.rs`) chỉ đổi
//! tên + bỏ metadata/thuộc tính + bỏ `alloca` chết. Bậc 1 thêm từng LUẬT dưới đây, MỖI LUẬT là một PHÉP BIẾN ĐỔI GIỮ NGỮ NGHĨA của LLVM IR
//! (lập luận ở chú thích từng luật; tóm tắt ở `docs/PHASE2_ADR_DRAFTS.md`, ADR-P2-02 "Q6b"). Luật được áp NHƯ NHAU cho cả hai phía, nên
//! "trùng sau bậc 1" ⇒ hai hàm tương đương (với điều kiện mỗi luật đúng). Luật CHỈ được thêm khi có lập luận; luật nào điều kiện không chắc
//! thì KHÔNG bắn (fail-closed về phía "khác"). Không có luật nào nhìn vào tên hàm/symbol hay đường hạ nào sinh ra IR.
//!
//! Hình thức: thân hàm đã qua bậc 0 (`%vN` cho mọi giá trị/khối, mỗi lệnh một dòng, đã bỏ thụt lề). Luật làm việc trên chuỗi lệnh (không dựng
//! lại module LLVM) — nhỏ, tất định; tên mới sinh ra dạng `%n.K` rồi được đánh số lại sau mỗi luật.
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Một hàm: dòng đầu (`define <kiểu>`), các khối (nhãn, lệnh). `switch` nhiều dòng được gộp thành MỘT lệnh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fun {
    head: String,
    blocks: Vec<(String, Vec<String>)>,
    fresh: usize,
}

/// Các luật theo thứ tự áp (cộng dồn). Tên dùng trong báo cáo đo.
/// luật: (tên, phép biến đổi tại chỗ)
pub type Rule = (&'static str, fn(&mut Fun));

pub const RULES: [Rule; 16] = [
    ("zst", zst),
    ("switch", switch),
    ("constbr", constbr),
    ("ovf", ovf),
    ("evfold", evfold),
    ("aggstore", aggstore),
    ("deadslot", dead_slot),
    ("spill", spill),
    ("loadsplit", loadsplit),
    ("gep0", gep0),
    ("arrgep", arrgep),
    ("dead", dead),
    ("blocks", merge_blocks),
    ("sinkgep", sinkgep),
    ("order", block_order),
    ("allocas", alloca_order),
];

impl Fun {
    /// Từ thân đã chuẩn hoá bậc 0 (chuỗi các dòng, dòng đầu là `define …`).
    #[must_use]
    pub fn parse(text: &str) -> Fun {
        let mut lines = text.lines();
        let head = lines.next().unwrap_or("").to_string();
        let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
        let mut sw: Option<String> = None;
        for l in lines {
            if let Some(s) = &mut sw {
                s.push(' ');
                s.push_str(l);
                if l == "]" {
                    let s = sw.take().unwrap_or_default();
                    push_inst(&mut blocks, s);
                }
                continue;
            }
            if is_label(l) {
                blocks.push((l[..l.len() - 1].to_string(), Vec::new()));
            } else if l.starts_with("switch ") && l.ends_with('[') {
                sw = Some(l.to_string());
            } else {
                push_inst(&mut blocks, l.to_string());
            }
        }
        Fun {
            head,
            blocks,
            fresh: 0,
        }
    }

    /// In lại (đã đánh số lại tên theo thứ tự xuất hiện).
    #[must_use]
    pub fn print(&self) -> String {
        let mut map: HashMap<String, usize> = HashMap::new();
        let mut out = vec![self.head.clone()];
        for (lbl, insts) in &self.blocks {
            out.push(format!("{}:", rename_tokens(lbl, &mut map)));
            for i in insts {
                out.push(rename_tokens(i, &mut map));
            }
        }
        out.join("\n")
    }

    fn fresh(&mut self) -> String {
        self.fresh += 1;
        format!("%n.{}", self.fresh)
    }

    fn all_insts(&self) -> impl Iterator<Item = &String> {
        self.blocks.iter().flat_map(|(_, i)| i.iter())
    }

    /// số lần mỗi tên xuất hiện như TOÁN HẠNG (không tính chỗ định nghĩa, có tính nhãn trong lệnh)
    fn use_counts(&self) -> HashMap<String, usize> {
        let mut c: HashMap<String, usize> = HashMap::new();
        for i in self.all_insts() {
            let d = def(i);
            for t in tokens(i) {
                if Some(t) != d {
                    *c.entry(t.to_string()).or_default() += 1;
                }
            }
        }
        c
    }

    /// thay mọi lần dùng của các tên theo `m` (định nghĩa bị xoá riêng)
    fn subst(&mut self, m: &HashMap<String, String>) {
        if m.is_empty() {
            return;
        }
        let resolve = |t: &str| -> String {
            let mut cur = t.to_string();
            let mut n = 0;
            while let Some(x) = m.get(&cur) {
                cur.clone_from(x);
                n += 1;
                if n > m.len() {
                    break;
                }
            }
            cur
        };
        for (_, insts) in &mut self.blocks {
            for i in insts.iter_mut() {
                *i = map_tokens(i, &|t| resolve(t));
            }
        }
    }

    fn defs(&self) -> HashMap<String, String> {
        let mut m = HashMap::new();
        for i in self.all_insts() {
            if let Some(d) = def(i) {
                m.insert(d.to_string(), i.clone());
            }
        }
        m
    }
}

/// Áp `k` luật đầu (cộng dồn) và in. `k = 0` ⇒ chỉ in lại bậc 0.
#[must_use]
pub fn normalize(text: &str, k: usize) -> String {
    let mut f = Fun::parse(text);
    for (_, r) in RULES.iter().take(k) {
        r(&mut f);
        f = Fun::parse(&f.print());
    }
    f.print()
}

/// Mọi mức cộng dồn: phần tử `j` = sau `j` luật (`0..=RULES.len()`).
#[must_use]
pub fn normalize_all(text: &str) -> Vec<String> {
    let mut f = Fun::parse(text);
    let mut out = vec![f.print()];
    for (_, r) in &RULES {
        r(&mut f);
        let s = f.print();
        f = Fun::parse(&s);
        out.push(s);
    }
    out
}

fn push_inst(blocks: &mut Vec<(String, Vec<String>)>, s: String) {
    if blocks.is_empty() {
        blocks.push(("%entry".to_string(), Vec::new()));
    }
    if let Some(b) = blocks.last_mut() {
        b.1.push(s);
    }
}

fn is_label(l: &str) -> bool {
    l.starts_with('%') && l.ends_with(':') && !l.contains(' ')
}

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '$' | '-')
}

/// các tên `%x` trong một dòng
fn tokens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let mut j = i + 1;
            while j < b.len() && name_char(b[j] as char) {
                j += 1;
            }
            out.push(&s[i..j]);
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn map_tokens(s: &str, f: &dyn Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    let mut last = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let mut j = i + 1;
            while j < b.len() && name_char(b[j] as char) {
                j += 1;
            }
            out.push_str(&s[last..i]);
            out.push_str(&f(&s[i..j]));
            i = j;
            last = j;
        } else {
            i += 1;
        }
    }
    out.push_str(&s[last..]);
    out
}

fn rename_tokens(s: &str, map: &mut HashMap<String, usize>) -> String {
    let cell = std::cell::RefCell::new(map);
    map_tokens(s, &|t| {
        let mut m = cell.borrow_mut();
        let n = m.len();
        format!("%v{}", *m.entry(t.to_string()).or_insert(n))
    })
}

/// tên được định nghĩa bởi lệnh (`%x = …`)
fn def(i: &str) -> Option<&str> {
    let (d, _) = i.split_once(" = ")?;
    (d.starts_with('%') && !d.contains(' ')).then_some(d)
}

fn rhs(i: &str) -> &str {
    match i.split_once(" = ") {
        Some((d, r)) if d.starts_with('%') && !d.contains(' ') => r,
        _ => i,
    }
}

fn is_term(i: &str) -> bool {
    i.starts_with("br ")
        || i.starts_with("ret ")
        || i == "ret void"
        || i.starts_with("switch ")
        || i == "unreachable"
}

fn succs(term: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = term;
    while let Some(p) = rest.find("label ") {
        rest = &rest[p + 6..];
        if let Some(t) = tokens(rest).first() {
            out.push((*t).to_string());
        }
    }
    out
}

/// `phi` đã tách: `d = phi ty [ v, %p ], …` (V4-49). Chỉ nhận dạng mà `parse_ty` đọc hết được; dạng khác (cờ fast-math, kiểu lạ, ô lồng nhau
/// không cân) ⇒ `None` và luật gọi nó TỪ CHỐI biến đổi (fail-closed: không viết lại cái không hiểu).
struct Phi {
    d: String,
    ty: String,
    entries: Vec<(String, String)>,
}

fn parse_phi(i: &str) -> Option<Phi> {
    let d = def(i)?.to_string();
    let r = rhs(i).strip_prefix("phi ")?;
    let (_, rest) = parse_ty(r)?;
    let ty = r[..r.len() - rest.len()].trim().to_string();
    let mut rest = rest.trim();
    let mut entries = Vec::new();
    loop {
        let inner = rest.strip_prefix('[')?;
        let mut depth = 1usize;
        let mut end = None;
        for (k, c) in inner.char_indices() {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(k);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end?;
        let (v, p) = inner[..end].trim().rsplit_once(", ")?;
        if !p.starts_with('%') || p.contains(' ') {
            return None;
        }
        entries.push((v.trim().to_string(), p.to_string()));
        rest = inner[end + 1..].trim_start();
        if rest.is_empty() {
            break;
        }
        rest = rest.strip_prefix(',')?.trim_start();
    }
    Some(Phi { d, ty, entries })
}

fn print_phi(p: &Phi) -> String {
    let es: Vec<String> = p
        .entries
        .iter()
        .map(|(v, b)| format!("[ {v}, {b} ]"))
        .collect();
    format!("{} = phi {} {}", p.d, p.ty, es.join(", "))
}

fn is_phi(i: &str) -> bool {
    rhs(i).starts_with("phi ")
}

/// Mọi `phi` của khối `name` đọc được? (khối không có `phi` ⇒ đúng). `name` không tồn tại ⇒ sai.
fn phis_parse(f: &Fun, name: &str) -> bool {
    f.blocks.iter().find(|b| b.0 == name).is_some_and(|b| {
        b.1.iter()
            .filter(|i| is_phi(i))
            .all(|i| parse_phi(i).is_some())
    })
}

/// Các ô `phi` của khối `target` nhắc tiền nhiệm `old` được thay bằng MỘT ô (cùng giá trị — LLVM đòi các cạnh trùng cùng giá trị) cho mỗi tiền nhiệm
/// mới trong `news` (mỗi CẠNH một ô).
fn retarget_phis(f: &mut Fun, target: &str, old: &str, news: &[String]) {
    let Some(b) = f.blocks.iter_mut().find(|b| b.0 == target) else {
        return;
    };
    for i in &mut b.1 {
        if !is_phi(i) {
            continue;
        }
        let Some(mut p) = parse_phi(i) else { continue };
        let Some(first) = p.entries.iter().position(|(_, b)| b == old) else {
            continue;
        };
        let v = p.entries[first].0.clone();
        let mut out = Vec::new();
        for (k, e) in p.entries.drain(..).enumerate() {
            if k == first {
                out.extend(news.iter().map(|n| (v.clone(), n.clone())));
            }
            if e.1 != old {
                out.push(e);
            }
        }
        p.entries = out;
        *i = print_phi(&p);
    }
}

/// Sau khi CFG mất cạnh/khối: mỗi `phi` giữ tối đa MỘT ô cho mỗi cạnh `tiền nhiệm → khối` còn lại (ô của khối đã bỏ hoặc cạnh đã gộp bị xoá).
/// Trả `false` nếu gặp `phi` không đọc được (người gọi hoàn nguyên).
fn prune_phis(f: &mut Fun) -> bool {
    let mut edges: HashMap<(String, String), usize> = HashMap::new();
    for (n, insts) in &f.blocks {
        if let Some(t) = insts.last() {
            for s in succs(t) {
                *edges.entry((n.clone(), s)).or_default() += 1;
            }
        }
    }
    for (bn, insts) in &mut f.blocks {
        for i in insts.iter_mut() {
            if !is_phi(i) {
                continue;
            }
            let Some(mut p) = parse_phi(i) else {
                return false;
            };
            let mut left: HashMap<String, usize> = HashMap::new();
            p.entries.retain(|(_, pred)| {
                let l = left.entry(pred.clone()).or_insert_with(|| {
                    edges.get(&(pred.clone(), bn.clone())).copied().unwrap_or(0)
                });
                if *l > 0 {
                    *l -= 1;
                    true
                } else {
                    false
                }
            });
            *i = print_phi(&p);
        }
    }
    true
}

// ---------------- kiểu LLVM (chỉ phần cần: cỡ/căn lề x86_64 để biết có đệm hay không) ----------------

#[derive(Clone, Debug, PartialEq, Eq)]
enum LTy {
    Int(u32),
    Ptr,
    Double,
    Struct(Vec<LTy>),
    Array(u64, Box<LTy>),
}

fn parse_ty(s: &str) -> Option<(LTy, &str)> {
    let s = s.trim_start();
    if let Some(r) = s.strip_prefix('{') {
        let mut r = r.trim_start();
        let mut fs = Vec::new();
        loop {
            if let Some(x) = r.strip_prefix('}') {
                return Some((LTy::Struct(fs), x));
            }
            let (t, x) = parse_ty(r)?;
            fs.push(t);
            r = x.trim_start();
            if let Some(x) = r.strip_prefix(',') {
                r = x.trim_start();
            }
        }
    }
    if let Some(r) = s.strip_prefix('[') {
        let (n, r) = r.split_once(" x ")?;
        let n: u64 = n.trim().parse().ok()?;
        let (t, r) = parse_ty(r)?;
        let r = r.trim_start().strip_prefix(']')?;
        return Some((LTy::Array(n, Box::new(t)), r));
    }
    if let Some(r) = s.strip_prefix("ptr") {
        return Some((LTy::Ptr, r));
    }
    if let Some(r) = s.strip_prefix("double") {
        return Some((LTy::Double, r));
    }
    let r = s.strip_prefix('i')?;
    let n = r.chars().take_while(char::is_ascii_digit).count();
    if n == 0 {
        return None;
    }
    let bits: u32 = r[..n].parse().ok()?;
    Some((LTy::Int(bits), &r[n..]))
}

fn show(t: &LTy) -> String {
    match t {
        LTy::Int(b) => format!("i{b}"),
        LTy::Ptr => "ptr".into(),
        LTy::Double => "double".into(),
        LTy::Struct(fs) if fs.is_empty() => "{}".into(),
        LTy::Struct(fs) => format!(
            "{{ {} }}",
            fs.iter().map(show).collect::<Vec<_>>().join(", ")
        ),
        LTy::Array(n, e) => format!("[{n} x {}]", show(e)),
    }
}

/// (cỡ, căn lề) theo DataLayout x86_64 (LLVM ≥ 18: i128 căn 16). Kiểu nguyên lạ ⇒ `None` (luật không bắn).
fn layout(t: &LTy) -> Option<(u64, u64)> {
    Some(match t {
        LTy::Int(1 | 8) => (1, 1),
        LTy::Int(16) => (2, 2),
        LTy::Int(32) => (4, 4),
        LTy::Int(64) | LTy::Ptr | LTy::Double => (8, 8),
        LTy::Int(128) => (16, 16),
        LTy::Int(_) => return None,
        LTy::Array(n, e) => {
            let (s, a) = layout(e)?;
            (s.checked_mul(*n)?, a)
        }
        LTy::Struct(fs) => {
            let (mut off, mut al) = (0u64, 1u64);
            for f in fs {
                let (s, a) = layout(f)?;
                off = off.div_ceil(a).checked_mul(a)?.checked_add(s)?;
                al = al.max(a);
            }
            (off.div_ceil(al).checked_mul(al)?, al)
        }
    })
}

/// tổng cỡ các lá (không tính đệm). Tràn thì không chứng minh được kiểu không đệm.
fn leaf_size(t: &LTy) -> Option<u64> {
    Some(match t {
        LTy::Array(n, e) => n.checked_mul(leaf_size(e)?)?,
        LTy::Struct(fs) => fs
            .iter()
            .try_fold(0u64, |sum, f| sum.checked_add(leaf_size(f)?))?,
        _ => layout(t)?.0,
    })
}

fn no_padding(t: &LTy) -> bool {
    matches!((layout(t), leaf_size(t)), (Some((s, _)), Some(l)) if s == l)
}

fn zero_of(t: &LTy) -> String {
    match t {
        LTy::Int(1) => "false".into(),
        LTy::Int(_) => "0".into(),
        LTy::Ptr => "null".into(),
        LTy::Double => "0.000000e+00".into(),
        _ => "zeroinitializer".into(),
    }
}

// ---------------- các luật ----------------

/// ZST: `{}` có cỡ 0 (DataLayout) và chỉ có MỘT giá trị (`zeroinitializer`): `store {}`/`load {}`/`alloca {}` không đọc/ghi byte nào; trả về
/// `{}` trên x86_64 SysV không chiếm thanh ghi nào (backend hạ như `void`). Nên `define {}` ≡ `define void`, `ret {} x` ≡ `ret void`,
/// `%x = call {} @f(…)` ≡ `call void @f(…)` (bên gọi bỏ giá trị không mang thông tin). GLIR xoá kiểu đơn vị ngay khi hạ; codegen giữ `{}`.
pub fn zst(f: &mut Fun) {
    if let Some(r) = f.head.strip_suffix("{}") {
        f.head = format!("{r}void");
    } else if f.head.contains(" {} ") {
        f.head = f.head.replacen(" {} ", " void ", 1);
    }
    // Lời gọi luôn giữ hiệu ứng và các đối số. Lan truyền nhu cầu
    // từ lệnh còn lại tới khi không còn định nghĩa nào phải giữ thêm.
    let slot = |i: &str| rhs(i).starts_with("alloca {},") || rhs(i).starts_with("load {},");
    let mut live = BTreeSet::new();
    loop {
        let before = live.len();
        for i in f.all_insts() {
            if i.starts_with("store {} ")
                || i.starts_with("ret {} ")
                || (slot(i) && def(i).is_some_and(|d| !live.contains(d)))
            {
                continue;
            }
            live.extend(tokens(rhs(i)).into_iter().map(str::to_owned));
        }
        if live.len() == before {
            break;
        }
    }
    for (_, insts) in &mut f.blocks {
        insts.retain(|i| {
            !i.starts_with("store {} ") && (!slot(i) || def(i).is_some_and(|d| live.contains(d)))
        });
        for i in insts.iter_mut() {
            if i.starts_with("ret {} ") {
                *i = "ret void".into();
            } else if def(i).is_some_and(|d| !live.contains(d)) && rhs(i).starts_with("call {} ") {
                *i = format!("call void {}", &rhs(i)["call {} ".len()..]);
            }
        }
    }
}

/// `switch T c, label D [T k1, label A1 … T kn, label An]` (các `ki` khác nhau — LLVM verifier đòi) ≡ chuỗi `icmp eq T c, ki` + `br i1` theo
/// thứ tự ca, nhánh cuối `br label D` (đúng ngữ nghĩa LangRef: tới ca khớp, không khớp ⇒ mặc định). GLIR hạ `SwitchInt` đúng bằng chuỗi này.
pub fn switch(f: &mut Fun) {
    let mut bi = 0;
    while bi < f.blocks.len() {
        let Some(last) = f.blocks[bi].1.last().cloned() else {
            bi += 1;
            continue;
        };
        if !last.starts_with("switch ") {
            bi += 1;
            continue;
        }
        let w: Vec<&str> = last.split_whitespace().collect();
        // switch T %c, label %d [ (T k, label %a)* ]
        if w.len() < 6 || w[3] != "label" || w[5] != "[" || *w.last().unwrap_or(&"") != "]" {
            bi += 1;
            continue;
        }
        let (ty, c, dflt) = (
            w[1].to_string(),
            w[2].trim_end_matches(',').to_string(),
            w[4].to_string(),
        );
        let cases: Vec<(String, String)> = w[6..w.len() - 1]
            .chunks(4)
            .filter(|ch| ch.len() == 4 && ch[2] == "label")
            .map(|ch| (ch[1].trim_end_matches(',').to_string(), ch[3].to_string()))
            .collect();
        if cases.len() * 4 != w.len() - 7 {
            bi += 1;
            continue;
        }
        // từ chối nếu một đích không có khối hoặc có `phi` không đọc được (không viết lại cái không hiểu)
        let targets: Vec<&str> = cases
            .iter()
            .map(|c| c.1.as_str())
            .chain(std::iter::once(dflt.as_str()))
            .collect();
        if !targets.iter().all(|t| phis_parse(f, t)) {
            bi += 1;
            continue;
        }
        let p_name = f.blocks[bi].0.clone();
        f.blocks[bi].1.pop();
        let mut cur = bi;
        // cạnh MỚI (nguồn, đích) theo thứ tự ca rồi mặc định; `phi` ở đích phải đổi tiền nhiệm `p_name` sang nguồn của từng cạnh
        let mut edges: Vec<(String, String)> = Vec::new();
        if cases.is_empty() {
            f.blocks[cur].1.push(format!("br label {dflt}"));
            edges.push((p_name.clone(), dflt.clone()));
        }
        for (k, (v, tgt)) in cases.iter().enumerate() {
            let t = f.fresh();
            let next = f.fresh();
            f.blocks[cur].1.push(format!("{t} = icmp eq {ty} {c}, {v}"));
            f.blocks[cur]
                .1
                .push(format!("br i1 {t}, label {tgt}, label {next}"));
            edges.push((f.blocks[cur].0.clone(), tgt.clone()));
            f.blocks.insert(cur + 1, (next, Vec::new()));
            cur += 1;
            if k + 1 == cases.len() {
                f.blocks[cur].1.push(format!("br label {dflt}"));
                edges.push((f.blocks[cur].0.clone(), dflt.clone()));
            }
        }
        let mut done: Vec<&str> = Vec::new();
        for (_, t) in &edges {
            if done.contains(&t.as_str()) {
                continue;
            }
            done.push(t);
            let news: Vec<String> = edges
                .iter()
                .filter(|e| e.1 == *t)
                .map(|e| e.0.clone())
                .collect();
            retarget_phis(f, t, &p_name, &news);
        }
        bi = cur + 1;
    }
}

/// `br i1 true|false, label A, label B` ≡ `br label A|B`; khối không tới được từ khối vào không bao giờ chạy ⇒ bỏ.
pub fn constbr(f: &mut Fun) {
    let saved = f.clone();
    constbr_fold(f);
    // cạnh/khối bị bỏ kéo theo ô `phi` của nó; không sửa được (phi lạ) ⇒ KHÔNG áp luật
    if !prune_phis(f) {
        *f = saved;
    }
}

fn constbr_fold(f: &mut Fun) {
    for (_, insts) in &mut f.blocks {
        if let Some(t) = insts.last_mut() {
            for (lit, pick) in [("br i1 true, ", 0), ("br i1 false, ", 1)] {
                if let Some(r) = t.strip_prefix(lit) {
                    let s = succs(r);
                    if s.len() == 2 {
                        *t = format!("br label {}", s[pick]);
                    }
                }
            }
        }
    }
    drop_unreachable(f);
}

fn drop_unreachable(f: &mut Fun) {
    if f.blocks.is_empty() {
        return;
    }
    let idx: HashMap<String, usize> = f
        .blocks
        .iter()
        .enumerate()
        .map(|(i, (n, _))| (n.clone(), i))
        .collect();
    let mut seen = vec![false; f.blocks.len()];
    let mut st = vec![0usize];
    while let Some(b) = st.pop() {
        if seen[b] {
            continue;
        }
        seen[b] = true;
        if let Some(t) = f.blocks[b].1.last() {
            for s in succs(t) {
                if let Some(&j) = idx.get(&s) {
                    st.push(j);
                }
            }
        }
    }
    let mut k = 0;
    f.blocks.retain(|_| {
        k += 1;
        seen[k - 1]
    });
}

/// Mở intrinsic tràn ra CÔNG THỨC của GLIR (`gt-glirgen` `checked`): `{u,s}{add,sub}` mọi độ rộng, `{u,s}mul` 8/16/32/64 bit (nhân mở rộng gấp
/// đôi). Đẳng thức đại số (kết quả bao quanh + cờ tràn đúng định nghĩa LangRef) kiểm VÉT CẠN trên i8 ở test `irnorm`
/// (`overflow_formulas_match_intrinsics_exhaustively_i8`); công thức không phụ thuộc độ rộng. Giá trị cặp được dựng lại bằng `insertvalue`
/// (luật `evfold`/`aggstore` xử lý tiếp). Hằng được gập như IRBuilder (ép kiểu hằng).
pub fn ovf(f: &mut Fun) {
    for bi in 0..f.blocks.len() {
        let mut out = Vec::with_capacity(f.blocks[bi].1.len());
        let insts = std::mem::take(&mut f.blocks[bi].1);
        for i in insts {
            match expand_ovf(f, &i) {
                Some(v) => out.extend(v),
                None => out.push(i),
            }
        }
        f.blocks[bi].1 = out;
    }
}

fn expand_ovf(f: &mut Fun, i: &str) -> Option<Vec<String>> {
    let d = def(i)?.to_string();
    let r = rhs(i);
    let r = r.strip_prefix("call { ")?;
    let (ty, r) = r.split_once(", i1 } @llvm.")?;
    let (op, r) = r.split_once(".with.overflow.")?;
    let (ty2, args) = r.split_once('(')?;
    if ty != ty2 {
        return None;
    }
    let args = args.strip_suffix(')')?;
    let (a, b) = args.split_once(", ")?;
    let a = a.strip_prefix(ty)?.trim().to_string();
    let b = b.strip_prefix(ty)?.trim().to_string();
    let bits: u32 = ty.strip_prefix('i')?.parse().ok()?;
    let mut v = Vec::new();
    let (res, o) = (f.fresh(), f.fresh());
    match op {
        "uadd" => {
            v.push(format!("{res} = add {ty} {a}, {b}"));
            v.push(format!("{o} = icmp ult {ty} {res}, {a}"));
        }
        "usub" => {
            v.push(format!("{res} = sub {ty} {a}, {b}"));
            v.push(format!("{o} = icmp ult {ty} {a}, {b}"));
        }
        "sadd" | "ssub" => {
            let (x, y, z) = (f.fresh(), f.fresh(), f.fresh());
            if op == "sadd" {
                v.push(format!("{res} = add {ty} {a}, {b}"));
                v.push(format!("{x} = xor {ty} {a}, {res}"));
                v.push(format!("{y} = xor {ty} {b}, {res}"));
            } else {
                v.push(format!("{res} = sub {ty} {a}, {b}"));
                v.push(format!("{x} = xor {ty} {a}, {b}"));
                v.push(format!("{y} = xor {ty} {a}, {res}"));
            }
            v.push(format!("{z} = and {ty} {x}, {y}"));
            v.push(format!("{o} = icmp slt {ty} {z}, 0"));
        }
        "umul" | "smul" if matches!(bits, 8 | 16 | 32 | 64) => {
            let w = format!("i{}", bits * 2);
            let ext = if op == "smul" { "sext" } else { "zext" };
            let cast = |f: &mut Fun, v: &mut Vec<String>, x: &str| -> String {
                if x.starts_with('%') {
                    let n = f.fresh();
                    v.push(format!("{n} = {ext} {ty} {x} to {w}"));
                    n
                } else {
                    // ép hằng (IRBuilder gập): zext lấy giá trị không dấu, sext giữ giá trị có dấu
                    match x.parse::<i128>() {
                        Ok(c) if ext == "zext" => (c.rem_euclid(1i128 << bits)).to_string(),
                        Ok(c) => {
                            // Dịch bit dấu gốc lên đỉnh i128 rồi dịch phải số học để mở rộng dấu.
                            let shift = 128 - bits;
                            ((c << shift) >> shift).to_string()
                        }
                        Err(_) => x.to_string(),
                    }
                }
            };
            let wa = cast(f, &mut v, &a);
            let wb = cast(f, &mut v, &b);
            let (wm, back) = (f.fresh(), f.fresh());
            v.push(format!("{wm} = mul {w} {wa}, {wb}"));
            v.push(format!("{res} = trunc {w} {wm} to {ty}"));
            v.push(format!("{back} = {ext} {ty} {res} to {w}"));
            v.push(format!("{o} = icmp ne {w} {back}, {wm}"));
        }
        _ => return None,
    }
    let p0 = f.fresh();
    v.push(format!(
        "{p0} = insertvalue {{ {ty}, i1 }} undef, {ty} {res}, 0"
    ));
    v.push(format!("{d} = insertvalue {{ {ty}, i1 }} {p0}, i1 {o}, 1"));
    Some(v)
}

/// giá trị đã biết của từng trường của một aggregate SSA dựng bằng chuỗi `insertvalue` từ `undef` (trường chưa gán ⇒ `None`)
fn insert_chains(f: &Fun) -> HashMap<String, (LTy, Vec<Option<String>>)> {
    let mut m: HashMap<String, (LTy, Vec<Option<String>>)> = HashMap::new();
    for i in f.all_insts() {
        let Some(d) = def(i) else { continue };
        let Some(r) = rhs(i).strip_prefix("insertvalue ") else {
            continue;
        };
        let Some((t, rest)) = parse_ty(r) else {
            continue;
        };
        let LTy::Struct(fs) = &t else { continue };
        let rest = rest.trim_start();
        let Some((base, rest)) = rest.split_once(", ") else {
            continue;
        };
        // Tách kiểu trước vì kiểu cấu trúc có thể chứa dấu phẩy.
        // Chỉ nhận giá trị đơn và đúng một chỉ số. Đường dẫn lồng
        // không ghi đè toàn trường nên không được đưa vào chuỗi.
        let Some((ft, operand)) = parse_ty(rest) else {
            continue;
        };
        let Some((v, k)) = operand.split_once(',') else {
            continue;
        };
        let Ok(k) = k.trim().parse::<usize>() else {
            continue;
        };
        let mut fields = if base == "undef" || base == "poison" {
            vec![None; fs.len()]
        } else if let Some((_, b)) = m.get(base) {
            b.clone()
        } else {
            continue;
        };
        if k >= fields.len() {
            continue;
        }
        if ft != fs[k] {
            continue;
        }
        fields[k] = Some(v.trim().to_string());
        m.insert(d.to_string(), (t.clone(), fields));
    }
    m
}

/// `extractvalue S %p, k` với `%p` dựng bằng `insertvalue` đã biết trường `k` ≡ chính giá trị đã chèn (LangRef: `extractvalue(insertvalue(a,
/// v, k), k) = v`, và `extractvalue(insertvalue(a, v, j), k) = extractvalue(a, k)` khi `j ≠ k`).
pub fn evfold(f: &mut Fun) {
    let ch = insert_chains(f);
    let mut m = HashMap::new();
    for i in f.all_insts() {
        let Some(d) = def(i) else { continue };
        let Some(r) = rhs(i).strip_prefix("extractvalue ") else {
            continue;
        };
        let Some((_, rest)) = parse_ty(r) else {
            continue;
        };
        let Some((p, k)) = rest.trim_start().split_once(", ") else {
            continue;
        };
        let Ok(k) = k.trim().parse::<usize>() else {
            continue;
        };
        if let Some((_, fs)) = ch.get(p)
            && let Some(Some(v)) = fs.get(k)
            && v.starts_with('%')
        {
            m.insert(d.to_string(), v.clone());
        }
    }
    remove_defs(f, &m);
    f.subst(&m);
}

fn remove_defs(f: &mut Fun, m: &HashMap<String, String>) {
    if m.is_empty() {
        return;
    }
    for (_, insts) in &mut f.blocks {
        insts.retain(|i| def(i).is_none_or(|d| !m.contains_key(d)));
    }
}

// V4-45: chỉ truy cập đúng trường mới không chạm đệm ngoài trường.
// Không suy diễn qua bí danh thứ hai hay khi địa chỉ trở thành dữ liệu.
fn field_only(f: &Fun, i: &str, base: &str, alloc: &str) -> Option<bool> {
    let g = def(i)?;
    let (ty, _) = parse_ty(rhs(alloc).strip_prefix("alloca ")?)?;
    let r = rhs(i).strip_prefix("getelementptr ")?;
    let r = r.strip_prefix("inbounds ").unwrap_or(r);
    let (src, rest) = parse_ty(r.strip_prefix("nuw ").unwrap_or(r))?;
    if src != ty {
        return None;
    }
    let LTy::Struct(fs) = ty else { return None };
    let idx = rest
        .strip_prefix(&format!(", ptr {base}, i32 0, i32 "))?
        .parse::<usize>()
        .ok()?;
    let field = fs.get(idx)?;
    for u in f.all_insts() {
        let r = rhs(u);
        if !tokens(r).contains(&g) {
            continue;
        }
        let x = r
            .strip_prefix("load ")
            .or_else(|| r.strip_prefix("store "))?;
        let (t, v) = parse_ty(x)?;
        let (value, dest) = v.rsplit_once(", ptr ")?;
        if &t != field || first_opd(dest) != g || tokens(value).contains(&g) {
            return None;
        }
    }
    Some(true)
}

// Mỗi lá ở độ dời chia hết cho căn lề của nó. Một lá đạt ABI
// bảo đảm các lệnh mới đòi đúng căn lề gốc theo cả hai chiều.
fn preserves_align(t: &LTy, a: &str, out: &[String]) -> bool {
    layout(t).is_some_and(|(_, abi)| {
        a == abi.to_string() && out.iter().any(|i| i.ends_with(&format!(", align {a}")))
    })
}

/// tập con trỏ `alloca` mà phần ĐỆM không bao giờ bị quan sát: mọi lần dùng khác là toán hạng con trỏ của `load`/`store` kiểu VÔ HƯỚNG, gốc của
/// `getelementptr`, hoặc đích của `store` aggregate (chính lệnh đang xét). Không được truyền đi, không bị nạp nguyên khối.
fn padding_unobserved(f: &Fun) -> BTreeSet<String> {
    let defs = f.defs();
    let mut ok: BTreeSet<String> = f
        .all_insts()
        .filter(|i| rhs(i).starts_with("alloca "))
        .filter_map(|i| def(i).map(str::to_string))
        .collect();
    for i in f.all_insts() {
        let r = rhs(i);
        for t in tokens(i) {
            if !ok.contains(t) || def(i) == Some(t) {
                continue;
            }
            let fine = if let Some(x) = r.strip_prefix("load ") {
                !(x.starts_with('{') || x.starts_with('['))
                    && x.split_once(", ptr ")
                        .is_some_and(|(_, p)| first_opd(p) == t)
                    && !x.starts_with("atomic")
            } else if r.starts_with("store ") {
                // con trỏ đích (sau `, ptr `), không phải giá trị được ghi
                r.rsplit_once(", ptr ")
                    .is_some_and(|(v, p)| first_opd(p) == t && !tokens(v).contains(&t))
            } else if r.starts_with("getelementptr ") {
                field_only(f, i, t, &defs[t]).unwrap_or(false)
            } else {
                false
            };
            if !fine {
                ok.remove(t);
            }
        }
    }
    ok
}

/// toán hạng con trỏ của `load T, ptr P, …` / `getelementptr [inbounds] [nuw] T, ptr P, …` (phân tích kiểu, không tách chuỗi ngây thơ)
fn ptr_operand(r: &str) -> Option<&str> {
    let mut x = r
        .strip_prefix("load ")
        .or_else(|| r.strip_prefix("getelementptr "))?;
    for w in ["inbounds ", "nuw "] {
        x = x.strip_prefix(w).unwrap_or(x);
    }
    let (_, rest) = parse_ty(x)?;
    let p = rest.strip_prefix(", ptr ")?;
    Some(first_opd(p))
}

fn first_opd(s: &str) -> &str {
    s.split(',').next().unwrap_or("").trim()
}

/// `store S V, ptr X` (S struct) ≡ ghi TỪNG TRƯỜNG (`getelementptr inbounds nuw S, ptr X, i32 0, i32 k` + `store`) theo thứ tự trường, KHI các
/// byte được ghi trùng nhau: S không có đệm, HOẶC đệm của X không bao giờ bị quan sát (`padding_unobserved`). V phải biết từng trường:
/// `zeroinitializer`, hằng `{ … }`, hoặc chuỗi `insertvalue` đủ trường. Căn lề lệnh ghi trường = căn lề ABI của kiểu trường (cả hai đường đều
/// dùng ô `alloca`/con trỏ trường căn đúng ABI).
pub fn aggstore(f: &mut Fun) {
    let ch = insert_chains(f);
    let pad_ok = padding_unobserved(f);
    for bi in 0..f.blocks.len() {
        let insts = std::mem::take(&mut f.blocks[bi].1);
        let mut out = Vec::with_capacity(insts.len());
        for i in insts {
            match split_store(f, &i, &ch, &pad_ok) {
                Some(v) => out.extend(v),
                None => out.push(i),
            }
        }
        f.blocks[bi].1 = out;
    }
}

fn split_store(
    f: &mut Fun,
    i: &str,
    ch: &HashMap<String, (LTy, Vec<Option<String>>)>,
    pad_ok: &BTreeSet<String>,
) -> Option<Vec<String>> {
    let r = i.strip_prefix("store ")?;
    if !r.starts_with('{') {
        return None;
    }
    let (t, rest) = parse_ty(r)?;
    let LTy::Struct(fs) = &t else { return None };
    if fs.is_empty() {
        return None;
    }
    let (val, ptr) = rest.trim_start().rsplit_once(", ptr ")?;
    let (ptr, a) = ptr.split_once(", align ")?;
    if !(no_padding(&t) || pad_ok.contains(ptr)) {
        return None;
    }
    let mut out = Vec::new();
    store_fields(f, &t, val.trim(), ptr, ch, &mut out)?;
    preserves_align(&t, a, &out).then_some(out)
}

fn store_fields(
    f: &mut Fun,
    t: &LTy,
    val: &str,
    ptr: &str,
    ch: &HashMap<String, (LTy, Vec<Option<String>>)>,
    out: &mut Vec<String>,
) -> Option<()> {
    let LTy::Struct(fs) = t else {
        let (_, al) = layout(t)?;
        out.push(format!("store {} {val}, ptr {ptr}, align {al}", show(t)));
        return Some(());
    };
    let vals: Vec<String> = if val == "zeroinitializer" {
        fs.iter().map(zero_of).collect()
    } else if val.starts_with('{') {
        const_fields(val, fs)?
    } else if let Some((ct, v)) = ch.get(val) {
        if ct != t {
            return None;
        }
        v.iter().cloned().collect::<Option<Vec<_>>>()?
    } else {
        // aggregate SSA không rõ trường: ghi nguyên (chỉ ở mức lồng — mức ngoài cùng không bắn)
        let (_, al) = layout(t)?;
        out.push(format!("store {} {val}, ptr {ptr}, align {al}", show(t)));
        return Some(());
    };
    let ts = show(t);
    for (k, (ft, fv)) in fs.iter().zip(vals.iter()).enumerate() {
        let g = f.fresh();
        out.push(format!(
            "{g} = getelementptr inbounds nuw {ts}, ptr {ptr}, i32 0, i32 {k}"
        ));
        if matches!(ft, LTy::Array(..)) {
            let (_, al) = layout(ft)?;
            out.push(format!("store {} {fv}, ptr {g}, align {al}", show(ft)));
        } else {
            store_fields(f, ft, fv, &g, ch, out)?;
        }
    }
    Some(())
}

/// hằng struct `{ T1 v1, T2 v2 }` ⇒ các giá trị trường (đã đối chiếu kiểu)
fn const_fields(val: &str, fs: &[LTy]) -> Option<Vec<String>> {
    let inner = val.strip_prefix('{')?.strip_suffix('}')?.trim();
    let mut parts = Vec::new();
    let (mut depth, mut cur) = (0i32, String::new());
    for c in inner.chars() {
        match c {
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            _ => {}
        }
        if c == ',' && depth == 0 {
            parts.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }
    if parts.len() != fs.len() {
        return None;
    }
    let mut out = Vec::new();
    for (p, ft) in parts.iter().zip(fs) {
        let (pt, v) = parse_ty(p)?;
        if &pt != ft {
            return None;
        }
        out.push(v.trim().to_string());
    }
    Some(out)
}

/// Ô `alloca` chỉ bị GHI (mọi lần dùng là con trỏ đích của `store` không nguyên tử/không volatile; không nạp, không truyền đi, không lấy địa
/// chỉ) ⇒ nội dung không bao giờ được đọc ⇒ bỏ ô và mọi lệnh ghi vào nó. (Codegen chép bản sao MIR vào local không dùng; GLIR không cấp ô.)
pub fn dead_slot(f: &mut Fun) {
    let defs = f.defs();
    let allocas: BTreeSet<String> = f
        .all_insts()
        .filter(|i| rhs(i).starts_with("alloca "))
        .filter_map(|i| def(i).map(str::to_string))
        .collect();
    let mut only_stored = allocas.clone();
    for i in f.all_insts() {
        for t in tokens(i) {
            if !allocas.contains(t) || def(i) == Some(t) {
                continue;
            }
            let ok = i.starts_with("store ")
                && !i.starts_with("store atomic")
                && !i.starts_with("store volatile")
                && safe_access(i, &defs)
                && i.rsplit_once(", ptr ")
                    .is_some_and(|(v, p)| first_opd(p) == t && !tokens(v).contains(&t));
            if !ok {
                only_stored.remove(t);
            }
        }
    }
    if only_stored.is_empty() {
        return;
    }
    for (_, insts) in &mut f.blocks {
        insts.retain(|i| {
            if let Some(d) = def(i) {
                return !only_stored.contains(d);
            }
            !(i.starts_with("store ")
                && i.rsplit_once(", ptr ")
                    .is_some_and(|(_, p)| only_stored.contains(first_opd(p))))
        });
    }
}

// Không có toán hạng số phần tử: ô chứa đúng một đối tượng.
fn static_slot(i: &str) -> Option<(LTy, u64)> {
    let (t, r) = parse_ty(rhs(i).strip_prefix("alloca ")?)?;
    let a = if r.is_empty() {
        layout(&t)?.1
    } else {
        r.strip_prefix(", align ")?.parse().ok()?
    };
    Some((t, a))
}

/// Ô tạm (`alloca` T) nhận ĐÚNG một lệnh ghi aggregate `store S %x, ptr T`, sau đó CHỈ bị đọc từng trường (`load` vô hướng qua
/// `getelementptr S, ptr T, i32 0, i32 k`) trong CÙNG khối, không có `store`/`call`/lệnh nguyên tử nào xen giữa, và T không dùng ở đâu khác ⇒
/// mỗi lần đọc trường k ≡ `extractvalue S %x, k` (vòng ghi–đọc qua bộ nhớ cục bộ không thoát của một giá trị). GLIR không có `extractvalue`
/// nên chiếu trường của một giá trị aggregate bằng cách ghi ra ô tạm; codegen dùng `extractvalue`.
pub fn spill(f: &mut Fun) {
    let defs = f.defs();
    let uses = f.use_counts();
    for bi in 0..f.blocks.len() {
        let mut k = 0;
        while k < f.blocks[bi].1.len() {
            let i = f.blocks[bi].1[k].clone();
            let Some(r) = i.strip_prefix("store ") else {
                k += 1;
                continue;
            };
            let Some((t, rest)) = parse_ty(r).filter(|(t, _)| matches!(t, LTy::Struct(_))) else {
                k += 1;
                continue;
            };
            let Some((x, p)) = rest.trim_start().rsplit_once(", ptr ") else {
                k += 1;
                continue;
            };
            // V4-46: chỉ chiếu khi ô chứa đúng kiểu tổng hợp, store
            // đòi căn lề ABI và load đọc đúng kiểu trường.
            let align = p
                .split_once(", align ")
                .and_then(|(_, a)| a.parse::<u64>().ok());
            let (x, p) = (x.trim().to_string(), first_opd(p).to_string());
            if !x.starts_with('%')
                || !defs
                    .get(&p)
                    .and_then(|i| static_slot(i))
                    .is_some_and(|(slot, _)| slot == t)
                || !layout(&t).is_some_and(|(_, abi)| align == Some(abi))
            {
                k += 1;
                continue;
            }
            let ts = show(&t);
            let LTy::Struct(fs) = &t else { break };
            // các lệnh sau: gep trường của T và load vô hướng từ các gep đó; dừng ở lệnh ghi/gọi/nguyên tử đầu tiên
            let insts = &f.blocks[bi].1;
            let gpfx = format!("getelementptr inbounds nuw {ts}, ptr {p}, i32 0, i32 ");
            let mut geps: HashMap<String, usize> = HashMap::new();
            let mut loads: Vec<(usize, String, usize)> = Vec::new();
            let mut seen_uses = 1usize; // chính lệnh store
            for (j, y) in insts.iter().enumerate().skip(k + 1) {
                let ry = rhs(y);
                if y.starts_with("store ")
                    || ry.starts_with("call ")
                    || y.starts_with("call ")
                    || ry.contains("atomic")
                    || is_term(y)
                {
                    break;
                }
                if let (Some(d), Some(idx)) = (def(y), ry.strip_prefix(&gpfx))
                    && let Ok(idx) = idx.parse::<usize>()
                {
                    geps.insert(d.to_string(), idx);
                    seen_uses += 1;
                    continue;
                }
                if let (Some(d), Some(lr)) = (def(y), ry.strip_prefix("load "))
                    && !lr.starts_with('{')
                    && !lr.starts_with('[')
                    && let Some(pp) = ptr_operand(ry)
                    && let Some(&idx) = geps.get(pp)
                    && parse_ty(lr).is_some_and(|(lt, _)| fs.get(idx) == Some(&lt))
                {
                    loads.push((j, d.to_string(), idx));
                }
            }
            // T dùng đúng: 1 store + các gep đã thấy; mỗi gep chỉ dùng bởi load đã thấy
            let gep_uses_ok = geps.iter().all(|(g, _)| {
                uses.get(g).copied().unwrap_or(0)
                    == loads
                        .iter()
                        .filter(|(j, _, _)| {
                            ptr_operand(rhs(&f.blocks[bi].1[*j])) == Some(g.as_str())
                        })
                        .count()
            });
            if uses.get(&p).copied().unwrap_or(0) != seen_uses
                || !gep_uses_ok
                || loads.iter().any(|(_, _, idx)| *idx >= fs.len())
            {
                k += 1;
                continue;
            }
            for (j, d, idx) in &loads {
                f.blocks[bi].1[*j] = format!("{d} = extractvalue {ts} {x}, {idx}");
            }
            let gnames: BTreeSet<String> = geps.keys().cloned().collect();
            let pp = p.clone();
            f.blocks[bi].1.remove(k);
            f.blocks[bi]
                .1
                .retain(|y| def(y).is_none_or(|d| !gnames.contains(d)));
            for (_, insts) in &mut f.blocks {
                insts.retain(|y| def(y) != Some(pp.as_str()));
            }
        }
    }
}

/// `%a = load S, ptr X` theo SAU NGAY bởi các `extractvalue S %a, k` (và `%a` không dùng ở đâu khác) ≡ nạp TỪNG TRƯỜNG
/// (`getelementptr` + `load`): không có lệnh nào xen giữa nên bộ nhớ không đổi; nạp không nguyên tử, không volatile.
pub fn loadsplit(f: &mut Fun) {
    let uses = f.use_counts();
    for bi in 0..f.blocks.len() {
        let insts = std::mem::take(&mut f.blocks[bi].1);
        let mut out = Vec::with_capacity(insts.len());
        let mut k = 0;
        while k < insts.len() {
            let i = &insts[k];
            if let (Some(d), Some(r)) = (def(i), rhs(i).strip_prefix("load "))
                && r.starts_with('{')
                && let Some((t, rest)) = parse_ty(r)
                && let LTy::Struct(fs) = &t
                && let Some((_, p)) = rest.split_once(", ptr ")
                && let Some((p, a)) = p.split_once(", align ")
            {
                let pfx = format!("extractvalue {} {d}, ", show(&t));
                let n = insts[k + 1..]
                    .iter()
                    .take_while(|x| rhs(x).starts_with(&pfx) && def(x).is_some())
                    .count();
                if n > 0 && uses.get(d).copied().unwrap_or(0) == n {
                    let ts = show(&t);
                    let p = p.to_string();
                    let mut ok = Vec::new();
                    for x in &insts[k + 1..=k + n] {
                        let e = def(x).unwrap_or_default().to_string();
                        let Ok(j) = rhs(x)[pfx.len()..].parse::<usize>() else {
                            break;
                        };
                        let Some(ft) = fs.get(j) else { break };
                        let Some((_, al)) = layout(ft) else { break };
                        let g = f.fresh();
                        ok.push(format!(
                            "{g} = getelementptr inbounds nuw {ts}, ptr {p}, i32 0, i32 {j}"
                        ));
                        ok.push(format!("{e} = load {}, ptr {g}, align {al}", show(ft)));
                    }
                    if ok.len() == 2 * n && preserves_align(&t, a, &ok) {
                        out.extend(ok);
                        k += n + 1;
                        continue;
                    }
                }
            }
            out.push(insts[k].clone());
            k += 1;
        }
        f.blocks[bi].1 = out;
    }
}

/// `getelementptr inbounds [nuw] S, ptr p, i32 0, i32 0` (S struct) tính ra đúng `p` (độ dời 0; GEP độ dời 0 không sinh poison) ⇒ thay bằng `p`.
pub fn gep0(f: &mut Fun) {
    let mut m = HashMap::new();
    for i in f.all_insts() {
        let Some(d) = def(i) else { continue };
        let r = rhs(i);
        let Some(r) = r
            .strip_prefix("getelementptr inbounds nuw ")
            .or_else(|| r.strip_prefix("getelementptr inbounds "))
        else {
            continue;
        };
        if !r.starts_with('{') {
            continue;
        }
        let Some((_, rest)) = parse_ty(r) else {
            continue;
        };
        let Some(rest) = rest.strip_prefix(", ptr ") else {
            continue;
        };
        if let Some(p) = rest.strip_suffix(", i32 0, i32 0")
            && p.starts_with('%')
            && !p.contains(' ')
        {
            m.insert(d.to_string(), p.to_string());
        }
    }
    remove_defs(f, &m);
    f.subst(&m);
}

/// `getelementptr inbounds [N x T], ptr p, i64 0, i64 k` ≡ `getelementptr inbounds T, ptr p, i64 k` (cùng độ dời k·cỡ(T), cùng đối tượng).
pub fn arrgep(f: &mut Fun) {
    for (_, insts) in &mut f.blocks {
        for i in insts.iter_mut() {
            let Some(d) = def(i) else { continue };
            let Some(r) = rhs(i).strip_prefix("getelementptr inbounds ") else {
                continue;
            };
            if !r.starts_with('[') {
                continue;
            }
            let Some((t, rest)) = parse_ty(r) else {
                continue;
            };
            let LTy::Array(_, e) = t else { continue };
            let Some(rest) = rest.strip_prefix(", ptr ") else {
                continue;
            };
            let Some((p, k)) = rest.split_once(", i64 0, i64 ") else {
                continue;
            };
            *i = format!(
                "{d} = getelementptr inbounds {}, ptr {p}, i64 {k}",
                show(&e)
            );
        }
    }
}

/// Bỏ lệnh KHÔNG TÁC DỤNG PHỤ có kết quả không dùng: `alloca`, `getelementptr`, `insertvalue`/`extractvalue`, phép nguyên/so sánh/ép kiểu/
/// `select` (KHÔNG gồm chia/lấy dư: chia 0 là UB, bỏ đi là làm mịn chứ không tương đương), và `load` không nguyên tử/không volatile từ con trỏ
/// gốc `alloca` (luôn đọc được). Lặp tới điểm bất động.
pub fn dead(f: &mut Fun) {
    loop {
        let uses = f.use_counts();
        let defs = f.defs();
        let before: usize = f.blocks.iter().map(|b| b.1.len()).sum();
        for (_, insts) in &mut f.blocks {
            insts.retain(|i| {
                let Some(d) = def(i) else { return true };
                if uses.get(d).copied().unwrap_or(0) > 0 {
                    return true;
                }
                !pure(i, &defs)
            });
        }
        let after: usize = f.blocks.iter().map(|b| b.1.len()).sum();
        if after == before {
            break;
        }
    }
}

fn pure(i: &str, defs: &HashMap<String, String>) -> bool {
    let r = rhs(i);
    let op = r.split_whitespace().next().unwrap_or("");
    match op {
        "alloca" | "getelementptr" | "insertvalue" | "extractvalue" | "add" | "sub" | "mul"
        | "and" | "or" | "xor" | "shl" | "lshr" | "ashr" | "icmp" | "fcmp" | "select" | "zext"
        | "sext" | "trunc" | "phi" => true,
        "load" => {
            if r.starts_with("load atomic") || r.starts_with("load volatile") {
                return false;
            }
            safe_access(r, defs)
        }
        _ => false,
    }
}

fn safe_access(r: &str, defs: &HashMap<String, String>) -> bool {
    let Some((_, x)) = r.split_once(' ') else {
        return false;
    };
    let Some((ty, rest)) = parse_ty(x) else {
        return false;
    };
    let Some((_, dest)) = rest.rsplit_once(", ptr ") else {
        return false;
    };
    let Some((ptr, a)) = dest.split_once(", align ") else {
        return false;
    };
    a.parse()
        .is_ok_and(|align| access_in_alloca(ptr, &ty, align, defs))
}

// V4-47: chỉ bỏ truy cập nếu toàn bộ khoảng byte nằm trong ô.
// Địa chỉ gốc và độ dời đều phải chia hết cho căn lề (lũy thừa hai).
fn access_in_alloca(ptr: &str, ty: &LTy, align: u64, defs: &HashMap<String, String>) -> bool {
    let Some((size, base, off)) = slot_offset(ptr, defs, 64) else {
        return false;
    };
    align.is_power_of_two()
        && base.is_multiple_of(align)
        && off.is_multiple_of(align)
        && layout(ty)
            .and_then(|(n, _)| off.checked_add(n))
            .is_some_and(|end| end <= size)
}

// Chỉ chứng minh chỉ số không âm biểu diễn được có dấu. Kiểm
// từng bước để không bỏ qua poison của GEP inbounds trung gian.
fn slot_offset(ptr: &str, defs: &HashMap<String, String>, depth: u32) -> Option<(u64, u64, u64)> {
    let i = defs.get(ptr)?;
    if let Some((ty, a)) = static_slot(i) {
        return Some((layout(&ty)?.0, a, 0));
    }
    let x = rhs(i).strip_prefix("getelementptr inbounds ")?;
    let (mut ty, r) = parse_ty(x.strip_prefix("nuw ").unwrap_or(x))?;
    let (p, indices) = r.strip_prefix(", ptr ")?.split_once(", ")?;
    let (size, a, mut off) = slot_offset(p, defs, depth.checked_sub(1)?)?;
    for (k, index) in indices.split(", ").enumerate() {
        let (width, n) = index.split_once(' ')?;
        let n = match width {
            "i32" => u64::try_from(n.parse::<i32>().ok()?).ok()?,
            "i64" => u64::try_from(n.parse::<i64>().ok()?).ok()?,
            _ => return None,
        };
        let delta = if k == 0 {
            layout(&ty)?.0.checked_mul(n)?
        } else {
            match ty {
                LTy::Array(_, elem) => {
                    ty = *elem;
                    layout(&ty)?.0.checked_mul(n)?
                }
                LTy::Struct(fs) => {
                    let idx = usize::try_from(n).ok()?;
                    ty = fs.get(idx)?.clone();
                    let mut field = 0u64;
                    for f in &fs[..idx] {
                        let (s, b) = layout(f)?;
                        field = field.div_ceil(b).checked_mul(b)?.checked_add(s)?;
                    }
                    let b = layout(&ty)?.1;
                    field.div_ceil(b).checked_mul(b)?
                }
                _ => return None,
            }
        };
        off = off.checked_add(delta)?;
        if off > size || off > i64::MAX as u64 {
            return None;
        }
    }
    Some((size, a, off))
}

/// Đơn giản CFG KHÔNG đổi chuỗi lệnh của bất kỳ đường chạy nào: (a) khối B (không phải khối vào) chỉ gồm `br label X` (X ≠ B) và X không có
/// `phi` ⇒ trỏ mọi cạnh vào B sang X, bỏ B; (b) khối B có ĐÚNG một tiền nhiệm P, P kết thúc bằng `br label B`, B không có `phi` ⇒ nối B vào P.
pub fn merge_blocks(f: &mut Fun) {
    loop {
        let mut changed = false;
        let has_phi = |b: &(String, Vec<String>)| b.1.iter().any(|i| rhs(i).starts_with("phi "));
        // (a) bàn đạp
        for k in 1..f.blocks.len() {
            let b = &f.blocks[k];
            if b.1.len() != 1 {
                continue;
            }
            let Some(x) = b.1[0].strip_prefix("br label ") else {
                continue;
            };
            let x = x.to_string();
            let name = b.0.clone();
            if x == name || f.blocks.iter().any(|c| c.0 == x && has_phi(c)) {
                continue;
            }
            f.blocks.remove(k);
            for (_, insts) in &mut f.blocks {
                if let Some(t) = insts.last_mut() {
                    *t = map_tokens(t, &|tok| {
                        if tok == name {
                            x.clone()
                        } else {
                            tok.to_string()
                        }
                    });
                }
            }
            changed = true;
            break;
        }
        if changed {
            continue;
        }
        // (b) nối khối thẳng
        let mut preds: HashMap<String, Vec<usize>> = HashMap::new();
        for (k, (_, insts)) in f.blocks.iter().enumerate() {
            if let Some(t) = insts.last() {
                for s in succs(t) {
                    preds.entry(s).or_default().push(k);
                }
            }
        }
        for k in 1..f.blocks.len() {
            let name = f.blocks[k].0.clone();
            let Some(ps) = preds.get(&name) else { continue };
            if ps.len() != 1 || ps[0] == k || has_phi(&f.blocks[k]) {
                continue;
            }
            let p = ps[0];
            if f.blocks[p].1.last().map(String::as_str) != Some(&format!("br label {name}")) {
                continue;
            }
            let body = f.blocks.remove(k).1;
            let p = if p > k { p - 1 } else { p };
            f.blocks[p].1.pop();
            f.blocks[p].1.extend(body);
            // phi ở các khối sau tham chiếu B ⇒ nay là P
            let pn = f.blocks[p].0.clone();
            for (_, insts) in &mut f.blocks {
                for i in insts.iter_mut() {
                    if rhs(i).starts_with("phi ") {
                        *i = map_tokens(i, &|tok| {
                            if tok == name {
                                pn.clone()
                            } else {
                                tok.to_string()
                            }
                        });
                    }
                }
            }
            changed = true;
            break;
        }
        if !changed {
            break;
        }
    }
}

/// `getelementptr` không đọc/ghi bộ nhớ, không tác dụng phụ: dời nó xuống NGAY TRƯỚC lần dùng đầu tiên trong CÙNG khối (toán hạng vẫn đã định
/// nghĩa trước đó) không đổi giá trị nào. GEP không dùng trong khối của nó giữ nguyên chỗ.
pub fn sinkgep(f: &mut Fun) {
    for (_, insts) in &mut f.blocks {
        let names: BTreeMap<String, usize> = insts
            .iter()
            .enumerate()
            .filter(|(_, i)| rhs(i).starts_with("getelementptr "))
            .filter_map(|(k, i)| def(i).map(|d| (d.to_string(), k)))
            .collect();
        if names.is_empty() {
            continue;
        }
        // GEP có người dùng trong khối ⇒ hoãn
        let mut used_here: BTreeSet<usize> = BTreeSet::new();
        // V4-48: phi dùng giá trị ở cuối tiền nhiệm. GEP chỉ dùng
        // trên cạnh giữ nguyên vị trí, vẫn chi phối cuối khối.
        for i in insts.iter().filter(|i| !rhs(i).starts_with("phi ")) {
            for t in tokens(i) {
                if let Some(&k) = names.get(t)
                    && def(i) != Some(t)
                {
                    used_here.insert(k);
                }
            }
        }
        let old = std::mem::take(insts);
        let mut emitted = vec![false; old.len()];
        fn emit(
            k: usize,
            old: &[String],
            names: &BTreeMap<String, usize>,
            used: &BTreeSet<usize>,
            emitted: &mut [bool],
            out: &mut Vec<String>,
        ) {
            if emitted[k] {
                return;
            }
            emitted[k] = true;
            // Phát nguyên nhóm phi theo thứ tự cũ, kể cả khi GEP
            // còn có người dùng thông thường trong khối này.
            if rhs(&old[k]).starts_with("phi ") {
                out.push(old[k].clone());
                return;
            }
            let d = def(&old[k]);
            for t in tokens(&old[k]) {
                if Some(t) != d
                    && let Some(&j) = names.get(t)
                    && used.contains(&j)
                {
                    emit(j, old, names, used, emitted, out);
                }
            }
            out.push(old[k].clone());
        }
        for k in 0..old.len() {
            if used_here.contains(&k) {
                continue;
            }
            emit(k, &old, &names, &used_here, &mut emitted, insts);
        }
        // GEP chỉ được dùng bởi GEP khác không bao giờ được phát (cả chuỗi không dùng) — giữ ở cuối trước kết thúc khối? Không xảy ra: chuỗi
        // như vậy đã bị `dead` bỏ. Phòng thủ: phát nốt trước lệnh kết thúc.
        let rest: Vec<String> = (0..old.len())
            .filter(|&k| !emitted[k])
            .map(|k| old[k].clone())
            .collect();
        if !rest.is_empty() {
            let t = insts.pop();
            insts.extend(rest);
            insts.extend(t);
        }
    }
}

/// Thứ tự khối trong hàm LLVM không có ngữ nghĩa (trừ khối vào đứng đầu): xếp theo duyệt sâu TIỀN THỨ TỰ từ khối vào, đích theo thứ tự xuất
/// hiện trong lệnh kết thúc.
pub fn block_order(f: &mut Fun) {
    if f.blocks.is_empty() {
        return;
    }
    let idx: HashMap<String, usize> = f
        .blocks
        .iter()
        .enumerate()
        .map(|(i, (n, _))| (n.clone(), i))
        .collect();
    let mut seen = vec![false; f.blocks.len()];
    let mut order = Vec::new();
    let mut st = vec![0usize];
    while let Some(b) = st.pop() {
        if seen[b] {
            continue;
        }
        seen[b] = true;
        order.push(b);
        if let Some(t) = f.blocks[b].1.last() {
            for s in succs(t).iter().rev() {
                if let Some(&j) = idx.get(s)
                    && !seen[j]
                {
                    st.push(j);
                }
            }
        }
    }
    for (k, s) in seen.iter().enumerate() {
        if !s {
            order.push(k);
        }
    }
    let old = std::mem::take(&mut f.blocks);
    let mut slots: Vec<Option<(String, Vec<String>)>> = old.into_iter().map(Some).collect();
    f.blocks = order.into_iter().filter_map(|k| slots[k].take()).collect();
}

/// `alloca` cỡ hằng ở khối vào: thứ tự cấp không quan sát được (địa chỉ các đối tượng khác nhau không so được có nghĩa) ⇒ xếp theo vị trí dùng
/// ĐẦU TIÊN trong hàm (ổn định).
pub fn alloca_order(f: &mut Fun) {
    if f.blocks.is_empty() {
        return;
    }
    let entry = std::mem::take(&mut f.blocks[0].1);
    let (mut al, rest): (Vec<String>, Vec<String>) = entry
        .into_iter()
        // Chỉ ô tĩnh độc lập với giá trị tính trong khối. Giữ thứ tự phần còn lại để định nghĩa luôn đứng trước số phần tử.
        .partition(|i| static_slot(i).is_some() && def(i).is_some());
    let mut first: HashMap<String, usize> = HashMap::new();
    for (pos, i) in rest
        .iter()
        .chain(f.blocks[1..].iter().flat_map(|(_, i)| i.iter()))
        .enumerate()
    {
        for t in tokens(i) {
            first.entry(t.to_string()).or_insert(pos);
        }
    }
    al.sort_by_key(|i| {
        def(i)
            .and_then(|d| first.get(d).copied())
            .unwrap_or(usize::MAX)
    });
    al.extend(rest);
    f.blocks[0].1 = al;
}
