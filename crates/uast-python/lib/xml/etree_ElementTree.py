"""xml.etree.ElementTree: elements read whole, searched by simple paths and
written back."""

from xml.parsers import expat as _expat


class ParseError(SyntaxError):
    def __init__(self, message, position=None):
        SyntaxError.__init__(self, message)
        self.msg = message
        self.position = position
        self.code = 0


class Element:
    def __init__(self, tag, attrib={}, **extra):
        self.tag = tag
        self.attrib = dict(attrib)
        self.attrib.update(extra)
        self.text = None
        self.tail = None
        self._children = []

    def __repr__(self):
        return "<Element %r at %#x>" % (self.tag, id(self))

    def makeelement(self, tag, attrib):
        return self.__class__(tag, attrib)

    def copy(self):
        clone = self.makeelement(self.tag, self.attrib)
        clone.text = self.text
        clone.tail = self.tail
        clone._children = list(self._children)
        return clone

    def __len__(self):
        return len(self._children)

    def __bool__(self):
        return len(self._children) != 0

    def __getitem__(self, index):
        return self._children[index]

    def __setitem__(self, index, element):
        self._children[index] = element

    def __delitem__(self, index):
        del self._children[index]

    def __iter__(self):
        return iter(self._children)

    def append(self, element):
        self._children.append(element)

    def extend(self, elements):
        self._children.extend(elements)

    def insert(self, index, element):
        self._children.insert(index, element)

    def remove(self, element):
        self._children.remove(element)

    def clear(self):
        self.attrib.clear()
        self._children = []
        self.text = self.tail = None

    def get(self, key, default=None):
        return self.attrib.get(key, default)

    def set(self, key, value):
        self.attrib[key] = value

    def keys(self):
        return self.attrib.keys()

    def items(self):
        return self.attrib.items()

    def iter(self, tag=None):
        if tag == "*":
            tag = None
        if tag is None or self.tag == tag:
            yield self
        for child in self._children:
            yield from child.iter(tag)

    def itertext(self):
        if self.text:
            yield self.text
        for child in self._children:
            yield from child.itertext()
            if child.tail:
                yield child.tail

    def find(self, path, namespaces=None):
        for element in self.iterfind(path, namespaces):
            return element
        return None

    def findall(self, path, namespaces=None):
        return list(self.iterfind(path, namespaces))

    def findtext(self, path, default=None, namespaces=None):
        element = self.find(path, namespaces)
        if element is None:
            return default
        return element.text or ""

    def iterfind(self, path, namespaces=None):
        return iter(_find(self, path))


def _matches(element, step):
    tag, predicate = step
    if tag != "*" and element.tag != tag:
        return False
    if predicate is None:
        return True
    kind, key, value = predicate
    if kind == "attr":
        return key in element.attrib
    if kind == "attr=":
        return element.attrib.get(key) == value
    if kind == "child":
        return any(c.tag == key for c in element)
    if kind == "child=":
        return any(c.tag == key and (c.text or "") == value for c in element)
    if kind == "index":
        return True
    return False


def _parse_step(text):
    predicate = None
    if "[" in text and text.endswith("]"):
        text, inner = text[:-1].split("[", 1)
        if inner.startswith("@"):
            if "=" in inner:
                key, value = inner[1:].split("=", 1)
                predicate = ("attr=", key, value.strip("'\""))
            else:
                predicate = ("attr", inner[1:], None)
        elif inner.isdigit():
            predicate = ("index", int(inner), None)
        elif "=" in inner:
            key, value = inner.split("=", 1)
            predicate = ("child=", key, value.strip("'\""))
        else:
            predicate = ("child", inner, None)
    return (text, predicate)


def _find(element, path):
    if path.startswith("/"):
        raise SyntaxError("cannot use absolute path on element")
    current = [element]
    steps = path.split("/")
    descend = False
    for n, raw in enumerate(steps):
        if raw == "":
            if n == 0:
                continue
            descend = True
            continue
        if raw == ".":
            continue
        if raw == "..":
            raise SyntaxError("parent paths are not supported")
        step = _parse_step(raw)
        found = []
        for parent in current:
            if descend:
                candidates = [e for e in parent.iter() if e is not parent]
            else:
                candidates = list(parent)
            matched = [e for e in candidates if _matches(e, step)]
            if step[1] is not None and step[1][0] == "index":
                at = step[1][1] - 1
                matched = matched[at:at + 1]
            for e in matched:
                if not any(e is f for f in found):
                    found.append(e)
        current = found
        descend = False
    if descend:
        raise SyntaxError("path ends with //")
    return current


