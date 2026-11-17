"""The integer-index sequence fallback for iter()."""
class Iterator:
    def __init__(self, value):
        self.value = value
        self.index = 0
        self.exhausted = False

    def __iter__(self):
        return self

    def __next__(self):
        if self.exhausted:
            raise StopIteration
        try:
            value = self.value[self.index]
        except (IndexError, StopIteration):
            self.exhausted = True
            raise StopIteration
        self.index += 1
        return value


class CallableIterator:
    """iter(callable, sentinel): calls until the sentinel comes back."""

    def __init__(self, function, sentinel):
        self.function = function
        self.sentinel = sentinel
        self.exhausted = False

    def __iter__(self):
        return self

    def __next__(self):
        if self.exhausted:
            raise StopIteration
        try:
            value = self.function()
        except StopIteration:
            self.exhausted = True
            raise
        if value == self.sentinel:
            self.exhausted = True
            raise StopIteration
        return value


class reversed:
    """reversed(sequence) for what has a length and takes whole numbers."""

    def __init__(self, sequence, length):
        self.sequence = sequence
        self.index = length - 1

    def __iter__(self):
        return self

    def __next__(self):
        if self.index >= 0:
            try:
                value = self.sequence[self.index]
            except (IndexError, StopIteration):
                self.index = -1
                self.sequence = None
                raise StopIteration
            self.index -= 1
            return value
        self.sequence = None
        raise StopIteration
