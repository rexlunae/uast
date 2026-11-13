# Classes: inheritance, properties, operators and what a class body reads.
import shapes
from shapes import Circle, area_of
from shapes.polygons import Square, sides


class Vector:
    dimensions = 2
    made = 0

    def __init__(self, x, y):
        self.x = x
        self.y = y
        Vector.made += 1

    def __repr__(self):
        return "Vector(%r, %r)" % (self.x, self.y)

    def __add__(self, other):
        return Vector(self.x + other.x, self.y + other.y)

    def __eq__(self, other):
        return (self.x, self.y) == (other.x, other.y)

    def __iter__(self):
        yield self.x
        yield self.y

    def __len__(self):
        return self.dimensions

    @property
    def length(self):
        return (self.x**2 + self.y**2) ** 0.5

    @classmethod
    def zero(cls):
        return cls(0, 0)

    @staticmethod
    def parse(text):
        x, y = text.split(",")
        return Vector(int(x), int(y))


class Labelled(Vector):
    scale = Vector.dimensions * 2
    names = [n.upper() for n in ("a", "b")]

    def __init__(self, x, y, label):
        super().__init__(x, y)
        self.label = label

    def __repr__(self):
        return self.label + ":" + super().__repr__()


v = Vector(3, 4) + Vector.parse("1,1")
print(v, v.length, list(v), len(v), v == Vector(4, 5), Vector.zero(), Vector.made)
w = Labelled(1, 2, "w")
print(w, w + v, isinstance(w, Vector), Labelled.scale, Labelled.names, Labelled.__mro__[1].__name__)
print(shapes.NAME, area_of(Circle(1)) > 3.14, Square(3).area(), sides(Square(2)), shapes.polygons.__name__)
try:
    w.missing
except AttributeError as error:
    print("attribute:", type(error).__name__)
print(hasattr(w, "label"), getattr(w, "nothing", "default"), vars(w))


class Managed:
    def __init__(self, log):
        self.log = log

    def __enter__(self):
        self.log.append("enter")
        return self

    def __exit__(self, kind, value, trace):
        self.log.append("exit %s" % (kind.__name__ if kind else None))
        return kind is KeyError


log = []
with Managed(log) as managed:
    log.append("body")
with Managed(log):
    raise KeyError("swallowed")
print(log)
try:
    with Managed(log):
        raise ValueError("passes")
except ValueError as error:
    print(error, log[-1])
