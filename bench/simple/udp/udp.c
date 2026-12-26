#define _GNU_SOURCE
#include <math.h>
#include <netinet/in.h>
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

typedef struct {
  int fd;
  int expected;
} udp_srv_ctx;

static void *udp_server_thread(void *arg) {
  udp_srv_ctx *ctx = (udp_srv_ctx *)arg;
  uint8_t buf[1024];
  struct sockaddr_in peer;
  for (int i = 0; i < ctx->expected; i++) {
    socklen_t pl = sizeof(peer);
    ssize_t r = recvfrom(ctx->fd, buf, sizeof(buf), 0, (struct sockaddr *)&peer, &pl);
    if (r <= 0) break;
    sendto(ctx->fd, buf, (size_t)r, 0, (struct sockaddr *)&peer, pl);
  }
  return NULL;
}

static void bench_udp(void) {
  int sfd = socket(AF_INET, SOCK_DGRAM, 0);
  struct sockaddr_in sa = {0};
  sa.sin_family = AF_INET;
  sa.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  sa.sin_port = 0;
  bind(sfd, (struct sockaddr *)&sa, sizeof(sa));
  socklen_t sl = sizeof(sa);
  getsockname(sfd, (struct sockaddr *)&sa, &sl);

  const int total = 5000, warmup = 50;
  udp_srv_ctx ctx = {sfd, total + warmup};
  pthread_t th;
  pthread_create(&th, NULL, udp_server_thread, &ctx);

  int cfd = socket(AF_INET, SOCK_DGRAM, 0);
  connect(cfd, (struct sockaddr *)&sa, sizeof(sa));
  char payload[64];
  for (int i = 0; i < 4; i++) memcpy(payload + i * 16, "0123456789abcdef", 16);
  char buf[1024];

  for (int i = 0; i < warmup; i++) {
    send(cfd, payload, 64, 0);
    recv(cfd, buf, sizeof(buf), 0);
  }
  int errors = 0;
  int dropped = 0;
  double *lats = (double *)malloc(sizeof(double) * (size_t)total);
  double t_start = now_ms();
  for (int i = 0; i < total; i++) {
    double t0 = now_ms();
    if (send(cfd, payload, 64, 0) < 0) {
      dropped++;
      errors++;
      lats[i] = (now_ms() - t0) * 1000.0;
      continue;
    }
    ssize_t r = recv(cfd, buf, sizeof(buf), 0);
    lats[i] = (now_ms() - t0) * 1000.0;
    if (r <= 0) {
      dropped++;
      errors++;
    } else if (r != 64) {
      errors++;
    }
  }
  double elapsed_ms = now_ms() - t_start;
  close(cfd);
  pthread_join(th, NULL);
  close(sfd);
  print_latency("udp", total, errors, dropped, elapsed_ms, lats, (size_t)total);
  free(lats);
}
int main(void) {
  bench_udp();
  return 0;
}
