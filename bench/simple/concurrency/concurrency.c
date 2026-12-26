#define _GNU_SOURCE
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <time.h>
#include <unistd.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

typedef struct {
  int64_t buf[64];
  size_t head, tail, count;
  pthread_mutex_t mu;
  pthread_cond_t not_full;
  pthread_cond_t not_empty;
} c_chan_t;

typedef struct { c_chan_t *ch; int64_t start; } c_prod_arg_t;

static void *c_chan_producer(void *arg) {
  c_prod_arg_t *a = (c_prod_arg_t *)arg;
  c_chan_t *ch = a->ch;
  for (int64_t i = 0; i < 10000; i++) {
    pthread_mutex_lock(&ch->mu);
    while (ch->count == 64) pthread_cond_wait(&ch->not_full, &ch->mu);
    ch->buf[ch->tail] = a->start + i;
    ch->tail = (ch->tail + 1) & 63;
    ch->count++;
    pthread_cond_signal(&ch->not_empty);
    pthread_mutex_unlock(&ch->mu);
  }
  return NULL;
}

static void bench_concurrency(void) {
  c_chan_t ch = {0};
  pthread_mutex_init(&ch.mu, NULL);
  pthread_cond_init(&ch.not_full, NULL);
  pthread_cond_init(&ch.not_empty, NULL);
  pthread_t threads[4];
  c_prod_arg_t args[4] = {{&ch, 1}, {&ch, 10001}, {&ch, 20001}, {&ch, 30001}};

  double t0 = now_ms();
  for (int i = 0; i < 4; i++) pthread_create(&threads[i], NULL, c_chan_producer, &args[i]);
  int64_t sum = 0;
  int count = 0;
  while (count < 40000) {
    pthread_mutex_lock(&ch.mu);
    while (ch.count == 0) pthread_cond_wait(&ch.not_empty, &ch.mu);
    int64_t v = ch.buf[ch.head];
    ch.head = (ch.head + 1) & 63;
    ch.count--;
    pthread_cond_signal(&ch.not_full);
    pthread_mutex_unlock(&ch.mu);
    sum += v;
    count++;
  }
  for (int i = 0; i < 4; i++) pthread_join(threads[i], NULL);
  double elapsed_ms = now_ms() - t0;
  int errors = (count == 40000 && sum == 800020000LL) ? 0 : 1;
  printf("{\"bench\":\"concurrency\",\"ops\":40000,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f}\n",
         errors, elapsed_ms, (40000.0 * 1000.0) / elapsed_ms);
  fflush(stdout);
  pthread_mutex_destroy(&ch.mu);
  pthread_cond_destroy(&ch.not_full);
  pthread_cond_destroy(&ch.not_empty);
}
int main(void) {
  bench_concurrency();
  return 0;
}
