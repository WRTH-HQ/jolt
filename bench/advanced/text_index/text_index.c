#define _GNU_SOURCE
#define PCRE2_CODE_UNIT_WIDTH 8
#include <ctype.h>
#include <pcre2.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static uint64_t fnv1a_str(const char *s, size_t len) {
  uint64_t h = 14695981039346656037ULL;
  for (size_t i = 0; i < len; i++) {
    h ^= (unsigned char)s[i];
    h *= 1099511628211ULL;
  }
  return h;
}

typedef struct {
  char *key;
  int *docs;
  int len, cap;
  int last_doc;
} PostEntry;

static int intersect_sorted_c(const int *a, int al, const int *b, int bl) {
  int i = 0, j = 0, cnt = 0;
  while (i < al && j < bl) {
    if (a[i] == b[j]) { cnt++; i++; j++; }
    else if (a[i] < b[j]) i++;
    else j++;
  }
  return cnt;
}

static void bench_text_index(void) {
  static const char *base_words[64] = {
    "server", "client", "socket", "latency", "cache", "index", "query", "thread",
    "memory", "buffer", "packet", "stream", "router", "worker", "parser", "engine",
    "metric", "vector", "matrix", "kernel", "signal", "handle", "future", "status",
    "header", "cookie", "crypto", "digest", "cipher", "schema", "record", "bucket",
    "region", "deploy", "commit", "branch", "module", "import", "export", "object",
    "string", "number", "filter", "sorted", "merged", "hashed", "packed", "framed",
    "secure", "verify", "decode", "encode", "listen", "accept", "closed", "active",
    "queued", "failed", "passed", "result", "option", "target", "source", "output",
  };
  char vocab[256][32];
  for (int i = 0; i < 256; i++) {
    if (i / 64 == 0) snprintf(vocab[i], 32, "%s", base_words[i % 64]);
    else snprintf(vocab[i], 32, "%s%d", base_words[i % 64], i / 64);
  }
  const int num_docs = 40000;
  char **docs = (char **)malloc(sizeof(char *) * (size_t)num_docs);
  uint32_t x = 1337;
  for (int d = 0; d < num_docs; d++) {
    char buf[512];
    size_t off = 0;
    for (int k = 0; k < 28; k++) {
      x = x * 1664525u + 1013904223u;
      const char *w = vocab[(x >> 8) % 256];
      if (k > 0) buf[off++] = ' ';
      int up = (x % 5u == 0);
      for (size_t c = 0; w[c]; c++) buf[off++] = up ? (char)toupper((unsigned char)w[c]) : w[c];
    }
    if (d % 17 == 0) off += (size_t)snprintf(buf + off, sizeof(buf) - off, " err_code=E%d", 100 + (d % 900));
    else off += (size_t)snprintf(buf + off, sizeof(buf) - off, " ok_status=200");
    buf[off] = '\0';
    docs[d] = strdup(buf);
  }

  double t0 = now_ms();
  int errnum = 0; PCRE2_SIZE erroff = 0;
  pcre2_code *re = pcre2_compile((PCRE2_SPTR)"err_code=e([0-9]+)", PCRE2_ZERO_TERMINATED, 0, &errnum, &erroff, NULL);
  pcre2_jit_compile(re, PCRE2_JIT_COMPLETE);
  pcre2_match_data *md = pcre2_match_data_create_from_pattern(re, NULL);

  const size_t tcap = 4096;
  PostEntry *tab = (PostEntry *)calloc(tcap, sizeof(PostEntry));
  int regex_hits = 0, total_postings = 0;
  char low[512];
  for (int d = 0; d < num_docs; d++) {
    size_t dl = strlen(docs[d]);
    for (size_t i = 0; i < dl; i++) low[i] = (char)tolower((unsigned char)docs[d][i]);
    low[dl] = '\0';
    if (pcre2_match(re, (PCRE2_SPTR)low, dl, 0, 0, md, NULL) >= 0) regex_hits++;
    size_t pos = 0;
    while (pos < dl) {
      while (pos < dl && low[pos] == ' ') pos++;
      size_t start = pos;
      while (pos < dl && low[pos] != ' ') pos++;
      size_t tl = pos - start;
      if (tl == 0) continue;
      char saved = low[pos];
      low[pos] = '\0';
      size_t slot = (size_t)(fnv1a_str(low + start, tl) & (tcap - 1));
      while (tab[slot].key && strcmp(tab[slot].key, low + start) != 0) slot = (slot + 1) & (tcap - 1);
      if (!tab[slot].key) {
        tab[slot].key = strdup(low + start);
        tab[slot].cap = 16;
        tab[slot].docs = (int *)malloc(sizeof(int) * 16);
        tab[slot].len = 0;
        tab[slot].last_doc = -1;
      }
      if (tab[slot].last_doc != d) {
        tab[slot].last_doc = d;
        if (tab[slot].len >= tab[slot].cap) {
          tab[slot].cap *= 2;
          tab[slot].docs = (int *)realloc(tab[slot].docs, sizeof(int) * (size_t)tab[slot].cap);
        }
        tab[slot].docs[tab[slot].len++] = d;
        total_postings++;
      }
      low[pos] = saved;
    }
  }
  int query_hit_sum = 0;
  for (int q = 0; q < 2000; q++) {
    const char *w1 = vocab[q % 64];
    const char *w2 = vocab[(q * 7 + 3) % 64];
    size_t s1 = (size_t)(fnv1a_str(w1, strlen(w1)) & (tcap - 1));
    while (tab[s1].key && strcmp(tab[s1].key, w1) != 0) s1 = (s1 + 1) & (tcap - 1);
    size_t s2 = (size_t)(fnv1a_str(w2, strlen(w2)) & (tcap - 1));
    while (tab[s2].key && strcmp(tab[s2].key, w2) != 0) s2 = (s2 + 1) & (tcap - 1);
    if (tab[s1].key && tab[s2].key) {
      query_hit_sum += intersect_sorted_c(tab[s1].docs, tab[s1].len, tab[s2].docs, tab[s2].len);
    }
  }
  double elapsed_ms = now_ms() - t0;
  int expected_regex = (num_docs - 1) / 17 + 1;
  int errors = (regex_hits == expected_regex && total_postings > 1000000 && query_hit_sum > 0) ? 0 : 1;
  printf("{\"bench\":\"text_index\",\"ops\":%d,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"postings\":%d,\"regex_hits\":%d,\"query_hits\":%d}\n",
         num_docs, errors, elapsed_ms, (double)num_docs * 1000.0 / elapsed_ms, total_postings, regex_hits, query_hit_sum);
  fflush(stdout);
  for (size_t i = 0; i < tcap; i++) { free(tab[i].key); free(tab[i].docs); }
  free(tab);
  pcre2_match_data_free(md);
  pcre2_code_free(re);
  for (int d = 0; d < num_docs; d++) free(docs[d]);
  free(docs);
}
int main(void) {
  bench_text_index();
  return 0;
}
