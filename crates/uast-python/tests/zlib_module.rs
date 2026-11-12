//! `zlib` and `gzip` on stdpython's zlib: the three framings and
//! auto-detection, the checksums, a decompressor's unused data, and options
//! that are out of range. The expected output is CPython's.

mod common;
use common::run;

#[test]
fn zlib_matches_cpython() {
    let out = run(r##"
import zlib, gzip
data = b'hello hello hello hello zlib'
for wbits in (-15, 15, 31):
    c = zlib.compress(data, 9, wbits)
    print(wbits, zlib.decompress(c, wbits) == data, zlib.decompress(c, 47) == data if wbits > 0 else '-')
print(zlib.compress(data)[:2].hex(), zlib.compress(data, 9, 31)[:4].hex())
print(zlib.crc32(data), zlib.adler32(data), zlib.crc32(b'more', zlib.crc32(data)), zlib.adler32(b''))
print(gzip.decompress(gzip.compress(data)) == data)
d = zlib.decompressobj()
print(d.decompress(zlib.compress(data) + b'tail') == data, d.unused_data, d.eof)
for name, call in (
    ('level', lambda: zlib.compress(data, 18446744073709551622)),
    ('level32', lambda: zlib.compress(data, 2**31)),
    ('wbits', lambda: zlib.compress(data, 6, 18446744073709551631)),
    ('dwbits', lambda: zlib.decompress(zlib.compress(data), 18446744073709551631)),
    ('dowbits', lambda: zlib.decompressobj(18446744073709551631).decompress(zlib.compress(data))),
    ('badlevel', lambda: zlib.compress(data, 10)),
    ('badwbits', lambda: zlib.compress(data, 6, 7)),
    ('trunc', lambda: zlib.decompress(zlib.compress(data)[:-3])),
):
    try:
        call()
        print(name, 'ok')
    except OverflowError:
        print(name, 'OverflowError')
    except zlib.error:
        print(name, 'zlib.error')
"##);
    assert_eq!(
        out,
        "\
-15 True -\n\
15 True True\n\
31 True True\n\
789c 1f8b0800\n\
3950264114 2558003842 2194466809 1\n\
True\n\
True b'tail' True\n\
level OverflowError\n\
level32 OverflowError\n\
wbits OverflowError\n\
dwbits OverflowError\n\
dowbits OverflowError\n\
badlevel zlib.error\n\
badwbits zlib.error\n\
trunc zlib.error\n"
    );
}

#[test]
fn small_windows_match_cpython() {
    // A zlib header declares the window wbits asks for, and every window
    // round-trips. The expected output is CPython's.
    let out = run(r##"
import zlib
d = b'hello world ' * 50
print([zlib.compress(d, 6, w)[:2].hex() for w in range(9, 16)])
print(all(zlib.decompress(zlib.compress(d, 6, w), w) == d for w in (*range(9, 16), -9, -15, 25, 31)))
"##);
    assert_eq!(
        out,
        "['1895', '2891', '388d', '4889', '5885', '6881', '789c']\nTrue\n"
    );
}
