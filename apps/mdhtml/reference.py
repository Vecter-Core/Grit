import html
import re
import sys
from pathlib import Path


def escape(s):
    return html.escape(s, quote=False).replace('"', '&quot;')


def replace(m):
    if m[1] is not None:
        return f'<a href="{escape(m[2])}">{escape(m[1])}</a>'
    tag = {'*': 'em', '**': 'strong', '`': 'code'}[m[3]]
    return f'<{tag}>{escape(m[4])}</{tag}>'


def inline(s):
    pattern = r'\[([^\]]*)\]\(([^)]*)\)|(\*\*|\*(?!\*)|`)(.*?)\3'
    parts = []
    pos = 0
    for m in re.finditer(pattern, s):
        parts.extend([escape(s[pos:m.start()]), replace(m)])
        pos = m.end()
    return ''.join(parts) + escape(s[pos:])


MARKER = re.compile(r'([-+*]|[0-9]{1,9}\.) ')
FENCE = re.compile(r'```([A-Za-z0-9_-]*)$')


def group(lines, indent=''):
    items = []
    tag = None
    while lines and lines[-1].startswith(indent):
        m = MARKER.match(lines[-1][len(indent):])
        if not m:
            break
        new_tag = 'ol' if m[1].endswith('.') else 'ul'
        if tag and tag != new_tag:
            break
        tag = new_tag
        content = inline(lines.pop()[len(indent)+m.end():])
        if not indent:
            while lines and lines[-1].startswith('  ') and MARKER.match(lines[-1][2:]):
                content += group(lines, '  ')
        items.append('<li>' + content + '</li>')
    return f'<{tag}>' + ''.join(items) + f'</{tag}>'


def paragraph(s):
    return s and not (MARKER.match(s) or FENCE.match(s) or re.match(r'#{1,6} ', s))


def convert(lines):
    result = []
    while lines:
        s = lines.pop()
        if not s:
            continue
        if fence := FENCE.match(s):
            block = []
            while lines[-1] != '```':
                block.append(escape(lines.pop()) + '\n')
            lines.pop()
            attr = f' class="language-{fence[1]}"' if fence[1] else ''
            result.append(f'<pre><code{attr}>' + ''.join(block) + '</code></pre>')
        elif MARKER.match(s):
            lines.append(s)
            result.append(group(lines))
        elif m := re.match(r'^(#{1,6}) ', s):
            n = len(m[1])
            result.append(f'<h{n}>{inline(s[n+1:])}</h{n}>')
        else:
            p = [inline(s)]
            while lines and paragraph(lines[-1]):
                p.append(inline(lines.pop()))
            result.append('<p>' + ' '.join(p) + '</p>')
    return ''.join(x + '\n' for x in result)


try:
    _, path = sys.argv
    lines = Path(path).read_bytes().decode().split('\n')
    if lines[-1] == '':
        lines.pop()
    sys.stdout.buffer.write(convert([s.removesuffix('\r') for s in reversed(lines)]).encode())
except (ValueError, IndexError, OSError):
    sys.exit(2)
