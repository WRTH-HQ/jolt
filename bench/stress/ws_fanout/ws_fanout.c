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

static int ws_write_frame(int fd, const uint8_t *payload, size_t len, int masked) {
  uint8_t hdr[14];
  size_t hl = 0;
  hdr[hl++] = 0x81;
  uint8_t mb = masked ? 0x80 : 0x00;
  if (len < 126) hdr[hl++] = (uint8_t)(mb | len);
  else { hdr[hl++] = (uint8_t)(mb | 126); hdr[hl++] = (uint8_t)(len >> 8); hdr[hl++] = (uint8_t)(len & 0xff); }
  uint8_t mask[4] = {0x12, 0x34, 0x56, 0x78};
  if (masked) { memcpy(hdr + hl, mask, 4); hl += 4; }
  if (write_all(fd, hdr, hl) < 0) return -1;
  if (!masked) return write_all(fd, payload, len) < 0 ? -1 : 0;
  uint8_t tmp[512];
  for (size_t i = 0; i < len; i++) tmp[i] = payload[i] ^ mask[i & 3];
  return write_all(fd, tmp, len) < 0 ? -1 : 0;
}

static int ws_read_frame(int fd, uint8_t *out, size_t *out_len) {
  uint8_t b[2];
  if (read_exact(fd, b, 2) < 0) return -1;
  uint8_t op = b[0] & 0x0f;
  if (op == 8) return -1;
  int masked = (b[1] & 0x80) != 0;
  size_t len = b[1] & 0x7f;
  if (len == 126) {
    uint8_t ext[2];
    if (read_exact(fd, ext, 2) < 0) return -1;
    len = ((size_t)ext[0] << 8) | ext[1];
  }
  uint8_t mask[4] = {0};
  if (masked && read_exact(fd, mask, 4) < 0) return -1;
  if (len > 0 && read_exact(fd, out, len) < 0) return -1;
  if (masked) for (size_t i = 0; i < len; i++) out[i] ^= mask[i & 3];
  *out_len = len;
  return 0;
}

static void *ws_conn_thread(void *arg) {
  int fd = *(int *)arg; free(arg);
  int one = 1;
  setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
  char hdr[1024], leftover[1024];
  size_t lo = 0;
  uint8_t *body = NULL; size_t blen = 0;
  if (read_http_msg(fd, hdr, sizeof(hdr), &body, &blen, leftover, &lo) != 0) { close(fd); return NULL; }
  free(body);
  const char *resp = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n";
  if (write_all(fd, resp, strlen(resp)) < 0) { close(fd); return NULL; }
  uint8_t buf[512];
  size_t len = 0;
  while (ws_read_frame(fd, buf, &len) == 0) {
    if (ws_write_frame(fd, buf, len, 0) != 0) break;
  }
  close(fd);
  return NULL;
}

static void *ws_accept_thread(void *arg) {
  int lfd = *(int *)arg;
  while (1) {
    int cfd = accept(lfd, NULL, NULL);
    if (cfd < 0) break;
    int *p = (int *)malloc(sizeof(int)); *p = cfd;
    pthread_t th;
    pthread_create(&th, NULL, ws_conn_thread, p);
    pthread_detach(th);
  }
  return NULL;
}

typedef struct { int fd, cid, msgs, errors, dropped; double *lats; } WsClientArg;
static void *ws_client_thread(void *arg) {
  WsClientArg *ca = (WsClientArg *)arg;
  if (ca->fd < 0) { ca->dropped = 1; ca->errors = ca->msgs; return NULL; }
  char payload[128];
  size_t plen = (size_t)snprintf(payload, sizeof(payload), "fanout-client-%d-payload-0123456789abcdef", ca->cid);
  uint8_t reply[512];
  size_t rlen = 0;
  for (int i = 0; i < ca->msgs; i++) {
    double t0 = now_ms();
    if (ws_write_frame(ca->fd, (const uint8_t *)payload, plen, 1) != 0 || ws_read_frame(ca->fd, reply, &rlen) != 0) {
      ca->dropped++;
      ca->errors += ca->msgs - i;
      break;
    }
    ca->lats[i] = (now_ms() - t0) * 1000.0;
    if (rlen != plen || memcmp(reply, payload, plen) != 0) ca->errors++;
  }
  close(ca->fd);
  return NULL;
}

static void bench_stress_ws_fanout(void) {
  const int clients = 100, msgs = 80, total = clients * msgs;
  int port = 0;
  int lfd = make_listen_sock(&port);
  pthread_t srv_th;
  pthread_create(&srv_th, NULL, ws_accept_thread, &lfd);

  int fds[100];
  const char *hs = "GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";
  for (int c = 0; c < clients; c++) {
    int fd = connect_local(port);
    if (fd >= 0) {
      write_all(fd, hs, strlen(hs));
      char hdr[512], lo[512]; size_t lol = 0; uint8_t *b = NULL; size_t bl = 0;
      if (read_http_msg(fd, hdr, sizeof(hdr), &b, &bl, lo, &lol) != 0) { close(fd); fd = -1; }
      free(b);
    }
    fds[c] = fd;
  }

  double *all_lats = (double *)calloc((size_t)total, sizeof(double));
  pthread_t cths[100];
  WsClientArg cargs[100];
  double t_start = now_ms();
  for (int c = 0; c < clients; c++) {
    cargs[c] = (WsClientArg){ fds[c], c, msgs, 0, 0, all_lats + c * msgs };
    pthread_create(&cths[c], NULL, ws_client_thread, &cargs[c]);
  }
  int errors = 0, dropped = 0;
  for (int c = 0; c < clients; c++) { pthread_join(cths[c], NULL); errors += cargs[c].errors; dropped += cargs[c].dropped; }
  double elapsed_ms = now_ms() - t_start;
  shutdown(lfd, SHUT_RDWR);
  close(lfd);
  pthread_join(srv_th, NULL);
  print_latency_json("stress_ws_fanout", total, errors, dropped, elapsed_ms, all_lats, (size_t)total);
  free(all_lats);
}
int main(void) {
  bench_stress_ws_fanout();
  return 0;
}
