"""importlib.metadata: the installed distributions a program can find on
sys.path, by their `*.dist-info` and `*.egg-info` directories, with their
metadata, version and entry points (Mako looks up its plugins this way).

Only what is on the program's own sys.path is found, as CPython finds
it; a distribution none of those directories holds is not installed.
"""

import importlib
import os
import re
import sys

__all__ = [
    "Distribution",
    "EntryPoint",
    "EntryPoints",
    "PackageMetadata",
    "PackageNotFoundError",
    "PackagePath",
    "FileHash",
    "distribution",
    "distributions",
    "entry_points",
    "files",
    "metadata",
    "packages_distributions",
    "requires",
    "version",
]


class PackageNotFoundError(ModuleNotFoundError):
    """No distribution of that name is installed."""

    def __str__(self):
        return "No package metadata was found for %s" % (self.name,)

    @property
    def name(self):
        return self.args[0]


def _normalized(name):
    # PEP 503: runs of -, _ and . are one -, and case does not matter.
    return re.sub(r"[-_.]+", "-", name).lower()


class EntryPoint:
    """A named object a distribution offers in a group: `module:attr`."""

    pattern = re.compile(
        r"(?P<module>[\w.]+)\s*"
        r"(:\s*(?P<attr>[\w.]+)\s*)?"
        r"((?P<extras>\[.*\])\s*)?$"
    )

    def __init__(self, name, value, group, dist=None):
        self.name = name
        self.value = value
        self.group = group
        self.dist = dist

    def _match(self):
        match = self.pattern.match(self.value)
        if match is None:
            raise ValueError("invalid entry point value %r" % (self.value,))
        return match

    @property
    def module(self):
        return self._match().group("module")

    @property
    def attr(self):
        return self._match().group("attr")

    @property
    def extras(self):
        extras = self._match().group("extras") or ""
        return re.findall(r"\w+", extras)

    def load(self):
        match = self._match()
        found = importlib.import_module(match.group("module"))
        attrs = filter(None, (match.group("attr") or "").split("."))
        for attr in attrs:
            found = getattr(found, attr)
        return found

    def matches(self, **params):
        for key, value in params.items():
            if getattr(self, key) != value:
                return False
        return True

    def _key(self):
        return (self.name, self.value, self.group)

    def __eq__(self, other):
        return isinstance(other, EntryPoint) and self._key() == other._key()

    def __lt__(self, other):
        return self._key() < other._key()

    def __hash__(self):
        return hash(self._key())

    def __repr__(self):
        return "EntryPoint(name=%r, value=%r, group=%r)" % self._key()


class EntryPoints:
    """Entry points, read in order, by position or by name, and narrowed
    with `select`."""

    def __init__(self, points=()):
        self._points = tuple(points)

    def __iter__(self):
        return iter(self._points)

    def __len__(self):
        return len(self._points)

    def __bool__(self):
        return bool(self._points)

    def __getitem__(self, name):
        if isinstance(name, int):
            return self._points[name]
        for point in self._points:
            if point.name == name:
                return point
        raise KeyError(name)

    def __eq__(self, other):
        if isinstance(other, EntryPoints):
            return self._points == other._points
        return self._points == other

    # CPython's EntryPoints is a tuple, and hashes as one.
    def __hash__(self):
        return hash(self._points)

    def __repr__(self):
        return "EntryPoints(%r)" % (self._points,)

    def select(self, **params):
        return EntryPoints(p for p in self._points if p.matches(**params))

    @property
    def names(self):
        return {p.name for p in self._points}

    @property
    def groups(self):
        return {p.group for p in self._points}


class PackageMetadata:
    """A distribution's METADATA (or PKG-INFO): headers in email form,
    some given more than once, then the description."""

    def __init__(self, text):
        self._headers = []
        lines = text.splitlines()
        at = 0
        while at < len(lines):
            line = lines[at]
            if not line.strip():
                at += 1
                break
            if line[:1] in (" ", "\t") and self._headers:
                name, value = self._headers[-1]
                self._headers[-1] = (name, value + "\n" + line.strip())
            elif ":" in line:
                name, _, value = line.partition(":")
                self._headers.append((name.strip(), value.strip()))
            at += 1
        body = "\n".join(lines[at:])
        if body.strip() and self.get("Description") is None:
            self._headers.append(("Description", body))

    def __getitem__(self, name):
        value = self.get(name)
        if value is None:
            raise KeyError(name)
        return value

    def __contains__(self, name):
        return self.get(name) is not None

    def __iter__(self):
        return iter([name for name, _ in self._headers])

    def __len__(self):
        return len(self._headers)

    def get(self, name, default=None):
        wanted = name.lower()
        for key, value in self._headers:
            if key.lower() == wanted:
                return value
        return default

    def get_all(self, name, failobj=None):
        wanted = name.lower()
        found = [value for key, value in self._headers if key.lower() == wanted]
        return found or failobj

    def keys(self):
        return list(self)

    # The headers a distribution may give more than once, which `json`
    # always gives as a list.
    multiple_use_keys = {
        "classifier", "obsoletes-dist", "platform", "project-url",
        "provides-dist", "provides-extra", "requires-dist",
        "requires-external", "supported-platform", "dynamic",
    }

    @property
    def json(self):
        out = {}
        for key, _ in self._headers:
            name = key.lower().replace("-", "_")
            if name in out:
                continue
            if key.lower() in self.multiple_use_keys:
                value = self.get_all(key)
            else:
                value = self.get(key)
            if key.lower() == "keywords":
                value = re.split(r"\s+", value)
            out[name] = value
        return out


