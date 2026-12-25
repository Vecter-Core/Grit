//! `rig doc`: Markdown của API công khai, chọn bằng AST (không khớp chữ trong mã nguồn).
use crate::project::Package;
use gt_ast::{Item, ItemKind, TypeKind, Visibility};
use gt_span::Span;
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Chú thích `//` liền ngay trên khai báo, bỏ dòng kẻ trang trí.
fn comments(src: &str, start: u32) -> String {
    let mut lines = src[..start as usize].split('\n').rev();
    if lines.next().is_some_and(|s| !s.trim().is_empty()) {
        return String::new();
    }
    let mut doc: Vec<_> = lines
        .map_while(|s| s.trim().strip_prefix("//"))
        // dòng kẻ trang trí, có thể kèm tên mục: `---- băm`
        .map(|s| s.trim().trim_start_matches(['-', '=']).trim())
        .filter(|s| !s.is_empty())
        .collect();
    doc.reverse();
    doc.join(" ")
}

fn entry(out: &mut String, text: &str, doc: &str) {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let sep = if doc.is_empty() { "" } else { " — " };
    let _ = writeln!(out, "- `{text}`{sep}{doc}");
}

fn module(out: &mut String, src: &str, name: &str, items: &[Item]) {
    let public = || items.iter().filter(|i| i.vis == Visibility::Public);
    let (mut types, mut fns, mut impls) = (String::new(), String::new(), String::new());
    let mut private_types = BTreeSet::new();
    for i in items.iter().filter(|i| i.vis == Visibility::Private) {
        match &i.kind {
            ItemKind::Struct(s) => private_types.insert(s.name.name.as_str()),
            ItemKind::Enum(e) => private_types.insert(e.name.name.as_str()),
            ItemKind::TypeAlias(t) => private_types.insert(t.name.name.as_str()),
            _ => false,
        };
    }
    for item in public() {
        let (start, end) = (item.span.start as usize, item.span.end as usize);
        let doc = comments(src, item.span.start);
        match &item.kind {
            ItemKind::Fn(f) => {
                entry(&mut fns, &src[start..f.body.span.start as usize], &doc);
            }
            ItemKind::Struct(s) => {
                let head = s.generics.as_ref().map_or(s.name.span.end, |g| g.span.end);
                let slice = |s: Span| &src[s.start as usize..s.end as usize];
                let shown = s.fields.iter().filter(|f| f.vis == Visibility::Public);
                let mut fields: Vec<_> = shown.map(|f| slice(f.span)).collect();
                if fields.len() < s.fields.len() {
                    fields.push("…");
                }
                let head = &src[start..head as usize];
                entry(
                    &mut types,
                    &format!("{head} {{ {} }}", fields.join(", ")),
                    &doc,
                );
            }
            ItemKind::Const(c) => entry(&mut types, &src[start..c.ty.span.end as usize], &doc),
            ItemKind::Static(c) => entry(&mut types, &src[start..c.ty.span.end as usize], &doc),
            ItemKind::Mod(_) | ItemKind::Impl(_) => {}
            _ => entry(&mut types, &src[start..end], &doc),
        }
    }
    for item in items {
        let ItemKind::Impl(imp) = &item.kind else {
            continue;
        };
        if let TypeKind::Path { path, .. } = &imp.self_ty.kind
            && private_types.contains(&src[path.span.start as usize..path.span.end as usize])
        {
            continue;
        }
        let head = &src[item.span.start as usize..imp.self_ty.span.end as usize];
        let head = head.split_whitespace().collect::<Vec<_>>().join(" ");
        let _ = writeln!(impls, "### `{head}`\n");
        for m in &imp.members {
            let sig = &src[m.span.start as usize..m.func.body.span.start as usize];
            entry(&mut impls, sig, &comments(src, m.span.start));
        }
        impls.push('\n');
    }
    if types.len() + fns.len() + impls.len() > 0 {
        let _ = writeln!(out, "## `{name}`\n");
    }
    for (title, text) in [("Kiểu và hằng", &types), ("Hàm tự do", &fns)] {
        if !text.is_empty() {
            let _ = writeln!(out, "### {title}\n\n{text}");
        }
    }
    out.push_str(&impls);
    for item in public() {
        if let ItemKind::Mod(m) = &item.kind {
            module(out, src, &format!("{name}::{}", m.name.name), &m.items);
        }
    }
}

/// # Errors
/// Tệp nguồn không phân tích được: không in tài liệu thiếu.
pub fn render(pkg: &Package) -> Result<String, String> {
    let mut out = format!("# `{}`\n\n", pkg.name);
    for (file, src) in &pkg.files {
        let id = gt_span::FileId::new(0);
        let parsed = gt_parser::parse_file_with_edition(id, file, src, pkg.edition);
        if parsed.report.has_errors() {
            return Err(format!("không phân tích được {file}; chạy `rig check`"));
        }
        module(
            &mut out,
            src,
            file.trim_end_matches(".gt"),
            &parsed.program.items,
        );
    }
    Ok(format!("{}\n", out.trim_end()))
}
