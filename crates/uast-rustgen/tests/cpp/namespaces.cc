// Namespaces: nested, reopened, anonymous, qualified names and lookup
// from the innermost namespace outward.
#include <stdint.h>

int counter = 1;

namespace geometry {
struct Point {
    int x;
    int y;
};

int scale = 3;

int dot(Point a, Point b) { return a.x * b.x + a.y * b.y; }

namespace detail {
int counter = 10;
int twice(int v) { return v * 2; }
int bump() {
    counter += 1;
    return counter + ::counter;
}
}  // namespace detail

int scaled(int v) { return detail::twice(v) * scale; }
}  // namespace geometry

namespace {
int hidden(int v) { return v + 4; }
}

namespace geometry {
int area(Point p);
}

int geometry::area(Point p) { return p.x * p.y; }

namespace a::b {
int deep() { return 7; }
}

namespace outer {
namespace {
int seven = 7;
}
}  // namespace outer

bool positive(int v) { return v > 0; }

int main() {
    geometry::Point p = {2, 5};
    geometry::Point q = {3, 4};
    int total = geometry::dot(p, q);              // 26
    total += geometry::scaled(2);                 // 12
    total += geometry::detail::bump();            // 11 + 1 = 12
    total += geometry::area(p);                   // 10
    total += hidden(1);                           // 5
    total += a::b::deep();                        // 7
    total += geometry::scale + counter;           // 4
    total += outer::seven - ::outer::seven;       // 0
    if (positive(total)) total += 1;
    return total;                                 // 77
}
