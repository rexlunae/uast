struct Counter {
    virtual int get() const = 0;
    virtual int size() const = 0;
    virtual int into() const = 0;
    virtual void grow(int by) = 0;
};
struct One : Counter {
    int n;
    One(int v) : n(v) {}
    int get() {
        n += 1;
        return n;
    }
    int get() const override { return n; }
    int size() const override { return n; }
    void size(int v) { n = v; }
    int into() const override { return n * 2; }
    void grow(int by) override { n += by; }
    void clone() { n += 2; }
};
static int peek(const Counter& c) { return c.get() + c.size(); }
static int run(Counter* c) {
    c->grow(1);
    return c->into();
}
int main() {
    One q(3);
    int a = q.get();
    q.size(5);
    q.clone();
    int b = q.into();
    return a * 10 + peek(q) + run(&q) + b;
}
