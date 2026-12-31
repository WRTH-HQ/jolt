#include <openssl/bio.h>
#include <openssl/err.h>
#include <openssl/evp.h>
#include <openssl/pem.h>
#include <openssl/rsa.h>
#include <openssl/ssl.h>
#include <openssl/x509.h>
#include <openssl/x509v3.h>

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

static uint8_t *make_buf(size_t len, uint8_t seed) {
  uint8_t *b = (uint8_t *)malloc(len > 0 ? len : 1);
  if (!b) {
    fprintf(stderr, "oom\n");
    exit(1);
  }
  size_t tile = len < 4096 ? len : 4096;
  for (size_t i = 0; i < tile; i++) {
    b[i] = (uint8_t)((i * 31u + seed) & 0xffu);
  }
  size_t off = tile;
  while (off < len) {
    size_t n = (len - off) < tile ? (len - off) : tile;
    memcpy(b + off, b, n);
    off += n;
  }
  return b;
}

static void to_hex(const uint8_t *buf, size_t len, char *out) {
  static const char lut[] = "0123456789abcdef";
  for (size_t i = 0; i < len; i++) {
    out[i * 2] = lut[buf[i] >> 4];
    out[i * 2 + 1] = lut[buf[i] & 0x0f];
  }
  out[len * 2] = '\0';
}

typedef struct {
  int batch;
  int in_batch;
  double t_batch;
  double *samples;
  int count;
  int cap;
} LatRec;

static int cmp_double(const void *a, const void *b) {
  double da = *(const double *)a;
  double db = *(const double *)b;
  return (da > db) - (da < db);
}

static void lat_init(LatRec *r, int iters, double t0) {
  r->batch = iters > 250 ? ((iters + 199) / 200) : 1;
  r->in_batch = 0;
  r->t_batch = t0;
  r->cap = (iters / r->batch) + 4;
  r->samples = (double *)malloc((size_t)r->cap * sizeof(double));
  if (!r->samples) {
    fprintf(stderr, "oom\n");
    exit(1);
  }
  r->count = 0;
}

static inline void lat_tick(LatRec *r) {
  r->in_batch++;
  if (r->in_batch >= r->batch) {
    double now = now_ms();
    if (r->count < r->cap) {
      r->samples[r->count++] = (now - r->t_batch) * 1000.0 / (double)r->in_batch;
    }
    r->in_batch = 0;
    r->t_batch = now;
  }
}

static void lat_finish(LatRec *r) {
  if (r->in_batch > 0 && r->count < r->cap) {
    double now = now_ms();
    r->samples[r->count++] = (now - r->t_batch) * 1000.0 / (double)r->in_batch;
    r->in_batch = 0;
  }
  if (r->count > 1) {
    qsort(r->samples, (size_t)r->count, sizeof(double), cmp_double);
  }
}

static double lat_pct(const LatRec *r, double p) {
  if (r->count <= 0) return 0.0;
  int idx = (int)(p * (double)(r->count - 1));
  if (idx < 0) idx = 0;
  if (idx >= r->count) idx = r->count - 1;
  return r->samples[idx];
}

static void lat_free(LatRec *r) {
  free(r->samples);
  r->samples = NULL;
}

static void emit_digest(
    const char *name,
    double value,
    const char *unit,
    double elapsed_ms,
    int iters,
    const LatRec *lat,
    const char *digest) {
  double avg_us = iters > 0 ? elapsed_ms * 1000.0 / (double)iters : 0.0;
  if (digest && digest[0]) {
    printf(
        "{\"bench\":\"%s\",\"value\":%.2f,\"unit\":\"%s\",\"elapsed_ms\":%.2f,\"iters\":%d,"
        "\"avg_us\":%.3f,\"p50_us\":%.3f,\"p95_us\":%.3f,\"p99_us\":%.3f,\"digest\":\"%s\"}\n",
        name,
        value,
        unit,
        elapsed_ms,
        iters,
        avg_us,
        lat_pct(lat, 0.5),
        lat_pct(lat, 0.95),
        lat_pct(lat, 0.99),
        digest);
  } else {
    printf(
        "{\"bench\":\"%s\",\"value\":%.2f,\"unit\":\"%s\",\"elapsed_ms\":%.2f,\"iters\":%d,"
        "\"avg_us\":%.3f,\"p50_us\":%.3f,\"p95_us\":%.3f,\"p99_us\":%.3f}\n",
        name,
        value,
        unit,
        elapsed_ms,
        iters,
        avg_us,
        lat_pct(lat, 0.5),
        lat_pct(lat, 0.95),
        lat_pct(lat, 0.99));
  }
}

static void emit(
    const char *name,
    double value,
    const char *unit,
    double elapsed_ms,
    int iters,
    const LatRec *lat) {
  emit_digest(name, value, unit, elapsed_ms, iters, lat, NULL);
}

static void die_ssl(const char *msg) {
  fprintf(stderr, "OpenSSL error: %s\n", msg);
  ERR_print_errors_fp(stderr);
  exit(1);
}

static void make_path(char *dst, size_t dst_len, const char *dir, const char *file) {
  snprintf(dst, dst_len, "%s/%s", dir, file);
}

