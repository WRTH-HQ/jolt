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

static ssize_t read_exact(int fd, void *buf, size_t len) {
  uint8_t *p = (uint8_t *)buf;
  size_t got = 0;
  while (got < len) {
    ssize_t n = recv(fd, p + got, len - got, 0);
    if (n <= 0) {
      if (n < 0 && errno == EINTR) continue;
      return -1;
    }
    got += (size_t)n;
  }
  return (ssize_t)got;
}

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

typedef struct { int port, wid, reqs, errors, dropped; double *lats; } ApiClientArg;

static char *g_p64, *g_p1k, *g_p4k, *g_p16k;

static void *storm_conn_thread(void *arg) {
  int fd = *(int *)arg; free(arg);
  int one = 1;
  setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
  char hdr[2048], leftover[2048];
  size_t lo = 0;
  while (1) {
    uint8_t *body = NULL; size_t blen = 0;
    if (read_http_msg(fd, hdr, sizeof(hdr), &body, &blen, leftover, &lo) != 0) break;
    free(body);
    const char *pay = g_p64; size_t plen = 64;
    if (strstr(hdr, "size=16384")) { pay = g_p16k; plen = 16384; }
    else if (strstr(hdr, "size=4096")) { pay = g_p4k; plen = 4096; }
    else if (strstr(hdr, "size=1024")) { pay = g_p1k; plen = 1024; }
    char rhdr[160];
    int rhl = snprintf(rhdr, sizeof(rhdr), "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: %zu\r\nConnection: keep-alive\r\n\r\n", plen);
    if (write_all(fd, rhdr, (size_t)rhl) < 0 || write_all(fd, pay, plen) < 0) break;
  }
  close(fd);
  return NULL;
}

static void *storm_accept_thread(void *arg) {
  int lfd = *(int *)arg;
  while (1) {
    int cfd = accept(lfd, NULL, NULL);
    if (cfd < 0) break;
    int *p = (int *)malloc(sizeof(int)); *p = cfd;
    pthread_t th;
    pthread_create(&th, NULL, storm_conn_thread, p);
    pthread_detach(th);
  }
  return NULL;
}

static void *storm_client_thread(void *arg) {
  ApiClientArg *ca = (ApiClientArg *)arg;
  static const int sizes[4] = {64, 1024, 4096, 16384};
  int fd = connect_local(ca->port);
  if (fd < 0) { ca->dropped = 1; ca->errors = ca->reqs; return NULL; }
  char hdr[2048], leftover[2048];
  size_t lo = 0;
  for (int i = 0; i < ca->reqs; i++) {
    int sz = sizes[(ca->wid + i) % 4];
    char req[160];
    int rl = snprintf(req, sizeof(req), "GET /payload?size=%d&i=%d HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: keep-alive\r\n\r\n", sz, i);
    double t0 = now_ms();
    if (write_all(fd, req, (size_t)rl) < 0) { ca->dropped++; ca->errors += ca->reqs - i; break; }
    uint8_t *rb = NULL; size_t rbl = 0;
    int rc = read_http_msg(fd, hdr, sizeof(hdr), &rb, &rbl, leftover, &lo);
    ca->lats[i] = (now_ms() - t0) * 1000.0;
    if (rc != 0) { ca->dropped++; ca->errors += ca->reqs - i; free(rb); break; }
    if (!strstr(hdr, "200") || (int)rbl != sz) ca->errors++;
    free(rb);
  }
  close(fd);
  return NULL;
}

static void bench_stress_http_storm(void) {
  g_p64 = (char *)malloc(64); memset(g_p64, 'a', 64);
  g_p1k = (char *)malloc(1024); memset(g_p1k, 'b', 1024);
  g_p4k = (char *)malloc(4096); memset(g_p4k, 'c', 4096);
  g_p16k = (char *)malloc(16384); memset(g_p16k, 'd', 16384);
  int port = 0;
  int lfd = make_listen_sock(&port);
  pthread_t srv_th;
  pthread_create(&srv_th, NULL, storm_accept_thread, &lfd);

  const int clients = 128, per_client = 100, total = clients * per_client;
  double *all_lats = (double *)calloc((size_t)total, sizeof(double));
  pthread_t cths[128];
  ApiClientArg cargs[128];
  double t_start = now_ms();
  for (int c = 0; c < clients; c++) {
    cargs[c] = (ApiClientArg){ port, c, per_client, 0, 0, all_lats + c * per_client };
    pthread_create(&cths[c], NULL, storm_client_thread, &cargs[c]);
  }
  int errors = 0, dropped = 0;
  for (int c = 0; c < clients; c++) { pthread_join(cths[c], NULL); errors += cargs[c].errors; dropped += cargs[c].dropped; }
  double elapsed_ms = now_ms() - t_start;
  shutdown(lfd, SHUT_RDWR);
  close(lfd);
  pthread_join(srv_th, NULL);
  print_latency_json("stress_http_storm", total, errors, dropped, elapsed_ms, all_lats, (size_t)total);
  free(all_lats); free(g_p64); free(g_p1k); free(g_p4k); free(g_p16k);
}
int main(void) {
  bench_stress_http_storm();
  return 0;
}
