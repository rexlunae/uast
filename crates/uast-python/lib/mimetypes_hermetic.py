
# uast: the machine's MIME files are never read. CPython's `init()` reads
# the files `knownfiles` names (`/etc/mime.types` and the like) where they
# exist, so what a script is told would depend on the machine it runs on,
# and a build step confined to its own tree would reach into /etc. Here the
# answers come from the table above alone, the same on every machine;
# `init(files)` still reads the files a script names itself.
knownfiles = []
