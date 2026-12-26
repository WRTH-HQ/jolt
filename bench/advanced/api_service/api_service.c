#define _GNU_SOURCE
#include <arpa/inet.h>
#include <cjson/cJSON.h>
#include <errno.h>
#include <math.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <openssl/evp.h>
#include <openssl/hmac.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
#include <zlib.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static int cmp_double(const void *a, const void *b) {
  double da = *(const double *)a, db = *(const double *)b;
  return (da > db) - (da < db);
}

static double pct(const double *sorted, size_t n, double p) {
  if (n == 0) return 0.0;
  return sorted[(size_t)floor((double)(n - 1) * p)];
}

static void print_latency_json(const char *bench, int ops, int errors, int dropped, double elapsed_ms, double *lats, size_t n) {
  if (n > 1) qsort(lats, n, sizeof(double), cmp_double);
  double ops_sec = elapsed_ms > 0 ? ((double)ops * 1000.0) / elapsed_ms : 0.0;
  printf("{\"bench\":\"%s\",\"ops\":%d,\"errors\":%d,\"dropped\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"p50_us\":%.2f,\"p95_us\":%.2f,\"p99_us\":%.2f,\"p999_us\":%.2f}\n",
         bench, ops, errors, dropped, elapsed_ms, ops_sec,
         pct(lats, n, 0.5), pct(lats, n, 0.95), pct(lats, n, 0.99), pct(lats, n, 0.999));
  fflush(stdout);
}

static uint64_t fnv1a_str(const char *s, size_t len) {
  uint64_t h = 14695981039346656037ULL;
  for (size_t i = 0; i < len; i++) {
    h ^= (unsigned char)s[i];
    h *= 1099511628211ULL;
  }
  return h;
}

static ssize_t write_all(int fd, const void *buf, size_t len) {
  const uint8_t *p = (const uint8_t *)buf;
  size_t off = 0;
  while (off < len) {
    ssize_t n = send(fd, p + off, len - off, MSG_NOSIGNAL);
    if (n <= 0) {
      if (n < 0 && errno == EINTR) continue;
      return -1;
    }
    off += (size_t)n;
  }
  return (ssize_t)off;
}

static ssize_t read_exact(int fd, void *buf, size_t len) {
  uint8_t *p = (uint8_t *)buf;
  size_t off = 0;
  while (off < len) {
    ssize_t n = recv(fd, p + off, len - off, 0);
    if (n <= 0) {
      if (n < 0 && errno == EINTR) continue;
      return -1;
    }
    off += (size_t)n;
  }
  return (ssize_t)off;
}

static int make_listen_sock(int *out_port) {
  int fd = socket(AF_INET, SOCK_STREAM, 0);
  int one = 1;
  setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
  struct sockaddr_in addr = {0};
  addr.sin_family = AF_INET;
  addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  addr.sin_port = 0;
  bind(fd, (struct sockaddr *)&addr, sizeof(addr));
  listen(fd, 256);
  socklen_t alen = sizeof(addr);
  getsockname(fd, (struct sockaddr *)&addr, &alen);
  *out_port = ntohs(addr.sin_port);
  return fd;
}

static int connect_local(int port) {
  int fd = socket(AF_INET, SOCK_STREAM, 0);
  int one = 1;
  setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
  struct sockaddr_in addr = {0};
  addr.sin_family = AF_INET;
  addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  addr.sin_port = htons((uint16_t)port);
  if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
    close(fd);
    return -1;
  }
  return fd;
}
static const char *API_SECRET = "jolt-bench-secret-key";

static void hmac_hex_c(const char *data, size_t len, char out_hex[65]) {
  unsigned char md[32];
  unsigned int md_len = 0;
  HMAC(EVP_sha256(), API_SECRET, (int)strlen(API_SECRET), (const unsigned char *)data, len, md, &md_len);
  static const char hex[] = "0123456789abcdef";
  for (int i = 0; i < 32; i++) {
    out_hex[i * 2] = hex[md[i] >> 4];
    out_hex[i * 2 + 1] = hex[md[i] & 15];
  }
  out_hex[64] = '\0';
}

static size_t gzip_buf(const uint8_t *src, size_t slen, uint8_t *dst, size_t dcap) {
  z_stream zs = {0};
  deflateInit2(&zs, Z_DEFAULT_COMPRESSION, Z_DEFLATED, 15 + 16, 8, Z_DEFAULT_STRATEGY);
  zs.next_in = (Bytef *)src;
  zs.avail_in = (uInt)slen;
  zs.next_out = dst;
  zs.avail_out = (uInt)dcap;
  deflate(&zs, Z_FINISH);
  size_t out = zs.total_out;
  deflateEnd(&zs);
  return out;
}

static size_t gunzip_buf(const uint8_t *src, size_t slen, uint8_t *dst, size_t dcap) {
  z_stream zs = {0};
  inflateInit2(&zs, 15 + 16);
  zs.next_in = (Bytef *)src;
  zs.avail_in = (uInt)slen;
  zs.next_out = dst;
  zs.avail_out = (uInt)dcap;
  int rc = inflate(&zs, Z_FINISH);
  size_t out = (rc == Z_STREAM_END) ? zs.total_out : 0;
  inflateEnd(&zs);
  return out;
}

