#define _GNU_SOURCE
#include <cjson/cJSON.h>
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
  char key[32];
  int used;
  int count;
  double sum, min, max;
} AggBucket;

static int cmp_agg_desc(const void *a, const void *b) {
  const AggBucket *aa = (const AggBucket *)a, *bb = (const AggBucket *)b;
  return (bb->sum > aa->sum) - (bb->sum < aa->sum);
}

static void bench_etl_agg(void) {
  static const char *regions[8] = {"us-east", "us-west", "eu-west", "eu-cent", "ap-east", "ap-south", "sa-east", "af-west"};
  static const char *cats[10] = {"compute", "storage", "network", "database", "ml", "analytics", "security", "edge", "iot", "media"};
  const int rows = 1000000;
  size_t cap = (size_t)rows * 44;
  char *csv = (char *)malloc(cap);
  size_t len = 0;
  uint32_t x = 42;
  for (int i = 0; i < rows; i++) {
    if (i > 0) csv[len++] = '\n';
    x = x * 1664525u + 1013904223u;
    const char *reg = regions[i % 8];
    const char *cat = cats[(x >> 8) % 10];
    int cents = 100 + (int)(x % 50000u);
    int status = (x % 20u == 0) ? 500 : 200;
    len += (size_t)snprintf(csv + len, cap - len, "%d,%s,%s,%d.%02d,%d", i, reg, cat, cents / 100, cents % 100, status);
  }
  csv[len] = '\0';

  double t0 = now_ms();
  AggBucket tab[256];
  memset(tab, 0, sizeof(tab));
  int kept = 0;
  char *p = csv;
  char *end = csv + len;
  while (p < end) {
    char *nl = (char *)memchr(p, '\n', (size_t)(end - p));
    char *line_end = nl ? nl : end;
    char *c1 = (char *)memchr(p, ',', (size_t)(line_end - p));
    if (!c1) { p = nl ? nl + 1 : end; continue; }
    char *c2 = (char *)memchr(c1 + 1, ',', (size_t)(line_end - (c1 + 1)));
    if (!c2) { p = nl ? nl + 1 : end; continue; }
    char *c3 = (char *)memchr(c2 + 1, ',', (size_t)(line_end - (c2 + 1)));
    if (!c3) { p = nl ? nl + 1 : end; continue; }
    char *c4 = (char *)memchr(c3 + 1, ',', (size_t)(line_end - (c3 + 1)));
    if (!c4) { p = nl ? nl + 1 : end; continue; }
    if ((size_t)(line_end - (c4 + 1)) == 3 && memcmp(c4 + 1, "200", 3) == 0) {
      double amt = strtod(c3 + 1, NULL);
      char key[32];
      size_t rl = (size_t)(c2 - (c1 + 1));
      size_t cl = (size_t)(c3 - (c2 + 1));
      memcpy(key, c1 + 1, rl);
      key[rl] = ':';
      memcpy(key + rl + 1, c2 + 1, cl);
      size_t kl = rl + 1 + cl;
      key[kl] = '\0';
      size_t slot = (size_t)(fnv1a_str(key, kl) & 255);
      while (tab[slot].used && strcmp(tab[slot].key, key) != 0) slot = (slot + 1) & 255;
      if (!tab[slot].used) {
        tab[slot].used = 1;
        memcpy(tab[slot].key, key, kl + 1);
        tab[slot].count = 1;
        tab[slot].sum = tab[slot].min = tab[slot].max = amt;
      } else {
        tab[slot].count++;
        tab[slot].sum += amt;
        if (amt < tab[slot].min) tab[slot].min = amt;
        if (amt > tab[slot].max) tab[slot].max = amt;
      }
      kept++;
    }
    p = nl ? nl + 1 : end;
  }
  AggBucket list[256];
  int nlist = 0;
  for (int i = 0; i < 256; i++) if (tab[i].used) list[nlist++] = tab[i];
  qsort(list, (size_t)nlist, sizeof(AggBucket), cmp_agg_desc);
  cJSON *arr = cJSON_CreateArray();
  int lim = nlist < 20 ? nlist : 20;
  for (int i = 0; i < lim; i++) {
    cJSON *o = cJSON_CreateObject();
    cJSON_AddStringToObject(o, "key", list[i].key);
    cJSON_AddNumberToObject(o, "count", list[i].count);
    cJSON_AddNumberToObject(o, "sum", round(list[i].sum * 100.0) / 100.0);
    cJSON_AddNumberToObject(o, "avg", round((list[i].sum / list[i].count) * 100.0) / 100.0);
    cJSON_AddNumberToObject(o, "min", list[i].min);
    cJSON_AddNumberToObject(o, "max", list[i].max);
    cJSON_AddItemToArray(arr, o);
  }
  char *report = cJSON_PrintUnformatted(arr);
  double elapsed_ms = now_ms() - t0;
  int top0 = nlist > 0 ? (int)llround(list[0].sum) : 0;
  int errors = (nlist == 80 && kept == 949927 && strlen(report) > 500) ? 0 : 1;
  printf("{\"bench\":\"etl_agg\",\"ops\":%d,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"kept\":%d,\"top0_sum\":%d}\n",
         rows, errors, elapsed_ms, (double)rows * 1000.0 / elapsed_ms, kept, top0);
  fflush(stdout);
  free(report);
  cJSON_Delete(arr);
  free(csv);
}
int main(void) {
  bench_etl_agg();
  return 0;
}