def _entry_points_of(text, dist):
    # entry_points.txt is in INI form: [group] then `name = value` lines.
    points = []
    group = None
    for line in text.splitlines():
        line = line.strip()
        if not line or line[0] in "#;":
            continue
        if line.startswith("[") and line.endswith("]"):
            group = line[1:-1].strip()
            continue
        if group is None or "=" not in line:
            continue
        name, _, value = line.partition("=")
        points.append(EntryPoint(name.strip(), value.strip(), group, dist))
    return points


class FileHash:
    """A file's hash in RECORD: `mode=value`."""

    def __init__(self, spec):
        self.mode, _, self.value = spec.partition("=")

    def __repr__(self):
        return "<FileHash mode: %s value: %s>" % (self.mode, self.value)


class PackagePath(str):
    """A file a distribution installed, relative to where it is installed,
    with its RECORD hash and size when RECORD gives them."""

    hash = None
    size = None
    dist = None

    def locate(self):
        return self.dist.locate_file(str(self))

    def read_text(self, encoding="utf-8"):
        # As a file opened in text mode reads it: universal newlines.
        text = self.read_binary().decode(encoding or "utf-8")
        return text.replace("\r\n", "\n").replace("\r", "\n")

    def read_binary(self):
        # A file of a distribution in a zip archive is read from it.
        if self.dist._archive is not None:
            return self.dist._archive.read(str(self))
        with open(self.locate(), "rb") as f:
            return f.read()

    @property
    def name(self):
        return str(self).rsplit("/", 1)[-1]

    @property
    def parts(self):
        return tuple(part for part in str(self).split("/") if part)


def _requires_of_egg(text):
    # requires.txt: plain requirements, then `[extra]`, `[extra:marker]`
    # or `[:marker]` sections, given back as Requires-Dist markers.
    found = []
    section = ""
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1].strip()
            continue
        extra, _, markers = section.partition(":")
        conditions = []
        if markers:
            conditions.append("(" + markers + ")" if extra else markers)
        if extra:
            conditions.append('extra == "%s"' % extra)
        if conditions:
            found.append(line + "; " + " and ".join(conditions))
        else:
            found.append(line)
    return found


class Distribution:
    """An installed distribution: a `*.dist-info` or `*.egg-info`
    directory, an `*.egg-info` file, or such a directory inside a zip
    archive on the path."""

    def __init__(self, path, archive=None, member=None):
        self._path = path
        # A zip archive and the directory in it, for one found there.
        self._archive = archive
        self._member = member

    @classmethod
    def from_name(cls, name):
        if not name:
            raise ValueError("A distribution name is required.")
        wanted = _normalized(name)
        for dist in distributions():
            if _normalized(dist.name or "") == wanted:
                return dist
        raise PackageNotFoundError(name)

    @classmethod
    def discover(cls, **kwargs):
        return distributions(**kwargs)

    @staticmethod
    def at(path):
        return Distribution(os.fspath(path))

    def read_text(self, filename):
        if self._archive is not None:
            try:
                data = self._archive.read(self._member + filename)
            except KeyError:
                return None
            try:
                return data.decode("utf-8")
            except UnicodeDecodeError:
                return None
        # An *.egg-info file is the metadata itself, and holds nothing else.
        if os.path.isfile(self._path):
            if filename != "":
                return None
            target = self._path
        else:
            target = os.path.join(self._path, filename)
        try:
            with open(target, encoding="utf-8") as f:
                return f.read()
        except (OSError, UnicodeDecodeError):
            return None

    def locate_file(self, path):
        return os.path.join(os.path.dirname(self._path), path)

    @property
    def metadata(self):
        for name in ("METADATA", "PKG-INFO", ""):
            text = self.read_text(name)
            if text is not None:
                return PackageMetadata(text)
        return PackageMetadata("")

    @property
    def name(self):
        return self.metadata.get("Name")

    @property
    def version(self):
        return self.metadata.get("Version")

    @property
    def entry_points(self):
        return EntryPoints(_entry_points_of(self.read_text("entry_points.txt") or "", self))

    def _path_of(self, name, hash_spec=None, size=None):
        path = PackagePath(name)
        path.hash = FileHash(hash_spec) if hash_spec else None
        path.size = int(size) if size else None
        path.dist = self
        return path

    def _exists(self, path):
        if self._archive is not None:
            return path in self._archive.namelist()
        return os.path.exists(self.locate_file(path))

    @property
    def files(self):
        # Those that are there, as CPython gives them: a file a record
        # names but which is gone is left out.
        found = self._recorded()
        if found is None:
            return None
        return [path for path in found if self._exists(str(path))]

    def _recorded(self):
        record = self.read_text("RECORD")
        if record is not None:
            import csv
            rows = csv.reader(record.splitlines())
            return [self._path_of(*row[:3]) for row in rows if row]
        installed = self.read_text("installed-files.txt")
        if installed is not None:
            # Relative to the egg-info directory; given relative to where
            # the distribution is installed.
            base = os.path.basename(self._path.rstrip("/"))
            return [self._path_of(os.path.normpath(os.path.join(base, line)).replace(os.sep, "/"))
                    for line in installed.splitlines() if line.strip()]
        sources = self.read_text("SOURCES.txt")
        if sources is not None:
            return [self._path_of(line) for line in sources.splitlines() if line.strip()]
        return None

    @property
    def requires(self):
        found = self.metadata.get_all("Requires-Dist")
        if found is not None:
            return found
        text = self.read_text("requires.txt")
        if text is None:
            return None
        return _requires_of_egg(text)

    def __repr__(self):
        return "<Distribution %r>" % (self._path,)


