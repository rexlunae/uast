"""xml.sax: a document read whole and reported to a ContentHandler."""

from xml.sax.handler import ContentHandler, ErrorHandler
from xml.sax import handler as _handler
from xml.parsers import expat as _expat


class SAXException(Exception):
    def __init__(self, msg, exception=None):
        Exception.__init__(self, msg)
        self._msg = msg
        self._exception = exception

    def getMessage(self):
        return self._msg

    def getException(self):
        return self._exception

    def __str__(self):
        return self._msg


class SAXParseException(SAXException):
    def __init__(self, msg, exception=None, locator=None, line=None,
                 column=None, system_id=None):
        SAXException.__init__(self, msg, exception)
        self._line = line
        self._column = column
        self._system_id = system_id

    def getLineNumber(self):
        return self._line

    def getColumnNumber(self):
        return self._column

    def getSystemId(self):
        return self._system_id

    def getPublicId(self):
        return None

    def __str__(self):
        return '%s:%s:%s: %s' % (self._system_id or '<unknown>', self._line,
                                 self._column, self._msg)


class SAXNotRecognizedException(SAXException):
    pass


class SAXNotSupportedException(SAXException):
    pass


class AttributesImpl:
    def __init__(self, attrs):
        self._attrs = attrs

    def getLength(self):
        return len(self._attrs)

    def getType(self, name):
        return 'CDATA'

    def getValue(self, name):
        return self._attrs[name]

    def getValueByQName(self, name):
        return self._attrs[name]

    def getNameByQName(self, name):
        if name not in self._attrs:
            raise KeyError(name)
        return name

    def getQNameByName(self, name):
        if name not in self._attrs:
            raise KeyError(name)
        return name

    def getNames(self):
        return list(self._attrs.keys())

    def getQNames(self):
        return list(self._attrs.keys())

    def __len__(self):
        return len(self._attrs)

    def __getitem__(self, name):
        return self._attrs[name]

    def keys(self):
        return list(self._attrs.keys())

    def __contains__(self, name):
        return name in self._attrs

    def get(self, name, alternative=None):
        return self._attrs.get(name, alternative)

    def copy(self):
        return self.__class__(dict(self._attrs))

    def items(self):
        return list(self._attrs.items())

    def values(self):
        return list(self._attrs.values())


class _Locator:
    def __init__(self, system_id):
        self._system_id = system_id

    def getLineNumber(self):
        return None

    def getColumnNumber(self):
        return None

    def getSystemId(self):
        return self._system_id

    def getPublicId(self):
        return None


class XMLReader:
    def __init__(self):
        self._content = ContentHandler()
        self._errors = ErrorHandler()
        self._features = {}

    def getContentHandler(self):
        return self._content

    def setContentHandler(self, handler):
        self._content = handler

    def getErrorHandler(self):
        return self._errors

    def setErrorHandler(self, handler):
        self._errors = handler

    def setDTDHandler(self, handler):
        pass

    def setEntityResolver(self, resolver):
        pass

    def getFeature(self, name):
        return self._features.get(name, False)

    def setFeature(self, name, state):
        self._features[name] = state

    def setProperty(self, name, value):
        pass

    def setLocale(self, locale):
        pass

    def parse(self, source):
        system_id = None
        if isinstance(source, str):
            system_id = source
            with open(source, 'rb') as f:
                data = f.read()
        elif hasattr(source, 'read'):
            system_id = getattr(source, 'name', None)
            data = source.read()
        elif hasattr(source, 'getByteStream'):
            system_id = source.getSystemId()
            stream = source.getByteStream() or source.getCharacterStream()
            if stream is None:
                with open(system_id, 'rb') as f:
                    data = f.read()
            else:
                data = stream.read()
        else:
            data = source
        if isinstance(data, bytes):
            data = data.decode('utf-8')
        try:
            nodes = _expat.read(data, True)
        except _expat.ExpatError as e:
            error = SAXParseException(str(e), e, None, e.lineno, e.offset,
                                      system_id)
            self._errors.fatalError(error)
            return
        handler = self._content
        handler.setDocumentLocator(_Locator(system_id))
        handler.startDocument()
        self._report(nodes, handler)
        handler.endDocument()

    def _report(self, nodes, handler):
        for node in nodes:
            if isinstance(node, str):
                handler.characters(node)
            elif isinstance(node, list):
                name, attributes, children = node
                handler.startElement(name, AttributesImpl(dict(attributes)))
                self._report(children, handler)
                handler.endElement(name)
            elif node[0] == '#pi':
                handler.processingInstruction(node[1], node[2])


class InputSource:
    def __init__(self, system_id=None):
        self._system_id = system_id
        self._byte_stream = None
        self._character_stream = None
        self._encoding = None

    def getSystemId(self):
        return self._system_id

    def setSystemId(self, system_id):
        self._system_id = system_id

    def getPublicId(self):
        return None

    def setPublicId(self, public_id):
        pass

    def getByteStream(self):
        return self._byte_stream

    def setByteStream(self, stream):
        self._byte_stream = stream

    def getCharacterStream(self):
        return self._character_stream

    def setCharacterStream(self, stream):
        self._character_stream = stream

    def setEncoding(self, encoding):
        self._encoding = encoding

    def getEncoding(self):
        return self._encoding


def make_parser(parser_list=()):
    return XMLReader()


def parse(source, handler, errorHandler=None):
    parser = make_parser()
    parser.setContentHandler(handler)
    if errorHandler is not None:
        parser.setErrorHandler(errorHandler)
    parser.parse(source)


def parseString(string, handler, errorHandler=None):
    parser = make_parser()
    parser.setContentHandler(handler)
    if errorHandler is not None:
        parser.setErrorHandler(errorHandler)
    parser.parse(string)
