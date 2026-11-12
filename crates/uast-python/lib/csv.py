"""csv: writing comma-separated values, field by field as CPython's _csv
writes them.

writer and DictWriter are here, with CPython's dialects and quoting rules.
Reading (reader, DictReader, Sniffer) is not: it is an error rather than
an answer made up."""

QUOTE_MINIMAL, QUOTE_ALL, QUOTE_NONNUMERIC, QUOTE_NONE = range(4)
QUOTE_STRINGS, QUOTE_NOTNULL = 4, 5

__version__ = "1.0"


class Error(Exception):
    pass


class Dialect:
    _name = ""
    _valid = False
    delimiter = None
    quotechar = None
    escapechar = None
    doublequote = None
    skipinitialspace = None
    lineterminator = None
    quoting = None
    strict = None

    def __init__(self):
        if self.__class__ != Dialect:
            self._valid = True
        self._validate()

    def _validate(self):
        try:
            _Params(self, {})
        except TypeError as e:
            raise Error(str(e)) from None


class excel(Dialect):
    delimiter = ","
    quotechar = '"'
    doublequote = True
    skipinitialspace = False
    lineterminator = "\r\n"
    quoting = QUOTE_MINIMAL


class excel_tab(excel):
    delimiter = "\t"


class unix_dialect(Dialect):
    delimiter = ","
    quotechar = '"'
    doublequote = True
    skipinitialspace = False
    lineterminator = "\n"
    quoting = QUOTE_ALL


_dialects = {"excel": excel, "excel-tab": excel_tab, "unix": unix_dialect}


def register_dialect(name, dialect=None, **fmtparams):
    if not isinstance(name, str):
        raise TypeError("dialect name must be a string")
    _dialects[name] = _Params(dialect, fmtparams)


def unregister_dialect(name):
    if name not in _dialects:
        raise Error("unknown dialect")
    del _dialects[name]


def get_dialect(name):
    if name not in _dialects:
        raise Error("unknown dialect")
    return _dialects[name]


def list_dialects():
    return list(_dialects)


# A parameter that was not given, as apart from one given as None.
_UNSET = object()
_NAMES = (
    "delimiter",
    "doublequote",
    "escapechar",
    "lineterminator",
    "quotechar",
    "quoting",
    "skipinitialspace",
    "strict",
)


def _char(name, value, default):
    if value is _UNSET:
        return default
    if not isinstance(value, str):
        raise TypeError('"%s" must be string, not %s' % (name, type(value).__name__))
    if len(value) != 1:
        raise TypeError('"%s" must be a 1-character string' % name)
    return value


def _char_or_none(name, value, default):
    if value is _UNSET:
        return default
    if value is None:
        return None
    if not isinstance(value, str):
        raise TypeError(
            '"%s" must be string or None, not %s' % (name, type(value).__name__)
        )
    if len(value) != 1:
        raise TypeError('"%s" must be a 1-character string' % name)
    return value


def _truth(value, default):
    return default if value is _UNSET else bool(value)


def _check_char(name, c, lineterminator, allow_space):
    if c is None:
        return
    if c == "\r" or c == "\n" or (c == " " and not allow_space):
        raise ValueError("bad %s value" % name)
    if c in lineterminator:
        raise ValueError("bad %s or lineterminator value" % name)


class _Params:
    """A dialect's parameters with the ones given over them, checked as
    CPython checks them. A parameter that is not given, and that the
    dialect has no attribute for, takes its default; one that is given as
    None is checked as any other value is."""

    def __init__(self, dialect, fmtparams):
        given = {name: fmtparams.pop(name, _UNSET) for name in _NAMES}
        if fmtparams:
            name = next(iter(fmtparams))
            raise TypeError("'%s' is an invalid keyword argument for this function" % name)
        if isinstance(dialect, str):
            dialect = get_dialect(dialect)
        for name in _NAMES:
            if given[name] is _UNSET:
                given[name] = getattr(dialect, name, _UNSET)
        self.delimiter = _char("delimiter", given["delimiter"], ",")
        self.doublequote = _truth(given["doublequote"], True)
        self.escapechar = _char_or_none("escapechar", given["escapechar"], None)
        self.lineterminator = given["lineterminator"]
        if self.lineterminator is _UNSET:
            self.lineterminator = "\r\n"
        elif self.lineterminator is not None and not isinstance(self.lineterminator, str):
            raise TypeError('"lineterminator" must be a string')
        self.quotechar = _char_or_none("quotechar", given["quotechar"], '"')
        self.quoting = given["quoting"]
        if self.quoting is _UNSET:
            self.quoting = QUOTE_MINIMAL
        elif type(self.quoting) is not int:
            raise TypeError('"quoting" must be an integer')
        self.skipinitialspace = _truth(given["skipinitialspace"], False)
        self.strict = _truth(given["strict"], False)
        if self.quoting not in range(6):
            raise TypeError("bad \"quoting\" value")
        # No quote character and no word on quoting: nothing is quoted.
        if given["quotechar"] is None and given["quoting"] is _UNSET:
            self.quoting = QUOTE_NONE
        if self.quoting != QUOTE_NONE and self.quotechar is None:
            raise TypeError("quotechar must be set if quoting enabled")
        if self.lineterminator is None:
            raise TypeError("lineterminator must be set")
        _check_char("delimiter", self.delimiter, self.lineterminator, True)
        spaces = not self.skipinitialspace
        _check_char("escapechar", self.escapechar, self.lineterminator, spaces)
        _check_char("quotechar", self.quotechar, self.lineterminator, spaces)
        for first, second in (
            ("delimiter", "escapechar"),
            ("delimiter", "quotechar"),
            ("escapechar", "quotechar"),
        ):
            c = getattr(self, first)
            if c is not None and c == getattr(self, second):
                raise ValueError("bad %s or %s value" % (first, second))