static SSL_CTX *make_client_ctx(const char *certs_dir) {
  char ca_path[512];
  make_path(ca_path, sizeof(ca_path), certs_dir, "ca.pem");
  SSL_CTX *ctx = SSL_CTX_new(TLS_client_method());
  if (!ctx) die_ssl("SSL_CTX_new client");
  if (!SSL_CTX_set_min_proto_version(ctx, TLS1_3_VERSION) ||
      !SSL_CTX_set_max_proto_version(ctx, TLS1_3_VERSION)) {
    die_ssl("set tls 1.3 client");
  }
  if (!SSL_CTX_set_ciphersuites(ctx, "TLS_AES_128_GCM_SHA256")) {
    die_ssl("set ciphersuites client");
  }
  if (!SSL_CTX_set1_groups_list(ctx, "X25519")) {
    die_ssl("set X25519 client");
  }
  if (!SSL_CTX_load_verify_locations(ctx, ca_path, NULL)) {
    die_ssl("load verify CA");
  }
  SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER, NULL);
  SSL_CTX_set_quiet_shutdown(ctx, 1);
  return ctx;
}

static SSL_CTX *make_server_ctx(const char *certs_dir, const char *cert_file, const char *key_file) {
  char cert_path[512], key_path[512];
  make_path(cert_path, sizeof(cert_path), certs_dir, cert_file);
  make_path(key_path, sizeof(key_path), certs_dir, key_file);
  SSL_CTX *ctx = SSL_CTX_new(TLS_server_method());
  if (!ctx) die_ssl("SSL_CTX_new server");
  if (!SSL_CTX_set_min_proto_version(ctx, TLS1_3_VERSION) ||
      !SSL_CTX_set_max_proto_version(ctx, TLS1_3_VERSION)) {
    die_ssl("set tls 1.3 server");
  }
  if (!SSL_CTX_set_ciphersuites(ctx, "TLS_AES_128_GCM_SHA256")) {
    die_ssl("set ciphersuites server");
  }
  if (!SSL_CTX_set1_groups_list(ctx, "X25519")) {
    die_ssl("set X25519 server");
  }
  if (!SSL_CTX_use_certificate_file(ctx, cert_path, SSL_FILETYPE_PEM) ||
      !SSL_CTX_use_PrivateKey_file(ctx, key_path, SSL_FILETYPE_PEM)) {
    die_ssl("load server cert/key");
  }
  // Match Jolt's 1 NewSessionTicket per connection.
  SSL_CTX_set_num_tickets(ctx, 1);
  SSL_CTX_set_quiet_shutdown(ctx, 1);
  return ctx;
}

typedef struct {
  SSL *c;
  SSL *s;
  BIO *c_io;
  BIO *s_io;
} TlsPair;

static void pair_init(TlsPair *p, SSL_CTX *c_ctx, SSL_CTX *s_ctx, SSL_SESSION *sess) {
  BIO *c_int = NULL, *s_int = NULL;
  p->c = SSL_new(c_ctx);
  p->s = SSL_new(s_ctx);
  if (!p->c || !p->s) die_ssl("SSL_new");
  if (!BIO_new_bio_pair(&c_int, 65536, &p->c_io, 65536) ||
      !BIO_new_bio_pair(&s_int, 65536, &p->s_io, 65536)) {
    die_ssl("BIO_new_bio_pair");
  }
  SSL_set_bio(p->c, c_int, c_int);
  SSL_set_bio(p->s, s_int, s_int);
  SSL_set_connect_state(p->c);
  SSL_set_accept_state(p->s);
  SSL_set_tlsext_host_name(p->c, "bench.jolt.test");
  X509_VERIFY_PARAM_set1_host(SSL_get0_param(p->c), "bench.jolt.test", 0);
  if (sess) {
    SSL_set_session(p->c, sess);
  }
}

static void pair_free(TlsPair *p) {
  SSL_shutdown(p->c);
  SSL_shutdown(p->s);
  SSL_free(p->c);
  SSL_free(p->s);
  BIO_free(p->c_io);
  BIO_free(p->s_io);
}

static void pump_bio(BIO *src, BIO *dst) {
  uint8_t tmp[32768];
  for (;;) {
    int n = BIO_read(src, tmp, (int)sizeof(tmp));
    if (n <= 0) break;
    int off = 0;
    while (off < n) {
      int w = BIO_write(dst, tmp + off, n - off);
      if (w <= 0) die_ssl("BIO_write pump");
      off += w;
    }
  }
}

