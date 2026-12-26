#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <math.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static int cmp_double(const void *a, const void *b) {
  double da = *(const double *)a;
  double db = *(const double *)b;
  return (da > db) - (da < db);
}

static double pct(double *sorted, size_t n, double p) {
  if (n == 0) return 0.0;
  size_t idx = (size_t)floor((double)(n - 1) * p);
  return sorted[idx];
}

static void print_latency(const char *bench, int ops, int errors, int dropped, double elapsed_ms, double *lats, size_t n) {
  qsort(lats, n, sizeof(double), cmp_double);
  double ops_sec = elapsed_ms > 0.0 ? ((double)ops * 1000.0) / elapsed_ms : 0.0;
  printf("{\"bench\":\"%s\",\"ops\":%d,\"errors\":%d,\"dropped\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"p50_us\":%.2f,\"p95_us\":%.2f,\"p99_us\":%.2f}\n",
         bench, ops, errors, dropped, elapsed_ms, ops_sec, pct(lats, n, 0.50), pct(lats, n, 0.95), pct(lats, n, 0.99));
  fflush(stdout);
}

static int write_all(int fd, const void *buf, size_t len) {
  const uint8_t *p = (const uint8_t *)buf;
  while (len > 0) {
    ssize_t w = send(fd, p, len, MSG_NOSIGNAL);
    if (w < 0) {
      if (errno == EINTR) continue;
      return -1;
    }
    p += w;
    len -= (size_t)w;
  }
  return 0;
}

static int listen_loopback(uint16_t *out_port) {
  int fd = socket(AF_INET, SOCK_STREAM, 0);
  int one = 1;
  setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
  struct sockaddr_in sa = {0};
  sa.sin_family = AF_INET;
  sa.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  sa.sin_port = 0;
  bind(fd, (struct sockaddr *)&sa, sizeof(sa));
  listen(fd, 64);
  socklen_t sl = sizeof(sa);
  getsockname(fd, (struct sockaddr *)&sa, &sl);
  *out_port = ntohs(sa.sin_port);
  return fd;
}

static int connect_loopback(uint16_t port) {
  int fd = socket(AF_INET, SOCK_STREAM, 0);
  int one = 1;
  setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
  struct sockaddr_in sa = {0};
  sa.sin_family = AF_INET;
  sa.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  sa.sin_port = htons(port);
  if (connect(fd, (struct sockaddr *)&sa, sizeof(sa)) < 0) {
    close(fd);
    return -1;
  }
  return fd;
}
typedef struct {
  int lfd;
  volatile int stop;
} http1_srv_ctx;

static void *http1_server_thread(void *arg) {
  http1_srv_ctx *ctx = (http1_srv_ctx *)arg;
  int cfd = accept(ctx->lfd, NULL, NULL);
  if (cfd < 0) return NULL;
  int one = 1;
  setsockopt(cfd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
  char buf[8192];
  size_t len = 0;
  while (!ctx->stop) {
    ssize_t r = recv(cfd, buf + len, sizeof(buf) - 1 - len, 0);
    if (r <= 0) break;
    len += (size_t)r;
    buf[len] = '\0';
    char *end = strstr(buf, "\r\n\r\n");
    while (end) {
      size_t req_len = (size_t)(end - buf) + 4;
      int id = 0;
      char *q = strstr(buf, "i=");
      if (q && q < end) id = atoi(q + 2);
      char body[64];
      int blen = snprintf(body, sizeof(body), "{\"ok\":true,\"id\":%d}", id);
      char resp[256];
      int rlen = snprintf(resp, sizeof(resp),
                          "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: %d\r\nConnection: keep-alive\r\n\r\n%s",
                          blen, body);
      if (write_all(cfd, resp, (size_t)rlen) < 0) {
        close(cfd);
        return NULL;
      }
      memmove(buf, buf + req_len, len - req_len);
      len -= req_len;
      buf[len] = '\0';
      end = strstr(buf, "\r\n\r\n");
    }
  }
  close(cfd);
  return NULL;
}

static int http1_read_resp(int fd, char *out_body, size_t max_body) {
  char buf[4096];
  size_t len = 0;
  char *hdr_end = NULL;
  while (!hdr_end) {
    ssize_t r = recv(fd, buf + len, sizeof(buf) - 1 - len, 0);
    if (r <= 0) return -1;
    len += (size_t)r;
    buf[len] = '\0';
    hdr_end = strstr(buf, "\r\n\r\n");
  }
  int cl = 0;
  char *clp = strcasestr(buf, "content-length:");
  if (clp && clp < hdr_end) cl = atoi(clp + 15);
  size_t hlen = (size_t)(hdr_end - buf) + 4;
  size_t have = len - hlen;
  while (have < (size_t)cl) {
    ssize_t r = recv(fd, buf + len, (size_t)cl - have, 0);
    if (r <= 0) return -1;
    len += (size_t)r;
    have += (size_t)r;
  }
  size_t copy = have < max_body - 1 ? have : max_body - 1;
  memcpy(out_body, buf + hlen, copy);
  out_body[copy] = '\0';
  return strstr(buf, "200 OK") != NULL ? 200 : 500;
}

static void bench_http1(void) {
  uint16_t port = 0;
  int lfd = listen_loopback(&port);
  http1_srv_ctx ctx = {lfd, 0};
  pthread_t th;
  pthread_create(&th, NULL, http1_server_thread, &ctx);

  int fd = connect_loopback(port);
  char req[256], body[256];
  for (int i = 0; i < 100 && fd >= 0; i++) {
    int n = snprintf(req, sizeof(req), "GET /echo?i=%d HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: keep-alive\r\n\r\n", i);
    if (write_all(fd, req, (size_t)n) < 0 || http1_read_resp(fd, body, sizeof(body)) < 0) break;
  }

  const int total = 2000;
  int errors = 0;
  int dropped = (fd < 0) ? 1 : 0;
  double *lats = (double *)calloc((size_t)total, sizeof(double));
  size_t n_lats = 0;
  double t_start = now_ms();
  if (fd < 0) {
    errors = total;
  } else {
    for (int i = 0; i < total; i++) {
      double t0 = now_ms();
      int n = snprintf(req, sizeof(req), "GET /echo?i=%d HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: keep-alive\r\n\r\n", i);
      if (write_all(fd, req, (size_t)n) < 0) {
        dropped++;
        errors += total - i;
        break;
      }
      int st = http1_read_resp(fd, body, sizeof(body));
      lats[n_lats++] = (now_ms() - t0) * 1000.0;
      if (st < 0) {
        dropped++;
        errors += total - i;
        break;
      }
      if (st != 200 || strncmp(body, "{\"ok\":true", 10) != 0) errors++;
    }
  }
  double elapsed_ms = now_ms() - t_start;
  if (fd >= 0) close(fd);
  ctx.stop = 1;
  pthread_join(th, NULL);
  close(lfd);
  print_latency("http1", total, errors, dropped, elapsed_ms, lats, n_lats);
  free(lats);
}
int main(void) {
  bench_http1();
  return 0;
}
