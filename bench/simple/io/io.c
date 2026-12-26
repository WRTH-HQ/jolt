#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}


static void bench_io(void) {
  const size_t len = 16 * 16384;
  uint8_t *payload = (uint8_t *)malloc(len);
  for (size_t i = 0; i < 16384; i++) memcpy(payload + i * 16, "0123456789abcdef", 16);
  const char *path = "/tmp/jolt-bench-io-c.bin";
  const int iters = 100;
  int errors = 0;
  uint8_t chunk[8192];

  double t0 = now_ms();
  for (int it = 0; it < iters; it++) {
    FILE *wf = fopen(path, "wb");
    if (!wf || fwrite(payload, 1, len, wf) != len) {
      errors++;
      if (wf) fclose(wf);
      continue;
    }
    fclose(wf);
    FILE *rf = fopen(path, "rb");
    if (!rf) { errors++; continue; }
    size_t dcap = 16384, dlen = 0;
    uint8_t *dst = (uint8_t *)malloc(dcap);
    size_t n;
    while ((n = fread(chunk, 1, sizeof(chunk), rf)) > 0) {
      if (dlen + n > dcap) {
        while (dlen + n > dcap) dcap *= 2;
        dst = (uint8_t *)realloc(dst, dcap);
      }
      memcpy(dst + dlen, chunk, n);
      dlen += n;
    }
    fclose(rf);
    if (dlen != len || dst[0] != payload[0] || dst[dlen - 1] != payload[len - 1]) errors++;
    free(dst);
  }
  double elapsed_ms = now_ms() - t0;
  unlink(path);
  double total_mb = ((double)len * 2.0 * (double)iters) / (1024.0 * 1024.0);
  printf("{\"bench\":\"io\",\"ops\":%d,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f}\n",
         iters, errors, elapsed_ms, (total_mb * 1000.0) / elapsed_ms);
  fflush(stdout);
  free(payload);
}


int main(void) {
  bench_io();
  return 0;
}