static void drive_handshake(TlsPair *p) {
  for (int round = 0; round < 20; round++) {
    int cr = SSL_do_handshake(p->c);
    if (cr <= 0) {
      int err = SSL_get_error(p->c, cr);
      if (err != SSL_ERROR_WANT_READ && err != SSL_ERROR_WANT_WRITE) die_ssl("client handshake");
    }
    pump_bio(p->c_io, p->s_io);

    int sr = SSL_do_handshake(p->s);
    if (sr <= 0) {
      int err = SSL_get_error(p->s, sr);
      if (err != SSL_ERROR_WANT_READ && err != SSL_ERROR_WANT_WRITE) die_ssl("server handshake");
    }
    pump_bio(p->s_io, p->c_io);

    if (SSL_is_init_finished(p->c) && SSL_is_init_finished(p->s)) {
      break;
    }
  }
  if (!SSL_is_init_finished(p->c) || !SSL_is_init_finished(p->s)) {
    die_ssl("handshake did not finish");
  }
  // Drain server post-handshake NewSessionTicket into client just like Jolt's drive().
  pump_bio(p->s_io, p->c_io);
  uint8_t dummy[1];
  int rr = SSL_read(p->c, dummy, 1);
  if (rr <= 0) {
    int err = SSL_get_error(p->c, rr);
    if (err != SSL_ERROR_WANT_READ) die_ssl("drain post-handshake ticket");
  }
}

static SSL_SESSION *g_captured_session = NULL;
static int on_new_session(SSL *ssl, SSL_SESSION *sess) {
  (void)ssl;
  if (!g_captured_session) {
    g_captured_session = sess;
    return 1;
  }
  return 0;
}

static void bench_tls_bulk(const char *certs_dir, const char *mode) {
  SSL_CTX *c_ctx = make_client_ctx(certs_dir);
  SSL_CTX *s_ctx = make_server_ctx(certs_dir, "srv_p256.pem", "srv_p256.key");
  TlsPair p;
  pair_init(&p, c_ctx, s_ctx, NULL);
  drive_handshake(&p);

  if (strcmp(mode, "tls_send_16k") == 0) {
    const int iters = 16384;
    uint8_t *chunk = make_buf(16384, 7);
    uint8_t wire[20480];
    size_t sink = 0;

    // Warm up.
    if (SSL_write(p.c, chunk, 16384) != 16384) die_ssl("warm write");
    pump_bio(p.c_io, p.s_io);
    if (SSL_read(p.s, wire, 16384) != 16384) die_ssl("warm read");

    double t0 = now_ms();
    LatRec lat;
    lat_init(&lat, iters, t0);
    for (int i = 0; i < iters; i++) {
      int w = SSL_write(p.c, chunk, 16384);
      if (w != 16384) die_ssl("SSL_write");
      int n = BIO_read(p.c_io, wire, (int)sizeof(wire));
      if (n <= 0) die_ssl("BIO_read send");
      sink += (size_t)n;
      lat_tick(&lat);
    }
    double elapsed = now_ms() - t0;
    lat_finish(&lat);
    if (sink == 0) die_ssl("zero sink");
    double mib = (double)iters * 16384.0 / (1024.0 * 1024.0);
    emit(mode, elapsed > 0 ? mib * 1000.0 / elapsed : 0, "MiB/s", elapsed, iters, &lat);
    lat_free(&lat);
    free(chunk);
  } else if (strcmp(mode, "tls_recv_16k") == 0) {
    const int iters = 8192;
    uint8_t *chunk = make_buf(16384, 11);
    const size_t rec_stride = 16384 + 22;
    uint8_t *wire_all = (uint8_t *)malloc((size_t)iters * rec_stride);
    int *rec_lens = (int *)malloc((size_t)iters * sizeof(int));
    if (!wire_all || !rec_lens) exit(1);

    for (int i = 0; i < iters; i++) {
      if (SSL_write(p.c, chunk, 16384) != 16384) die_ssl("pre-enc write");
      int n = BIO_read(p.c_io, wire_all + (size_t)i * rec_stride, (int)rec_stride);
      if (n <= 0) die_ssl("pre-enc read");
      rec_lens[i] = n;
    }

    uint8_t dst[16384];
    size_t sink = 0;
    double t0 = now_ms();
    LatRec lat;
    lat_init(&lat, iters, t0);
    for (int i = 0; i < iters; i++) {
      int w = BIO_write(p.s_io, wire_all + (size_t)i * rec_stride, rec_lens[i]);
      if (w != rec_lens[i]) die_ssl("BIO_write recv");
      int r = SSL_read(p.s, dst, 16384);
      if (r != 16384) die_ssl("SSL_read recv");
      sink += (size_t)r;
      lat_tick(&lat);
    }
    double elapsed = now_ms() - t0;
    lat_finish(&lat);
    if (sink != (size_t)iters * 16384) die_ssl("recv size mismatch");
    double mib = (double)iters * 16384.0 / (1024.0 * 1024.0);
    emit(mode, elapsed > 0 ? mib * 1000.0 / elapsed : 0, "MiB/s", elapsed, iters, &lat);
    lat_free(&lat);
    free(wire_all);
    free(rec_lens);
    free(chunk);
  } else if (strcmp(mode, "tls_roundtrip_1m") == 0 || strcmp(mode, "tls_stream_1g") == 0) {
    const int iters = strcmp(mode, "tls_stream_1g") == 0 ? 1024 : 128;
    const size_t msg_len = 1048576;
    uint8_t *chunk = make_buf(msg_len, 13);
    uint8_t *dst = (uint8_t *)malloc(msg_len);
    size_t sink = 0;

    double t0 = now_ms();
    LatRec lat;
    lat_init(&lat, iters, t0);
    for (int i = 0; i < iters; i++) {
      size_t sent = 0, recvd = 0;
      while (recvd < msg_len) {
        if (sent < msg_len) {
          size_t to_send = msg_len - sent;
          if (to_send > 16384) to_send = 16384;
          int w = SSL_write(p.c, chunk + sent, (int)to_send);
          if (w > 0) sent += (size_t)w;
        }
        pump_bio(p.c_io, p.s_io);
        for (;;) {
          int r = SSL_read(p.s, dst + recvd, (int)(msg_len - recvd));
          if (r > 0) {
            recvd += (size_t)r;
            if (recvd >= msg_len) break;
          } else {
            break;
          }
        }
      }
      sink += recvd;
      lat_tick(&lat);
    }
    double elapsed = now_ms() - t0;
    lat_finish(&lat);
    if (sink != (size_t)iters * msg_len) die_ssl("roundtrip mismatch");
    double mib = (double)iters;
    emit(mode, elapsed > 0 ? mib * 1000.0 / elapsed : 0, "MiB/s", elapsed, iters, &lat);
    lat_free(&lat);
    free(chunk);
    free(dst);
  } else if (strcmp(mode, "tls_small_64b") == 0) {
    const int iters = 40000;
    uint8_t *chunk = make_buf(64, 19);
    uint8_t dst[64];
    size_t sink = 0;
    double t0 = now_ms();
    LatRec lat;
    lat_init(&lat, iters, t0);
    for (int i = 0; i < iters; i++) {
      if (SSL_write(p.c, chunk, 64) != 64) die_ssl("small write");
      pump_bio(p.c_io, p.s_io);
      if (SSL_read(p.s, dst, 64) != 64) die_ssl("small read");
      sink += 64;
      lat_tick(&lat);
    }
    double elapsed = now_ms() - t0;
    lat_finish(&lat);
    if (sink != (size_t)iters * 64) die_ssl("small mismatch");
    emit(mode, elapsed > 0 ? (double)iters * 1000.0 / elapsed : 0, "ops/s", elapsed, iters, &lat);
    lat_free(&lat);
    free(chunk);
  }

  pair_free(&p);
  SSL_CTX_free(c_ctx);
  SSL_CTX_free(s_ctx);
}

