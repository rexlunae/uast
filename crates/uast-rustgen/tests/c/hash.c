#include <stdint.h>
#include <stddef.h>

static uint32_t rotl32(uint32_t x, int r) { return (x << r) | (x >> (32 - r)); }

uint32_t murmur3_32(const uint8_t *data, size_t len, uint32_t seed) {
  const size_t nblocks = len / 4;
  uint32_t h1 = seed;
  const uint32_t c1 = 0xcc9e2d51;
  const uint32_t c2 = 0x1b873593;
  const uint32_t *blocks = (const uint32_t *)data;
  for (size_t i = 0; i < nblocks; i++) {
    uint32_t k1 = blocks[i];
    k1 *= c1; k1 = rotl32(k1, 15); k1 *= c2;
    h1 ^= k1; h1 = rotl32(h1, 13); h1 = h1 * 5 + 0xe6546b64;
  }
  const uint8_t *tail = data + nblocks * 4;
  uint32_t k1 = 0;
  switch (len & 3) {
    case 3: k1 ^= (uint32_t)tail[2] << 16; k1 ^= (uint32_t)tail[1] << 8; k1 ^= tail[0]; break;
    case 2: k1 ^= (uint32_t)tail[1] << 8; k1 ^= tail[0]; break;
    case 1: k1 ^= tail[0]; break;
  }
  if (len & 3) { k1 *= c1; k1 = rotl32(k1, 15); k1 *= c2; h1 ^= k1; }
  h1 ^= (uint32_t)len;
  h1 ^= h1 >> 16; h1 *= 0x85ebca6b; h1 ^= h1 >> 13; h1 *= 0xc2b2ae35; h1 ^= h1 >> 16;
  return h1;
}

void fill(uint8_t *out, size_t n, uint8_t v) {
  for (size_t i = 0; i < n; i++) out[i] = v + (uint8_t)i;
}

int64_t sum64(const int64_t *p, size_t n) {
  int64_t s = 0;
  const int64_t *end = p + n;
  while (p < end) s += *p++ ;
  return s;
}

const uint8_t *find(const uint8_t *p, const uint8_t *end, uint8_t c) {
  while (p < end) { if (*p == c) return p; p++; }
  return NULL;
}

ptrdiff_t index_of(const uint8_t *p, size_t n, uint8_t c) {
  const uint8_t *hit = find(p, p + n, c);
  return hit ? hit - p : -1;
}
