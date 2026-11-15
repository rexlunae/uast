"""Formatting exceptions, after Python's traceback. A traceback holds
the file and line of each call, not the function's name or the source
line, so a frame is shown as `File "...", line N`."""

import sys

_sentinel = object()


def _value_of(exc, value):
    if (value is None or value is _sentinel) and isinstance(exc, BaseException):
        return exc
    return None if value is _sentinel else value


def _traceback_of(exc, value, tb):
    """The traceback to show: the one given (None shows no frames), or,
    for an exception given alone, its own; the one of the exception being
    handled stands in for its own while it is handled."""
    if tb is not _sentinel:
        return tb
    value = _value_of(exc, value)
    tb = getattr(value, "__traceback__", None)
    if tb is None and value is not None:
        _, handled, handled_tb = sys.exc_info()
        if handled is value:
            tb = handled_tb
    return tb


def format_exception_only(exc, value=_sentinel):
    value = _value_of(exc, value)
    if value is None:
        return ["%s\n" % getattr(exc, "__name__", exc)]
    name = type(value).__name__
    text = str(value)
    return ["%s: %s\n" % (name, text) if text else "%s\n" % name]


def format_exception(exc, value=_sentinel, tb=_sentinel, limit=None, chain=True):
    tb = _traceback_of(exc, value, tb)
    value = _value_of(exc, value)
    made = TracebackException(type(value), value, tb, limit=limit, compact=True)
    return list(made.format(chain=chain))


def format_exc(limit=None, chain=True):
    _, value, tb = sys.exc_info()
    if value is None:
        return "NoneType: None\n"
    return "".join(format_exception(type(value), value, tb, limit, chain))


def print_exception(exc, value=_sentinel, tb=_sentinel, limit=None, file=None, chain=True):
    (file or sys.stderr).write("".join(format_exception(exc, value, tb, limit, chain)))


def print_exc(limit=None, file=None, chain=True):
    (file or sys.stderr).write(format_exc(limit, chain))


def format_tb(tb, limit=None):
    return extract_tb(tb, limit).format()


def print_tb(tb, limit=None, file=None):
    (file or sys.stderr).write("".join(format_tb(tb, limit)))


def extract_tb(tb, limit=None):
    return StackSummary.extract(walk_tb(tb), limit=limit)


def extract_stack(f=None, limit=None):
    return StackSummary()


def format_stack(f=None, limit=None):
    return []


def print_stack(f=None, limit=None, file=None):
    pass


def format_list(extracted_list):
    return StackSummary.from_list(extracted_list).format()


_cause_message = (
    "\nThe above exception was the direct cause of the following exception:\n\n"
)
_context_message = (
    "\nDuring handling of the above exception, another exception occurred:\n\n"
)


class TracebackException:
    """An exception made ready to format: its type, its text, and the
    exceptions it was raised from or while handling."""

    def __init__(self, exc_type, exc_value, exc_traceback, *, limit=None,
                 lookup_lines=True, capture_locals=False, compact=False,
                 max_group_width=15, max_group_depth=10, _seen=None):
        if _seen is None:
            _seen = set()
        _seen.add(id(exc_value))
        self.exc_type = exc_type
        self.stack = StackSummary.extract(walk_tb(exc_traceback), limit=limit)
        self._str = "" if exc_value is None else str(exc_value)
        self.__notes__ = getattr(exc_value, "__notes__", None)
        self.__cause__ = None
        self.__context__ = None
        self.__suppress_context__ = False
        if exc_value is None:
            return
        self.__suppress_context__ = bool(getattr(exc_value, "__suppress_context__", False))
        cause = getattr(exc_value, "__cause__", None)
        if cause is not None and id(cause) not in _seen:
            self.__cause__ = TracebackException(
                type(cause), cause, getattr(cause, "__traceback__", None), limit=limit, _seen=_seen)
        context = getattr(exc_value, "__context__", None)
        if context is not None and id(context) not in _seen:
            if not (compact and (self.__cause__ is not None or self.__suppress_context__)):
                self.__context__ = TracebackException(
                    type(context), context, getattr(context, "__traceback__", None),
                    limit=limit, _seen=_seen)

    @classmethod
    def from_exception(cls, exc, *args, **kwargs):
        return cls(type(exc), exc, _traceback_of(exc, _sentinel, _sentinel), *args, **kwargs)

    @property
    def exc_type_str(self):
        return getattr(self.exc_type, "__qualname__", getattr(self.exc_type, "__name__", "None"))

    def __eq__(self, other):
        if isinstance(other, TracebackException):
            return self.__dict__ == other.__dict__
        return NotImplemented

    def __str__(self):
        return self._str

    def format_exception_only(self, *, show_group=False):
        if self.exc_type is None:
            yield "NoneType: None\n"
            return
        name = self.exc_type_str
        module = getattr(self.exc_type, "__module__", "builtins")
        if module not in ("__main__", "builtins", None):
            name = module + "." + name
        yield "%s: %s\n" % (name, self._str) if self._str else "%s\n" % name
        for note in self.__notes__ or ():
            yield "%s\n" % note

    def format(self, *, chain=True, _ctx=None):
        if chain:
            if self.__cause__ is not None:
                yield from self.__cause__.format(chain=chain)
                yield _cause_message
            elif self.__context__ is not None and not self.__suppress_context__:
                yield from self.__context__.format(chain=chain)
                yield _context_message
        if self.stack:
            yield "Traceback (most recent call last):\n"
            yield from self.stack.format()
        yield from self.format_exception_only()

    def print(self, *, file=None, chain=True):
        for line in self.format(chain=chain):
            print(line, file=file or sys.stderr, end="")


