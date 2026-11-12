"""xml.dom.minidom: a document read whole into a tree of nodes."""

from xml.dom import Node, NotFoundErr
from xml.parsers import expat as _expat
from xml.sax.saxutils import escape as _escape


def _escape_text(data):
    return _escape(data).replace('"', "&quot;")


def _escape_attr(data):
    data = _escape(data)
    data = data.replace('"', "&quot;")
    data = data.replace("\r", "&#13;")
    data = data.replace("\n", "&#10;")
    data = data.replace("\t", "&#9;")
    return data


class NodeList(list):
    @property
    def length(self):
        return len(self)

    def item(self, index):
        if 0 <= index < len(self):
            return self[index]
        return None


class _Node(Node):
    parentNode = None
    ownerDocument = None
    nodeValue = None
    namespaceURI = None
    prefix = None

    def __init__(self):
        self.childNodes = NodeList()

    def __bool__(self):
        return True

    @property
    def firstChild(self):
        return self.childNodes[0] if self.childNodes else None

    @property
    def lastChild(self):
        return self.childNodes[-1] if self.childNodes else None

    def _sibling(self, step):
        parent = self.parentNode
        if parent is None:
            return None
        siblings = parent.childNodes
        for n, node in enumerate(siblings):
            if node is self:
                at = n + step
                if 0 <= at < len(siblings):
                    return siblings[at]
                return None
        return None

    @property
    def nextSibling(self):
        return self._sibling(1)

    @property
    def previousSibling(self):
        return self._sibling(-1)

    def hasChildNodes(self):
        return bool(self.childNodes)

    def appendChild(self, node):
        if node.nodeType == Node.DOCUMENT_FRAGMENT_NODE:
            for child in list(node.childNodes):
                self.appendChild(child)
            return node
        if node.parentNode is not None:
            node.parentNode.removeChild(node)
        node.parentNode = self
        self.childNodes.append(node)
        return node

    def insertBefore(self, node, reference):
        if reference is None:
            return self.appendChild(node)
        if node.parentNode is not None:
            node.parentNode.removeChild(node)
        for n, child in enumerate(self.childNodes):
            if child is reference:
                self.childNodes.insert(n, node)
                node.parentNode = self
                return node
        raise NotFoundErr()

    def removeChild(self, node):
        for n, child in enumerate(self.childNodes):
            if child is node:
                del self.childNodes[n]
                node.parentNode = None
                return node
        raise NotFoundErr()

    def replaceChild(self, node, old):
        self.insertBefore(node, old)
        return self.removeChild(old)

    def normalize(self):
        kept = NodeList()
        for child in self.childNodes:
            if child.nodeType == Node.TEXT_NODE:
                if not child.data:
                    child.parentNode = None
                    continue
                if kept and kept[-1].nodeType == Node.TEXT_NODE:
                    kept[-1].data = kept[-1].data + child.data
                    child.parentNode = None
                    continue
            elif child.nodeType == Node.ELEMENT_NODE:
                child.normalize()
            kept.append(child)
        self.childNodes = kept

    def unlink(self):
        for child in self.childNodes:
            child.unlink()
        self.parentNode = None

    def __enter__(self):
        return self

    def __exit__(self, *rest):
        self.unlink()

    def toxml(self, encoding=None, standalone=None):
        return self.toprettyxml("", "", encoding, standalone)

    def toprettyxml(self, indent="\t", newl="\n", encoding=None,
                    standalone=None):
        out = []

        class Writer:
            def write(self, text):
                out.append(text)

        if self.nodeType == Node.DOCUMENT_NODE:
            self.writexml(Writer(), "", indent, newl, encoding, standalone)
        else:
            self.writexml(Writer(), "", indent, newl)
        text = ''.join(out)
        if encoding is None:
            return text
        return text.encode(encoding)

    def _elements_named(self, name, out):
        for child in self.childNodes:
            if child.nodeType == Node.ELEMENT_NODE:
                if name == "*" or child.tagName == name:
                    out.append(child)
                child._elements_named(name, out)
        return out

    def getElementsByTagName(self, name):
        return self._elements_named(name, NodeList())

    def cloneNode(self, deep):
        raise NotImplementedError


class Attr(Node):
    nodeType = Node.ATTRIBUTE_NODE
    specified = True

    def __init__(self, name, value=""):
        self.name = name
        self.nodeName = name
        self.localName = name.split(':')[-1]
        self.value = value
        self.ownerElement = None

    @property
    def nodeValue(self):
        return self.value


