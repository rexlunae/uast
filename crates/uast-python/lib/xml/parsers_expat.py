"""xml.parsers.expat: the errors, and a parser that reads a whole document
and reports it to its handlers as expat does."""

import _xmlparse


class ExpatError(Exception):
    def __init__(self, message, lineno=None, offset=None):
        Exception.__init__(self, message)
        self.lineno = lineno
        self.offset = offset
        self.code = 0


error = ExpatError


class errors:
    pass


class model:
    pass


def read(text, pieces=False):
    """The document `text` as `_xmlparse` gives it, or ExpatError. With
    `pieces`, its text comes in the pieces expat reports it in."""
    try:
        return _xmlparse.parse(text, pieces)
    except ValueError as e:
        message = str(e)
        line, column, what = message.split(':', 2)
        raise ExpatError('%s: line %s, column %s' % (what, line, column),
                         int(line), int(column))


class XMLParserType:
    def __init__(self, encoding=None, namespace_separator=None):
        self.StartElementHandler = None
        self.EndElementHandler = None
        self.CharacterDataHandler = None
        self.CommentHandler = None
        self.ProcessingInstructionHandler = None
        self.buffer_text = False
        self.ordered_attributes = False
        self.specified_attributes = False
        self._pieces = []

    def Parse(self, data, isfinal=False):
        if isinstance(data, bytes):
            data = data.decode('utf-8')
        self._pieces.append(data)
        if isfinal:
            text = ''.join(self._pieces)
            self._pieces = []
            self._report(read(text, not self.buffer_text))
        return 1

    def ParseFile(self, file):
        return self.Parse(file.read(), True)

    def _report(self, nodes):
        for node in nodes:
            if isinstance(node, str):
                if self.CharacterDataHandler:
                    self.CharacterDataHandler(node)
            elif isinstance(node, list):
                name, attributes, children = node
                if self.StartElementHandler:
                    if self.ordered_attributes:
                        flat = []
                        for k, v in attributes:
                            flat.append(k)
                            flat.append(v)
                        self.StartElementHandler(name, flat)
                    else:
                        self.StartElementHandler(name, dict(attributes))
                self._report(children)
                if self.EndElementHandler:
                    self.EndElementHandler(name)
            elif node[0] == '#comment':
                if self.CommentHandler:
                    self.CommentHandler(node[1])
            elif node[0] == '#pi':
                if self.ProcessingInstructionHandler:
                    self.ProcessingInstructionHandler(node[1], node[2])


def ParserCreate(encoding=None, namespace_separator=None):
    return XMLParserType(encoding, namespace_separator)