static void bench_tls_handshake(const char *certs_dir, const char *mode) {
  if (strcmp(mode, "hs_full_pqc_mlkem768") == 0) {
    printf("{\"bench\":\"hs_full_pqc_mlkem768\",\"skipped\":true}\n");
    return;
  }

  SSL_CTX *c_ctx = make_client_ctx(certs_dir);
  SSL_CTX *s_ctx = NULL;
  int iters = 200;

  if (strcmp(mode, "hs_full_ecdsa_p256") == 0) {
    s_ctx = make_server_ctx(certs_dir, "srv_p256.pem", "srv_p256.key");
  } else if (strcmp(mode, "hs_full_ed25519") == 0) {
    s_ctx = make_server_ctx(certs_dir, "srv_ed25519.pem", "srv_ed25519.key");
  } else if (strcmp(mode, "hs_full_rsa2048") == 0) {
    s_ctx = make_server_ctx(certs_dir, "srv_rsa2048.pem", "srv_rsa2048.key");
    iters = 100;
  } else if (strcmp(mode, "hs_resumed_psk") == 0) {
    s_ctx = make_server_ctx(certs_dir, "srv_p256.pem", "srv_p256.key");
    SSL_CTX_set_session_cache_mode(c_ctx, SSL_SESS_CACHE_CLIENT | SSL_SESS_CACHE_NO_INTERNAL_STORE);
    SSL_CTX_sess_set_new_cb(c_ctx, on_new_session);

    TlsPair init_p;
    pair_init(&init_p, c_ctx, s_ctx, NULL);
    drive_handshake(&init_p);
    pair_free(&init_p);
    if (!g_captured_session) die_ssl("failed to capture TLS 1.3 session ticket");

    iters = 500;
    double t0 = now_ms();
    LatRec lat;
    lat_init(&lat, iters, t0);
    for (int i = 0; i < iters; i++) {
      SSL_SESSION *dup = SSL_SESSION_dup(g_captured_session);
      if (!dup) die_ssl("SSL_SESSION_dup");
      TlsPair p;
      pair_init(&p, c_ctx, s_ctx, dup);
      SSL_SESSION_free(dup);
      drive_handshake(&p);
      if (!SSL_session_reused(p.c) || !SSL_session_reused(p.s)) {
        die_ssl("expected resumed PSK session");
      }
      pair_free(&p);
      lat_tick(&lat);
    }
    double elapsed = now_ms() - t0;
    lat_finish(&lat);
    emit(mode, elapsed > 0 ? (double)iters * 1000.0 / elapsed : 0, "hs/s", elapsed, iters, &lat);
    lat_free(&lat);
    SSL_SESSION_free(g_captured_session);
    g_captured_session = NULL;
    SSL_CTX_free(c_ctx);
    SSL_CTX_free(s_ctx);
    return;
  } else {
    fprintf(stderr, "unknown handshake mode: %s\n", mode);
    exit(1);
  }

  double t0 = now_ms();
  LatRec lat;
  lat_init(&lat, iters, t0);
  for (int i = 0; i < iters; i++) {
    TlsPair p;
    pair_init(&p, c_ctx, s_ctx, NULL);
    drive_handshake(&p);
    pair_free(&p);
    lat_tick(&lat);
  }
  double elapsed = now_ms() - t0;
  lat_finish(&lat);
  emit(mode, elapsed > 0 ? (double)iters * 1000.0 / elapsed : 0, "hs/s", elapsed, iters, &lat);
  lat_free(&lat);

  SSL_CTX_free(c_ctx);
  SSL_CTX_free(s_ctx);
}

