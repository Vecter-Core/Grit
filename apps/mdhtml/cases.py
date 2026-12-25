import random


def cases():
    rng = random.Random(2512)
    docs = ['', '```\nabc', '## x\r\n- a\r\n  - b\r\n- c',
            '**a** *b* `<>` [x](a&")', 'a\nb\n\nc', '*unclosed']
    docs.extend(['1. first\n  - x\n  2. y\n2. last\n- switch',
                 '```gt\n# **raw**\n```', 'a\n* b\n+ c\n  - d'])
    for i in range(300):
        lines = []
        for _ in range(rng.randrange(2, 16)):
            prefix = rng.choice(['# ', '###### ', '', '- ', '  - ', '### ', '1. ', '  2. ', '+ ', '  * '])
            body = rng.choice(['Việt', '**x**', '*"&*', '`*a*`', '[<>](a&b)', ''])
            lines.append(rng.choice([prefix + body + str(i), '', '```gt\n<&"\n```']))
        docs.append('\n'.join(lines))
    return [(str(i), {'in': s.encode()}, ['in']) for i, s in enumerate(docs)] + [
        ('missing', {}, ['in']), ('usage', {}, [])]
