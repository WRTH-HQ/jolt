#define _GNU_SOURCE
#define PCRE2_CODE_UNIT_WIDTH 8
#include <pcre2.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static void bench_regex(void) {
  const char *methods[3] = {"GET", "POST", "PUT"};
  const char *statuses[3] = {"200", "404", "500"};
  size_t cap = 64000, len = 0;
  char *corpus = (char *)malloc(cap);
  for (int i = 0; i < 400; i++) {
    len += (size_t)snprintf(corpus + len, cap - len,
      "2026-12-21T10:00:01Z INFO req_id=ab12cd%d method=%s path=/api/v1/users/%d status=%s latency=12.4ms ip=192.168.1.%d\n",
      i, methods[i % 3], 1000 + i, statuses[i % 3], i % 250);
  }
  const char *pat = "method=(GET|POST|PUT)\\s+path=/api/v1/users/([0-9]+)\\s+status=(200|404|500)";
  int errcode = 0;
  PCRE2_SIZE erroff = 0;
  pcre2_code *re = pcre2_compile((PCRE2_SPTR)pat, PCRE2_ZERO_TERMINATED, 0, &errcode, &erroff, NULL);
  pcre2_jit_compile(re, PCRE2_JIT_COMPLETE);
  pcre2_match_data *md = pcre2_match_data_create_from_pattern(re, NULL);

  const int iters = 50;
  int errors = 0;
  double t0 = now_ms();
  for (int it = 0; it < iters; it++) {
    PCRE2_SIZE off = 0;
    int count = 0;
    while (off < len) {
      int rc = pcre2_match(re, (PCRE2_SPTR)corpus, len, off, 0, md, NULL);
      if (rc < 0) break;
      PCRE2_SIZE *ov = pcre2_get_ovector_pointer(md);
      count++;
      off = (ov[1] > off) ? ov[1] : off + 1;
    }
    if (count != 400) errors++;
  }
  double elapsed_ms = now_ms() - t0;
  printf("{\"bench\":\"regex\",\"ops\":20000,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f}\n",
         errors, elapsed_ms, (20000.0 * 1000.0) / elapsed_ms);
  fflush(stdout);
  pcre2_match_data_free(md);
  pcre2_code_free(re);
  free(corpus);
}
int main(void) {
  bench_regex();
  return 0;
}