def SubElement(parent, tag, attrib={}, **extra):
    attrib = dict(attrib)
    attrib.update(extra)
    element = parent.makeelement(tag, attrib)
    parent.append(element)
    return element


def Comment(text=None):
    element = Element(Comment)
    element.text = text
    return element


def ProcessingInstruction(target, text=None):
    element = Element(ProcessingInstruction)
    element.text = target
    if text:
        element.text = target + " " + text
    return element


PI = ProcessingInstruction


def _build(nodes):
    """The root element of the document `nodes`, comments and processing
    instructions left out, as ElementTree's default builder does."""
    for node in nodes:
        if isinstance(node, list):
            return _element(node)
    raise ParseError("no element found")


def _element(node):
    name, attributes, children = node
    element = Element(name, dict(attributes))
    last = None
    for child in children:
        if isinstance(child, str):
            if last is None:
                element.text = (element.text or "") + child
            else:
                last.tail = (last.tail or "") + child
        elif isinstance(child, list):
            last = _element(child)
            element.append(last)
    return element


def _read(text):
    if isinstance(text, bytes):
        text = text.decode("utf-8")
    try:
        return _expat.read(text)
    except _expat.ExpatError as e:
        raise ParseError(str(e), (e.lineno, e.offset))


def fromstring(text, parser=None):
    return _build(_read(text))


XML = fromstring


def fromstringlist(sequence, parser=None):
    return fromstring("".join(sequence))


def iselement(element):
    return hasattr(element, "tag")


class ElementTree:
    def __init__(self, element=None, file=None):
        self._root = element
        if file is not None:
            self.parse(file)

    def getroot(self):
        return self._root

    def _setroot(self, element):
        self._root = element

    def parse(self, source, parser=None):
        if isinstance(source, str):
            with open(source, "rb") as f:
                data = f.read()
        else:
            data = source.read()
        self._root = fromstring(data)
        return self._root

    def iter(self, tag=None):
        return self._root.iter(tag)

    def find(self, path, namespaces=None):
        if path[:1] == "/":
            path = "." + path
        return self._root.find(path, namespaces)

    def findall(self, path, namespaces=None):
        if path[:1] == "/":
            path = "." + path
        return self._root.findall(path, namespaces)

    def findtext(self, path, default=None, namespaces=None):
        if path[:1] == "/":
            path = "." + path
        return self._root.findtext(path, default, namespaces)

    def iterfind(self, path, namespaces=None):
        if path[:1] == "/":
            path = "." + path
        return self._root.iterfind(path, namespaces)

    def write(self, file_or_filename, encoding=None, xml_declaration=None,
              default_namespace=None, method=None, *,
              short_empty_elements=True):
        if encoding is None:
            encoding = "us-ascii"
        text_mode = encoding.lower() == "unicode"
        out = []
        if xml_declaration or (xml_declaration is None and not text_mode and
                               encoding.lower() not in ("utf-8", "us-ascii")):
            out.append("<?xml version='1.0' encoding='%s'?>\n" % (
                "utf-8" if text_mode else encoding))
        _serialize(out, self._root, short_empty_elements)
        text = "".join(out)
        if isinstance(file_or_filename, str):
            if text_mode:
                with open(file_or_filename, "w") as f:
                    f.write(text)
            else:
                with open(file_or_filename, "wb") as f:
                    f.write(_encode(text, encoding))
        else:
            if text_mode:
                file_or_filename.write(text)
            else:
                file_or_filename.write(_encode(text, encoding))


def parse(source, parser=None):
    tree = ElementTree()
    tree.parse(source, parser)
    return tree


def _escape_cdata(text):
    return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def _escape_attrib(text):
    text = _escape_cdata(text).replace('"', "&quot;")
    return text.replace("\r", "&#13;").replace("\n", "&#10;").replace(
        "\t", "&#09;")


