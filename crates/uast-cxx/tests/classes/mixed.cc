namespace geo {
struct Vec3 {
    long x, y, z;
    Vec3() : x(0), y(0), z(0) {}
    Vec3(long a, long b, long c) : x(a), y(b), z(c) {}
    Vec3 operator+(const Vec3& o) const { return Vec3(x + o.x, y + o.y, z + o.z); }
    Vec3& operator+=(const Vec3& o) { x += o.x; y += o.y; z += o.z; return *this; }
    long sum() const { return x + y + z; }
    bool operator==(const Vec3& o) const { return x == o.x && y == o.y && z == o.z; }
};
}
template <class T>
struct Box {
    T value;
    int hits;
    explicit Box(T v) : value(v), hits(0) {}
    T get() { hits++; return value; }
    void set(T v) { value = v; }
};
struct Stack {
    int items[4];
    int size;
    Stack() : size(0) {}
    void push(int v) { items[size++] = v; }
    int pop() { return items[--size]; }
    bool empty() const { return size == 0; }
};
struct Account {
    int balance = 10;
    char tier = 'b';
    void deposit(int n) { if (n > 0) balance += n; }
    int total() const { return balance + (tier == 'b' ? 1 : 0); }
};
static geo::Vec3 make(long k) { geo::Vec3 v(k, k + 1, k + 2); return v; }
int main() {
    geo::Vec3 a(1, 2, 3);
    geo::Vec3 b = make(4);
    geo::Vec3 c = a + b;
    c += a;
    Box<int> bi(7);
    Box<long> bl(9);
    bi.set(bi.get() + 1);
    Stack s;
    s.push(3); s.push(4);
    int top = s.pop();
    Account acct;
    acct.deposit(5);
    geo::Vec3* p = &c;
    int same = (a == a) ? 1 : 0;
    return (int)(p->sum() + bi.get() + bl.get() + top + (s.empty() ? 0 : 1) + acct.total() + same + bi.hits);
}