class NamedNodeMap:
    def __init__(self, element):
        self._element = element

    @property
    def length(self):
        return len(self._element._attrs)

    def __len__(self):
        return len(self._element._attrs)

    def item(self, index):
        keys = list(self._element._attrs.keys())
        if 0 <= index < len(keys):
            return self._attr(keys[index])
        return None

    def _attr(self, name):
        a = Attr(name, self._element._attrs[name])
        a.ownerElement = self._element
        return a

    def keys(self):
        return list(self._element._attrs.keys())

    def values(self):
        return [self._attr(k) for k in self._element._attrs]

    def items(self):
        return list(self._element._attrs.items())

    def __contains__(self, name):
        return name in self._element._attrs

    def __getitem__(self, name):
        return self._attr(name)

    def get(self, name, default=None):
        if name in self._element._attrs:
            return self._attr(name)
        return default

    def getNamedItem(self, name):
        return self.get(name)

    def setNamedItem(self, attr):
        self._element._attrs[attr.name] = attr.value

    def removeNamedItem(self, name):
        a = self._attr(name)
        del self._element._attrs[name]
        return a

    def __iter__(self):
        return iter(list(self._element._attrs.keys()))


class Element(_Node):
    nodeType = Node.ELEMENT_NODE

    def __init__(self, tagName, namespaceURI=None, prefix=None,
                 localName=None):
        _Node.__init__(self)
        self.tagName = tagName
        self.nodeName = tagName
        self.localName = localName or tagName.split(':')[-1]
        self.namespaceURI = namespaceURI
        self.prefix = prefix
        self._attrs = {}

    @property
    def attributes(self):
        return NamedNodeMap(self)

    def getAttribute(self, name):
        return self._attrs.get(name, "")

    def getAttributeNS(self, namespaceURI, localName):
        return self._attrs.get(localName, "")

    def setAttribute(self, name, value):
        self._attrs[name] = value

    def setAttributeNS(self, namespaceURI, qualifiedName, value):
        self._attrs[qualifiedName] = value

    def hasAttribute(self, name):
        return name in self._attrs

    def hasAttributes(self):
        return bool(self._attrs)

    def removeAttribute(self, name):
        if name not in self._attrs:
            raise NotFoundErr()
        del self._attrs[name]

    def getAttributeNode(self, name):
        if name in self._attrs:
            return NamedNodeMap(self)._attr(name)
        return None

    def setAttributeNode(self, attr):
        self._attrs[attr.name] = attr.value

    def cloneNode(self, deep):
        clone = Element(self.tagName, self.namespaceURI, self.prefix,
                        self.localName)
        clone.ownerDocument = self.ownerDocument
        clone._attrs = dict(self._attrs)
        if deep:
            for child in self.childNodes:
                clone.appendChild(child.cloneNode(True))
        return clone

    def writexml(self, writer, indent="", addindent="", newl=""):
        writer.write(indent + "<" + self.tagName)
        for name, value in self._attrs.items():
            writer.write(' %s="%s"' % (name, _escape_attr(value)))
        if self.childNodes:
            writer.write(">")
            if (len(self.childNodes) == 1 and
                    self.childNodes[0].nodeType in (Node.TEXT_NODE,
                                                    Node.CDATA_SECTION_NODE)):
                self.childNodes[0].writexml(writer, '', '', '')
            else:
                writer.write(newl)
                for node in self.childNodes:
                    node.writexml(writer, indent + addindent, addindent, newl)
                writer.write(indent)
            writer.write("</%s>%s" % (self.tagName, newl))
        else:
            writer.write("/>%s" % newl)

    def __repr__(self):
        return "<DOM Element: %s at %#x>" % (self.tagName, id(self))


class _CharacterData(_Node):
    def __init__(self, data):
        _Node.__init__(self)
        self.data = data

    @property
    def nodeValue(self):
        return self.data

    @property
    def length(self):
        return len(self.data)

    def __len__(self):
        return len(self.data)


class Text(_CharacterData):
    nodeType = Node.TEXT_NODE
    nodeName = "#text"

    @property
    def wholeText(self):
        return self.data

    def cloneNode(self, deep):
        clone = Text(self.data)
        clone.ownerDocument = self.ownerDocument
        return clone

    def writexml(self, writer, indent="", addindent="", newl=""):
        writer.write("%s%s%s" % (indent, _escape_text(self.data), newl))

    def __repr__(self):
        return "<DOM Text node %r>" % self.data[:10]


