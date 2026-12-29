#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

typedef struct {
  uint32_t start;
  uint32_t len;
  uint32_t kind;
  uint32_t hash;
} SpanRecord;

typedef struct {
  uint8_t *buf;
  size_t cap;
  size_t pos;
} BumpArena;

static void arena_init(BumpArena *a, size_t cap) {
  a->buf = (uint8_t *)malloc(cap);
  a->cap = cap;
  a->pos = 0;
}

static void *arena_alloc_zero(BumpArena *a, size_t bytes, size_t align) {
  size_t p = (a->pos + (align - 1)) & ~(align - 1);
  if (p + bytes > a->cap) return NULL;
  void *ptr = a->buf + p;
  memset(ptr, 0, bytes);
  a->pos = p + bytes;
  return ptr;
}

static uint32_t fill_tokens(uint32_t *buf, size_t n, uint32_t seed) {
  uint32_t h = seed + 2166136261U;
  for (size_t i = 0; i < n; i++) {
    h = (h ^ ((uint32_t)i + 1U)) * 16777619U;
    buf[i] = h;
  }
  return h;
}

static uint64_t fill_spans(SpanRecord *spans, size_t m, const uint32_t *tokens, size_t n, uint32_t seed) {
  uint64_t acc = 0;
  for (size_t i = 0; i < m; i++) {
    uint32_t t = tokens[i % n];
    uint32_t h = (t ^ seed) * 2654435761U;
    spans[i].start = (uint32_t)i * 4U;
    spans[i].len = (t & 31U) + 1U;
    spans[i].kind = (seed + (uint32_t)i) & 7U;
    spans[i].hash = h;
    acc += (uint64_t)spans[i].hash + (uint64_t)spans[i].len + (uint64_t)spans[i].kind;
  }
  return acc;
}

static uint64_t run_batch(BumpArena *a, uint32_t b) {
  size_t n0 = (size_t)(64U + ((b * 13U) & 63U));
  size_t n1 = (size_t)(64U + ((b * 29U) & 63U));
  size_t n2 = (size_t)(64U + ((b * 43U) & 63U));
  size_t n3 = (size_t)(64U + ((b * 59U) & 63U));

  size_t m0 = (size_t)(16U + ((b * 7U) & 31U));
  size_t m1 = (size_t)(16U + ((b * 11U) & 31U));
  size_t m2 = (size_t)(16U + ((b * 17U) & 31U));
  size_t m3 = (size_t)(16U + ((b * 23U) & 31U));

  uint32_t *t0 = (uint32_t *)arena_alloc_zero(a, n0 * sizeof(uint32_t), 4);
  uint32_t *t1 = (uint32_t *)arena_alloc_zero(a, n1 * sizeof(uint32_t), 4);
  uint32_t *t2 = (uint32_t *)arena_alloc_zero(a, n2 * sizeof(uint32_t), 4);
  uint32_t *t3 = (uint32_t *)arena_alloc_zero(a, n3 * sizeof(uint32_t), 4);

  SpanRecord *r0 = (SpanRecord *)arena_alloc_zero(a, m0 * sizeof(SpanRecord), 4);
  SpanRecord *r1 = (SpanRecord *)arena_alloc_zero(a, m1 * sizeof(SpanRecord), 4);
  SpanRecord *r2 = (SpanRecord *)arena_alloc_zero(a, m2 * sizeof(SpanRecord), 4);
  SpanRecord *r3 = (SpanRecord *)arena_alloc_zero(a, m3 * sizeof(SpanRecord), 4);

  if (!t0 || !t1 || !t2 || !t3 || !r0 || !r1 || !r2 || !r3) return 0;

  uint64_t acc = 0;
  acc += (uint64_t)fill_tokens(t0, n0, b + 1U);
  acc += (uint64_t)fill_tokens(t1, n1, b + 2U);
  acc += (uint64_t)fill_tokens(t2, n2, b + 3U);
  acc += (uint64_t)fill_tokens(t3, n3, b + 4U);

  acc += fill_spans(r0, m0, t0, n0, b + 11U);
  acc += fill_spans(r1, m1, t1, n1, b + 22U);
  acc += fill_spans(r2, m2, t2, n2, b + 33U);
  acc += fill_spans(r3, m3, t3, n3, b + 44U);
  return acc;
}

static void bench_stress_arena_burst(void) {
  const uint32_t batches = 50000;
  const uint64_t total_ops = (uint64_t)batches * 8ULL;
  uint64_t checksum = 0;

  double t0 = now_ms();
  BumpArena arena;
  arena_init(&arena, 16384);
  for (uint32_t b = 0; b < batches; b++) {
    uint64_t digest = run_batch(&arena, b);
    checksum = (checksum + digest) % 1000000007ULL;
    arena.pos = 0;
  }
  double elapsed_ms = now_ms() - t0;

  int errors = checksum == 471172686ULL ? 0 : 1;
  double ops_sec = elapsed_ms > 0.0 ? (double)total_ops * 1000.0 / elapsed_ms : 0.0;
  printf("{\"bench\":\"stress_arena_burst\",\"ops\":%llu,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"checksum\":%llu}\n",
         (unsigned long long)total_ops, errors, elapsed_ms, ops_sec, (unsigned long long)checksum);
  fflush(stdout);
  free(arena.buf);
}

int main(void) {
  bench_stress_arena_burst();
  return 0;
}
