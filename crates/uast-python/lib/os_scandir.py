"""os.scandir and its DirEntry, over os.listdir and os.stat."""

import os


class DirEntry:
    def __init__(self, directory, name):
        self.name = name
        if directory in ('', '.') and not isinstance(directory, bytes):
            self.path = name if directory == '' else os.path.join(directory, name)
        else:
            self.path = os.path.join(directory, name)
        self._stat = None

    def __fspath__(self):
        return self.path

    def __repr__(self):
        return '<DirEntry %r>' % (self.name,)

    def stat(self, *, follow_symlinks=True):
        if self._stat is None:
            self._stat = os.stat(self.path)
        return self._stat

    def is_dir(self, *, follow_symlinks=True):
        return os.path.isdir(self.path)

    def is_file(self, *, follow_symlinks=True):
        return os.path.isfile(self.path)

    def is_symlink(self):
        return os.path.islink(self.path)

    def inode(self):
        return self.stat().st_ino


class _Scandir:
    def __init__(self, path):
        self._entries = [DirEntry(path, n) for n in os.listdir(path)]
        self._at = 0

    def __iter__(self):
        return self

    def __next__(self):
        if self._at >= len(self._entries):
            raise StopIteration
        entry = self._entries[self._at]
        self._at += 1
        return entry

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()
        return False

    def close(self):
        self._at = len(self._entries)


def scandir(path='.'):
    if hasattr(path, '__fspath__'):
        path = path.__fspath__()
    return _Scandir(path)
