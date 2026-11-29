"""Empty matches as Python has them since 3.7: after an empty match the
next one may start where it ended if it takes something there, in
findall, finditer, sub, subn and split alike. And escapes Python gives no
meaning to, refused where they are."""

import re


def spans(found):
    return [m.span() for m in found]


CASES = [
    (r'x*', 'abxd'),
    (r'\b', 'one two'),
    (r'\b|a', 'ab ba'),
    (r'(?=b)|b', 'abc'),
    (r'^|\w+', 'one two'),
    (r'|a', 'aa'),
    (r'a|', 'aa'),
    (r'a*?', 'aa'),
    (r'(?<=a)', 'aaa'),
    (r'$', 'ab\n'),
    (r'(?m)^', 'a\nb\n'),
    (r'(?m)$', 'a\nb\n'),
    (r'\B', 'ab cd'),
    (r'(a)|b*', 'abba'),
    (r'(a)(x)?|', 'ab'),
    (r'', ''),
    (r'x*', ''),
    (r'é*|(?=ü)', 'aéüb'),
    (r'\s*', 'a  b'),
    (r'(?i)A*', 'aAbA'),
    (r'(?x) a* # a comment at the end', 'baab'),
    (r'(a*)\1', 'aaab'),
]

for pattern, text in CASES:
    print(repr(pattern), repr(text))
    print('  findall ', re.findall(pattern, text))
    print('  finditer', spans(re.finditer(pattern, text)))
    print('  sub     ', repr(re.sub(pattern, '-', text)), re.subn(pattern, r'<\g<0>>', text))
    print('  split   ', re.split(pattern, text))

# What a count or maxsplit lets through, with empty matches among them.
print(re.sub('x*', '-', 'abxd', count=3), re.subn('x*', '-', 'abxd', count=4))
print(re.split('x*', 'abxd', maxsplit=2), re.split(r'\b', 'a b c', maxsplit=3))
# A replacement that is called sees each match, the empty ones too.
print(re.sub(r'\b|a', lambda m: '[%s:%d]' % (m.group(), m.start()), 'ab ba'))
# Groups in what split gives, also those that took no part.
print(re.split(r'(\b)', 'a b'), re.split(r'(x)*', 'axb'), re.split(r'(a)|b*', 'abba'))

# A compiled pattern searched between pos and endpos.
found = re.compile(r'\b|a')
print(found.findall('ab ba', 1), found.findall('ab ba', 1, 4))
print(spans(found.finditer('ab ba', 2, 5)), spans(found.finditer('ab ba', 0, 1)))
print(found.sub('-', 'ab ba'), found.split('ab ba'))

# Bytes, as text.
print(re.findall(rb'\b|a', b'ab ba'), re.sub(rb'x*', b'-', b'abxd'))
print(re.split(rb'\b', b'a b'), spans(re.finditer(rb'(?=b)|b', b'abc')))

# A buffer changed (not resized) between matches: after an empty match
# the next is looked for where it was, and may take what is there now.
buffer = bytearray(b'ab')
walk = re.finditer(rb'x*', buffer)
print(next(walk).span())
buffer[0:2] = b'xx'
print(spans(walk))
buffer = bytearray(b'aa aa')
walk = re.finditer(rb'a*', buffer)
print(next(walk).span())
buffer[2:3] = b'a'
print(spans(walk))

# An iterator taken a step at a time ends after an empty match at the end.
walk = re.finditer(r'x*', 'ab')
print([next(walk).span() for _ in range(3)], next(walk, 'spent'))

# Escapes Python refuses, where it says they are; the engine would read
# some of them as its own (\G, \K, \e, \h, \z, braces after \x).
for pattern in [r'\G', r'a\K', r'\e', r'\h', r'(?x) a \z', r'[\Z]', r'[\A]',
                r'[\B]', r'[ab\G]', r'\x4', r'\x{41}', r'[\x4]', r'\u12',
                r'(?i)ab\U0001', r'[\9]', r'\Q', 'a\n\\G', r'(?s)(?m)\p']:
    try:
        re.compile(pattern)
        print(repr(pattern), 'compiles')
    except re.error as e:
        print(repr(pattern), e.msg, e.pos, e.lineno, e.colno, '|', e)
# Those Python gives a meaning to.
for pattern, text in [(r'\x41', 'A'), (r'\u00e9', 'é'), (r'[\b]', '\b'),
                      (r'a\Z', 'a'), (r'\Aa', 'a'), (r'\a\f\v', '\a\f\v'),
                      (r'[\a\f\n\r\t\v]+', '\a\f\n\r\t\v'), (r'\U0001F600', '\U0001F600'),
                      (r'[\d\D]', 'x')]:
    print(repr(pattern), re.fullmatch(pattern, text) is not None)
