"""Dòng nào thuộc mã chỉ-dành-cho-test trong một tệp Rust đã qua rustfmt. Dùng chung cho `fail_open_scan.py` và `mut.py`.
`#[cfg(test)]` chỉ che ĐÚNG mục/câu lệnh ngay sau nó, không che phần còn lại của tệp (FB-TOOLX-1)."""
import re

_STR = re.compile(r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])\'')


def test_item_lines(lines):
    """Tập chỉ số dòng (từ 0) thuộc mục/câu lệnh có `#[cfg(test)]`. Không thấy điểm cuối ⇒ chỉ che dòng đầu (thà quét thừa còn hơn bỏ sót)."""
    out = set()
    i = 0
    while i < len(lines):
        if not lines[i].strip().startswith("#[cfg(test)]"):
            i += 1
            continue
        first = i
        i += 1
        while i < len(lines) and (not lines[i].strip() or lines[i].strip().startswith(("#[", "//"))):
            i += 1
        end = min(i, len(lines) - 1)
        if i < len(lines):
            head = _STR.sub("", lines[i]).split("//", 1)[0].rstrip()
            indent = lines[i][: len(lines[i]) - len(lines[i].lstrip())]
            if not head.endswith((";", ",")) and not (head.endswith("}") and head.count("{") == head.count("}")):
                close = re.compile(re.escape(indent) + r"(\}|[)\]].*[;,]\s*$)")
                end = next((j for j in range(i + 1, len(lines)) if close.match(lines[j])), i)
        out.update(range(first, end + 1))
        i = end + 1
    return out
