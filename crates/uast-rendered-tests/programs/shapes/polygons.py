from .circles import Circle


class Square:
    def __init__(self, side):
        self.side = side

    def area(self):
        return self.side * self.side


def sides(shape):
    return 0 if isinstance(shape, Circle) else 4
