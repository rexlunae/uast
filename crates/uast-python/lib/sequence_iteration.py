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