def _is_metadata(entry):
    return entry.endswith(".dist-info") or entry.endswith(".egg-info")


def _found_in(directory):
    """The distributions a directory on the path holds, or a zip archive
    on it."""
    if os.path.isfile(directory):
        try:
            import zipfile
            archive = zipfile.ZipFile(directory)
        except Exception:
            return []
        members = set()
        for name in archive.namelist():
            top = name.split("/", 1)[0]
            if _is_metadata(top) and "/" in name:
                members.add(top)
        return [Distribution(os.path.join(directory, top), archive, top + "/")
                for top in sorted(members)]
    try:
        entries = sorted(os.listdir(directory))
    except (OSError, TypeError):
        return []
    found = []
    for entry in entries:
        if not _is_metadata(entry):
            continue
        full = os.path.join(directory, entry)
        # A *.dist-info is a directory; an *.egg-info a directory or a file.
        if os.path.isdir(full) or (entry.endswith(".egg-info") and os.path.isfile(full)):
            found.append(Distribution(full))
    return found


def distributions(**kwargs):
    """Each distribution found in the directories (or zip archives) on
    `path` (sys.path when none is given), whose name is `name` when one is
    given."""
    path = kwargs.get("path", sys.path)
    name = kwargs.get("name")
    wanted = _normalized(name) if name else None
    for directory in path:
        for dist in _found_in(directory or "."):
            dist_name = dist.name
            if dist_name is None:
                continue
            key = _normalized(dist_name)
            if wanted is not None and key != wanted:
                continue
            yield dist


def distribution(distribution_name):
    return Distribution.from_name(distribution_name)


def metadata(distribution_name):
    return Distribution.from_name(distribution_name).metadata


def version(distribution_name):
    return Distribution.from_name(distribution_name).version


def files(distribution_name):
    return Distribution.from_name(distribution_name).files


def requires(distribution_name):
    return Distribution.from_name(distribution_name).requires


def entry_points(**params):
    points = []
    seen = set()
    for dist in distributions():
        # Of a distribution installed twice, the first on the path, as
        # imports find it.
        key = _normalized(dist.name)
        if key in seen:
            continue
        seen.add(key)
        points.extend(dist.entry_points)
    return EntryPoints(points).select(**params)


def _top_level_inferred(dist):
    # Without top_level.txt, from the files it installed: the directory
    # each is in at the top, or a module's own name, if importable.
    names = set()
    for path in dist.files or ():
        parts = path.parts
        if len(parts) > 1:
            names.add(parts[0])
            continue
        name = str(path)
        for suffix in (".py", ".pyc", ".pyd", ".so"):
            if name.endswith(suffix):
                name = name[:-len(suffix)].split(".")[0]
                break
        names.add(name)
    return sorted(name for name in names if "." not in name)


def packages_distributions():
    """Each top-level package the installed distributions give, by the
    distributions that give it."""
    found = {}
    for dist in distributions():
        top = dist.read_text("top_level.txt")
        names = top.split() if top else []
        for name in names or _top_level_inferred(dist):
            found.setdefault(name, []).append(dist.metadata["Name"])
    return found
