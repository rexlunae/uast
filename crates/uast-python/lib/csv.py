"""csv: reading and writing comma-separated values, character by character
as CPython's _csv reads and writes them.

reader, writer, DictReader and DictWriter are here, with CPython's dialects
and quoting rules. Sniffer, which guesses a dialect, is not: it is an error
rather than an answer made up."""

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


# The reader's states, as CPython's _csv names them.
(
    _START_RECORD,
    _START_FIELD,
    _ESCAPED_CHAR,
    _IN_FIELD,
    _IN_QUOTED_FIELD,
    _ESCAPE_IN_QUOTED_FIELD,
    _QUOTE_IN_QUOTED_FIELD,
    _EAT_CRNL,
    _AFTER_ESCAPED_CRNL,
) = range(9)

# The end of a line the iterator gave, as apart from any character in it.
_EOL = object()

_field_limit = 128 * 1024


def field_size_limit(*args):
    global _field_limit
    if len(args) > 1:
        raise TypeError(
            "field_size_limit expected at most 1 argument, got %d" % len(args)
        )
    old = _field_limit
    if args:
        if not isinstance(args[0], int):
            raise TypeError("limit must be an integer")
        _field_limit = args[0]
    return old


class _Reader:
    def __init__(self, iterable, dialect, fmtparams):
        self._lines = iter(iterable)
        self.dialect = _Params(dialect, dict(fmtparams))
        self.line_num = 0
        self._reset()

    def _reset(self):
        self._fields = []
        self._field = []
        self._unquoted = True
        self._state = _START_RECORD

    def __iter__(self):
        return self

    def _save(self):
        d = self.dialect
        if (
            self._unquoted
            and not self._field
            and d.quoting in (QUOTE_NOTNULL, QUOTE_STRINGS)
        ):
            value = None
        else:
            value = "".join(self._field)
            if (
                self._unquoted
                and self._field
                and d.quoting in (QUOTE_NONNUMERIC, QUOTE_STRINGS)
            ):
                value = float(value)
        self._field = []
        self._unquoted = True
        self._fields.append(value)

    def _add(self, c):
        if len(self._field) >= _field_limit:
            raise Error("field larger than field limit (%d)" % _field_limit)
        self._field.append(c)

    def _end_of_line(self, c):
        self._save()
        self._state = _START_RECORD if c is _EOL else _EAT_CRNL

    def _char(self, c):
        d = self.dialect
        quoted = d.quoting != QUOTE_NONE
        state = self._state
        if state == _START_RECORD:
            if c is _EOL:
                return
            if c == "\n" or c == "\r":
                self._state = _EAT_CRNL
                return
            state = self._state = _START_FIELD
        if state == _START_FIELD:
            if c is _EOL or c == "\n" or c == "\r":
                self._end_of_line(c)
            elif quoted and c == d.quotechar:
                self._unquoted = False
                self._state = _IN_QUOTED_FIELD
            elif c == d.escapechar:
                self._state = _ESCAPED_CHAR
            elif c == " " and d.skipinitialspace:
                pass
            elif c == d.delimiter:
                self._save()
            else:
                self._add(c)
                self._state = _IN_FIELD
        elif state == _ESCAPED_CHAR:
            if c == "\n" or c == "\r":
                self._add(c)
                self._state = _AFTER_ESCAPED_CRNL
                return
            self._add("\n" if c is _EOL else c)
            self._state = _IN_FIELD
        elif state == _AFTER_ESCAPED_CRNL or state == _IN_FIELD:
            if state == _AFTER_ESCAPED_CRNL and c is _EOL:
                return
            if c is _EOL or c == "\n" or c == "\r":
                self._end_of_line(c)
            elif c == d.escapechar:
                self._state = _ESCAPED_CHAR
            elif c == d.delimiter:
                self._save()
                self._state = _START_FIELD
            else:
                # As CPython: the state stays as it is, so after an escaped
                # line end the end of the next line is still not the
                # record's.
                self._add(c)
        elif state == _IN_QUOTED_FIELD:
            if c is _EOL:
                pass
            elif c == d.escapechar:
                self._state = _ESCAPE_IN_QUOTED_FIELD
            elif quoted and c == d.quotechar:
                self._state = _QUOTE_IN_QUOTED_FIELD if d.doublequote else _IN_FIELD
            else:
                self._add(c)
        elif state == _ESCAPE_IN_QUOTED_FIELD:
            self._add("\n" if c is _EOL else c)
            self._state = _IN_QUOTED_FIELD
        elif state == _QUOTE_IN_QUOTED_FIELD:
            if quoted and c == d.quotechar:
                self._add(c)
                self._state = _IN_QUOTED_FIELD
            elif c == d.delimiter:
                self._save()
                self._state = _START_FIELD
            elif c is _EOL or c == "\n" or c == "\r":
                self._end_of_line(c)
            elif not d.strict:
                self._add(c)
                self._state = _IN_FIELD
            else:
                raise Error("'%s' expected after '%s'" % (d.delimiter, d.quotechar))
        elif state == _EAT_CRNL:
            if c == "\n" or c == "\r":
                pass
            elif c is _EOL:
                self._state = _START_RECORD
            else:
                raise Error(
                    "new-line character seen in unquoted field - "
                    "do you need to open the file with newline=''?"
                )

    def __next__(self):
        self._reset()
        while True:
            try:
                line = next(self._lines)
            except StopIteration:
                if self._field or self._state == _IN_QUOTED_FIELD:
                    if self.dialect.strict:
                        raise Error("unexpected end of data") from None
                    self._save()
                    break
                raise
            if not isinstance(line, str):
                raise Error(
                    "iterator should return strings, not %s "
                    "(the file should be opened in text mode)" % type(line).__name__
                )
            self.line_num += 1
            for c in line:
                self._char(c)
            self._char(_EOL)
            if self._state == _START_RECORD:
                break
        fields = self._fields
        self._fields = []
        return fields


