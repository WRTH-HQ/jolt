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


static uint64_t fnv1a_str(const char *s, size_t len) {
  uint64_t h = 14695981039346656037ULL;
  for (size_t i = 0; i < len; i++) {
    h ^= (unsigned char)s[i];
    h *= 1099511628211ULL;
  }
  return h;
}


typedef struct {
  int id;
  char *label;
  char *tag;
  uint8_t *payload;
  double score;
} ChurnRecord;

typedef struct { char *key; int val; } MapEntry;

static void bench_stress_mem_churn(void) {
  const int waves = 50, per_wave = 10000, total = waves * per_wave;
  int64_t checksum = 0;
  const char *raw_pay = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

  double t0 = now_ms();
  for (int w = 0; w < waves; w++) {
    ChurnRecord **records = (ChurnRecord **)malloc(sizeof(ChurnRecord *) * (size_t)per_wave);
    const size_t mcap = 4096;
    MapEntry *map = (MapEntry *)calloc(mcap, sizeof(MapEntry));
    for (int i = 0; i < per_wave; i++) {
      int id = w * per_wave + i;
      ChurnRecord *r = (ChurnRecord *)malloc(sizeof(ChurnRecord));
      r->id = id;
      r->label = (char *)malloc(24);
      snprintf(r->label, 24, "rec-%d", id);
      r->tag = (char *)malloc(16);
      snprintf(r->tag, 16, "wave-%d", w);
      r->payload = (uint8_t *)malloc(64);
      memcpy(r->payload, raw_pay, 64);
      r->score = (double)(id % 1000) * 1.25;
      records[i] = r;
      if (i < 2000) {
        size_t slot = (size_t)(fnv1a_str(r->label, strlen(r->label)) & (mcap - 1));
        while (map[slot].key) slot = (slot + 1) & (mcap - 1);
        map[slot].key = r->label;
        map[slot].val = id;
      }
    }
    char qk[24];
    for (int q = 0; q < 4000; q++) {
      int kl = snprintf(qk, sizeof(qk), "rec-%d", w * per_wave + (q % 2000));
      size_t slot = (size_t)(fnv1a_str(qk, (size_t)kl) & (mcap - 1));
      while (map[slot].key) {
        if (strcmp(map[slot].key, qk) == 0) { checksum = (checksum + map[slot].val) % 1000000007LL; break; }
        slot = (slot + 1) & (mcap - 1);
      }
    }
    checksum = (checksum + per_wave) % 1000000007LL;
    free(map);
    for (int i = 0; i < per_wave; i++) {
      free(records[i]->label);
      free(records[i]->tag);
      free(records[i]->payload);
      free(records[i]);
    }
    free(records);
  }
  double elapsed_ms = now_ms() - t0;
  int errors = (checksum == 200399657LL) ? 0 : 1;
  printf("{\"bench\":\"stress_mem_churn\",\"ops\":%d,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"checksum\":%lld}\n",
         total, errors, elapsed_ms, (double)total * 1000.0 / elapsed_ms, (long long)checksum);
  fflush(stdout);
}


int main(void) {
  bench_stress_mem_churn();
  return 0;
}
