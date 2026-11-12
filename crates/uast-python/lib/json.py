"""Python's json. Writing is _json's (native); reading is _json's too when
nothing asks for more, and otherwise CPython's own json.decoder and
json.scanner, which also say where a document goes wrong."""

import _json
from json import decoder as _decoder
from json.decoder import JSONDecodeError

__all__ = [
    "dump", "dumps", "load", "loads",
    "JSONDecoder", "JSONDecodeError", "JSONEncoder",
]


class JSONEncoder:
    item_separator = ", "
    key_separator = ": "

    def __init__(self, *, skipkeys=False, ensure_ascii=True,
                 check_circular=True, allow_nan=True, sort_keys=False,
                 indent=None, separators=None, default=None):
        self.skipkeys = skipkeys
        self.ensure_ascii = ensure_ascii
        self.check_circular = check_circular
        self.allow_nan = allow_nan
        self.sort_keys = sort_keys
        self.indent = indent
        if separators is not None:
            self.item_separator, self.key_separator = separators
        elif indent is not None:
            self.item_separator = ","
        if default is not None:
            self.default = default

    def default(self, o):
        raise TypeError(
            f"Object of type {o.__class__.__name__} is not JSON serializable")

    def encode(self, o):
        return _json.dumps(
            o,
            skipkeys=self.skipkeys,
            check_circular=self.check_circular,
            allow_nan=self.allow_nan,
            ensure_ascii=self.ensure_ascii,
            sort_keys=self.sort_keys,
            indent=self.indent,
            separators=(self.item_separator, self.key_separator),
            default=self.default,
        )

    def iterencode(self, o, _one_shot=False):
        yield self.encode(o)


class JSONDecoder(_decoder.JSONDecoder):
    """CPython's decoder, which reads a document the native decoder's way
    when given none of the options only CPython's has."""

    def __init__(self, *, object_hook=None, parse_float=None, parse_int=None,
                 parse_constant=None, strict=True, object_pairs_hook=None):
        super().__init__(object_hook=object_hook, parse_float=parse_float,
                         parse_int=parse_int, parse_constant=parse_constant,
                         strict=strict, object_pairs_hook=object_pairs_hook)
        self._native = (parse_float is None and parse_int is None
                        and parse_constant is None and strict)

    def decode(self, s, _w=_decoder.WHITESPACE.match):
        if self._native:
            try:
                return _json.loads(
                    s,
                    object_hook=self.object_hook,
                    object_pairs_hook=self.object_pairs_hook,
                )
            except JSONDecodeError:
                # CPython's decoder says where it goes wrong (or reads
                # what the native one does not).
                pass
        return super().decode(s, _w)


_default_decoder = JSONDecoder()


def dumps(obj, *, cls=None, **kw):
    if cls is not None:
        return cls(**kw).encode(obj)
    return _json.dumps(obj, **kw)


def dump(obj, fp, *, cls=None, **kw):
    fp.write(dumps(obj, cls=cls, **kw))


def loads(s, *, cls=None, **kw):
    if isinstance(s, (bytes, bytearray)):
        s = s.decode("utf-8")
    if cls is None:
        if not kw:
            return _default_decoder.decode(s)
        cls = JSONDecoder
    return cls(**kw).decode(s)


def load(fp, *, cls=None, **kw):
    return loads(fp.read(), cls=cls, **kw)
