static int p0(int a) { return a + 1; }
struct Base {
    int k;
    Base() : k(1) {}
    virtual int grow(int) { return k; }
};
struct Derived : Base {
    int grow(int n) override { return n + p0(k); }
};
static int ask(Base& s) { return s.grow(4); }
int main() {
    Derived d;
    return ask(d);
}
