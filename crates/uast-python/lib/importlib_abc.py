"""importlib.abc: the abstract bases of finders and loaders, with the
behavior CPython's give a subclass that fills in their abstract methods."""

import abc


class Finder(metaclass=abc.ABCMeta):
    pass


class MetaPathFinder(metaclass=abc.ABCMeta):
    def invalidate_caches(self):
        pass


class PathEntryFinder(metaclass=abc.ABCMeta):
    def invalidate_caches(self):
        pass


class Loader(metaclass=abc.ABCMeta):
    def create_module(self, spec):
        # None: the module is made the usual way.
        return None

    def load_module(self, fullname):
        raise ImportError


class ResourceLoader(Loader):
    def get_data(self, path):
        raise OSError


class InspectLoader(Loader):
    def is_package(self, fullname):
        raise ImportError

    def get_code(self, fullname):
        source = self.get_source(fullname)
        if source is None:
            return None
        return self.source_to_code(source)

    def get_source(self, fullname):
        raise ImportError

    @staticmethod
    def source_to_code(data, path="<string>"):
        if isinstance(data, bytes):
            data = data.decode("utf-8")
        return compile(data, path, "exec")

    def exec_module(self, module):
        code = self.get_code(module.__name__)
        if code is None:
            raise ImportError("cannot load module " + module.__name__)
        exec(code, module.__dict__)


class ExecutionLoader(InspectLoader):
    def get_filename(self, fullname):
        raise ImportError

    def get_code(self, fullname):
        source = self.get_source(fullname)
        if source is None:
            return None
        try:
            path = self.get_filename(fullname)
        except ImportError:
            return self.source_to_code(source)
        return self.source_to_code(source, path)


class FileLoader(ResourceLoader, ExecutionLoader):
    def __init__(self, fullname, path):
        self.name = fullname
        self.path = path

    def get_filename(self, name=None):
        return self.path

    def get_data(self, path):
        with open(path, "rb") as f:
            return f.read()


class SourceLoader(ResourceLoader, ExecutionLoader):
    def path_mtime(self, path):
        raise OSError

    def path_stats(self, path):
        return {"mtime": self.path_mtime(path)}

    def set_data(self, path, data):
        pass

    def get_source(self, fullname):
        path = self.get_filename(fullname)
        data = self.get_data(path)
        if isinstance(data, bytes):
            data = _decode_source(data)
        return data

    def is_package(self, fullname):
        filename = self.get_filename(fullname).rpartition("/")[2]
        return filename.rpartition(".")[0] == "__init__"


class ResourceReader(metaclass=abc.ABCMeta):
    pass


class Traversable(metaclass=abc.ABCMeta):
    pass


class TraversableResources(ResourceReader):
    pass


def _normal_encoding(name):
    """The name tokenize gives an encoding a declaration names."""
    enc = name[:12].lower().replace("_", "-")
    if enc == "utf-8" or enc.startswith("utf-8-"):
        return "utf-8"
    if enc in ("latin-1", "iso-8859-1", "iso-latin-1") or enc.startswith(
            ("latin-1-", "iso-8859-1-", "iso-latin-1-")):
        return "iso-8859-1"
    return name


def _decode_source(data):
    """Source bytes as text, as CPython's decode_source reads them
    (tokenize.detect_encoding): in the encoding a coding declaration in the
    first two lines names (PEP 263), UTF-8 otherwise, without a byte order
    mark, with universal newlines. A declaration naming an unknown encoding,
    or one other than UTF-8 after a byte order mark, is a SyntaxError."""
    import re
    cookie = re.compile(r"^[ \t\f]*#.*?coding[:=][ \t]*([-\w.]+)", re.ASCII)
    blank = re.compile(rb"^[ \t\f]*(?:[#\r\n]|$)", re.ASCII)
    bom = data.startswith(b"\xef\xbb\xbf")
    if bom:
        data = data[3:]

    def declared(line):
        try:
            text = line.decode("utf-8")
        except UnicodeDecodeError:
            raise SyntaxError("invalid or missing encoding declaration")
        match = cookie.match(text)
        if not match:
            return None
        encoding = _normal_encoding(match.group(1))
        try:
            b"".decode(encoding)
        except LookupError:
            raise SyntaxError("unknown encoding: " + encoding)
        if bom and encoding != "utf-8":
            raise SyntaxError("encoding problem: utf-8")
        return encoding

    encoding = None
    first, newline, rest = data.partition(b"\n")
    first += newline
    if first:
        encoding = declared(first)
        if encoding is None and blank.match(first):
            second = rest.partition(b"\n")
            second = second[0] + second[1]
            if second:
                encoding = declared(second)
    text = data.decode(encoding or "utf-8")
    return text.replace("\r\n", "\n").replace("\r", "\n")
