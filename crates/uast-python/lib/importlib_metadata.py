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

    @property
    def json(self):
        out = {}
        for key, value in self._headers:
            out.setdefault(key.lower().replace("-", "_"), []).append(value)
        return {k: v if len(v) > 1 else v[0] for k, v in out.items()}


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


class Distribution:
    """An installed distribution, by its `*.dist-info` or `*.egg-info`
    directory."""

    def __init__(self, path):
        self._path = path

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
        try:
            with open(os.path.join(self._path, filename), encoding="utf-8") as f:
                return f.read()
        except (OSError, UnicodeDecodeError):
            return None

    def locate_file(self, path):
        return os.path.join(os.path.dirname(self._path), path)

    @property
    def metadata(self):
        text = self.read_text("METADATA")
        if text is None:
            text = self.read_text("PKG-INFO")
        return PackageMetadata(text or "")

    @property
    def name(self):
        return self.metadata.get("Name")

    @property
    def version(self):
        return self.metadata.get("Version")

    @property
    def entry_points(self):
        return EntryPoints(_entry_points_of(self.read_text("entry_points.txt") or "", self))

    @property
    def files(self):
        record = self.read_text("RECORD")
        if record is None:
            record = self.read_text("installed-files.txt")
            if record is None:
                return None
            return [line for line in record.splitlines() if line.strip()]
        return [line.split(",")[0] for line in record.splitlines() if line.strip()]

    @property
    def requires(self):
        found = self.metadata.get_all("Requires-Dist")
        if found is not None:
            return found
        text = self.read_text("requires.txt")
        if text is None:
            return None
        return [line.strip() for line in text.splitlines()
                if line.strip() and not line.startswith("[")]

    def __repr__(self):
        return "<Distribution %r>" % (self._path,)


def distributions(**kwargs):
    """Each distribution found in the directories on `path` (sys.path when
    none is given), whose name is `name` when one is given."""
    path = kwargs.get("path", sys.path)
    name = kwargs.get("name")
    wanted = _normalized(name) if name else None
    seen = set()
    for directory in path:
        directory = directory or "."
        try:
            entries = sorted(os.listdir(directory))
        except (OSError, TypeError):
            continue
        for entry in entries:
            if not (entry.endswith(".dist-info") or entry.endswith(".egg-info")):
                continue
            full = os.path.join(directory, entry)
            if not os.path.isdir(full):
                continue
            dist = Distribution(full)
            dist_name = dist.name
            if dist_name is None:
                continue
            key = _normalized(dist_name)
            if wanted is not None and key != wanted:
                continue
            # The first on the path is the one installed, as for imports.
            if key in seen:
                continue
            seen.add(key)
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
    for dist in distributions():
        points.extend(dist.entry_points)
    return EntryPoints(points).select(**params)


def packages_distributions():
    found = {}
    for dist in distributions():
        top = dist.read_text("top_level.txt")
        names = top.split() if top else []
        for name in names:
            found.setdefault(name, []).append(dist.metadata["Name"])
    return found
