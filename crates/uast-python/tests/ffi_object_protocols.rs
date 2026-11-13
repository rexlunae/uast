//! Object protocols used by ctypes and Clang's Python bindings.
mod common;
use common::run;

#[test]
fn dynamically_created_classes_keep_their_metaclass_operators() {
    // Verified against python3.
    assert_eq!(
        run(r#"
class Meta(type):
    def __mul__(cls, n): return (cls.__name__, n)
    def __rmul__(cls, n): return (n, cls.__name__)
A = Meta('A', (), {})
class B(A): pass
print(A * 3, 4 * B, type(A) is Meta)
"#),
        "('A', 3) (4, 'B') True\n"
    );
}

#[test]
fn sequence_iteration_stops_on_index_error_and_stays_lazy() {
    // Verified against python3.
    assert_eq!(
        run(r#"
import collections
class Sequence:
    def __getitem__(self, n):
        if n == 3: raise IndexError
        return n + 10
print(list(Sequence()))
it = iter(Sequence())
print(next(it), next(it), next(it), next(it, 'end'), next(it, 'end'))
class Forever:
    def __getitem__(self, n): return n
for x in Forever():
    print(x)
    break
# Built-in dict iteration takes precedence over its inherited __getitem__.
print(list(collections.defaultdict(int, x=1)))
"#),
        "[10, 11, 12]\n10 11 12 end end\n0\n['x']\n"
    );
}
