class Registry(type):
    """A metaclass whose property and methods are read from its classes."""

    @property
    def members(cls):
        return sorted(name for name in vars(cls) if not name.startswith('_'))

    @property
    def title(cls):
        return 'the class ' + cls.__name__

    def describe(cls):
        return '%s has %d' % (cls.__name__, len(cls.members))


class Shape(metaclass=Registry):
    sides = 4
    name = 'square'

    @property
    def label(self):
        return 'an object of ' + type(self).__name__


class Round(Shape):
    sides = 0


print(Shape.members, Round.members, Shape.describe(), Round.describe())
# The class's own property is its objects'; the metaclass's is the class's.
print(Shape.title, Shape().label, Round.title, Round().label)
try:
    Shape().members
except AttributeError as e:
    print('AttributeError')
print(isinstance(Registry.members, property), type(Shape).members is Registry.members)
