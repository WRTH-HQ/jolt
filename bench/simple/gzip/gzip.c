#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <zlib.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static void bench_gzip(void) {
  const char *row = "{\"id\":123456,\"user\":\"alice_wonder\",\"role\":\"engineer\",\"active\":true,\"score\":98.5,\"tags\":[\"http2\",\"ws\",\"jolt\",\"bench\"]},\n";
  size_t rlen = strlen(row);
  char *raw = (char *)malloc(70000);
  size_t len = 0;
  raw[len++] = '[';
  while (len < 65400) {
    memcpy(raw + len, row, rlen);
    len += rlen;
  }
  memcpy(raw + len, "{\"end\":true}]", 13);
  len += 13;

  const int iters = 100;
  int errors = 0;
  size_t last_comp_len = 0;
  uint8_t *comp = (uint8_t *)malloc(len + 1024);
  uint8_t *dec = (uint8_t *)malloc(len + 1024);

  double t_start = now_ms();
  for (int i = 0; i < iters; i++) {
    z_stream zs = {0};
    deflateInit2(&zs, Z_DEFAULT_COMPRESSION, Z_DEFLATED, 15 + 16, 8, Z_DEFAULT_STRATEGY);
    zs.next_in = (Bytef *)raw;
    zs.avail_in = (uInt)len;
    zs.next_out = comp;
    zs.avail_out = (uInt)(len + 1024);
    deflate(&zs, Z_FINISH);
    size_t clen = zs.total_out;
    deflateEnd(&zs);
    last_comp_len = clen;

    z_stream is = {0};
    inflateInit2(&is, 15 + 16);
    is.next_in = comp;
    is.avail_in = (uInt)clen;
    is.next_out = dec;
    is.avail_out = (uInt)(len + 1024);
    int rc = inflate(&is, Z_FINISH);
    size_t dlen = is.total_out;
    inflateEnd(&is);
    if (rc != Z_STREAM_END || dlen != len) errors++;
  }
  double elapsed_ms = now_ms() - t_start;
  double total_mb = ((double)len * 2.0 * (double)iters) / (1024.0 * 1024.0);
  printf("{\"bench\":\"gzip\",\"ops\":%d,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"raw_bytes\":%zu,\"compressed_bytes\":%zu}\n",
         iters, errors, elapsed_ms, (total_mb * 1000.0) / elapsed_ms, len, last_comp_len);
  fflush(stdout);
  free(raw); free(comp); free(dec);
}
int main(void) {
  bench_gzip();
  return 0;
}
