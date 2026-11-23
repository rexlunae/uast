struct Named {
    int id;
    virtual int value() const = 0;
};
struct One : Named {
    int n;
    One(int i, int v) : n(v) { id = i; }
    int value() const override { return n + id; }
};
static int read(const Named& x) { return x.value() + x.id; }
int main() {
    One a(1, 5);
    return read(a);
}