def reader(iterable, dialect=None, **fmtparams):
    # Given no dialect, the parameters are excel's defaults, which give way
    # to what is asked for: `quotechar=None` alone means no quoting.
    return _Reader(iterable, dialect, fmtparams)


class DictReader:
    def __init__(
        self, f, fieldnames=None, restkey=None, restval=None, dialect="excel", *args, **kwds
    ):
        if fieldnames is not None and iter(fieldnames) is fieldnames:
            fieldnames = list(fieldnames)
        self._fieldnames = fieldnames
        self.restkey = restkey
        self.restval = restval
        self.reader = reader(f, dialect, *args, **kwds)
        self.dialect = dialect
        self.line_num = 0

    def __iter__(self):
        return self

    @property
    def fieldnames(self):
        if self._fieldnames is None:
            try:
                self._fieldnames = next(self.reader)
            except StopIteration:
                pass
        self.line_num = self.reader.line_num
        return self._fieldnames

    @fieldnames.setter
    def fieldnames(self, value):
        self._fieldnames = value

    def __next__(self):
        if self.line_num == 0:
            # Read for what it sets: the field names, from the first row.
            self.fieldnames
        row = next(self.reader)
        self.line_num = self.reader.line_num
        # Blank rows are skipped, which would give a dict of restval only.
        while row == []:
            row = next(self.reader)
        d = dict(zip(self.fieldnames, row))
        lf = len(self.fieldnames)
        lr = len(row)
        if lf < lr:
            d[self.restkey] = row[lf:]
        elif lf > lr:
            for key in self.fieldnames[lr:]:
                d[key] = self.restval
        return d


def _not_here(name):
    def refuse(*args, **kwargs):
        raise NotImplementedError("csv.%s is not implemented here" % name)

    refuse.__name__ = name
    return refuse


Sniffer = _not_here("Sniffer")