def _is_number(value):
    return isinstance(value, (int, float, complex)) or (
        hasattr(value, "__index__") or hasattr(value, "__float__")
    ) and not isinstance(value, (str, bytes))


class _Writer:
    def __init__(self, fileobj, dialect, fmtparams):
        if not hasattr(fileobj, "write"):
            raise TypeError('argument 1 must have a "write" method')
        self._write = fileobj.write
        self.dialect = _Params(dialect, dict(fmtparams))

    def _field(self, field, quoted):
        d = self.dialect
        text = "" if field is None else str(field)
        if not text and d.delimiter == " " and d.skipinitialspace:
            # Unquoted, an empty field between spaces would be read as
            # the space before the next field.
            if d.quoting == QUOTE_NONE or (
                field is None and d.quoting in (QUOTE_STRINGS, QUOTE_NOTNULL)
            ):
                raise Error(
                    "empty field must be quoted if delimiter is a space "
                    "and skipinitialspace is true"
                )
            quoted = True
        out = []
        for c in text:
            want_escape = False
            if (
                c == d.delimiter
                or c == d.escapechar
                or c == d.quotechar
                or c == "\n"
                or c == "\r"
                or c in d.lineterminator
            ):
                if d.quoting == QUOTE_NONE:
                    want_escape = True
                else:
                    if c == d.quotechar:
                        if d.doublequote:
                            out.append(d.quotechar)
                        else:
                            want_escape = True
                    elif c == d.escapechar:
                        want_escape = True
                    if not want_escape:
                        quoted = True
                if want_escape:
                    if d.escapechar is None:
                        raise Error("need to escape, but no escapechar set")
                    out.append(d.escapechar)
            out.append(c)
        text = "".join(out)
        if quoted:
            text = d.quotechar + text + d.quotechar
        return text

    def writerow(self, row):
        d = self.dialect
        try:
            fields = list(row)
        except TypeError:
            raise Error("iterable expected, not %s" % type(row).__name__) from None
        written = []
        for field in fields:
            if d.quoting == QUOTE_NONNUMERIC:
                quoted = not _is_number(field)
            elif d.quoting == QUOTE_ALL:
                quoted = True
            elif d.quoting == QUOTE_STRINGS:
                quoted = isinstance(field, str)
            elif d.quoting == QUOTE_NOTNULL:
                quoted = field is not None
            else:
                quoted = False
            written.append(self._field(field, quoted))
        line = d.delimiter.join(written)
        if len(fields) == 1 and line == "":
            # A record of one empty field is written quoted, so that it
            # reads back as a field rather than as no fields.
            if d.quoting == QUOTE_NONE or (
                fields[0] is None and d.quoting in (QUOTE_STRINGS, QUOTE_NOTNULL)
            ):
                raise Error("single empty field record must be quoted")
            line = d.quotechar * 2
        return self._write(line + d.lineterminator)

    def writerows(self, rows):
        for row in rows:
            self.writerow(row)


def writer(fileobj, dialect=None, **fmtparams):
    # With no dialect the defaults are excel's, and they give way to what
    # is asked for: `quotechar=None` alone means no quoting.
    return _Writer(fileobj, dialect, fmtparams)


class DictWriter:
    def __init__(
        self, f, fieldnames, restval="", extrasaction="raise", dialect="excel", *args, **kwds
    ):
        if fieldnames is not None and iter(fieldnames) is fieldnames:
            fieldnames = list(fieldnames)
        self.fieldnames = fieldnames
        self.restval = restval
        if extrasaction.lower() not in ("raise", "ignore"):
            raise ValueError(
                "extrasaction (%s) must be 'raise' or 'ignore'" % extrasaction
            )
        self.extrasaction = extrasaction
        self.writer = writer(f, dialect, *args, **kwds)

    def writeheader(self):
        header = dict(zip(self.fieldnames, self.fieldnames))
        return self.writerow(header)

    def _dict_to_list(self, rowdict):
        if self.extrasaction == "raise":
            wrong_fields = rowdict.keys() - self.fieldnames
            if wrong_fields:
                raise ValueError(
                    "dict contains fields not in fieldnames: "
                    + ", ".join([repr(x) for x in wrong_fields])
                )
        return (rowdict.get(key, self.restval) for key in self.fieldnames)

    def writerow(self, rowdict):
        return self.writer.writerow(self._dict_to_list(rowdict))

    def writerows(self, rowdicts):
        return self.writer.writerows(map(self._dict_to_list, rowdicts))


def _not_here(name):
    def refuse(*args, **kwargs):
        raise NotImplementedError("csv.%s is not implemented here" % name)

    refuse.__name__ = name
    return refuse


reader = _not_here("reader")
DictReader = _not_here("DictReader")
Sniffer = _not_here("Sniffer")


def field_size_limit(*args):
    raise NotImplementedError("csv.field_size_limit is not implemented here")
