"""binascii: base64, hex and quoted-printable-free conversions, and CRC-32."""

import zlib as _zlib
from _zlib import held as _held


class Error(ValueError):
    pass


class Incomplete(Exception):
    pass


_B64 = b'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'
_B64_INDEX = {c: i for i, c in enumerate(_B64)}


_UNSET = object()


def _ascii(data):
    # What is turned back into bytes may be given as bytes, as an object
    # that holds bytes, or as text that is ASCII.
    if isinstance(data, str):
        try:
            return data.encode('ascii')
        except UnicodeEncodeError:
            raise ValueError('string argument should contain only ASCII characters')
    try:
        return _held(data)
    except TypeError:
        raise TypeError("argument should be bytes, buffer or ASCII string, not '%s'"
                        % type(data).__name__) from None


def b2a_base64(data, *, newline=True):
    data = _held(data)
    out = []
    for at in range(0, len(data) - len(data) % 3, 3):
        n = (data[at] << 16) | (data[at + 1] << 8) | data[at + 2]
        out.append(_B64[n >> 18])
        out.append(_B64[(n >> 12) & 63])
        out.append(_B64[(n >> 6) & 63])
        out.append(_B64[n & 63])
    rest = len(data) % 3
    if rest == 1:
        n = data[-1] << 16
        out.extend([_B64[n >> 18], _B64[(n >> 12) & 63], 61, 61])
    elif rest == 2:
        n = (data[-2] << 16) | (data[-1] << 8)
        out.extend([_B64[n >> 18], _B64[(n >> 12) & 63], _B64[(n >> 6) & 63], 61])
    if newline:
        out.append(10)
    return bytes(out)


def a2b_base64(data, *, strict_mode=False):
    data = _ascii(data)
    values = []
    pad = 0
    for c in data:
        if c == 61:
            pad += 1
            continue
        i = _B64_INDEX.get(c)
        if i is None:
            if strict_mode:
                raise Error('Only base64 data is allowed')
            continue
        if pad:
            if strict_mode:
                raise Error('Discontinuous padding')
            pad = 0
        values.append(i)
    if len(values) % 4 == 1:
        raise Error('Invalid base64-encoded string: number of data characters '
                    '(%d) cannot be 1 more than a multiple of 4' % len(values))
    out = []
    for at in range(0, len(values), 4):
        chunk = values[at:at + 4]
        n = 0
        for v in chunk:
            n = (n << 6) | v
        n <<= 6 * (4 - len(chunk))
        count = len(chunk) - 1
        for shift in (16, 8, 0)[:count]:
            out.append((n >> shift) & 0xff)
    return bytes(out)


def b2a_hex(data, sep=_UNSET, bytes_per_sep=1):
    data = _held(data)
    if sep is _UNSET:
        return data.hex().encode('ascii')
    # Between bytes, a separator may be any one byte, where text takes
    # only ASCII: it is put in after the grouping is done.
    high = None
    if isinstance(sep, (str, bytes)) and len(sep) == 1:
        byte = ord(sep) if isinstance(sep, str) else sep[0]
        if 127 < byte < 256:
            high, sep = bytes([byte]), ':'
    grouped = data.hex(sep, bytes_per_sep).encode('ascii')
    return grouped if high is None else grouped.replace(b':', high)


hexlify = b2a_hex


def a2b_hex(data):
    data = _ascii(data)
    if len(data) % 2:
        raise Error('Odd-length string')
    try:
        return bytes.fromhex(data.decode('ascii'))
    except ValueError:
        raise Error('Non-hexadecimal digit found')


unhexlify = a2b_hex


def crc32(data, value=0):
    return _zlib.crc32(_held(data), value)


def crc_hqx(data, value):
    for b in _held(data):
        value ^= b << 8
        for _ in range(8):
            if value & 0x8000:
                value = ((value << 1) ^ 0x1021) & 0xffff
            else:
                value = (value << 1) & 0xffff
    return value
