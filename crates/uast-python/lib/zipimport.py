"""zipimport: modules are never imported from zip archives here."""


class ZipImportError(ImportError):
    pass


class zipimporter:
    def __init__(self, path):
        raise ZipImportError("not a zip archive: %r" % (path,))
