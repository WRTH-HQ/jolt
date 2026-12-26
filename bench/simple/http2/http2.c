#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <math.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <nghttp2/nghttp2.h>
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
static const char *H2_PAD = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

typedef struct {
  int fd;
} h2_io;

typedef struct {
  char data[160];
  size_t len;
  size_t off;
} h2_srv_body;

static ssize_t h2_send_cb(nghttp2_session *s, const uint8_t *data, size_t len, int flags, void *ud) {
  (void)s; (void)flags;
  h2_io *io = (h2_io *)ud;
  ssize_t w = send(io->fd, data, len, MSG_NOSIGNAL);
  if (w < 0) return (errno == EAGAIN || errno == EWOULDBLOCK) ? NGHTTP2_ERR_WOULDBLOCK : NGHTTP2_ERR_CALLBACK_FAILURE;
  return w;
}

static ssize_t h2_data_read_cb(nghttp2_session *s, int32_t sid, uint8_t *buf, size_t len, uint32_t *flags, nghttp2_data_source *src, void *ud) {
  (void)s; (void)sid; (void)ud;
  h2_srv_body *b = (h2_srv_body *)src->ptr;
  size_t rem = b->len - b->off;
  size_t n = rem < len ? rem : len;
  memcpy(buf, b->data + b->off, n);
  b->off += n;
  if (b->off >= b->len) *flags |= NGHTTP2_DATA_FLAG_EOF;
  return (ssize_t)n;
}

static int h2_srv_on_stream_close(nghttp2_session *s, int32_t sid, uint32_t ec, void *ud) {
  (void)ec; (void)ud;
  h2_srv_body *b = (h2_srv_body *)nghttp2_session_get_stream_user_data(s, sid);
  if (b) free(b);
  return 0;
}

static int h2_srv_on_header(nghttp2_session *s, const nghttp2_frame *frame, const uint8_t *name, size_t namelen, const uint8_t *value, size_t valuelen, uint8_t flags, void *ud) {
  (void)flags; (void)ud;
  if (frame->hd.type == NGHTTP2_HEADERS && frame->headers.cat == NGHTTP2_HCAT_REQUEST && namelen == 5 && memcmp(name, ":path", 5) == 0) {
    h2_srv_body *b = (h2_srv_body *)calloc(1, sizeof(h2_srv_body));
    int id = 0;
    const char *q = memchr(value, '=', valuelen);
    if (q) id = atoi(q + 1);
    b->len = (size_t)snprintf(b->data, sizeof(b->data), "item:%d:%s", id, H2_PAD);
    nghttp2_session_set_stream_user_data(s, frame->hd.stream_id, b);
  }
  return 0;
}

static int h2_srv_on_frame_recv(nghttp2_session *s, const nghttp2_frame *frame, void *ud) {
  (void)ud;
  if ((frame->hd.type == NGHTTP2_HEADERS || frame->hd.type == NGHTTP2_DATA) && (frame->hd.flags & NGHTTP2_FLAG_END_STREAM)) {
    h2_srv_body *b = (h2_srv_body *)nghttp2_session_get_stream_user_data(s, frame->hd.stream_id);
    if (!b) {
      b = (h2_srv_body *)calloc(1, sizeof(h2_srv_body));
      b->len = (size_t)snprintf(b->data, sizeof(b->data), "item:0:%s", H2_PAD);
      nghttp2_session_set_stream_user_data(s, frame->hd.stream_id, b);
    }
    nghttp2_nv hdrs[] = {
        {(uint8_t *)":status", (uint8_t *)"200", 7, 3, NGHTTP2_NV_FLAG_NONE},
        {(uint8_t *)"content-type", (uint8_t *)"text/plain", 12, 10, NGHTTP2_NV_FLAG_NONE},
    };
    nghttp2_data_provider dp;
    dp.source.ptr = b;
    dp.read_callback = h2_data_read_cb;
    nghttp2_submit_response(s, frame->hd.stream_id, hdrs, 2, &dp);
  }
  return 0;
}

