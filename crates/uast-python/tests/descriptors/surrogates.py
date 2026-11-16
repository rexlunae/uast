# html5lib asks whether text can hold a lone surrogate by evaluating one
# and catching what fails. A string literal naming a lone surrogate is a
# SyntaxError here (this interpreter's text holds characters only), so
# the test takes its `except` branch; CPython's takes `else`. This file
# pins that the answer is an exception, and what text that has no
# surrogate still reads.
try:
    _x = eval('"\\uD800"')
    assert isinstance(_x, str)
except Exception as e:
    print('no lone surrogates', type(e).__name__)
else:
    print('lone surrogates', len(_x))

print(len("é\U0001F600"), "\x41B\U00000043")
for text in ['"\\x4"', '"\\u12"', '"\\U0011ffff"']:
    try:
        eval(text)
    except SyntaxError:
        print('SyntaxError', text)