def _serialize(out, element, short_empty_elements):
    tag = element.tag
    if tag is Comment:
        out.append("<!--%s-->" % element.text)
    elif tag is ProcessingInstruction:
        out.append("<?%s?>" % element.text)
    else:
        out.append("<" + tag)
        for key, value in element.attrib.items():
            out.append(' %s="%s"' % (key, _escape_attrib(value)))
        if element.text or len(element) or not short_empty_elements:
            out.append(">")
            if element.text:
                out.append(_escape_cdata(element.text))
            for child in element:
                _serialize(out, child, short_empty_elements)
            out.append("</" + tag + ">")
        else:
            out.append(" />")
    if element.tail:
        out.append(_escape_cdata(element.tail))


def _encode(text, encoding):
    if encoding.lower() in ("us-ascii", "ascii"):
        return "".join(c if ord(c) < 128 else "&#%d;" % ord(c)
                       for c in text).encode("ascii")
    return text.encode(encoding)


def tostring(element, encoding=None, method=None, *,
             xml_declaration=None, default_namespace=None,
             short_empty_elements=True):
    out = []
    if encoding is None:
        encoding = "us-ascii"
    text_mode = encoding.lower() == "unicode"
    if xml_declaration or (xml_declaration is None and not text_mode and
                           encoding.lower() not in ("utf-8", "us-ascii")):
        out.append("<?xml version='1.0' encoding='%s'?>\n" % (
            "utf-8" if text_mode else encoding))
    _serialize(out, element, short_empty_elements)
    text = "".join(out)
    if text_mode:
        return text
    return _encode(text, encoding)


def tostringlist(element, encoding=None, method=None, **rest):
    return [tostring(element, encoding, method, **rest)]


def dump(element):
    import sys
    if not isinstance(element, ElementTree):
        element = ElementTree(element)
    element.write(sys.stdout, encoding="unicode")
    tail = element.getroot().tail
    if not tail or tail[-1] != "\n":
        sys.stdout.write("\n")


def indent(tree, space="  ", level=0):
    if isinstance(tree, ElementTree):
        tree = tree.getroot()

    def walk(element, depth):
        if len(element):
            pad = "\n" + space * (depth + 1)
            if not element.text or not element.text.strip():
                element.text = pad
            for child in element:
                walk(child, depth + 1)
                if not child.tail or not child.tail.strip():
                    child.tail = pad
            if not element[-1].tail or not element[-1].tail.strip():
                element[-1].tail = "\n" + space * depth

    walk(tree, level)


def register_namespace(prefix, uri):
    pass


class TreeBuilder:
    def __init__(self, element_factory=None):
        self._factory = element_factory or Element
        self._stack = []
        self._last = None
        self._root = None
        self._data = []

    def _flush(self):
        if self._data:
            text = "".join(self._data)
            self._data = []
            if self._last is not None:
                if self._stack and self._last is self._stack[-1]:
                    self._last.text = (self._last.text or "") + text
                else:
                    self._last.tail = (self._last.tail or "") + text

    def start(self, tag, attrs):
        self._flush()
        element = self._factory(tag, attrs)
        if self._stack:
            self._stack[-1].append(element)
        elif self._root is None:
            self._root = element
        self._stack.append(element)
        self._last = element
        return element

    def end(self, tag):
        self._flush()
        self._last = self._stack.pop()
        return self._last

    def data(self, data):
        self._data.append(data)

    def close(self):
        self._flush()
        return self._root


class XMLParser:
    def __init__(self, *, target=None, encoding=None):
        self.target = target if target is not None else TreeBuilder()
        self._pieces = []

    def feed(self, data):
        if isinstance(data, bytes):
            data = data.decode("utf-8")
        self._pieces.append(data)

    def _report(self, nodes):
        for node in nodes:
            if isinstance(node, str):
                self.target.data(node)
            elif isinstance(node, list):
                name, attributes, children = node
                self.target.start(name, dict(attributes))
                self._report(children)
                self.target.end(name)

    def close(self):
        self._report(_read("".join(self._pieces)))
        return self.target.close()


XMLTreeBuilder = XMLParser