static void *h2_server_thread(void *arg) {
  int lfd = *(int *)arg;
  int cfd = accept(lfd, NULL, NULL);
  if (cfd < 0) return NULL;
  int one = 1;
  setsockopt(cfd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
  h2_io io = {cfd};
  nghttp2_session_callbacks *cbs;
  nghttp2_session_callbacks_new(&cbs);
  nghttp2_session_callbacks_set_send_callback(cbs, h2_send_cb);
  nghttp2_session_callbacks_set_on_header_callback(cbs, h2_srv_on_header);
  nghttp2_session_callbacks_set_on_frame_recv_callback(cbs, h2_srv_on_frame_recv);
  nghttp2_session_callbacks_set_on_stream_close_callback(cbs, h2_srv_on_stream_close);
  nghttp2_session *sess;
  nghttp2_session_server_new(&sess, cbs, &io);
  nghttp2_session_callbacks_del(cbs);
  nghttp2_settings_entry iv[1] = {{NGHTTP2_SETTINGS_MAX_CONCURRENT_STREAMS, 128}};
  nghttp2_submit_settings(sess, NGHTTP2_FLAG_NONE, iv, 1);
  nghttp2_session_send(sess);
  uint8_t buf[16384];
  while (1) {
    ssize_t r = recv(cfd, buf, sizeof(buf), 0);
    if (r <= 0) break;
    if (nghttp2_session_mem_recv(sess, buf, (size_t)r) < 0) break;
    if (nghttp2_session_send(sess) != 0) break;
  }
  nghttp2_session_del(sess);
  close(cfd);
  return NULL;
}

typedef struct {
  int fd;
  int pending;
  int batch_errors;
} h2_cli_ctx;

typedef struct {
  int status;
  size_t body_len;
  char prefix[6];
} h2_cli_stream;

static int h2_cli_on_header(nghttp2_session *s, const nghttp2_frame *f, const uint8_t *n, size_t nl, const uint8_t *v, size_t vl, uint8_t fl, void *ud) {
  (void)fl; (void)ud;
  if (f->hd.type == NGHTTP2_HEADERS && f->headers.cat == NGHTTP2_HCAT_RESPONSE && nl == 7 && memcmp(n, ":status", 7) == 0) {
    h2_cli_stream *st = (h2_cli_stream *)nghttp2_session_get_stream_user_data(s, f->hd.stream_id);
    if (st && vl == 3) st->status = atoi((const char *)v);
  }
  return 0;
}

static int h2_cli_on_data(nghttp2_session *s, uint8_t fl, int32_t sid, const uint8_t *data, size_t len, void *ud) {
  (void)fl; (void)ud;
  h2_cli_stream *st = (h2_cli_stream *)nghttp2_session_get_stream_user_data(s, sid);
  if (st) {
    if (st->body_len == 0 && len >= 5) memcpy(st->prefix, data, 5);
    st->body_len += len;
  }
  return 0;
}

static int h2_cli_on_close(nghttp2_session *s, int32_t sid, uint32_t ec, void *ud) {
  (void)ec;
  h2_cli_ctx *c = (h2_cli_ctx *)ud;
  h2_cli_stream *st = (h2_cli_stream *)nghttp2_session_get_stream_user_data(s, sid);
  if (st) {
    if (st->status != 200 || memcmp(st->prefix, "item:", 5) != 0) c->batch_errors++;
    free(st);
  }
  c->pending--;
  return 0;
}

static void bench_http2_clean(int batches, int concurrency) {
  uint16_t port = 0;
  int lfd = listen_loopback(&port);
  pthread_t th;
  pthread_create(&th, NULL, h2_server_thread, &lfd);

  int fd = connect_loopback(port);
  h2_cli_ctx ctx = {fd, 0, 0};
  nghttp2_session_callbacks *cbs;
  nghttp2_session_callbacks_new(&cbs);
  nghttp2_session_callbacks_set_send_callback(cbs, h2_send_cb);
  nghttp2_session_callbacks_set_on_header_callback(cbs, h2_cli_on_header);
  nghttp2_session_callbacks_set_on_data_chunk_recv_callback(cbs, h2_cli_on_data);
  nghttp2_session_callbacks_set_on_stream_close_callback(cbs, h2_cli_on_close);
  nghttp2_session *sess;
  nghttp2_session_client_new(&sess, cbs, &ctx);
  nghttp2_session_callbacks_del(cbs);
  nghttp2_submit_settings(sess, NGHTTP2_FLAG_NONE, NULL, 0);
  nghttp2_session_send(sess);

  uint8_t rbuf[16384];
  int total = batches * concurrency;
  double *lats = (double *)malloc(sizeof(double) * (size_t)total);
  int errors = 0;
  int dropped = (fd < 0) ? 1 : 0;
  double t_start = 0.0;

  for (int b = -1; b < batches; b++) {
    if (b == 0) t_start = now_ms();
    double t0 = now_ms();
    ctx.pending = concurrency;
    ctx.batch_errors = 0;
    for (int c = 0; c < concurrency; c++) {
      char path[64];
      int plen = snprintf(path, sizeof(path), "/item?i=%d", (b < 0 ? 0 : b) * concurrency + c);
      nghttp2_nv hdrs[] = {
          {(uint8_t *)":method", (uint8_t *)"GET", 7, 3, NGHTTP2_NV_FLAG_NONE},
          {(uint8_t *)":scheme", (uint8_t *)"http", 7, 4, NGHTTP2_NV_FLAG_NONE},
          {(uint8_t *)":authority", (uint8_t *)"127.0.0.1", 10, 9, NGHTTP2_NV_FLAG_NONE},
          {(uint8_t *)":path", (uint8_t *)path, 5, (size_t)plen, NGHTTP2_NV_FLAG_NONE},
      };
      h2_cli_stream *st = (h2_cli_stream *)calloc(1, sizeof(h2_cli_stream));
      nghttp2_submit_request(sess, NULL, hdrs, 4, NULL, st);
    }
    nghttp2_session_send(sess);
    while (ctx.pending > 0) {
      ssize_t r = recv(fd, rbuf, sizeof(rbuf), 0);
      if (r <= 0) {
        if (b >= 0) dropped++;
        ctx.batch_errors += ctx.pending;
        break;
      }
      nghttp2_session_mem_recv(sess, rbuf, (size_t)r);
      nghttp2_session_send(sess);
    }
    double dt_us = (now_ms() - t0) * 1000.0;
    if (b >= 0) {
      errors += ctx.batch_errors;
      for (int c = 0; c < concurrency; c++) lats[b * concurrency + c] = dt_us;
    }
  }
  double elapsed_ms = now_ms() - t_start;
  nghttp2_session_del(sess);
  if (fd >= 0) close(fd);
  pthread_join(th, NULL);
  close(lfd);
  print_latency("http2", total, errors, dropped, elapsed_ms, lats, (size_t)total);
  free(lats);
}
int main(void) {
  bench_http2_clean(250, 8);
  return 0;
}
