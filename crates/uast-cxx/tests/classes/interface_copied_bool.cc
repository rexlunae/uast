// A class that implements an interface, with a `bool` member, a member
// that holds one, an array of them and an array of numbers, copied as
// it is made and as it is assigned.
struct Shape {
    virtual int area() const = 0;
};
struct Pad {
    char c;
    bool on;
};
struct Flag : Shape {
    int side;
    bool visible;
    Pad pad;
    bool flags[3];
    short marks[2];
    Flag(int s) : side(s), visible(s > 2) {
        marks[0] = (short)s;
        marks[1] = 1;
        pad.c = 'b';
        pad.on = s > 1;
        flags[0] = false;
        flags[1] = s > 2;
        flags[2] = true;
    }
    int area() const override {
        return side + (visible ? 16 : 0) + (pad.on ? 32 : 0) + (flags[1] ? 64 : 0) +
               (flags[2] ? 8 : 0) + marks[0] * marks[1];
    }
};
static int measure(const Shape& s) { return s.area(); }
int main() {
    Flag a(3);
    Flag b = a;
    Flag c(1);
    c = a;
    return measure(a) + measure(b) + measure(c) - 2 * 126;
}
