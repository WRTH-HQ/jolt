#define _GNU_SOURCE
#include <libwebsockets.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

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
  unsigned char buf[LWS_PRE + 512];
  size_t len;
  int has_msg;
} ws_srv_pss;

static int ws_srv_cb(struct lws *wsi, enum lws_callback_reasons reason, void *user, void *in, size_t len) {
  ws_srv_pss *pss = (ws_srv_pss *)user;
  switch (reason) {
    case LWS_CALLBACK_RECEIVE:
      if (len <= 512) {
        memcpy(pss->buf + LWS_PRE, in, len);
        pss->len = len;
        pss->has_msg = 1;
        lws_callback_on_writable(wsi);
      }
      break;
    case LWS_CALLBACK_SERVER_WRITEABLE:
      if (pss->has_msg) {
        pss->has_msg = 0;
        lws_write(wsi, pss->buf + LWS_PRE, pss->len, LWS_WRITE_TEXT);
      }
      break;
    default:
      break;
  }
  return 0;
}

static struct {
  int count;
  int warmup;
  int total;
  int errors;
  int dropped;
  int done;
  double t_start;
  double t_req;
  double elapsed_ms;
  double *lats;
  unsigned char payload[LWS_PRE + 256];
} ws_cli_state;

static int ws_cli_cb(struct lws *wsi, enum lws_callback_reasons reason, void *user, void *in, size_t len) {
  (void)user; (void)in;
  switch (reason) {
    case LWS_CALLBACK_CLIENT_ESTABLISHED:
      lws_callback_on_writable(wsi);
      break;
    case LWS_CALLBACK_CLIENT_WRITEABLE:
      if (ws_cli_state.count == ws_cli_state.warmup) ws_cli_state.t_start = now_ms();
      ws_cli_state.t_req = now_ms();
      lws_write(wsi, ws_cli_state.payload + LWS_PRE, 256, LWS_WRITE_TEXT);
      break;
    case LWS_CALLBACK_CLIENT_RECEIVE: {
      double dt_us = (now_ms() - ws_cli_state.t_req) * 1000.0;
      if (ws_cli_state.count >= ws_cli_state.warmup) {
        int idx = ws_cli_state.count - ws_cli_state.warmup;
        ws_cli_state.lats[idx] = dt_us;
        if (len != 256) ws_cli_state.errors++;
      }
      ws_cli_state.count++;
      if (ws_cli_state.count >= ws_cli_state.warmup + ws_cli_state.total) {
        ws_cli_state.elapsed_ms = now_ms() - ws_cli_state.t_start;
        ws_cli_state.done = 1;
        return -1;
      }
      lws_callback_on_writable(wsi);
      break;
    }
    case LWS_CALLBACK_CLIENT_CONNECTION_ERROR:
    case LWS_CALLBACK_CLIENT_CLOSED:
      if (!ws_cli_state.done) {
        ws_cli_state.dropped++;
        int completed = ws_cli_state.count > ws_cli_state.warmup ? ws_cli_state.count - ws_cli_state.warmup : 0;
        if (completed < ws_cli_state.total) {
          ws_cli_state.errors += ws_cli_state.total - completed;
        }
        ws_cli_state.done = 1;
      }
      break;
    default:
      break;
  }
  return 0;
}

static struct lws_protocols ws_protos[] = {
    {"echo", ws_srv_cb, sizeof(ws_srv_pss), 512, 0, NULL, 0},
    {"cli", ws_cli_cb, 0, 512, 0, NULL, 0},
    {NULL, NULL, 0, 0, 0, NULL, 0},
};

static void bench_ws(void) {
  lws_set_log_level(0, NULL);
  struct lws_context_creation_info info = {0};
  info.port = 0;
  info.iface = "127.0.0.1";
  info.protocols = ws_protos;
  struct lws_context *ctx = lws_create_context(&info);
  struct lws_vhost *vh = lws_get_vhost_by_name(ctx, "default");
  int port = lws_get_vhost_listen_port(vh);

  memset(&ws_cli_state, 0, sizeof(ws_cli_state));
  ws_cli_state.warmup = 50;
  ws_cli_state.total = 2000;
  ws_cli_state.lats = (double *)calloc(2000, sizeof(double));
  for (int i = 0; i < 16; i++) memcpy(ws_cli_state.payload + LWS_PRE + i * 16, "0123456789abcdef", 16);

  struct lws_client_connect_info cc = {0};
  cc.context = ctx;
  cc.address = "127.0.0.1";
  cc.port = port;
  cc.path = "/ws";
  cc.host = "127.0.0.1";
  cc.origin = "http://127.0.0.1";
  cc.protocol = "echo";
  cc.local_protocol_name = "cli";
  lws_client_connect_via_info(&cc);

  while (!ws_cli_state.done) {
    lws_service(ctx, 10);
  }
  lws_context_destroy(ctx);
  int completed = ws_cli_state.count > ws_cli_state.warmup ? ws_cli_state.count - ws_cli_state.warmup : 0;
  if (completed > ws_cli_state.total) completed = ws_cli_state.total;
  print_latency("ws", ws_cli_state.total, ws_cli_state.errors, ws_cli_state.dropped, ws_cli_state.elapsed_ms, ws_cli_state.lats, (size_t)completed);
  free(ws_cli_state.lats);
}
int main(void) {
  bench_ws();
  return 0;
}