static void bench_tls_memory(const char *certs_dir, int count_pairs) {
  SSL_CTX *c_ctx = make_client_ctx(certs_dir);
  SSL_CTX *s_ctx = make_server_ctx(certs_dir, "srv_p256.pem", "srv_p256.key");
  TlsPair *pairs = count_pairs > 0 ? (TlsPair *)calloc((size_t)count_pairs, sizeof(TlsPair)) : NULL;
  uint8_t *ping = make_buf(32, 3);
  uint8_t pong[32];
  size_t sink = 0;
  for (int i = 0; i < count_pairs; i++) {
    pair_init(&pairs[i], c_ctx, s_ctx, NULL);
    drive_handshake(&pairs[i]);
    if (SSL_write(pairs[i].c, ping, 32) != 32) die_ssl("mem write");
    pump_bio(pairs[i].c_io, pairs[i].s_io);
    if (SSL_read(pairs[i].s, pong, 32) != 32) die_ssl("mem read");
    sink += 32;
  }
  printf("{\"bench\":\"mem\",\"conns\":%d,\"sink\":%zu}\n", count_pairs * 2, sink);
  for (int i = 0; i < count_pairs; i++) {
    pair_free(&pairs[i]);
  }
  free(pairs);
  free(ping);
  SSL_CTX_free(c_ctx);
  SSL_CTX_free(s_ctx);
}

static void bench_hash(const char *name, int is_sha512, size_t size, int iters) {
  const EVP_MD *md = is_sha512 ? EVP_sha512() : EVP_sha256();
  uint8_t *data = make_buf(size, 23);
  uint8_t out[64];
  unsigned int out_len = 0;
  EVP_MD_CTX *ctx = EVP_MD_CTX_new();
  size_t sink = 0;
  double t0 = now_ms();
  LatRec lat;
  lat_init(&lat, iters, t0);
  for (int i = 0; i < iters; i++) {
    EVP_DigestInit_ex(ctx, md, NULL);
    EVP_DigestUpdate(ctx, data, size);
    EVP_DigestFinal_ex(ctx, out, &out_len);
    sink += out[0];
    lat_tick(&lat);
  }
  double elapsed = now_ms() - t0;
  lat_finish(&lat);
  if (sink == 999999999) printf("never\n");
  char hex[130] = {0};
  if (size >= 1073741824ULL) {
    to_hex(out, out_len, hex);
  }
  double mib = (double)iters * (double)size / (1024.0 * 1024.0);
  emit_digest(name, elapsed > 0 ? mib * 1000.0 / elapsed : 0, "MiB/s", elapsed, iters, &lat, hex);
  lat_free(&lat);
  EVP_MD_CTX_free(ctx);
  free(data);
}

static void bench_hash_stream(const char *name, int is_sha512, size_t chunk_size, int chunks) {
  const EVP_MD *md = is_sha512 ? EVP_sha512() : EVP_sha256();
  uint8_t *data = make_buf(chunk_size, 29);
  uint8_t out[64];
  unsigned int out_len = 0;
  EVP_MD_CTX *ctx = EVP_MD_CTX_new();
  double t0 = now_ms();
  LatRec lat;
  lat_init(&lat, chunks, t0);
  EVP_DigestInit_ex(ctx, md, NULL);
  for (int i = 0; i < chunks; i++) {
    EVP_DigestUpdate(ctx, data, chunk_size);
    lat_tick(&lat);
  }
  EVP_DigestFinal_ex(ctx, out, &out_len);
  double elapsed = now_ms() - t0;
  lat_finish(&lat);
  char hex[130] = {0};
  to_hex(out, out_len, hex);
  double mib = (double)chunks * (double)chunk_size / (1024.0 * 1024.0);
  emit_digest(name, elapsed > 0 ? mib * 1000.0 / elapsed : 0, "MiB/s", elapsed, chunks, &lat, hex);
  lat_free(&lat);
  EVP_MD_CTX_free(ctx);
  free(data);
}

