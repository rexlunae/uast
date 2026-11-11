"""Reading and writing zip archives, after Python's zipfile: stored and
deflated members."""

import io
import os
import struct
import time
import zlib

ZIP_STORED = 0
ZIP_DEFLATED = 8
ZIP_BZIP2 = 12
ZIP_LZMA = 14


class BadZipFile(Exception):
    pass


BadZipfile = BadZipFile
error = BadZipFile


class LargeZipFile(Exception):
    pass


# The characters of code page 437 from 0x80 on, which names not marked
# UTF-8 are written in.
_CP437_HIGH = 'ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\xa0'


def _cp437(raw):
    return "".join(chr(b) if b < 128 else _CP437_HIGH[b - 128] for b in raw)


_LOCAL = b"PK\x03\x04"
_CENTRAL = b"PK\x01\x02"
_END = b"PK\x05\x06"


class ZipInfo:
    def __init__(self, filename="NoName", date_time=(1980, 1, 1, 0, 0, 0)):
        self.filename = filename.replace(os.sep, "/")
        self.orig_filename = filename
        self.date_time = date_time
        self.compress_type = ZIP_STORED
        self.compress_level = None
        self.comment = b""
        self.extra = b""
        self.create_system = 3
        self.create_version = 20
        self.extract_version = 20
        self.reserved = 0
        self.flag_bits = 0
        self.volume = 0
        self.internal_attr = 0
        self.external_attr = 0
        self.header_offset = 0
        self.CRC = 0
        self.compress_size = 0
        self.file_size = 0

    def is_dir(self):
        return self.filename.endswith("/")

    def _dos_time(self):
        y, mo, d, h, mi, s = self.date_time
        return ((y - 1980) << 9 | mo << 5 | d), (h << 11 | mi << 5 | s // 2)

    def __repr__(self):
        return "<ZipInfo filename=%r file_size=%d>" % (self.filename, self.file_size)


def _compress(data, kind):
    if kind == ZIP_STORED:
        return data
    if kind == ZIP_DEFLATED:
        return zlib.compress(data, -1, -15)
    raise NotImplementedError("compression type %d" % kind)


def _decompress(data, kind):
    if kind == ZIP_STORED:
        return data
    if kind == ZIP_DEFLATED:
        return zlib.decompress(data, -15)
    raise NotImplementedError("compression type %d" % kind)


class ZipFile:
    def __init__(self, file, mode="r", compression=ZIP_STORED, allowZip64=True,
                 compresslevel=None, *, strict_timestamps=True, metadata_encoding=None):
        if mode not in ("r", "w", "x", "a"):
            raise ValueError("ZipFile requires mode 'r', 'w', 'x', or 'a'")
        self.mode = mode
        self.compression = compression
        self.compresslevel = compresslevel
        self.filelist = []
        self.NameToInfo = {}
        self.comment = b""
        self._members = {}
        if isinstance(file, (str, os.PathLike)) if hasattr(os, "PathLike") else isinstance(file, str):
            self.filename = os.fspath(file) if hasattr(os, "fspath") else file
            self._own = True
            if mode == "x" and os.path.exists(self.filename):
                raise FileExistsError(17, "File exists", self.filename)
            if mode == "r" or (mode == "a" and os.path.exists(self.filename)):
                with open(self.filename, "rb") as f:
                    self._data = f.read()
            else:
                self._data = b""
        else:
            self.filename = getattr(file, "name", None)
            self._own = False
            self._file = file
            self._start = file.tell() if mode == "a" and hasattr(file, "tell") else 0
            self._data = file.read() if mode in ("r", "a") else b""
        if mode == "r" or (mode == "a" and self._data):
            self._read_directory()
        self._closed = False

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def _read_directory(self):
        data = self._data
        at = data.rfind(_END)
        if at < 0:
            raise BadZipFile("File is not a zip file")
        (_, _, _, _, count, size, offset, comment_length) = struct.unpack(
            "<4sHHHHIIH", data[at:at + 22]
        )
        self.comment = data[at + 22:at + 22 + comment_length]
        pos = offset
        for _ in range(count):
            fields = struct.unpack("<4sBBBBHHHHIIIHHHHHII", data[pos:pos + 46])
            if fields[0] != _CENTRAL:
                raise BadZipFile("Bad magic number for central directory")
            name_length, extra_length, comment_length = fields[12], fields[13], fields[14]
            name = data[pos + 46:pos + 46 + name_length]
            flags = fields[5]
            name = name.decode("utf-8") if flags & 0x800 else _cp437(name)
            info = ZipInfo(name)
            info.create_version, info.create_system = fields[1], fields[2]
            info.extract_version = fields[3]
            info.flag_bits = flags
            info.compress_type = fields[6]
            t, d = fields[7], fields[8]
            info.date_time = ((d >> 9) + 1980, (d >> 5) & 15, d & 31, t >> 11, (t >> 5) & 63, (t & 31) * 2)
            info.CRC, info.compress_size, info.file_size = fields[9], fields[10], fields[11]
            info.internal_attr, info.external_attr = fields[16], fields[17]
            info.header_offset = fields[18]
            start = pos + 46 + name_length
            info.extra = data[start:start + extra_length]
            info.comment = data[start + extra_length:start + extra_length + comment_length]
            pos = start + extra_length + comment_length
            self.filelist.append(info)
            self.NameToInfo[info.filename] = info

    def namelist(self):
        return [info.filename for info in self.filelist]

    def infolist(self):
        return list(self.filelist)

    def getinfo(self, name):
        info = self.NameToInfo.get(name)
        if info is None:
            raise KeyError("There is no item named %r in the archive" % name)
        return info

    def read(self, name, pwd=None):
        info = name if isinstance(name, ZipInfo) else self.getinfo(name)
        if info.filename in self._members:
            return self._members[info.filename]
        data = self._data
        at = info.header_offset
        header = struct.unpack("<4sHHHHHIIIHH", data[at:at + 30])
        if header[0] != _LOCAL:
            raise BadZipFile("Bad magic number for file header")
        start = at + 30 + header[9] + header[10]
        raw = data[start:start + info.compress_size]
        out = _decompress(raw, info.compress_type)
        if zlib.crc32(out) != info.CRC:
            raise BadZipFile("Bad CRC-32 for file %r" % info.filename)
        return out

    def open(self, name, mode="r", pwd=None):
        if mode != "r":
            raise NotImplementedError("writing members through open()")
        return io.BytesIO(self.read(name))

    def testzip(self):
        for info in self.filelist:
            self.read(info)
        return None

    def extract(self, member, path=None, pwd=None):
        info = member if isinstance(member, ZipInfo) else self.getinfo(member)
        # As CPython does: a member is written inside `path`, whatever its
        # name says (no drive, no root, no `..` or `.` parts).
        parts = [
            p for p in info.filename.replace("\\", "/").split("/")
            if p not in ("", ".", "..") and not p.endswith(":")
        ]
        target = os.path.join(path or os.getcwd(), *parts)
        if info.is_dir():
            os.makedirs(target, exist_ok=True)
            return target
        parent = os.path.dirname(target)
        if parent:
            os.makedirs(parent, exist_ok=True)
        with open(target, "wb") as f:
            f.write(self.read(info))
        return target

    def extractall(self, path=None, members=None, pwd=None):
        for member in members if members is not None else self.filelist:
            self.extract(member, path)

    def writestr(self, zinfo_or_arcname, data, compress_type=None, compresslevel=None):
        if isinstance(data, str):
            data = data.encode("utf-8")
        if isinstance(zinfo_or_arcname, ZipInfo):
            info = zinfo_or_arcname
            if compress_type is not None:
                info.compress_type = compress_type
        else:
            info = ZipInfo(zinfo_or_arcname, time.localtime(time.time())[:6])
            info.compress_type = self.compression if compress_type is None else compress_type
            info.external_attr = (0o40775 << 16 | 0x10) if info.filename.endswith("/") else 0o600 << 16
        self._add(info, bytes(data))

    def write(self, filename, arcname=None, compress_type=None, compresslevel=None):
        name = arcname if arcname is not None else filename
        name = os.path.normpath(os.path.splitdrive(name)[1]).lstrip("/")
        info = ZipInfo(name, time.localtime(os.stat(filename).st_mtime)[:6])
        info.compress_type = self.compression if compress_type is None else compress_type
        if os.path.isdir(filename):
            info.filename += "/"
            info.external_attr = 0o40775 << 16 | 0x10
            self._add(info, b"")
            return
        info.external_attr = (os.stat(filename).st_mode & 0xFFFF) << 16
        with open(filename, "rb") as f:
            self._add(info, f.read())

    def _add(self, info, data):
        if self.mode == "r":
            raise ValueError("write() requires mode 'w', 'x', or 'a'")
        info.file_size = len(data)
        info.CRC = zlib.crc32(data)
        info.compress_size = len(_compress(data, info.compress_type))
        if info.filename in self.NameToInfo:
            self.filelist = [i for i in self.filelist if i.filename != info.filename]
        self.filelist.append(info)
        self.NameToInfo[info.filename] = info
        self._members[info.filename] = data

    def _serialize(self):
        """The whole archive: each member's header and data, then the
        directory."""
        out = []
        offset = 0
        for info in self.filelist:
            data = self.read(info)
            raw = _compress(data, info.compress_type)
            name = info.filename.encode("utf-8")
            flags = info.flag_bits & ~0x08
            try:
                info.filename.encode("ascii")
            except UnicodeError:
                flags |= 0x800
            info.flag_bits = flags
            d, t = info._dos_time()
            header = struct.pack(
                "<4sHHHHHIIIHH", _LOCAL, info.extract_version, flags, info.compress_type,
                t, d, info.CRC, len(raw), len(data), len(name), 0,
            )
            info.header_offset = offset
            info.compress_size = len(raw)
            out.append(header + name + raw)
            offset += len(header) + len(name) + len(raw)
        directory = []
        for info in self.filelist:
            name = info.filename.encode("utf-8")
            d, t = info._dos_time()
            directory.append(struct.pack(
                "<4sBBBBHHHHIIIHHHHHII", _CENTRAL, info.create_version, info.create_system,
                info.extract_version, info.reserved, info.flag_bits, info.compress_type,
                t, d, info.CRC, info.compress_size, info.file_size, len(name), len(info.extra),
                len(info.comment), 0, info.internal_attr, info.external_attr, info.header_offset,
            ) + name + info.extra + info.comment)
        directory = b"".join(directory)
        end = struct.pack(
            "<4sHHHHIIH", _END, 0, 0, len(self.filelist), len(self.filelist),
            len(directory), offset, len(self.comment),
        )
        return b"".join(out) + directory + end + self.comment

    def close(self):
        if self._closed:
            return
        self._closed = True
        if self.mode == "r":
            return
        archive = self._serialize()
        if self._own:
            with open(self.filename, "wb") as f:
                f.write(archive)
        else:
            # The archive is rewritten whole, over what the stream held.
            if self.mode == "a" and hasattr(self._file, "seek"):
                self._file.seek(self._start)
            self._file.write(archive)
            if self.mode == "a" and hasattr(self._file, "truncate"):
                self._file.truncate()


def is_zipfile(filename):
    try:
        with open(filename, "rb") as f:
            data = f.read()
        return data.rfind(_END) >= 0
    except OSError:
        return False
