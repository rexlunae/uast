# Characters by their Unicode names, as codecs' namereplace asks.
import unicodedata as u
print(u.name('\xe9'), u.name('€'), u.name('\U0001F600'), u.name('\x00', 'dflt'), u.lookup('EURO SIGN'))
for call in (lambda: u.name('\x00'), lambda: u.lookup('NOT A NAME'), lambda: u.name('ab')):
    try:
        call()
    except Exception as x:
        print(type(x).__name__, x)
