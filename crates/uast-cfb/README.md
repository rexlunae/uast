# uast-cfb

Reads Microsoft Compound File Binary structured-storage files and their streams.
The original bytes are retained so the parsed file can be reproduced exactly,
including unused sectors and padding.

The Word 97–2003 reader walks the piece table and returns text from all
subdocuments in character-position order, retaining control characters.
It does not reconstruct formatting, and rejects encrypted files.
