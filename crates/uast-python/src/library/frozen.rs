//! Standard library modules written in Python, run like any other module.

/// Whether the frozen module `name` is a package (CPython's are), so that
/// its relative imports resolve inside it.
pub(crate) fn is_package(name: &str) -> bool {
    matches!(
        name,
        "collections"
            | "ctypes"
            | "urllib"
            | "html"
            | "http"
            | "pathlib"
            | "json"
            | "unittest"
            | "xml"
            | "xml.parsers"
            | "xml.sax"
            | "xml.dom"
            | "xml.etree"
            | "clang"
    )
}

/// The source of the frozen module `name`.
pub(crate) fn source(name: &str) -> Option<&'static str> {
    Some(match name {
        "_sequence_iteration" => include_str!("../../lib/sequence_iteration.py"),
        "ctypes" => include_str!("../../lib/ctypes.py"),
        "calendar" => include_str!("../../lib/calendar.py"),
        "clang" => include_str!("../../lib/clang_init.py"),
        "clang.cindex" => include_str!("../../lib/clang_cindex.py"),
        "datetime" => include_str!("../../lib/datetime.py"),
        "doctest" => include_str!("../../lib/doctest.py"),
        "abc" => include_str!("../../lib/abc.py"),
        "collections" => include_str!("../../lib/collections.py"),
        "collections.abc" => include_str!("../../lib/collections_abc.py"),
        "_collections_abc" => include_str!("../../lib/collections_abc.py"),
        "enum" => include_str!("../../lib/enum.py"),
        "fnmatch" => include_str!("../../lib/cpython/fnmatch.py"),
        "inspect" => include_str!("../../lib/inspect.py"),
        "io" => include_str!("../../lib/io.py"),
        "marshal" => include_str!("../../lib/marshal.py"),
        "operator" => include_str!("../../lib/operator.py"),
        "random" => include_str!("../../lib/random.py"),
        "tempfile" => include_str!("../../lib/tempfile.py"),
        "urllib" => include_str!("../../lib/urllib.py"),
        "urllib.parse" => include_str!("../../lib/urllib_parse.py"),
        "urllib.request" => include_str!("../../lib/urllib_request.py"),
        "urllib.response" => include_str!("../../lib/urllib_response.py"),
        "urllib.error" => include_str!("../../lib/cpython/urllib/error.py"),
        "http" => include_str!("../../lib/http_init.py"),
        "http.client" => include_str!("../../lib/http_client.py"),
        "threading" => include_str!("../../lib/threading.py"),
        "typing" => include_str!("../../lib/typing.py"),
        "weakref" => include_str!("../../lib/weakref.py"),
        "typing_extensions" => include_str!("../../lib/typing.py"),
        "functools" => include_str!("../../lib/functools.py"),
        "contextlib" => include_str!("../../lib/contextlib.py"),
        "itertools" => include_str!("../../lib/itertools.py"),
        "keyword" => include_str!("../../lib/keyword.py"),
        "numbers" => include_str!("../../lib/numbers.py"),
        "copy" => include_str!("../../lib/copy.py"),
        "logging" => include_str!("../../lib/logging.py"),
        "traceback" => include_str!("../../lib/traceback.py"),
        "warnings" => include_str!("../../lib/warnings.py"),
        "multiprocessing" => include_str!("../../lib/multiprocessing.py"),
        "zlib" => include_str!("../../lib/zlib.py"),
        "zipfile" => include_str!("../../lib/zipfile.py"),
        "importlib.util" => include_str!("../../lib/importlib_util.py"),
        "_import_finders" => include_str!("../../lib/import_finders.py"),
        "importlib.abc" => include_str!("../../lib/importlib_abc.py"),
        "importlib.machinery" => include_str!("../../lib/importlib_machinery.py"),
        "importlib.metadata" => include_str!("../../lib/importlib_metadata.py"),
        "json" => include_str!("../../lib/json.py"),
        "json.decoder" => include_str!("../../lib/cpython/json/decoder.py"),
        "json.scanner" => include_str!("../../lib/cpython/json/scanner.py"),
        "signal" => include_str!("../../lib/signal.py"),
        "zipimport" => include_str!("../../lib/zipimport.py"),
        "optparse" => include_str!("../../lib/cpython/optparse.py"),
        "pickle" => include_str!("../../lib/pickle.py"),
        "copyreg" => include_str!("../../lib/copyreg.py"),
        "stat" => include_str!("../../lib/cpython/stat.py"),
        "_bytearray" => include_str!("../../lib/bytearray.py"),
        "_memoryview" => include_str!("../../lib/memoryview.py"),
        "_thread" => include_str!("../../lib/thread.py"),
        "gc" => include_str!("../../lib/gc.py"),
        "struct" => include_str!("../../lib/struct.py"),
        "ast" => include_str!("../../lib/ast.py"),
        "_ast" => include_str!("../../lib/ast_names.py"),
        "timeit" => include_str!("../../lib/timeit.py"),
        "_os_scandir" => include_str!("../../lib/os_scandir.py"),
        "_os_walk" => include_str!("../../lib/os_walk.py"),
        "uuid" => include_str!("../../lib/uuid.py"),
        "string" => include_str!("../../lib/string.py"),
        "types" => include_str!("../../lib/types.py"),
        "codecs" => include_str!("../../lib/codecs.py"),
        "binascii" => include_str!("../../lib/binascii.py"),
        "shlex" => include_str!("../../lib/cpython/shlex.py"),
        "glob" => include_str!("../../lib/cpython/glob.py"),
        "textwrap" => include_str!("../../lib/cpython/textwrap.py"),
        "getopt" => include_str!("../../lib/cpython/getopt.py"),
        "bisect" => include_str!("../../lib/cpython/bisect.py"),
        "heapq" => include_str!("../../lib/cpython/heapq.py"),
        // CPython's, with the machine's MIME files left unread: see the
        // end added to it.
        "mimetypes" => concat!(
            include_str!("../../lib/cpython/mimetypes.py"),
            include_str!("../../lib/mimetypes_hermetic.py")
        ),
        "array" => include_str!("../../lib/array.py"),
        "atexit" => include_str!("../../lib/atexit.py"),
        "csv" => include_str!("../../lib/csv.py"),
        "_argparse_class" => include_str!("../../lib/argparse_class.py"),
        "gzip" => include_str!("../../lib/cpython/gzip.py"),
        "_compression" => include_str!("../../lib/cpython/_compression.py"),
        "dataclasses" => include_str!("../../lib/cpython/dataclasses.py"),
        "reprlib" => include_str!("../../lib/cpython/reprlib.py"),
        "filecmp" => include_str!("../../lib/cpython/filecmp.py"),
        "difflib" => include_str!("../../lib/cpython/difflib.py"),
        "base64" => include_str!("../../lib/cpython/base64.py"),
        "pprint" => include_str!("../../lib/cpython/pprint.py"),
        "fileinput" => include_str!("../../lib/cpython/fileinput.py"),
        "__future__" => include_str!("../../lib/cpython/__future__.py"),
        "ntpath" => include_str!("../../lib/cpython/ntpath.py"),
        "genericpath" => include_str!("../../lib/cpython/genericpath.py"),
        "pathlib" => include_str!("../../lib/cpython/pathlib/__init__.py"),
        "pathlib._abc" => include_str!("../../lib/cpython/pathlib/_abc.py"),
        "pathlib._local" => include_str!("../../lib/cpython/pathlib/_local.py"),
        "unittest" => include_str!("../../lib/cpython/unittest/__init__.py"),
        "unittest._log" => include_str!("../../lib/cpython/unittest/_log.py"),
        "unittest.case" => include_str!("../../lib/cpython/unittest/case.py"),
        "unittest.loader" => include_str!("../../lib/cpython/unittest/loader.py"),
        "unittest.main" => include_str!("../../lib/cpython/unittest/main.py"),
        "unittest.result" => include_str!("../../lib/cpython/unittest/result.py"),
        "unittest.runner" => include_str!("../../lib/cpython/unittest/runner.py"),
        "unittest.signals" => include_str!("../../lib/cpython/unittest/signals.py"),
        "unittest.suite" => include_str!("../../lib/cpython/unittest/suite.py"),
        "unittest.util" => include_str!("../../lib/cpython/unittest/util.py"),
        "unittest.async_case" => include_str!("../../lib/cpython/unittest/async_case.py"),
        "html" => include_str!("../../lib/cpython/html/__init__.py"),
        "html.entities" => include_str!("../../lib/cpython/html/entities.py"),
        "html.parser" => include_str!("../../lib/cpython/html/parser.py"),
        "_markupbase" => include_str!("../../lib/cpython/_markupbase.py"),
        "xml" => include_str!("../../lib/xml/xml_init.py"),
        "xml.parsers" => include_str!("../../lib/xml/xml_init.py"),
        "xml.parsers.expat" => include_str!("../../lib/xml/parsers_expat.py"),
        "xml.sax" => include_str!("../../lib/xml/sax_init.py"),
        "xml.sax.handler" => include_str!("../../lib/xml/sax_handler.py"),
        "xml.sax.saxutils" => include_str!("../../lib/xml/sax_saxutils.py"),
        "xml.dom" => include_str!("../../lib/xml/dom_init.py"),
        "xml.dom.minidom" => include_str!("../../lib/xml/dom_minidom.py"),
        "xml.etree" => include_str!("../../lib/xml/etree_init.py"),
        "xml.etree.ElementTree" => include_str!("../../lib/xml/etree_ElementTree.py"),
        _ => return None,
    })
}

/// The frozen module that defines the built-in `name`, for built-ins
/// written in Python, made when a program first reads them.
pub(crate) fn defines(name: &str) -> Option<&'static str> {
    Some(match name {
        "bytearray" => "_bytearray",
        "memoryview" => "_memoryview",
        _ => return None,
    })
}
