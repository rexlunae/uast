//! `os.path` beyond the basics: commonprefix, commonpath, splitroot,
//! expandvars (reading `os.environ`), ismount, isjunction, defpath. The
//! expected output is CPython's.

mod common;
use common::run;

#[test]
fn os_path_matches_cpython() {
    let out = run(r##"
import os, os.path, posixpath
print(os.path.commonprefix(['/a/b/c', '/a/b/cd', '/a/bx']), repr(os.path.commonprefix([])), os.path.commonprefix(('abc',)))
print(os.path.commonpath(['/a/b/c', '/a/b/cd', '/a/b']), os.path.commonpath(['a/./b', 'a/b/c']), repr(os.path.commonpath(['x', 'y'])), os.path.commonpath(['/x', '/y']))
for bad in ([], ['/a', 'b']):
    try: os.path.commonpath(bad)
    except ValueError as e: print('ValueError', e)
print(os.path.splitroot('/a/b'), os.path.splitroot('//a'), os.path.splitroot('///a'), os.path.splitroot('a/b'))
os.environ['UV_X'] = 'xv'
print(os.path.expandvars('$UV_X/${UV_X}/$UV_NOPE/${UV_NOPE}/$/${/a$UV_X.b/$'))
print(os.path.ismount('/'), os.path.ismount('/usr'), os.path.isjunction('/'))
"##);
    assert_eq!(
        out,
        "\
/a/b '' abc\n\
/a/b a/b '' /\n\
ValueError commonpath() arg is an empty sequence\n\
ValueError Can't mix absolute and relative paths\n\
('', '/', 'a/b') ('', '//', 'a') ('', '/', '//a') ('', '', 'a/b')\n\
xv/xv/$UV_NOPE/${UV_NOPE}/$/${/a$UV_X.b/$\n\
True False False\n\
"
    );
}
