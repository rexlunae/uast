"""Python's urllib.request, for converting paths to URLs; it does not
fetch anything."""

from urllib.parse import quote, unquote


def pathname2url(pathname):
    return quote(pathname)


def url2pathname(url):
    return unquote(url)
