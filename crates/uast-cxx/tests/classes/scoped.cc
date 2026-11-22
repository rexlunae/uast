static int trail = 0;
struct Tag {
    int id;
    explicit Tag(int i) : id(i) {}
    ~Tag() { trail = trail * 10 + id; }
    int twice() const { return id * 2; }
};
static int inner(int n) {
    Tag a(1);
    if (n > 0) {
        Tag b(2);
        return a.twice() + b.twice();
    }
    Tag c(3);
    return c.twice();
}
int main() {
    int r = inner(1);
    r += inner(0);
    for (int i = 0; i < 3; i++) {
        Tag t(i + 4);
        if (i == 1) continue;
        if (i == 2) break;
        r += t.twice();
    }
    return (trail + r) % 251;
}
