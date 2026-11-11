"""xml.sax.saxutils: escaping, and a generator that writes events back."""

from xml.sax import handler


def _replace(data, entities):
    for key, value in entities.items():
        data = data.replace(key, value)
    return data


def escape(data, entities={}):
    data = data.replace("&", "&amp;")
    data = data.replace(">", "&gt;")
    data = data.replace("<", "&lt;")
    if entities:
        data = _replace(data, entities)
    return data


def unescape(data, entities={}):
    data = data.replace("&lt;", "<")
    data = data.replace("&gt;", ">")
    if entities:
        data = _replace(data, entities)
    return data.replace("&amp;", "&")


def quoteattr(data, entities={}):
    entities = dict(entities)
    entities.update({'\n': '&#10;', '\r': '&#13;', '\t': '&#9;'})
    data = escape(data, entities)
    if '"' in data:
        if "'" in data:
            data = '"%s"' % data.replace('"', "&quot;")
        else:
            data = "'%s'" % data
    else:
        data = '"%s"' % data
    return data


class XMLGenerator(handler.ContentHandler):
    def __init__(self, out=None, encoding="iso-8859-1",
                 short_empty_elements=False):
        handler.ContentHandler.__init__(self)
        if out is None:
            import sys
            out = sys.stdout
        self._out = out
        self._encoding = encoding
        self._short_empty_elements = short_empty_elements
        self._pending = False

    def _write(self, text):
        self._out.write(text)

    def _finish_pending(self):
        if self._pending:
            self._write('>')
            self._pending = False

    def startDocument(self):
        self._write('<?xml version="1.0" encoding="%s"?>\n' % self._encoding)

    def endDocument(self):
        pass

    def startElement(self, name, attrs):
        self._finish_pending()
        self._write('<' + name)
        for key, value in attrs.items():
            self._write(' %s=%s' % (key, quoteattr(value)))
        if self._short_empty_elements:
            self._pending = True
        else:
            self._write('>')

    def endElement(self, name):
        if self._pending:
            self._write('/>')
            self._pending = False
        else:
            self._write('</%s>' % name)

    def characters(self, content):
        if content:
            self._finish_pending()
            self._write(escape(content))

    def ignorableWhitespace(self, content):
        if content:
            self._finish_pending()
            self._write(content)

    def processingInstruction(self, target, data):
        self._finish_pending()
        self._write('<?%s %s?>' % (target, data))


class XMLFilterBase:
    pass
