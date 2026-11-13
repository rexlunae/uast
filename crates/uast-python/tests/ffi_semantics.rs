//! Python-facing ctypes behavior and refusal in virtual environments.
mod common;
use common::run;

#[test]
fn cdata_views_scalars_and_string_subclasses() {
    // Verified against python3.
    let source = r#"
from ctypes import *
print(c_uint(-1).value, c_int(2**32 - 1).value)
class Pair(Structure):
    _fields_ = [('values', c_uint * 2)]
p = Pair()
p.values[0] = 7
p.values[1] = 9
q = pointer(p)
q.contents.values[1] = 11
print(list(p.values), p.values[-1], bool(q), bool(POINTER(Pair)()))
class Text(c_char_p):
    def __init__(self, value):
        super(c_char_p, self).__init__(value.encode())
    @property
    def value(self):
        return super(c_char_p, self).value.decode()
print(Text('native').value)
try:
    POINTER(Pair)().contents
except ValueError:
    print('null refused')
"#;
    assert_eq!(
        run(source),
        "4294967295 -1\n[7, 11] 11 True False\nnative\nnull refused\n"
    );
}

#[test]
fn native_libraries_are_refused_in_a_virtual_environment() {
    assert_eq!(
        run(r#"
from ctypes import CDLL
try:
    CDLL('/not-a-library')
except OSError as e:
    print('cannot be mapped or recorded' in str(e))
"#),
        "True\n"
    );
}

#[test]
fn unsupported_c_layouts_are_refused() {
    assert_eq!(
        run(r#"
from ctypes import *
for fields, pack in [([('x', c_uint, 3)], 0), ([('x', c_uint)], 1)]:
    class Record(Structure):
        _fields_ = fields
        _pack_ = pack
    try:
        sizeof(Record)
    except NotImplementedError:
        print('refused')
"#),
        "refused\nrefused\n"
    );
}
