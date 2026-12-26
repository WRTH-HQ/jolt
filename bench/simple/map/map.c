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

typedef struct { char *key; uint64_t hash; int64_t val; uint8_t state; } c_map_slot_t;
typedef struct { c_map_slot_t *slots; size_t cap; size_t len; } c_map_t;

static uint64_t fnv1a(const char *s) {
  uint64_t h = 14695981039346656037ULL;
  for (; *s; s++) { h ^= (uint8_t)*s; h *= 1099511628211ULL; }
  return h;
}
static void c_map_init(c_map_t *m, size_t cap) {
  m->cap = cap; m->len = 0;
  m->slots = (c_map_slot_t *)calloc(cap, sizeof(c_map_slot_t));
}
static void c_map_grow(c_map_t *m);
static void c_map_set(c_map_t *m, const char *key, int64_t val) {
  if ((m->len + 1) * 4 >= m->cap * 3) c_map_grow(m);
  uint64_t h = fnv1a(key);
  size_t mask = m->cap - 1, idx = (size_t)h & mask, first_tomb = (size_t)-1;
  while (1) {
    c_map_slot_t *s = &m->slots[idx];
    if (s->state == 0) {
      size_t dst = (first_tomb != (size_t)-1) ? first_tomb : idx;
      m->slots[dst].key = strdup(key); m->slots[dst].hash = h; m->slots[dst].val = val; m->slots[dst].state = 1;
      m->len++;
      return;
    }
    if (s->state == 2) { if (first_tomb == (size_t)-1) first_tomb = idx; }
    else if (s->hash == h && strcmp(s->key, key) == 0) { s->val = val; return; }
    idx = (idx + 1) & mask;
  }
}
static void c_map_grow(c_map_t *m) {
  size_t old_cap = m->cap;
  c_map_slot_t *old = m->slots;
  c_map_init(m, old_cap * 2);
  for (size_t i = 0; i < old_cap; i++) {
    if (old[i].state == 1) {
      size_t mask = m->cap - 1, idx = (size_t)old[i].hash & mask;
      while (m->slots[idx].state == 1) idx = (idx + 1) & mask;
      m->slots[idx] = old[i];
      m->len++;
    }
  }
  free(old);
}
static int c_map_get(c_map_t *m, const char *key, int64_t *out) {
  uint64_t h = fnv1a(key);
  size_t mask = m->cap - 1, idx = (size_t)h & mask;
  while (1) {
    c_map_slot_t *s = &m->slots[idx];
    if (s->state == 0) return 0;
    if (s->state == 1 && s->hash == h && strcmp(s->key, key) == 0) { *out = s->val; return 1; }
    idx = (idx + 1) & mask;
  }
}
static int c_map_del(c_map_t *m, const char *key) {
  uint64_t h = fnv1a(key);
  size_t mask = m->cap - 1, idx = (size_t)h & mask;
  while (1) {
    c_map_slot_t *s = &m->slots[idx];
    if (s->state == 0) return 0;
    if (s->state == 1 && s->hash == h && strcmp(s->key, key) == 0) {
      free(s->key); s->key = NULL; s->state = 2; m->len--; return 1;
    }
    idx = (idx + 1) & mask;
  }
}
static void c_map_free(c_map_t *m) {
  for (size_t i = 0; i < m->cap; i++) if (m->slots[i].state == 1) free(m->slots[i].key);
  free(m->slots);
}

static void bench_map(void) {
  char **keys = (char **)malloc(10000 * sizeof(char *));
  for (int i = 0; i < 10000; i++) {
    keys[i] = (char *)malloc(16);
    snprintf(keys[i], 16, "key-%d", i);
  }
  int errors = 0;
  double t0 = now_ms();
  for (int r = 0; r < 2; r++) {
    c_map_t m;
    c_map_init(&m, 16);
    for (int i = 0; i < 10000; i++) c_map_set(&m, keys[i], (int64_t)i * 3 + 1);
    int64_t sum = 0, v = 0;
    for (int pass = 0; pass < 4; pass++) {
      for (int i = 0; i < 10000; i++) if (c_map_get(&m, keys[i], &v)) sum += v;
    }
    if (sum != 599980000LL) errors++;
    for (int i = 9999; i >= 9750; i--) if (!c_map_del(&m, keys[i])) errors++;
    for (int i = 0; i < 5000; i += 20) if (!c_map_del(&m, keys[i])) errors++;
    if (m.len != 9500) errors++;
    c_map_free(&m);
  }
  double elapsed_ms = now_ms() - t0;
  printf("{\"bench\":\"map\",\"ops\":101000,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f}\n",
         errors, elapsed_ms, (101000.0 * 1000.0) / elapsed_ms);
  fflush(stdout);
  for (int i = 0; i < 10000; i++) free(keys[i]);
  free(keys);
}
int main(void) {
  bench_map();
  return 0;
}
