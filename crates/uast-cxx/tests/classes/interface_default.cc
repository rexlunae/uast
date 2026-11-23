struct Animal {
    virtual int legs() const { return 4; }
    virtual int sound() const = 0;
};
struct Dog : Animal {
    int volume;
    Dog(int v) : volume(v) {}
    int sound() const override { return volume; }
};
struct Bird : Animal {
    int pitch;
    Bird(int p) : pitch(p) {}
    int legs() const override { return 2; }
    int sound() const override { return pitch; }
};
static int describe(const Animal& a) { return a.legs() * 10 + a.sound(); }
int main() {
    Dog d(3);
    Bird b(5);
    return describe(d) + describe(b);
}
