"""UUIDs (RFC 4122): parsed from and shown as their standard text."""


class UUID:

    def __init__(self, hex=None, bytes=None, int=None, version=None):
        if [hex, bytes, int].count(None) != 2:
            raise TypeError('one of the hex, bytes or int arguments must be given')
        if hex is not None:
            text = hex.replace('urn:', '').replace('uuid:', '')
            text = text.strip('{}').replace('-', '')
            if len(text) != 32:
                raise ValueError('badly formed hexadecimal UUID string')
            for c in text.lower():
                if c not in '0123456789abcdef':
                    raise ValueError('badly formed hexadecimal UUID string')
            self._hex = text.lower()
            return
        elif bytes is not None:
            if len(bytes) != 16:
                raise ValueError('bytes is not a 16-char string')
            data = list(bytes)
        else:
            if int < 0 or int.bit_length() > 128:
                raise ValueError('int is out of range (need a 128-bit value)')
            data = [(int >> (8 * (15 - k))) & 0xff for k in range(16)]
        if version is not None:
            data[8] = (data[8] & 0x3f) | 0x80
            data[6] = (data[6] & 0x0f) | (version << 4)
        # Kept as text: a 128-bit value need not fit the evaluator's ints.
        self._hex = ''.join('%02x' % b for b in data)

    @property
    def hex(self):
        return self._hex

    @property
    def int(self):
        return __builtins_int(self._hex, 16)

    @property
    def bytes(self):
        return __builtins_bytes(__builtins_int(self._hex[k:k + 2], 16) for k in range(0, 32, 2))

    @property
    def version(self):
        return __builtins_int(self._hex[12], 16)

    def __str__(self):
        h = self.hex
        return '%s-%s-%s-%s-%s' % (h[:8], h[8:12], h[12:16], h[16:20], h[20:])

    def __repr__(self):
        return "UUID('%s')" % str(self)

    def __eq__(self, other):
        return isinstance(other, UUID) and self._hex == other._hex

    def __hash__(self):
        return hash(self._hex)


__builtins_int = int
__builtins_bytes = bytes


def uuid4():
    import os
    return UUID(bytes=os.urandom(16), version=4)
