//! The xml package (sax, saxutils, minidom, ElementTree, expat errors) on
//! uast's own XML reader, against what CPython prints.

mod common;
use common::run;

#[test]
fn xml_package_matches_cpython() {
    let out = run(r##"import io
import xml.sax
import xml.sax.handler
from xml.sax import saxutils
from xml.dom import minidom, Node
import xml.etree.ElementTree as ET
from xml.parsers.expat import ExpatError

DOC = '''<?xml version="1.0" encoding="UTF-8"?>
<!-- top -->
<grit latest_public_release="0" current_release="1">
  <outputs>
    <output filename="a.h" type="rc_header" />
    <output filename="b.pak" type="data_package" lang="en"/>
  </outputs>
  <release seq="1">
    <messages>
      <message name="IDS_A" desc="a &amp; b">Hello &lt;world&gt; &#169; <ph name="X">$1<ex>3</ex></ph> done</message>
      <message name="IDS_B"><![CDATA[x < y]]></message>
    </messages>
  </release>
</grit>
'''

class H(xml.sax.handler.ContentHandler):
    def __init__(self):
        xml.sax.handler.ContentHandler.__init__(self)
        self.out = []
    def startElement(self, name, attrs):
        self.out.append('start %s %s' % (name, sorted(attrs.items())))
        if 'name' in attrs:
            self.out.append('name=' + attrs.getValue('name') + ' ' + attrs.get('desc', '-'))
    def endElement(self, name):
        self.out.append('end ' + name)
    def characters(self, content):
        self.out.append('text %r' % content)

h = H()
xml.sax.parseString(DOC.encode(), h)
# CPython may split character data; join adjacent texts for comparison.
joined = []
for line in h.out:
    if line.startswith('text ') and joined and joined[-1].startswith('text '):
        joined[-1] = 'text ' + repr(eval(joined[-1][5:]) + eval(line[5:]))
    else:
        joined.append(line)
print('\n'.join(l for l in joined if not l.startswith('text ') or eval(l[5:]).strip()))
with open('doc.xml', 'w') as f:
    f.write(DOC)
h2 = H()
xml.sax.parse('doc.xml', h2)
print(len(h2.out) == len(h.out))

print(saxutils.escape('a<b>&c'), saxutils.quoteattr('say "hi"'), saxutils.quoteattr("it's \"x\""), saxutils.unescape('&lt;&amp;&gt;'))

d = minidom.parseString(DOC)
root = d.documentElement
print(root.tagName, root.getAttribute('current_release'), root.hasAttribute('nope'))
outs = d.getElementsByTagName('output')
print(len(outs), [o.getAttribute('filename') for o in outs], outs[1].attributes['lang'].value)
msg = d.getElementsByTagName('message')[0]
print([c.nodeType for c in msg.childNodes], msg.firstChild.data)
print(d.childNodes[0].nodeType == Node.COMMENT_NODE, d.childNodes[0].data)
print(msg.toxml())
e = d.createElement('new')
e.setAttribute('k', 'v "q"')
e.appendChild(d.createTextNode('t&t'))
root.appendChild(e)
print(e.toxml(), e.parentNode.tagName, root.lastChild.tagName)
print(minidom.parseString('<a><b/><c>x</c></a>').toprettyxml(indent='  '))
print(minidom.parseString('<a x="1">y</a>').toxml())

t = ET.fromstring(DOC)
print(t.tag, t.get('current_release'), [o.get('filename') for o in t.iter('output')])
print(t.find('outputs/output').attrib, len(t.findall('.//message')), t.find('.//message').text)
ph = t.find('.//ph')
print(ph.text, ph.tail, ph.find('ex').text, t.findtext('release/messages/message[@name="IDS_B"]'))
print(ET.tostring(t.find('outputs')))
print(ET.tostring(ET.fromstring('<a>x<b>y</b>z</a>'), encoding='unicode'))
r = ET.Element('root', {'a': '1'})
s = ET.SubElement(r, 'kid', name='n')
s.text = 'é<'
print(ET.tostring(r), ET.tostring(r, encoding='unicode'))
with open('doc.xml', 'rb') as f:
    tree = ET.parse(f)
print(tree.getroot().tag, len(list(tree.iter())))

for bad in ['<a><b></a>', '<a>', 'no']:
    try:
        minidom.parseString(bad)
    except ExpatError as e:
        print('ExpatError', e.lineno is not None)
    try:
        ET.fromstring(bad)
    except ET.ParseError:
        print('ParseError')
class E(xml.sax.handler.ErrorHandler):
    pass
try:
    xml.sax.parseString(b'<a><b></a>', xml.sax.handler.ContentHandler())
except xml.sax.SAXParseException as e:
    print('SAXParseException', e.getLineNumber())
"##);
    assert_eq!(
        out,
        r##"start grit [('current_release', '1'), ('latest_public_release', '0')]
start outputs []
start output [('filename', 'a.h'), ('type', 'rc_header')]
end output
start output [('filename', 'b.pak'), ('lang', 'en'), ('type', 'data_package')]
end output
end outputs
start release [('seq', '1')]
start messages []
start message [('desc', 'a & b'), ('name', 'IDS_A')]
name=IDS_A a & b
text 'Hello <world> © '
start ph [('name', 'X')]
name=X -
text '$1'
start ex []
text '3'
end ex
end ph
text ' done'
end message
start message [('name', 'IDS_B')]
name=IDS_B -
text 'x < y'
end message
end messages
end release
end grit
True
a&lt;b&gt;&amp;c 'say "hi"' "it's &quot;x&quot;" <&>
grit 1 False
2 ['a.h', 'b.pak'] en
[3, 1, 3] Hello <world> © 
True  top 
<message name="IDS_A" desc="a &amp; b">Hello &lt;world&gt; © <ph name="X">$1<ex>3</ex></ph> done</message>
<new k="v &quot;q&quot;">t&amp;t</new> grit new
<?xml version="1.0" ?>
<a>
  <b/>
  <c>x</c>
</a>

<?xml version="1.0" ?><a x="1">y</a>
grit 1 ['a.h', 'b.pak']
{'filename': 'a.h', 'type': 'rc_header'} 2 Hello <world> © 
$1  done 3 x < y
b'<outputs>\n    <output filename="a.h" type="rc_header" />\n    <output filename="b.pak" type="data_package" lang="en" />\n  </outputs>\n  '
<a>x<b>y</b>z</a>
b'<root a="1"><kid name="n">&#233;&lt;</kid></root>' <root a="1"><kid name="n">é&lt;</kid></root>
grit 10
ExpatError True
ParseError
ExpatError True
ParseError
ExpatError True
ParseError
SAXParseException 1
"##
    );
}
