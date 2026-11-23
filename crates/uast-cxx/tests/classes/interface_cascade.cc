// Three interfaces, each a member of a class of the one before: what
// makes the first not made makes the second, and so the third.
struct I1 {
    virtual int f() const = 0;
};
struct I2 {
    virtual int g() const = 0;
};
struct I3 {
    virtual int h() const = 0;
};
struct D3 : I3 {
    int k;
    D3() : k(3) {}
    int h() const override { return k; }
};
struct D2 : I2 {
    int k;
    D2() : k(2) {}
    int g() const override { return k; }
};
struct C2 : I2 {
    D3 d;
    int n;
    C2() : n(20) {}
    int g() const override { return n; }
};
struct C1 : I1 {
    D2 d;
    int n;
    C1(int v) : n(v) {}
    int f() const override { return n; }
};
static int use1(const I1& s) { return s.f(); }
static int use2(const I2& s) { return s.g(); }
static int use3(const I3& s) { return s.h(); }
static int pick() { return 0; }
int main() {
    C2 x2;
    D3 x3;
    D2 y2;
    return use1(pick() > 1 ? C1(1) : C1(10)) + use2(x2) + use2(y2) + use3(x3) - 35;
}
