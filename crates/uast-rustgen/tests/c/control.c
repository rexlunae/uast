#include <stdint.h>
#include <stdbool.h>

typedef unsigned long long u64;

static int digits(u64 v) {
  int n = 0;
  do { n++; v /= 10; } while (v != 0);
  return n;
}

static int skip_sum(int limit) {
  int total = 0;
  int i = 0;
  while (i < limit) {
    i++;
    if (i % 2 == 0) continue;
    if (i > 40) break;
    total += i;
  }
  for (int j = 0, k = 10; j < k; j++, k--) {
    if (j == 2) continue;
    total -= j * k;
  }
  return total;
}

static int grade(int score) {
  switch (score / 10) {
    default: return 0;
    case 10: case 9: return 4;
    case 8: return 3;
    case 7: return 2;
  }
}

static bool odd(unsigned x) { return x & 1u; }

static int64_t mix(int a, unsigned b, short c, signed char d) {
  int64_t r = a;
  r = r * 31 + b;
  r ^= (int64_t)c << 3;
  r += d < 0 ? -d : d;
  r -= (b > (unsigned)a);
  r += (-1 < 0u) + (sizeof(long) == 8);
  return r;
}

int main(void) {
  int n = 0;
  int x = 5;
  int y = x++;
  y += ++x;
  n += digits(18446744073709551615ull) + skip_sum(100) + grade(95) + grade(81) + grade(3);
  n += odd(7) + !odd(8) + y;
  n += (int)(mix(-123456, 4000000000u, -300, -7) % 251);
  return n & 0xff;
}
