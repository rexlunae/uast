// `struct T;` in a namespace declares a new `T` there, even though an
// enclosing namespace has one.
struct T {
    int a;
};

namespace n {
struct T;
int get(struct T *p);
struct T {
    int b;
    int c;
};
int get(struct T *p) { return p->b + p->c; }
}  // namespace n

namespace inline_helper {
int one() { return 1; }
}  // namespace inline_helper

int main() {
    n::T t = {2, 3};
    T outer = {4};
    return n::get(&t) + outer.a + inline_helper::one();  // 10
}
