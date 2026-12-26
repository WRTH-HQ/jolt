#define _GNU_SOURCE
#include <cjson/cJSON.h>
#include <openssl/evp.h>
#include <openssl/hmac.h>
#include <openssl/rand.h>
#include <openssl/sha.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static void bench_crypto(void) {
  uint8_t buf4k[4096], msg256[256];
  const uint8_t key[32] = "super-secret-benchmark-key-32byt";
  for (int i = 0; i < 256; i++) memcpy(buf4k + i * 16, "0123456789abcdef", 16);
  for (int i = 0; i < 8; i++) memcpy(msg256 + i * 32, "hmac-benchmark-message-012345678", 32);

  int errors = 0;
  uint8_t out[32];
  unsigned int outlen = 0;
  double t0 = now_ms();
  for (int i = 0; i < 5000; i++) {
    SHA256(buf4k, sizeof(buf4k), out);
    if (out[0] == out[1] && out[1] == out[2] && out[2] == out[3] && out[3] == 0) errors++;
  }
  double t1 = now_ms();
  for (int i = 0; i < 5000; i++) {
    HMAC(EVP_sha256(), key, 32, msg256, 256, out, &outlen);
    if (outlen != 32) errors++;
  }
  double t2 = now_ms();
  uint8_t rb[16];
  char ustr[40];
  for (int i = 0; i < 10000; i++) {
    RAND_bytes(rb, 16);
    rb[6] = (rb[6] & 0x0f) | 0x40;
    rb[8] = (rb[8] & 0x3f) | 0x80;
    int n = snprintf(ustr, sizeof(ustr), "%02x%02x%02x%02x-%02x%02x-%02x%02x-%02x%02x-%02x%02x%02x%02x%02x%02x",
                     rb[0],rb[1],rb[2],rb[3],rb[4],rb[5],rb[6],rb[7],rb[8],rb[9],rb[10],rb[11],rb[12],rb[13],rb[14],rb[15]);
    if (n != 36) errors++;
  }
  double t3 = now_ms();
  double sha_ms = t1 - t0, hmac_ms = t2 - t1, uuid_ms = t3 - t2, total_ms = t3 - t0;
  printf("{\"bench\":\"crypto\",\"ops\":20000,\"errors\":%d,\"elapsed_ms\":%.2f,\"sha256_mb_s\":%.2f,\"hmac_ops_s\":%.2f,\"uuid_ops_s\":%.2f}\n",
         errors, total_ms,
         ((5000.0 * 4096.0) / (1024.0 * 1024.0)) * (1000.0 / sha_ms),
         (5000.0 * 1000.0) / hmac_ms,
         (10000.0 * 1000.0) / uuid_ms);
  fflush(stdout);
}
int main(void) {
  bench_crypto();
  return 0;
}