class CDATASection(Text):
    nodeType = Node.CDATA_SECTION_NODE
    nodeName = "#cdata-section"

    def writexml(self, writer, indent="", addindent="", newl=""):
        writer.write("<![CDATA[%s]]>" % self.data)


class Comment(_CharacterData):
    nodeType = Node.COMMENT_NODE
    nodeName = "#comment"

    def cloneNode(self, deep):
        clone = Comment(self.data)
        clone.ownerDocument = self.ownerDocument
        return clone

    def writexml(self, writer, indent="", addindent="", newl=""):
        writer.write("%s<!--%s-->%s" % (indent, self.data, newl))


class ProcessingInstruction(_Node):
    nodeType = Node.PROCESSING_INSTRUCTION_NODE

    def __init__(self, target, data):
        _Node.__init__(self)
        self.target = target
        self.nodeName = target
        self.data = data

    @property
    def nodeValue(self):
        return self.data

    def cloneNode(self, deep):
        return ProcessingInstruction(self.target, self.data)

    def writexml(self, writer, indent="", addindent="", newl=""):
        writer.write("%s<?%s %s?>%s" % (indent, self.target, self.data, newl))


class DocumentFragment(_Node):
    nodeType = Node.DOCUMENT_FRAGMENT_NODE
    nodeName = "#document-fragment"


class Document(_Node):
    nodeType = Node.DOCUMENT_NODE
    nodeName = "#document"
    doctype = None

    @property
    def documentElement(self):
        for child in self.childNodes:
            if child.nodeType == Node.ELEMENT_NODE:
                return child
        return None

    def _own(self, node):
        node.ownerDocument = self
        return node

    def createElement(self, tagName):
        return self._own(Element(tagName))

    def createElementNS(self, namespaceURI, qualifiedName):
        return self._own(Element(qualifiedName, namespaceURI))

    def createTextNode(self, data):
        return self._own(Text(data))

    def createCDATASection(self, data):
        return self._own(CDATASection(data))

    def createComment(self, data):
        return self._own(Comment(data))

    def createProcessingInstruction(self, target, data):
        return self._own(ProcessingInstruction(target, data))

    def createDocumentFragment(self):
        return self._own(DocumentFragment())

    def createAttribute(self, name):
        return Attr(name)

    def importNode(self, node, deep):
        clone = node.cloneNode(deep)
        clone.ownerDocument = self
        return clone

    def cloneNode(self, deep):
        clone = Document()
        if deep:
            for child in self.childNodes:
                clone.appendChild(child.cloneNode(True))
        return clone

    def writexml(self, writer, indent="", addindent="", newl="",
                 encoding=None, standalone=None):
        declarations = []
        if encoding:
            declarations.append('encoding="%s"' % encoding)
        if standalone is not None:
            declarations.append('standalone="%s"' % ('yes' if standalone else 'no'))
        writer.write('<?xml version="1.0" %s?>%s' % (' '.join(declarations), newl))
        for node in self.childNodes:
            node.writexml(writer, indent, addindent, newl)


def _build(document, parent, nodes):
    for node in nodes:
        if isinstance(node, str):
            parent.appendChild(document.createTextNode(node))
        elif isinstance(node, list):
            name, attributes, children = node
            element = document.createElement(name)
            for key, value in attributes:
                element._attrs[key] = value
            parent.appendChild(element)
            _build(document, element, children)
        elif node[0] == '#comment':
            parent.appendChild(document.createComment(node[1]))
        elif node[0] == '#pi':
            parent.appendChild(
                document.createProcessingInstruction(node[1], node[2]))


def parseString(string, parser=None):
    if isinstance(string, bytes):
        string = string.decode('utf-8')
    document = Document()
    _build(document, document, _expat.read(string))
    return document


def parse(file, parser=None, bufsize=None):
    if isinstance(file, str):
        with open(file, 'rb') as f:
            data = f.read()
    else:
        data = file.read()
    return parseString(data)


class DOMImplementation:
    def createDocument(self, namespaceURI, qualifiedName, doctype):
        document = Document()
        if qualifiedName:
            document.appendChild(document.createElementNS(namespaceURI,
                                                          qualifiedName))
        return document

    def hasFeature(self, feature, version):
        return False


def getDOMImplementation(features=None):
    return DOMImplementation()
