"""A package the tests import."""
from . import polygons
from .circles import Circle

NAME = __name__ + " in " + __package__


def area_of(shape):
    return shape.area()
