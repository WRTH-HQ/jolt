#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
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
static void *sse_server_thread(void *arg) {
  int lfd = *(int *)arg;
  int cfd = accept(lfd, NULL, NULL);
  if (cfd < 0) return NULL;
  char req[1024];
  recv(cfd, req, sizeof(req), 0);
  const char *hdr = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nTransfer-Encoding: chunked\r\n\r\n";
  write_all(cfd, hdr, strlen(hdr));
  char ev[256], chunk[320];
  for (int i = 0; i < 2000; i++) {
    int elen = snprintf(ev, sizeof(ev), "id: %d\nevent: tick\ndata: {\"seq\":%d,\"msg\":\"jolt-sse-benchmark-payload-0123456789\"}\n\n", i, i);
    int clen = snprintf(chunk, sizeof(chunk), "%x\r\n%s\r\n", elen, ev);
    if (write_all(cfd, chunk, (size_t)clen) < 0) break;
  }
  write_all(cfd, "0\r\n\r\n", 5);
  close(cfd);
  return NULL;
}

static void bench_sse(void) {
  uint16_t port = 0;
  int lfd = listen_loopback(&port);
  pthread_t th;
  pthread_create(&th, NULL, sse_server_thread, &lfd);

  double t_start = now_ms();
  int fd = connect_loopback(port);
  int dropped = (fd < 0) ? 1 : 0;
  size_t cap = 512 * 1024, len = 0;
  char *buf = (char *)malloc(cap);
  if (fd >= 0) {
    const char *req = "GET /sse HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
    if (write_all(fd, req, strlen(req)) < 0) {
      dropped++;
    } else {
      while (1) {
        if (len + 16384 > cap) { cap *= 2; buf = (char *)realloc(buf, cap); }
        ssize_t r = recv(fd, buf + len, cap - len - 1, 0);
        if (r < 0) { dropped++; break; }
        if (r == 0) break;
        len += (size_t)r;
      }
    }
    close(fd);
  }
  buf[len] = '\0';
  pthread_join(th, NULL);
  close(lfd);

  int count = 0, errors = 0;
  char *p = strstr(buf, "\r\n\r\n");
  if (p) {
    p += 4;
    while ((p = strstr(p, "event: tick\ndata: ")) != NULL) {
      count++;
      p += 18;
    }
  }
  double elapsed_ms = now_ms() - t_start;
  free(buf);
  if (count != 2000) {
    if (dropped == 0) dropped++;
    errors += 2000 - count;
  }
  double ops_sec = elapsed_ms > 0 ? ((double)count * 1000.0) / elapsed_ms : 0.0;
  printf("{\"bench\":\"sse\",\"ops\":%d,\"errors\":%d,\"dropped\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"p50_us\":0,\"p95_us\":0,\"p99_us\":0}\n",
         count, errors, dropped, elapsed_ms, ops_sec);
  fflush(stdout);
}
int main(void) {
  bench_sse();
  return 0;
}
