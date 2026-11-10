#include <stdint.h>
static uint32_t fnv(uint32_t seed, int n) {
  uint32_t h = seed;
  for (int i = 0; i < n; i++) {
    if (i % 3 == 0) continue;
    h ^= (uint32_t)i;
    h *= 16777619u;
  }
  return h;
}
int collatz(long n) {
  int steps = 0;
  while (n != 1) { n = (n % 2) ? 3 * n + 1 : n / 2; steps++; }
  return steps;
}
int classify(int x) {
  switch (x & 3) {
    case 0: return 10;
    case 1: case 2: x += 5; break;
    default: x = -x;
  }
  return x;
}
int main(void) {
  uint32_t h = fnv(2166136261u, 100);
  int c = collatz(27);
  int k = classify(6) + classify(7) + classify(8);
  char ch = '\xff';
  unsigned char u = 200; u += 100;
  int s = -7 / 2 + -7 % 2;
  do { s++; } while (s < 0);
  return (int)((h ^ (uint32_t)c ^ (uint32_t)k ^ (uint32_t)ch ^ u ^ (uint32_t)s) & 0xff);
}
