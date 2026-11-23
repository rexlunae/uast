struct Base {
    int seen;
    Base() : seen(0) { seen = kind(); }
    virtual int kind() const { return 1; }
};
struct Derived : Base {
    int kind() const override { return 2; }
};
static int ask(const Base& b) { return b.kind(); }
int main() {
    Derived d;
    return d.seen * 10 + ask(d);
}
