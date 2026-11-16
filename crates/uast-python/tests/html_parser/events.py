from html.parser import HTMLParser


class Events(HTMLParser):
    """Prints every event the parser gives, with where it was."""

    def note(self, kind, *what):
        print(self.getpos(), kind, *[repr(w) for w in what])

    def handle_starttag(self, tag, attrs):
        self.note('start', tag, attrs)
        text = self.get_starttag_text()
        if text is not None and len(text) < 40:
            self.note('  as written', text)

    def handle_endtag(self, tag):
        self.note('end', tag)

    def handle_startendtag(self, tag, attrs):
        self.note('startend', tag, attrs)

    def handle_data(self, data):
        self.note('data', data)

    def handle_comment(self, data):
        self.note('comment', data)

    def handle_decl(self, decl):
        self.note('decl', decl)

    def handle_pi(self, data):
        self.note('pi', data)

    def unknown_decl(self, data):
        self.note('unknown decl', data)

    def handle_entityref(self, name):
        self.note('entityref', name)

    def handle_charref(self, name):
        self.note('charref', name)


PAGE = '''<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset=utf-8>
  <title>Trace &amp; view &#8212; r&eacute;sum&#xe9;</title>
  <link rel="import" href="/tracing/base/base.html">
  <style>
    .a > b { color: red; } /* <not a tag> */
  </style>
  <script src='a.js'></script>
  <script>
    'use strict';
    if (a < b && c > d) { document.write("</div>"); }
  </script>
</head>
<body class="one two" data-empty="" hidden>
  <!-- a comment with <b>tags</b> -->
  <p>Text with &lt;entities&gt;, a bare & and &unknown; one<br/>
  <img src="a.png" alt='it&apos;s "quoted"' / >
  <input disabled value = unquoted>
  <a href="?a=1&amp;b=2&c=3">link</a>
  <![CDATA[ raw <data> ]]>
  <?php echo 1; ?>
  <template><polymer-element name="x-y" extends="div"></polymer-element></template>
  <textarea><b>not bold</b></textarea>
  </p>
  <DIV CLASS=Upper>Mixed Case</div >
  unclosed <b attr
</body>
</html>
'''

for convert in (True, False):
    print('convert_charrefs', convert)
    parser = Events(convert_charrefs=convert)
    parser.feed(PAGE)
    parser.close()

print('in pieces')
parser = Events()
for at in range(0, len(PAGE), 7):
    parser.feed(PAGE[at:at + 7])
parser.close()

print('reset and odd input')
parser = Events()
for text in ['<a', ' b="1"', '>x</a', '>', '<!--open', ' still-->', '&am', 'p;', '</', '>', '<>', '< p>',
             '<p/><p a="1" a=2>', "<a b='c\nd'>", '<!>', '<!-', '-x>', '</a b>', '<a\tb\n=\n"c">']:
    parser.feed(text)
parser.close()
parser.reset()
parser.feed('<title>after reset</title>')
parser.close()
