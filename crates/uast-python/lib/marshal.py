"""Python's marshal, for the plain values it can hold: None, booleans,
integers, floats, strings, bytes, and tuples, lists, dicts, sets and
frozensets of them.

A code object is kept as what `compile` was given for it (its source,
file name and mode) and compiled again when read, since code here is
the source it was compiled from. The format is this module's own: it
reads back what it wrote, which is all callers such as caches (Jinja's
bytecode cache) need."""

version = 4


def _write(value, out):
    if value is None:
        out.append("N")
    elif value is True:
        out.append("T")
    elif value is False:
        out.append("F")
    elif isinstance(value, int):
        out.append("i%d;" % value)
    elif isinstance(value, float):
        out.append("f%s;" % repr(value))
    elif isinstance(value, str):
        data = value.encode("utf-8")
        out.append("s%d;" % len(data))
        out.append(data.hex())
    elif isinstance(value, bytes):
        out.append("b%d;" % len(value))
        out.append(value.hex())
    elif isinstance(value, (tuple, list, set, frozenset)):
        tag = {tuple: "(", list: "[", set: "<", frozenset: ">"}[type(value)]
        out.append("%s%d;" % (tag, len(value)))
        for item in value:
            _write(item, out)
    elif isinstance(value, dict):
        out.append("{%d;" % len(value))
        for key, item in value.items():
            _write(key, out)
            _write(item, out)
    else:
        from _ast_tree import code_parts
        parts = code_parts(value)
        if parts is None:
            raise ValueError("unmarshallable object")
        out.append("c")
        _write(parts, out)


def dumps(value, version=version):
    out = []
    _write(value, out)
    return "".join(out).encode("ascii")


def _number(text, at):
    end = text.find(";", at)
    if end < 0:
        raise EOFError("marshal data too short")
    return text[at:end], end + 1


def _read(text, at):
    tag = text[at]
    at += 1
    if tag == "N":
        return None, at
    if tag == "T":
        return True, at
    if tag == "F":
        return False, at
    if tag == "i":
        digits, at = _number(text, at)
        return int(digits), at
    if tag == "f":
        digits, at = _number(text, at)
        return float(digits), at
    if tag in "sb":
        count, at = _number(text, at)
        end = at + 2 * int(count)
        data = bytes.fromhex(text[at:end])
        return (data.decode("utf-8") if tag == "s" else data), end
    if tag in "([<>{":
        count, at = _number(text, at)
        items = []
        for _ in range(int(count) * (2 if tag == "{" else 1)):
            item, at = _read(text, at)
            items.append(item)
        if tag == "(":
            return tuple(items), at
        if tag == "[":
            return items, at
        if tag == "<":
            return set(items), at
        if tag == ">":
            return frozenset(items), at
        return dict(zip(items[0::2], items[1::2])), at
    if tag == "c":
        (source, filename, mode), at = _read(text, at)
        return compile(source, filename, mode), at
    raise ValueError("bad marshal data (unknown type code)")


def _value(text):
    if not text:
        raise EOFError("EOF read where object expected")
    try:
        value, at = _read(text, 0)
    except IndexError:
        raise EOFError("marshal data too short")
    if at > len(text):
        raise EOFError("marshal data too short")
    return value, at


def _first(data):
    """The first value in `data`, and how many bytes it took. The format
    is ASCII, so only the ASCII bytes before anything else are parsed:
    what follows the value may be any bytes."""
    data = bytes(data)
    cut = len(data)
    for at, byte in enumerate(data):
        if byte >= 0x80:
            cut = at
            break
    try:
        return _value(data[:cut].decode("ascii"))
    except EOFError:
        if cut < len(data):
            raise ValueError("bad marshal data (unknown type code)")
        raise


def loads(data):
    return _first(data)[0]


def dump(value, file, version=version):
    file.write(dumps(value))


def load(file):
    data = bytes(file.read())
    value, at = _first(data)
    # The file is left just past the value, for whatever reads on.
    _give_back(file, len(data) - at)
    return value


def _give_back(file, unread):
    """Puts the reading place of `file` back by `unread` bytes, where the
    file can seek: a stream that cannot keeps its place past them."""
    if not unread:
        return
    try:
        if not file.seekable():
            return
    except AttributeError:
        if not (hasattr(file, "seek") and hasattr(file, "tell")):
            return
    except (OSError, ValueError):
        return
    try:
        file.seek(file.tell() - unread)
    except (OSError, ValueError):
        pass