typedef struct {
  pthread_mutex_t mu;
  char keys[512][32];
  char vals[512][32];
  int used[512];
} ApiCache;

typedef struct {
  int fd;
  ApiCache *cache;
} ApiConnArg;

static int read_http_msg(int fd, char *hdr_buf, size_t hdr_cap, uint8_t **body_out, size_t *body_len_out, char *leftover, size_t *lo_len) {
  size_t total = *lo_len;
  memcpy(hdr_buf, leftover, total);
  *lo_len = 0;
  char *hend = NULL;
  while (1) {
    hdr_buf[total] = '\0';
    hend = strstr(hdr_buf, "\r\n\r\n");
    if (hend) break;
    if (total + 1 >= hdr_cap) return -1;
    ssize_t n = recv(fd, hdr_buf + total, hdr_cap - 1 - total, 0);
    if (n <= 0) return -1;
    total += (size_t)n;
  }
  size_t hlen = (size_t)(hend - hdr_buf) + 4;
  size_t clen = 0;
  const char *cl = strcasestr(hdr_buf, "content-length:");
  if (cl && cl < hend) clen = (size_t)strtoull(cl + 15, NULL, 10);
  uint8_t *body = (uint8_t *)malloc(clen + 1);
  size_t have = total - hlen;
  size_t take = have < clen ? have : clen;
  if (take > 0) memcpy(body, hdr_buf + hlen, take);
  if (have > clen) {
    *lo_len = have - clen;
    memcpy(leftover, hdr_buf + hlen + clen, *lo_len);
  }
  if (take < clen) {
    if (read_exact(fd, body + take, clen - take) < 0) { free(body); return -1; }
  }
  body[clen] = '\0';
  *body_out = body;
  *body_len_out = clen;
  return 0;
}

static void *api_conn_thread(void *arg) {
  ApiConnArg *a = (ApiConnArg *)arg;
  int fd = a->fd;
  ApiCache *cache = a->cache;
  free(a);
  int one = 1;
  setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
  char hdr[4096], leftover[4096];
  size_t lo = 0;
  uint8_t gz[1024];
  while (1) {
    uint8_t *body = NULL;
    size_t blen = 0;
    if (read_http_msg(fd, hdr, sizeof(hdr), &body, &blen, leftover, &lo) != 0) break;
    const char *sig_p = strcasestr(hdr, "x-sig:");
    char sig[80] = {0};
    if (sig_p) {
      sig_p += 6;
      while (*sig_p == ' ') sig_p++;
      size_t k = 0;
      while (sig_p[k] && sig_p[k] != '\r' && sig_p[k] != '\n' && k < 79) { sig[k] = sig_p[k]; k++; }
      sig[k] = '\0';
    }
    char expected[65];
    hmac_hex_c((const char *)body, blen, expected);
    if (strcmp(sig, expected) != 0) {
      const char *r401 = "HTTP/1.1 401 Unauthorized\r\nContent-Length: 7\r\n\r\nbad sig";
      write_all(fd, r401, strlen(r401));
      free(body);
      continue;
    }
    cJSON *j = cJSON_ParseWithLength((const char *)body, blen);
    free(body);
    if (!j) break;
    long long id = (long long)cJSON_GetObjectItem(j, "id")->valuedouble;
    const char *user = cJSON_GetObjectItem(j, "user")->valuestring;
    cJSON *vals = cJSON_GetObjectItem(j, "values");
    double sum = 0.0;
    cJSON *it = NULL;
    cJSON_ArrayForEach(it, vals) sum += it->valuedouble;
    int hit = 0;
    pthread_mutex_lock(&cache->mu);
    size_t slot = (size_t)(fnv1a_str(user, strlen(user)) & 511);
    while (cache->used[slot] && strcmp(cache->keys[slot], user) != 0) slot = (slot + 1) & 511;
    if (cache->used[slot]) hit = 1;
    else { cache->used[slot] = 1; snprintf(cache->keys[slot], 32, "%s", user); }
    snprintf(cache->vals[slot], 32, "%lld", id);
    pthread_mutex_unlock(&cache->mu);
    cJSON_Delete(j);

    cJSON *out = cJSON_CreateObject();
    cJSON_AddBoolToObject(out, "ok", 1);
    cJSON_AddNumberToObject(out, "id", (double)id);
    cJSON_AddNumberToObject(out, "score", sum);
    cJSON_AddBoolToObject(out, "cached", hit);
    cJSON_AddStringToObject(out, "sig_prefix", expected);
    char *js = cJSON_PrintUnformatted(out);
    cJSON_Delete(out);
    size_t gzlen = gzip_buf((const uint8_t *)js, strlen(js), gz, sizeof(gz));
    free(js);
    char rhdr[256];
    int rhl = snprintf(rhdr, sizeof(rhdr),
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Encoding: gzip\r\nContent-Length: %zu\r\nConnection: keep-alive\r\n\r\n",
        gzlen);
    if (write_all(fd, rhdr, (size_t)rhl) < 0 || write_all(fd, gz, gzlen) < 0) break;
  }
  close(fd);
  return NULL;
}