class FrameSummary:
    def __init__(self, filename, lineno, name, *, lookup_line=True,
                 locals=None, line=None, end_lineno=None, colno=None,
                 end_colno=None):
        self.filename = filename
        self.lineno = lineno
        self.name = name
        self._line = line
        self.locals = locals
        self.end_lineno = end_lineno
        self.colno = colno
        self.end_colno = end_colno

    @property
    def line(self):
        return self._line

    def __eq__(self, other):
        if isinstance(other, FrameSummary):
            return (self.filename == other.filename and
                    self.lineno == other.lineno and
                    self.name == other.name and
                    self.locals == other.locals)
        if isinstance(other, tuple):
            return (self.filename, self.lineno, self.name, self.line) == other
        return NotImplemented

    def __repr__(self):
        return "<FrameSummary file %s, line %s in %s>" % (self.filename, self.lineno, self.name)

    def __iter__(self):
        return iter([self.filename, self.lineno, self.name, self.line])

    def __getitem__(self, pos):
        return (self.filename, self.lineno, self.name, self.line)[pos]

    def __len__(self):
        return 4


class StackSummary(list):
    @classmethod
    def extract(klass, frame_gen, *, limit=None, lookup_lines=True,
                capture_locals=False):
        result = klass()
        for frame, lineno in frame_gen:
            code = frame.f_code
            result.append(FrameSummary(code.co_filename, lineno, code.co_name))
        # As Python's: the first `limit` frames, or the last `-limit`.
        if limit is not None:
            if limit >= 0:
                del result[limit:]
            else:
                del result[:max(0, len(result) + limit)]
        return result

    @classmethod
    def from_list(klass, a_list):
        result = klass()
        for frame in a_list:
            if isinstance(frame, FrameSummary):
                result.append(frame)
            else:
                filename, lineno, name, line = frame
                result.append(FrameSummary(filename, lineno, name, line=line))
        return result

    def format_frame_summary(self, frame_summary):
        row = '  File "%s", line %s' % (frame_summary.filename, frame_summary.lineno)
        # A frame taken from a traceback has no function name here.
        if frame_summary.name and frame_summary.name != "<unknown>":
            row += ", in %s" % frame_summary.name
        row += "\n"
        if frame_summary.line:
            row += "    %s\n" % frame_summary.line.strip()
        return row

    def format(self):
        return [self.format_frame_summary(frame) for frame in self]


def walk_tb(tb):
    """Each frame of the traceback `tb` and its line, the outermost call
    first."""
    while tb is not None:
        yield tb.tb_frame, tb.tb_lineno
        tb = tb.tb_next


def walk_stack(f):
    return iter(())


def clear_frames(tb):
    # Frames are not objects here; there are no locals to clear.
    pass
