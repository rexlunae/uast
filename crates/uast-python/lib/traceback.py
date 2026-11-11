"""Formatting exceptions, after Python's traceback. Frames are not
objects here, so the stack shows only the exception itself."""

import sys


def _value_of(exc, value):
    if value is None and isinstance(exc, BaseException):
        return exc
    return value


def format_exception_only(exc, value=None):
    value = _value_of(exc, value)
    if value is None:
        return ["%s\n" % getattr(exc, "__name__", exc)]
    name = type(value).__name__
    text = str(value)
    return ["%s: %s\n" % (name, text) if text else "%s\n" % name]


def format_exception(exc, value=None, tb=None, limit=None, chain=True):
    value = _value_of(exc, value)
    return ["Traceback (most recent call last):\n"] + format_exception_only(type(value), value)


def format_exc(limit=None, chain=True):
    _, value, _ = sys.exc_info()
    if value is None:
        return "NoneType: None\n"
    return "".join(format_exception(value))


def print_exception(exc, value=None, tb=None, limit=None, file=None, chain=True):
    (file or sys.stderr).write("".join(format_exception(exc, value, tb)))


def print_exc(limit=None, file=None, chain=True):
    (file or sys.stderr).write(format_exc())


def format_tb(tb, limit=None):
    return []


def extract_tb(tb, limit=None):
    return []


def extract_stack(f=None, limit=None):
    return []


def format_stack(f=None, limit=None):
    return []


def print_stack(f=None, limit=None, file=None):
    pass


def format_list(extracted_list):
    return []
