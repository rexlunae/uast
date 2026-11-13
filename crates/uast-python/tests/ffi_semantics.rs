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
fn a_virtual_script_cannot_forge_raw_memory_or_object_addresses() {
    assert_eq!(
        run(r#"
import _native_ffi as ffi
from ctypes import c_uint, c_char_p, c_void_p, sizeof, addressof
owned = c_uint(7)
attempts = [
    lambda: ffi.view(1, 8, None),
    lambda: ffi.view(1, 8, owned._mem),
    lambda: ffi.view(addressof(owned), 1024, owned._mem),
    lambda: ffi.string(1),
    lambda: ffi.object(1),
    lambda: c_char_p(1).value,
    lambda: ffi.view((1 << (sizeof(c_void_p) * 8)) - 1, 2, owned._mem),
]
for attempt in attempts:
    try:
        attempt()
    except OSError:
        print('blocked')
"#),
        "blocked\nblocked\nblocked\nblocked\nblocked\nblocked\nblocked\n"
    );
}

#[test]
fn managed_pointer_strings_and_python_objects_remain_available() {
    // Verified against python3. These operations only access values this
    // interpreter allocated, even though raw process access is disabled.
    assert_eq!(
        run(r#"
from ctypes import *
text = c_char_p(b'hello')
print(text.value)
data = [1, 2]
wrapped = py_object(data)
print(wrapped.value is data)
n = c_uint(3)
alias = cast(pointer(n), POINTER(c_uint))
alias[0] = 9
print(n.value)
"#),
        "b'hello'\nTrue\n9\n"
    );
}

#[test]
fn managed_views_keep_the_real_allocation_and_stale_handles_are_refused() {
    assert_eq!(
        run(r#"
import _native_ffi as ffi
memory = ffi.allocate(4)
ffi.write(memory, 0, b'abcd')
view = ffi.view(ffi.address(memory), 4, None)
del memory
print(ffi.read(view, 0, 4))
def expired_object():
    address, handle = ffi.object_address([1, 2])
    return address
address = expired_object()
try:
    ffi.object(address)
except OSError:
    print('stale object blocked')
memory = ffi.allocate(4)
address = ffi.address(memory)
del memory
try:
    ffi.view(address, 4, None)
except OSError:
    print('stale memory blocked')
"#),
        "b'abcd'\nstale object blocked\nstale memory blocked\n"
    );
}

#[test]
fn writes_through_temporary_pointers_keep_data_with_the_pointee() {
    // Verified against python3. Each pointer dies before the read, so the
    // copied strings must belong to the pointee's allocation.
    assert_eq!(
        run(r#"
import gc
from ctypes import *
class Record(Structure):
    _fields_ = [('name', c_char_p)]
record = Record()
p = pointer(record)
p.contents.name = b'hello'
del p
gc.collect()
print(record.name)
p = pointer(record)
p[0].name = b'indexed'
del p
gc.collect()
print(record.name)
p = pointer(record)
p[0] = Record(b'replaced')
del p
gc.collect()
print(record.name)
records = (Record * 2)()
p = pointer(records[1])
p.contents.name = b'element'
del p
gc.collect()
print(records[1].name)
"#),
        "b'hello'\nb'indexed'\nb'replaced'\nb'element'\n"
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