static void bench_aead(const char *name, int kind, size_t size, int iters) {
  const EVP_CIPHER *cipher =
      kind == 0 ? EVP_aes_128_gcm() : (kind == 1 ? EVP_aes_256_gcm() : EVP_chacha20_poly1305());
  uint8_t *key = make_buf(kind == 0 ? 16 : 32, 41);
  uint8_t *nonce = make_buf(12, 43);
  uint8_t *aad = make_buf(13, 47);
  uint8_t *data = make_buf(size, 53);
  uint8_t *out = make_buf(size + 16, 0);
  uint8_t tag[16];
  EVP_CIPHER_CTX *ctx = EVP_CIPHER_CTX_new();
  size_t sink = 0;

  double t0 = now_ms();
  LatRec lat;
  lat_init(&lat, iters, t0);
  for (int i = 0; i < iters; i++) {
    int outl = 0, finl = 0;
    EVP_EncryptInit_ex(ctx, cipher, NULL, key, nonce);
    EVP_EncryptUpdate(ctx, NULL, &outl, aad, 13);
    EVP_EncryptUpdate(ctx, out, &outl, data, (int)size);
    EVP_EncryptFinal_ex(ctx, out + outl, &finl);
    EVP_CIPHER_CTX_ctrl(ctx, EVP_CTRL_AEAD_GET_TAG, 16, tag);
    sink += out[0] + tag[0];
    lat_tick(&lat);
  }
  double elapsed = now_ms() - t0;
  lat_finish(&lat);
  if (sink == 999999999) printf("never\n");
  char hex[36] = {0};
  if (size >= 1073741824ULL) {
    to_hex(tag, 16, hex);
  }
  double mib = (double)iters * (double)size / (1024.0 * 1024.0);
  emit_digest(name, elapsed > 0 ? mib * 1000.0 / elapsed : 0, "MiB/s", elapsed, iters, &lat, hex);
  lat_free(&lat);

  EVP_CIPHER_CTX_free(ctx);
  free(key);
  free(nonce);
  free(aad);
  free(data);
  free(out);
}

static EVP_PKEY *load_key(const char *certs_dir, const char *file) {
  char path[512];
  make_path(path, sizeof(path), certs_dir, file);
  FILE *f = fopen(path, "r");
  if (!f) die_ssl("fopen key");
  EVP_PKEY *k = PEM_read_PrivateKey(f, NULL, NULL, NULL);
  fclose(f);
  if (!k) die_ssl("PEM_read_PrivateKey");
  return k;
}

