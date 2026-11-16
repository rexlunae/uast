import sys

# With no finder at all nothing new is imported, but what the language
# itself does goes on working.
kept = sys.meta_path
sys.meta_path = []


class Spelled:
    def __getitem__(self, at):
        if at > 2:
            raise IndexError(at)
        return 'abc'[at]


counter = iter([1, 2, 3, 4])
print(list(iter(lambda: next(counter), 3)))
print(list(Spelled()), [letter.upper() for letter in Spelled()])
held = bytearray(b'ab')
held.append(99)
print(held, bytes(memoryview(b'abcd')[1:3]))
try:
    import widget
except ImportError as e:
    print(type(e).__name__, e)
sys.meta_path = kept
import widget
print(widget.origin)