typedef struct { int lfd; ApiCache *cache; } ApiSrvArg;
static void *api_accept_thread(void *arg) {
  ApiSrvArg *sa = (ApiSrvArg *)arg;
  while (1) {
    int cfd = accept(sa->lfd, NULL, NULL);
    if (cfd < 0) break;
    ApiConnArg *ca = (ApiConnArg *)malloc(sizeof(ApiConnArg));
    ca->fd = cfd; ca->cache = sa->cache;
    pthread_t th;
    pthread_create(&th, NULL, api_conn_thread, ca);
    pthread_detach(th);
  }
  return NULL;
}

typedef struct { int port, wid, reqs, errors, dropped; double *lats; } ApiClientArg;
static void *api_client_thread(void *arg) {
  ApiClientArg *ca = (ApiClientArg *)arg;
  int fd = connect_local(ca->port);
  if (fd < 0) { ca->dropped = 1; ca->errors = ca->reqs; return NULL; }
  char hdr[4096], leftover[4096];
  size_t lo = 0;
  uint8_t plain[1024];
  for (int i = 0; i < ca->reqs; i++) {
    int id = ca->wid * ca->reqs + i;
    char body[256];
    int bl = snprintf(body, sizeof(body), "{\"id\":%d,\"user\":\"u%d\",\"values\":[1.5,2.5,3.5,4.5],\"tag\":\"prod\"}", id, id % 256);
    char sig[65];
    hmac_hex_c(body, (size_t)bl, sig);
    char req[512];
    int rl = snprintf(req, sizeof(req),
        "POST /api/score HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nX-Sig: %s\r\nAccept-Encoding: gzip\r\nContent-Length: %d\r\nConnection: keep-alive\r\n\r\n%s",
        sig, bl, body);
    double t0 = now_ms();
    if (write_all(fd, req, (size_t)rl) < 0) { ca->dropped++; ca->errors += ca->reqs - i; break; }
    uint8_t *rb = NULL;
    size_t rbl = 0;
    int rc = read_http_msg(fd, hdr, sizeof(hdr), &rb, &rbl, leftover, &lo);
    ca->lats[i] = (now_ms() - t0) * 1000.0;
    if (rc != 0) { ca->dropped++; ca->errors += ca->reqs - i; free(rb); break; }
    if (!strstr(hdr, "200")) { ca->errors++; free(rb); continue; }
    size_t pl = gunzip_buf(rb, rbl, plain, sizeof(plain) - 1);
    free(rb);
    if (pl == 0) { ca->errors++; continue; }
    plain[pl] = '\0';
    cJSON *j = cJSON_ParseWithLength((const char *)plain, pl);
    if (!j || !cJSON_IsTrue(cJSON_GetObjectItem(j, "ok")) ||
        (int)cJSON_GetObjectItem(j, "id")->valuedouble != id ||
        fabs(cJSON_GetObjectItem(j, "score")->valuedouble - 12.0) > 1e-9) {
      ca->errors++;
    }
    cJSON_Delete(j);
  }
  close(fd);
  return NULL;
}

static void bench_api_service(void) {
  ApiCache *cache = (ApiCache *)calloc(1, sizeof(ApiCache));
  pthread_mutex_init(&cache->mu, NULL);
  for (int i = 0; i < 256; i++) {
    char k[32]; snprintf(k, 32, "u%d", i);
    size_t slot = (size_t)(fnv1a_str(k, strlen(k)) & 511);
    while (cache->used[slot]) slot = (slot + 1) & 511;
    cache->used[slot] = 1;
    snprintf(cache->keys[slot], 32, "%s", k);
    snprintf(cache->vals[slot], 32, "tier-%d", i % 4);
  }
  int port = 0;
  int lfd = make_listen_sock(&port);
  ApiSrvArg sa = { lfd, cache };
  pthread_t srv_th;
  pthread_create(&srv_th, NULL, api_accept_thread, &sa);

  const int workers = 64, per_worker = 320, total = workers * per_worker;
  double *all_lats = (double *)calloc((size_t)total, sizeof(double));
  pthread_t cths[64];
  ApiClientArg cargs[64];
  double t_start = now_ms();
  for (int w = 0; w < workers; w++) {
    cargs[w] = (ApiClientArg){ port, w, per_worker, 0, 0, all_lats + w * per_worker };
    pthread_create(&cths[w], NULL, api_client_thread, &cargs[w]);
  }
  int errors = 0, dropped = 0;
  for (int w = 0; w < workers; w++) { pthread_join(cths[w], NULL); errors += cargs[w].errors; dropped += cargs[w].dropped; }
  double elapsed_ms = now_ms() - t_start;
  shutdown(lfd, SHUT_RDWR);
  close(lfd);
  pthread_join(srv_th, NULL);
  print_latency_json("api_service", total, errors, dropped, elapsed_ms, all_lats, (size_t)total);
  free(all_lats);
  pthread_mutex_destroy(&cache->mu);
  free(cache);
}
int main(void) {
  bench_api_service();
  return 0;
}
