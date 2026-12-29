#define _GNU_SOURCE
#include <math.h>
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
  float *x, *y, *z;
  float *vx, *vy, *vz;
  float *mass;
  int32_t *life;
  size_t len;
  size_t cap;
} Particles;

static void particles_grow(Particles *p) {
  size_t new_cap = p->cap == 0 ? 1024 : p->cap * 2;
  p->x = (float *)realloc(p->x, new_cap * sizeof(float));
  p->y = (float *)realloc(p->y, new_cap * sizeof(float));
  p->z = (float *)realloc(p->z, new_cap * sizeof(float));
  p->vx = (float *)realloc(p->vx, new_cap * sizeof(float));
  p->vy = (float *)realloc(p->vy, new_cap * sizeof(float));
  p->vz = (float *)realloc(p->vz, new_cap * sizeof(float));
  p->mass = (float *)realloc(p->mass, new_cap * sizeof(float));
  p->life = (int32_t *)realloc(p->life, new_cap * sizeof(int32_t));
  p->cap = new_cap;
}

static inline void particles_push(Particles *p, size_t id) {
  if (p->len == p->cap) particles_grow(p);
  size_t i = p->len++;
  p->x[i] = (float)((id * 37) % 1000) * 0.01f;
  p->y[i] = (float)(((id * 53) % 1000) + 100) * 0.01f;
  p->z[i] = (float)((id * 71) % 1000) * 0.01f;
  p->vx[i] = (float)((int32_t)((id * 19) % 200) - 100) * 0.005f;
  p->vy[i] = (float)((int32_t)((id * 29) % 200) - 50) * 0.005f;
  p->vz[i] = (float)((int32_t)((id * 41) % 200) - 100) * 0.005f;
  p->mass[i] = (float)(1 + (id % 10));
  p->life[i] = 2 + (int32_t)(id % 6);
}

static inline void particles_swap_remove(Particles *p, size_t idx) {
  size_t last = --p->len;
  if (idx != last) {
    p->x[idx] = p->x[last];
    p->y[idx] = p->y[last];
    p->z[idx] = p->z[last];
    p->vx[idx] = p->vx[last];
    p->vy[idx] = p->vy[last];
    p->vz[idx] = p->vz[last];
    p->mass[idx] = p->mass[last];
    p->life[idx] = p->life[last];
  }
}

static void step_columns(Particles *p) {
  const float dt = 0.016f;
  const float gdt = -9.81f * 0.016f;
  const float drag = 0.999f;
  const float bounce = -0.85f;
  const size_t n = p->len;

  float *restrict xs = p->x;
  float *restrict vx = p->vx;
  for (size_t i = 0; i < n; i++) {
    float v = vx[i] * drag;
    vx[i] = v;
    xs[i] += v * dt;
  }

  float *restrict ys = p->y;
  float *restrict vy = p->vy;
  for (size_t i = 0; i < n; i++) {
    float v = (vy[i] + gdt) * drag;
    float pos = ys[i] + v * dt;
    if (pos < 0.0f) {
      pos = -pos;
      v *= bounce;
    }
    vy[i] = v;
    ys[i] = pos;
  }

  float *restrict zs = p->z;
  float *restrict vz = p->vz;
  for (size_t i = 0; i < n; i++) {
    float v = vz[i] * drag;
    vz[i] = v;
    zs[i] += v * dt;
  }
}

static void bench_soa_sim(void) {
  const size_t count = 250000;
  const size_t ticks = 120;
  const size_t total_ops = count * ticks;

  double t0 = now_ms();
  Particles p = {0};
  for (size_t i = 0; i < count; i++) {
    particles_push(&p, i);
  }

  size_t next_id = count;
  int64_t respawned = 0;
  for (size_t t = 0; t < ticks; t++) {
    step_columns(&p);

    if ((t + 1) % 20 == 0) {
      for (size_t i = 0; i < p.len; i++) {
        p.life[i] -= 1;
      }

      size_t i = 0;
      size_t expired = 0;
      while (i < p.len) {
        if (p.life[i] <= 0) {
          particles_swap_remove(&p, i);
          expired++;
        } else {
          i++;
        }
      }

      for (size_t r = 0; r < expired; r++) {
        particles_push(&p, next_id++);
      }
      respawned += (int64_t)expired;
    }
  }

  double pos_sum = 0.0;
  int64_t life_sum = 0;
  for (size_t i = 0; i < p.len; i++) {
    pos_sum += (double)p.x[i] + (double)p.y[i] + (double)p.z[i];
    life_sum += p.life[i];
  }
  double elapsed_ms = now_ms() - t0;

  long long pos_int = llround(pos_sum);
  int errors = (p.len == count && respawned == 251158LL && life_sum == 755207LL) ? 0 : 1;
  double ops_sec = elapsed_ms > 0.0 ? (double)total_ops * 1000.0 / elapsed_ms : 0.0;
  printf("{\"bench\":\"soa_sim\",\"ops\":%zu,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"respawned\":%lld,\"life_sum\":%lld,\"pos_sum\":%lld}\n",
         total_ops, errors, elapsed_ms, ops_sec, (long long)respawned, (long long)life_sum, pos_int);
  fflush(stdout);

  free(p.x); free(p.y); free(p.z);
  free(p.vx); free(p.vy); free(p.vz);
  free(p.mass); free(p.life);
}

int main(void) {
  bench_soa_sim();
  return 0;
}