static void bench_asymmetric(const char *certs_dir, const char *mode) {
  uint8_t *msg = make_buf(128, 71);

  if (strcmp(mode, "x25519_dh") == 0) {
    EVP_PKEY_CTX *kctx = EVP_PKEY_CTX_new_id(EVP_PKEY_X25519, NULL);
    EVP_PKEY *k1 = NULL, *k2 = NULL;
    EVP_PKEY_keygen_init(kctx);
    EVP_PKEY_keygen(kctx, &k1);
    EVP_PKEY_keygen(kctx, &k2);
    EVP_PKEY_CTX_free(kctx);

    const int iters = 4000;
    uint8_t ss[32];
    size_t sink = 0;
    double t0 = now_ms();
    LatRec lat;
    lat_init(&lat, iters, t0);
    for (int i = 0; i < iters; i++) {
      EVP_PKEY_CTX *dctx = EVP_PKEY_CTX_new(k1, NULL);
      size_t sslen = sizeof(ss);
      EVP_PKEY_derive_init(dctx);
      EVP_PKEY_derive_set_peer(dctx, k2);
      EVP_PKEY_derive(dctx, ss, &sslen);
      EVP_PKEY_CTX_free(dctx);
      sink += ss[0];
      lat_tick(&lat);
    }
    double elapsed = now_ms() - t0;
    lat_finish(&lat);
    if (sink == 999999999) printf("never\n");
    emit(mode, elapsed > 0 ? (double)iters * 1000.0 / elapsed : 0, "ops/s", elapsed, iters, &lat);
    lat_free(&lat);
    EVP_PKEY_free(k1);
    EVP_PKEY_free(k2);
    free(msg);
    return;
  }

  if (strcmp(mode, "ed25519_sign") == 0 || strcmp(mode, "ed25519_verify") == 0) {
    EVP_PKEY *k = load_key(certs_dir, "srv_ed25519.key");
    uint8_t sig[64];
    size_t siglen = sizeof(sig);
    EVP_MD_CTX *mctx = EVP_MD_CTX_new();
    EVP_DigestSignInit(mctx, NULL, NULL, NULL, k);
    EVP_DigestSign(mctx, sig, &siglen, msg, 128);

    const int iters = 2000;
    int ok = 0;
    double t0 = now_ms();
    LatRec lat;
    lat_init(&lat, iters, t0);
    if (strcmp(mode, "ed25519_sign") == 0) {
      for (int i = 0; i < iters; i++) {
        size_t sl = sizeof(sig);
        EVP_DigestSignInit(mctx, NULL, NULL, NULL, k);
        if (EVP_DigestSign(mctx, sig, &sl, msg, 128) == 1) ok++;
        lat_tick(&lat);
      }
    } else {
      for (int i = 0; i < iters; i++) {
        EVP_DigestVerifyInit(mctx, NULL, NULL, NULL, k);
        if (EVP_DigestVerify(mctx, sig, siglen, msg, 128) == 1) ok++;
        lat_tick(&lat);
      }
    }
    double elapsed = now_ms() - t0;
    lat_finish(&lat);
    if (ok != iters) die_ssl("ed25519 mismatch");
    emit(mode, elapsed > 0 ? (double)iters * 1000.0 / elapsed : 0, "ops/s", elapsed, iters, &lat);
    lat_free(&lat);
    EVP_MD_CTX_free(mctx);
    EVP_PKEY_free(k);
    free(msg);
    return;
  }

  if (strcmp(mode, "p256_sign") == 0 || strcmp(mode, "p256_verify") == 0) {
    EVP_PKEY *k = load_key(certs_dir, "srv_p256.key");
    uint8_t sig[128];
    size_t siglen = sizeof(sig);
    EVP_MD_CTX *mctx = EVP_MD_CTX_new();
    EVP_DigestSignInit(mctx, NULL, EVP_sha256(), NULL, k);
    EVP_DigestSign(mctx, sig, &siglen, msg, 128);

    const int iters = 2000;
    int ok = 0;
    double t0 = now_ms();
    LatRec lat;
    lat_init(&lat, iters, t0);
    if (strcmp(mode, "p256_sign") == 0) {
      for (int i = 0; i < iters; i++) {
        size_t sl = sizeof(sig);
        EVP_DigestSignInit(mctx, NULL, EVP_sha256(), NULL, k);
        if (EVP_DigestSign(mctx, sig, &sl, msg, 128) == 1) ok++;
        lat_tick(&lat);
      }
    } else {
      for (int i = 0; i < iters; i++) {
        EVP_DigestVerifyInit(mctx, NULL, EVP_sha256(), NULL, k);
        if (EVP_DigestVerify(mctx, sig, siglen, msg, 128) == 1) ok++;
        lat_tick(&lat);
      }
    }
    double elapsed = now_ms() - t0;
    lat_finish(&lat);
    if (ok != iters) die_ssl("p256 mismatch");
    emit(mode, elapsed > 0 ? (double)iters * 1000.0 / elapsed : 0, "ops/s", elapsed, iters, &lat);
    lat_free(&lat);
    EVP_MD_CTX_free(mctx);
    EVP_PKEY_free(k);
    free(msg);
    return;
  }

  if (strcmp(mode, "rsa2048_sign") == 0 || strcmp(mode, "rsa2048_verify") == 0) {
    EVP_PKEY *k = load_key(certs_dir, "srv_rsa2048.key");
    uint8_t sig[256];
    size_t siglen = sizeof(sig);
    EVP_MD_CTX *mctx = EVP_MD_CTX_new();
    EVP_PKEY_CTX *pctx = NULL;
    EVP_DigestSignInit(mctx, &pctx, EVP_sha256(), NULL, k);
    EVP_PKEY_CTX_set_rsa_padding(pctx, RSA_PKCS1_PSS_PADDING);
    EVP_PKEY_CTX_set_rsa_pss_saltlen(pctx, RSA_PSS_SALTLEN_DIGEST);
    EVP_DigestSign(mctx, sig, &siglen, msg, 128);

    if (strcmp(mode, "rsa2048_sign") == 0) {
      const int iters = 200;
      int ok = 0;
      double t0 = now_ms();
      LatRec lat;
      lat_init(&lat, iters, t0);
      for (int i = 0; i < iters; i++) {
        size_t sl = sizeof(sig);
        EVP_PKEY_CTX *pc = NULL;
        EVP_DigestSignInit(mctx, &pc, EVP_sha256(), NULL, k);
        EVP_PKEY_CTX_set_rsa_padding(pc, RSA_PKCS1_PSS_PADDING);
        EVP_PKEY_CTX_set_rsa_pss_saltlen(pc, RSA_PSS_SALTLEN_DIGEST);
        if (EVP_DigestSign(mctx, sig, &sl, msg, 128) == 1) ok++;
        lat_tick(&lat);
      }
      double elapsed = now_ms() - t0;
      lat_finish(&lat);
      if (ok != iters) die_ssl("rsa2048 sign mismatch");
      emit(mode, elapsed > 0 ? (double)iters * 1000.0 / elapsed : 0, "ops/s", elapsed, iters, &lat);
      lat_free(&lat);
    } else {
      const int iters = 2000;
      int ok = 0;
      double t0 = now_ms();
      LatRec lat;
      lat_init(&lat, iters, t0);
      for (int i = 0; i < iters; i++) {
        EVP_PKEY_CTX *pc = NULL;
        EVP_DigestVerifyInit(mctx, &pc, EVP_sha256(), NULL, k);
        EVP_PKEY_CTX_set_rsa_padding(pc, RSA_PKCS1_PSS_PADDING);
        EVP_PKEY_CTX_set_rsa_pss_saltlen(pc, RSA_PSS_SALTLEN_DIGEST);
        if (EVP_DigestVerify(mctx, sig, siglen, msg, 128) == 1) ok++;
        lat_tick(&lat);
      }
      double elapsed = now_ms() - t0;
      lat_finish(&lat);
      if (ok != iters) die_ssl("rsa2048 verify mismatch");
      emit(mode, elapsed > 0 ? (double)iters * 1000.0 / elapsed : 0, "ops/s", elapsed, iters, &lat);
      lat_free(&lat);
    }
    EVP_MD_CTX_free(mctx);
    EVP_PKEY_free(k);
    free(msg);
    return;
  }

  fprintf(stderr, "unknown mode: %s\n", mode);
  exit(1);
}

