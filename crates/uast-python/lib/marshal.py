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


def loads(data):
    try:
        text = bytes(data).decode("ascii")
    except UnicodeDecodeError:
        raise ValueError("bad marshal data (unknown type code)")
    return _value(text)[0]


def dump(value, file, version=version):
    file.write(dumps(value))


def load(file):
    data = file.read()
    try:
        text = bytes(data).decode("ascii")
    except UnicodeDecodeError:
        raise ValueError("bad marshal data (unknown type code)")
    value, at = _value(text)
    # The file is left just past the value, for whatever reads on.
    if at < len(text) and hasattr(file, "seek") and hasattr(file, "tell"):
        file.seek(file.tell() - (len(text) - at))
    return value
