"""Python's tempfile: temporary files and directories, named so that
none collides with a file already there."""

import atexit
import os
import shutil

tempdir = None
template = "tmp"
_count = [0]

# The temporary files, and the temporary directories, that are deleted
# when they are closed or cleaned up, and have not been yet, by name.
# CPython deletes one when nothing refers to it any more, which for a
# program that never closes it is when the program ends at the latest;
# here it is when the program ends. Each is deleted as what it was made
# as: a directory put where a temporary file was is not the file, and is
# left alone, as is anything put where a temporary directory was.
_undeleted_files = set()
_undeleted_directories = set()


def _delete_undeleted():
    for name in sorted(_undeleted_files):
        try:
            os.unlink(name)
        except OSError:
            pass
    _undeleted_files.clear()
    for name in sorted(_undeleted_directories):
        try:
            if os.path.isdir(name) and not os.path.islink(name):
                shutil.rmtree(name)
        except OSError:
            pass
    _undeleted_directories.clear()


atexit.register(_delete_undeleted)


def gettempdir():
    global tempdir
    if tempdir is None:
        for name in ("TMPDIR", "TEMP", "TMP"):
            found = os.environ.get(name)
            if found:
                tempdir = found
                break
        else:
            tempdir = "/tmp"
    return tempdir


def gettempprefix():
    return template


def _names(prefix, suffix, dir):
    if dir is None:
        dir = gettempdir()
    if prefix is None:
        prefix = template
    if suffix is None:
        suffix = ""
    while True:
        _count[0] += 1
        letters = "%x%x" % (id(_count), _count[0])
        path = os.path.join(dir, prefix + letters[-8:] + suffix)
        if not os.path.exists(path):
            return path


def _create(prefix, suffix, dir):
    """A new empty file, made only if nothing (a file, or a link placed
    there by someone else) has the name, so that it is the caller's own."""
    while True:
        path = _names(prefix, suffix, dir)
        try:
            open(path, "x").close()
            return path
        except FileExistsError:
            continue


def mkdtemp(suffix=None, prefix=None, dir=None):
    path = _names(prefix, suffix, dir)
    os.mkdir(path)
    return os.path.abspath(path)


def mkstemp(suffix=None, prefix=None, dir=None, text=False):
    path = _create(prefix, suffix, dir)
    return (None, os.path.abspath(path))


def mktemp(suffix="", prefix=template, dir=None):
    return _names(prefix, suffix, dir)


class _TemporaryFile:
    def __init__(self, file, name, delete):
        self.file = file
        self.name = name
        self.delete = delete
        self.closed = False
        if delete:
            _undeleted_files.add(name)

    def write(self, data):
        return self.file.write(data)

    def writelines(self, lines):
        for line in lines:
            self.file.write(line)

    def read(self, *size):
        return self.file.read(*size)

    def readline(self):
        return self.file.readline()

    def readlines(self):
        return self.file.readlines()

    def seek(self, *where):
        return self.file.seek(*where)

    def tell(self):
        return self.file.tell()

    def flush(self):
        return self.file.flush()

    def fileno(self):
        return self.file.fileno()

    def __iter__(self):
        return iter(self.file)

    def close(self):
        if not self.closed:
            self.closed = True
            self.file.close()
            if self.delete:
                _undeleted_files.discard(self.name)
                if os.path.exists(self.name):
                    os.unlink(self.name)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()
        return False


def NamedTemporaryFile(mode="w+b", buffering=-1, encoding=None, newline=None,
                       suffix=None, prefix=None, dir=None, delete=True,
                       errors=None, delete_on_close=True):
    # Made by this very open, exclusively: the name is a file of the
    # caller's, and what is written goes only to it, never through a link
    # someone puts in its place.
    while True:
        name = os.path.abspath(_names(prefix, suffix, dir))
        try:
            file = open(name, mode.replace("w", "x"), encoding=encoding,
                        errors=errors, newline=newline)
        except FileExistsError:
            continue
        return _TemporaryFile(file, name, delete)


TemporaryFile = NamedTemporaryFile
SpooledTemporaryFile = NamedTemporaryFile


class TemporaryDirectory:
    def __init__(self, suffix=None, prefix=None, dir=None, ignore_cleanup_errors=False, delete=True):
        self.name = mkdtemp(suffix, prefix, dir)
        self.delete = delete
        if delete:
            _undeleted_directories.add(self.name)

    def cleanup(self):
        _undeleted_directories.discard(self.name)
        if os.path.exists(self.name):
            shutil.rmtree(self.name)

    def __enter__(self):
        return self.name

    def __exit__(self, *exc):
        if self.delete:
            self.cleanup()
        return False
