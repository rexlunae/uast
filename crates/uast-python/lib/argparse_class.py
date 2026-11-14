"""argparse.ArgumentParser as a class a program derives from.

The built-in parser is a function, not a class; a class deriving from
`argparse.ArgumentParser` derives from this one instead. Each of its parsers
holds a built-in parser and hands it what the class does not override, and
the built-in parser's errors come back to `self.error`, so a program that
overrides `error`, `exit` or `_print_message` (as pyjson5's does) sees them
as CPython's parsing gives them."""

import sys
import argparse as _argparse

_native = _argparse.ArgumentParser


class ArgumentParser:
    def __init__(self, *args, **kwargs):
        parser = _native(*args, **kwargs)
        self._parser = parser
        parser._route_errors(self._parse_error)

    def _parse_error(self, message):
        self.error(message)

    def __getattr__(self, name):
        if name == "_parser":
            raise AttributeError(name)
        return getattr(self._parser, name)

    def parse_args(self, args=None, namespace=None):
        return self._parser.parse_args(*_given(args, namespace))

    def parse_known_args(self, args=None, namespace=None):
        return self._parser.parse_known_args(*_given(args, namespace))

    def parse_intermixed_args(self, args=None, namespace=None):
        return self._parser.parse_intermixed_args(*_given(args, namespace))

    def error(self, message):
        self.print_usage(sys.stderr)
        self.exit(2, "%(prog)s: error: %(message)s\n" % {"prog": self.prog, "message": message})

    def exit(self, status=0, message=None):
        if message:
            self._print_message(message, sys.stderr)
        sys.exit(status)

    def _print_message(self, message, file=None):
        if message:
            if file is None:
                file = sys.stderr
            file.write(message)

    def print_usage(self, file=None):
        if file is None:
            file = sys.stdout
        self._print_message(self.format_usage(), file)

    def print_help(self, file=None):
        if file is None:
            file = sys.stdout
        self._print_message(self.format_help(), file)


def _given(args, namespace):
    given = [sys.argv[1:] if args is None else list(args)]
    if namespace is not None:
        given.append(namespace)
    return given