int main(int argc, char **argv) {
  if (argc < 3) {
    fprintf(stderr, "usage: tls_bench_openssl <certs_dir> <bench_name>\n");
    return 2;
  }
  const char *certs_dir = argv[1];
  const char *mode = argv[2];

  if (strcmp(mode, "tls_send_16k") == 0 ||
      strcmp(mode, "tls_recv_16k") == 0 ||
      strcmp(mode, "tls_roundtrip_1m") == 0 ||
      strcmp(mode, "tls_stream_1g") == 0 ||
      strcmp(mode, "tls_small_64b") == 0) {
    bench_tls_bulk(certs_dir, mode);
    return 0;
  }
  if (strcmp(mode, "hs_full_ecdsa_p256") == 0 ||
      strcmp(mode, "hs_full_ed25519") == 0 ||
      strcmp(mode, "hs_full_rsa2048") == 0 ||
      strcmp(mode, "hs_resumed_psk") == 0 ||
      strcmp(mode, "hs_full_pqc_mlkem768") == 0) {
    bench_tls_handshake(certs_dir, mode);
    return 0;
  }
  if (strcmp(mode, "mem_base") == 0) {
    bench_tls_memory(certs_dir, 0);
    return 0;
  }
  if (strcmp(mode, "mem_1000") == 0) {
    bench_tls_memory(certs_dir, 500);
    return 0;
  }

  if (strcmp(mode, "sha256_64b") == 0) { bench_hash(mode, 0, 64, 500000); return 0; }
  if (strcmp(mode, "sha256_16k") == 0) { bench_hash(mode, 0, 16384, 8192); return 0; }
  if (strcmp(mode, "sha256_1m") == 0) { bench_hash(mode, 0, 1048576, 128); return 0; }
  if (strcmp(mode, "sha256_64m") == 0) { bench_hash(mode, 0, 67108864, 4); return 0; }
  if (strcmp(mode, "sha256_1g") == 0) { bench_hash(mode, 0, 1073741824ULL, 1); return 0; }
  if (strcmp(mode, "sha256_stream_2g") == 0) { bench_hash_stream(mode, 0, 1048576, 2048); return 0; }

  if (strcmp(mode, "sha512_64b") == 0) { bench_hash(mode, 1, 64, 500000); return 0; }
  if (strcmp(mode, "sha512_16k") == 0) { bench_hash(mode, 1, 16384, 8192); return 0; }
  if (strcmp(mode, "sha512_1m") == 0) { bench_hash(mode, 1, 1048576, 128); return 0; }
  if (strcmp(mode, "sha512_64m") == 0) { bench_hash(mode, 1, 67108864, 4); return 0; }
  if (strcmp(mode, "sha512_1g") == 0) { bench_hash(mode, 1, 1073741824ULL, 1); return 0; }
  if (strcmp(mode, "sha512_stream_2g") == 0) { bench_hash_stream(mode, 1, 1048576, 2048); return 0; }

  if (strcmp(mode, "aes128_gcm_64b") == 0) { bench_aead(mode, 0, 64, 200000); return 0; }
  if (strcmp(mode, "aes128_gcm_16k") == 0) { bench_aead(mode, 0, 16384, 8192); return 0; }
  if (strcmp(mode, "aes128_gcm_1m") == 0) { bench_aead(mode, 0, 1048576, 128); return 0; }
  if (strcmp(mode, "aes128_gcm_64m") == 0) { bench_aead(mode, 0, 67108864, 4); return 0; }
  if (strcmp(mode, "aes128_gcm_1g") == 0) { bench_aead(mode, 0, 1073741824ULL, 1); return 0; }

  if (strcmp(mode, "aes256_gcm_64b") == 0) { bench_aead(mode, 1, 64, 200000); return 0; }
  if (strcmp(mode, "aes256_gcm_16k") == 0) { bench_aead(mode, 1, 16384, 8192); return 0; }
  if (strcmp(mode, "aes256_gcm_1m") == 0) { bench_aead(mode, 1, 1048576, 128); return 0; }
  if (strcmp(mode, "aes256_gcm_64m") == 0) { bench_aead(mode, 1, 67108864, 4); return 0; }
  if (strcmp(mode, "aes256_gcm_1g") == 0) { bench_aead(mode, 1, 1073741824ULL, 1); return 0; }

  if (strcmp(mode, "chacha20_64b") == 0) { bench_aead(mode, 2, 64, 100000); return 0; }
  if (strcmp(mode, "chacha20_16k") == 0) { bench_aead(mode, 2, 16384, 2048); return 0; }
  if (strcmp(mode, "chacha20_1m") == 0) { bench_aead(mode, 2, 1048576, 32); return 0; }
  if (strcmp(mode, "chacha20_64m") == 0) { bench_aead(mode, 2, 67108864, 2); return 0; }
  if (strcmp(mode, "chacha20_1g") == 0) { bench_aead(mode, 2, 1073741824ULL, 1); return 0; }

  bench_asymmetric(certs_dir, mode);
  return 0;
}
