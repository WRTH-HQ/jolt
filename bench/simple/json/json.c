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

static void bench_json(void) {
  const int count = 1000000;
  size_t cap = 140ULL * 1024ULL * 1024ULL, len = 0;
  char *raw = (char *)malloc(cap);
  raw[len++] = '[';
  for (int i = 0; i < count; i++) {
    if (i > 0) raw[len++] = ',';
    int n = snprintf(raw + len, cap - len,
      "{\"id\":%d,\"user\":\"user_%d\",\"role\":\"engineer\",\"active\":%s,\"score\":98.5,\"tags\":[\"jolt\",\"http2\",\"bench\",\"perf\"]}",
      i, i, (i % 2 == 0) ? "true" : "false");
    len += (size_t)n;
  }
  raw[len++] = ']';
  raw[len] = '\0';

  const int iters = 1;
  int errors = 0;
  double t0 = now_ms();
  for (int it = 0; it < iters; it++) {
    cJSON *root = cJSON_ParseWithLength(raw, len);
    if (!root || !cJSON_IsArray(root) || cJSON_GetArraySize(root) != count) {
      errors++;
      if (root) cJSON_Delete(root);
      continue;
    }
    int64_t id_sum = 0;
    cJSON *item = NULL;
    cJSON_ArrayForEach(item, root) {
      cJSON *id = cJSON_GetObjectItemCaseSensitive(item, "id");
      if (id) id_sum += (int64_t)id->valuedouble;
    }
    char *out = cJSON_PrintUnformatted(root);
    if (!out || id_sum != 499999500000LL || strlen(out) < 100000000ULL) errors++;
    free(out);
    cJSON_Delete(root);
  }
  double elapsed_ms = now_ms() - t0;
  double total_mb = ((double)len * 2.0 * (double)iters) / (1024.0 * 1024.0);
  printf("{\"bench\":\"json\",\"ops\":%d,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"roundtrips_s\":%.2f,\"raw_bytes\":%zu}\n",
         count, errors, elapsed_ms, (total_mb * 1000.0) / elapsed_ms, ((double)iters * 1000.0) / elapsed_ms, len);
  fflush(stdout);
  free(raw);
}
int main(void) {
  bench_json();
  return 0;
}
