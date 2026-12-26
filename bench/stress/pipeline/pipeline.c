#define _GNU_SOURCE
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

typedef struct {
  pthread_mutex_t mu;
  pthread_cond_t not_empty, not_full;
  uint64_t *buf;
  size_t head, len, cap;
  int closed;
} U64Chan;

static void chan_init(U64Chan *c, size_t cap) {
  pthread_mutex_init(&c->mu, NULL);
  pthread_cond_init(&c->not_empty, NULL);
  pthread_cond_init(&c->not_full, NULL);
  c->buf = (uint64_t *)malloc(sizeof(uint64_t) * cap);
  c->head = c->len = 0; c->cap = cap; c->closed = 0;
}

static void chan_send(U64Chan *c, uint64_t v) {
  pthread_mutex_lock(&c->mu);
  while (c->len == c->cap) pthread_cond_wait(&c->not_full, &c->mu);
  c->buf[(c->head + c->len) % c->cap] = v;
  c->len++;
  pthread_cond_signal(&c->not_empty);
  pthread_mutex_unlock(&c->mu);
}

static int chan_recv(U64Chan *c, uint64_t *out) {
  pthread_mutex_lock(&c->mu);
  while (c->len == 0 && !c->closed) pthread_cond_wait(&c->not_empty, &c->mu);
  if (c->len == 0) { pthread_mutex_unlock(&c->mu); return 0; }
  *out = c->buf[c->head];
  c->head = (c->head + 1) % c->cap;
  c->len--;
  pthread_cond_signal(&c->not_full);
  pthread_mutex_unlock(&c->mu);
  return 1;
}

static void chan_close(U64Chan *c) {
  pthread_mutex_lock(&c->mu);
  c->closed = 1;
  pthread_cond_broadcast(&c->not_empty);
  pthread_mutex_unlock(&c->mu);
}

static void chan_destroy(U64Chan *c) {
  free(c->buf);
  pthread_cond_destroy(&c->not_empty);
  pthread_cond_destroy(&c->not_full);
  pthread_mutex_destroy(&c->mu);
}

typedef struct { U64Chan *ch; uint64_t start, count; } ProdArg;
static void *pipe_prod_th(void *arg) {
  ProdArg *a = (ProdArg *)arg;
  for (uint64_t i = 0; i < a->count; i++) chan_send(a->ch, a->start + i);
  return NULL;
}

typedef struct { U64Chan *in, *out; } StageArg;
static void *pipe_work_th(void *arg) {
  StageArg *a = (StageArg *)arg;
  uint64_t v;
  while (chan_recv(a->in, &v)) chan_send(a->out, (v * 3 + 7) ^ (v >> 2));
  return NULL;
}

static void *pipe_agg_th(void *arg) {
  StageArg *a = (StageArg *)arg;
  uint64_t v, acc = 0; int cnt = 0;
  while (chan_recv(a->in, &v)) {
    acc += v;
    if (++cnt == 10) { chan_send(a->out, acc); acc = 0; cnt = 0; }
  }
  if (cnt > 0) chan_send(a->out, acc);
  return NULL;
}

typedef struct { pthread_t *ths; int n; U64Chan *to_close; } JoinArg;
static void *join_closer_th(void *arg) {
  JoinArg *a = (JoinArg *)arg;
  for (int i = 0; i < a->n; i++) pthread_join(a->ths[i], NULL);
  chan_close(a->to_close);
  return NULL;
}

static void bench_stress_pipeline(void) {
  const int n_prod = 16;
  const uint64_t per_prod = 10000;
  const int total_msgs = n_prod * (int)per_prod;
  const uint64_t expected_sum = 38638828736ULL;
  U64Chan ch1, ch2, ch3;
  chan_init(&ch1, 64); chan_init(&ch2, 64); chan_init(&ch3, 32);

  double t0 = now_ms();
  pthread_t pths[16], wths[8], aths[4], j1, j2, j3;
  ProdArg pargs[16];
  for (int p = 0; p < n_prod; p++) {
    pargs[p] = (ProdArg){ &ch1, (uint64_t)p * per_prod + 1, per_prod };
    pthread_create(&pths[p], NULL, pipe_prod_th, &pargs[p]);
  }
  StageArg warg = { &ch1, &ch2 }, aarg = { &ch2, &ch3 };
  for (int w = 0; w < 8; w++) pthread_create(&wths[w], NULL, pipe_work_th, &warg);
  for (int a = 0; a < 4; a++) pthread_create(&aths[a], NULL, pipe_agg_th, &aarg);
  JoinArg ja1 = { pths, 16, &ch1 }, ja2 = { wths, 8, &ch2 }, ja3 = { aths, 4, &ch3 };
  pthread_create(&j1, NULL, join_closer_th, &ja1);
  pthread_create(&j2, NULL, join_closer_th, &ja2);
  pthread_create(&j3, NULL, join_closer_th, &ja3);

  uint64_t total_sum = 0, b = 0;
  int batches = 0;
  while (chan_recv(&ch3, &b)) { total_sum += b; batches++; }
  pthread_join(j1, NULL); pthread_join(j2, NULL); pthread_join(j3, NULL);
  double elapsed_ms = now_ms() - t0;
  int errors = (total_sum == expected_sum && batches >= 16000) ? 0 : 1;
  printf("{\"bench\":\"stress_pipeline\",\"ops\":%d,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"batches\":%d,\"sum\":%llu}\n",
         total_msgs, errors, elapsed_ms, (double)total_msgs * 1000.0 / elapsed_ms, batches, (unsigned long long)total_sum);
  fflush(stdout);
  chan_destroy(&ch1); chan_destroy(&ch2); chan_destroy(&ch3);
}
int main(void) {
  bench_stress_pipeline();
  return 0;
}
