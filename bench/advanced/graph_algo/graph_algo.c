#define _GNU_SOURCE
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

typedef struct TreeNode {
  int64_t val;
  struct TreeNode *left, *right;
} TreeNode;

static TreeNode *build_tree_c(int depth, int64_t id) {
  TreeNode *n = (TreeNode *)malloc(sizeof(TreeNode));
  n->val = id;
  if (depth == 0) { n->left = n->right = NULL; return n; }
  n->left = build_tree_c(depth - 1, id * 2 + 1);
  n->right = build_tree_c(depth - 1, id * 2 + 2);
  return n;
}

static int64_t sum_and_free_tree_c(TreeNode *n) {
  if (!n) return 0;
  int64_t s = (n->val % 97) + sum_and_free_tree_c(n->left) + sum_and_free_tree_c(n->right);
  free(n);
  return s;
}

typedef struct { double d; int32_t u; } HItem;

static void bench_graph_algo(void) {
  const int n_verts = 250000, epv = 4;
  int32_t *edge_to = (int32_t *)malloc(sizeof(int32_t) * (size_t)(n_verts * epv));
  int32_t *edge_w = (int32_t *)malloc(sizeof(int32_t) * (size_t)(n_verts * epv));
  uint32_t x = 987654321u;
  for (int u = 0; u < n_verts; u++) {
    for (int e = 0; e < epv; e++) {
      x = x * 1664525u + 1013904223u;
      edge_to[u * epv + e] = (e == 0) ? ((u + 1) % n_verts) : (int32_t)((x >> 4) % (uint32_t)n_verts);
      edge_w[u * epv + e] = 1 + (int32_t)(x % 1000u);
    }
  }
  double t0 = now_ms();
  const double INF = 1e15;
  double *best = (double *)malloc(sizeof(double) * (size_t)n_verts);
  for (int i = 0; i < n_verts; i++) best[i] = INF;
  best[0] = 0.0;
  size_t hcap = 65536, hlen = 0;
  HItem *h = (HItem *)malloc(sizeof(HItem) * hcap);
  h[hlen++] = (HItem){ 0.0, 0 };
  while (hlen > 0) {
    HItem top = h[0];
    h[0] = h[--hlen];
    size_t i = 0;
    while (1) {
      size_t l = i * 2 + 1;
      if (l >= hlen) break;
      size_t r = l + 1;
      size_t sm = (r < hlen && h[r].d < h[l].d) ? r : l;
      if (h[i].d <= h[sm].d) break;
      HItem tmp = h[i]; h[i] = h[sm]; h[sm] = tmp;
      i = sm;
    }
    if (top.d > best[top.u]) continue;
    int base = top.u * epv;
    for (int e = 0; e < epv; e++) {
      int32_t v = edge_to[base + e];
      double nd = top.d + (double)edge_w[base + e];
      if (nd < best[v]) {
        best[v] = nd;
        if (hlen >= hcap) { hcap *= 2; h = (HItem *)realloc(h, sizeof(HItem) * hcap); }
        size_t k = hlen++;
        h[k] = (HItem){ nd, v };
        while (k > 0) {
          size_t p = (k - 1) >> 1;
          if (h[p].d <= h[k].d) break;
          HItem tmp = h[p]; h[p] = h[k]; h[k] = tmp;
          k = p;
        }
      }
    }
  }
  int64_t dcheck = 0;
  for (int i = 0; i < n_verts; i++) if (best[i] < INF) dcheck = (dcheck + (int64_t)best[i]) % 1000000007LL;
  int64_t tsum = 0;
  for (int r = 0; r < 5; r++) tsum += sum_and_free_tree_c(build_tree_c(18, r + 1));
  double elapsed_ms = now_ms() - t0;
  int ops = n_verts + 5 * 524287;
  int errors = (dcheck > 0 && tsum > 0) ? 0 : 1;
  printf("{\"bench\":\"graph_algo\",\"ops\":%d,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"dijkstra\":%lld,\"tree_sum\":%lld}\n",
         ops, errors, elapsed_ms, (double)ops * 1000.0 / elapsed_ms, (long long)dcheck, (long long)tsum);
  fflush(stdout);
  free(h); free(best); free(edge_to); free(edge_w);
}
int main(void) {
  bench_graph_algo();
  return 0;
}
