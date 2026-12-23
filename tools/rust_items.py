"""Dòng nào thuộc mã chỉ-dành-cho-test trong một tệp Rust đã qua rustfmt. Dùng chung cho `fail_open_scan.py` và `mut.py`.
`#[cfg(test)]` chỉ che ĐÚNG mục/câu lệnh ngay sau nó, không che phần còn lại của tệp (FB-TOOLX-1)."""
import re

_STR = re.compile(r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])\'')


def strip_comment(line):
    """Bỏ chú thích `//`, không cắt ở `//` nằm trong chuỗi."""
    masked = _STR.sub(lambda m: "_" * len(m.group()), line)
    return line[: masked.index("//")] if "//" in masked else line


def _code(line):
    return _STR.sub("", line).split("//", 1)[0].rstrip()


def _net(line):
    c = _code(line)
    return sum(c.count(x) for x in "([{") - sum(c.count(x) for x in ")]}")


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
            head = _code(lines[i])
            indent = lines[i][: len(lines[i]) - len(lines[i].lstrip())]
            if not head.endswith((";", ",")) and not (head.endswith("}") and head.count("{") == head.count("}")):
                close = re.compile(re.escape(indent) + r"(\}|[)\]].*[;,]\s*$)")
                depth, end = _net(lines[i]), i
                for j in range(i + 1, len(lines)):
                    depth += _net(lines[j])
                    # mục không có thân `{}` (const, type, use xuống dòng) hết ở `;` khi mọi ngoặc đã đóng (FB-TOOLX-2)
                    if close.match(lines[j]) or (depth == 0 and _code(lines[j]).endswith(";")):
                        end = j
                        break
        out.update(range(first, end + 1))
        i = end + 1
    return out
