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

static void bench_cpu_compute(void) {
  double t0 = now_ms();
  const int n = 512;
  double *a = (double *)malloc(sizeof(double) * n * n);
  double *b = (double *)malloc(sizeof(double) * n * n);
  double *c = (double *)calloc((size_t)(n * n), sizeof(double));
  for (int i = 0; i < n; i++) {
    for (int j = 0; j < n; j++) {
      a[i * n + j] = (double)((i * 7 + j * 13) % 100) * 0.01;
      b[i * n + j] = (double)((i * 11 + j * 5) % 100) * 0.01;
    }
  }
  for (int i = 0; i < n; i++) {
    double *rc = c + i * n;
    const double *ra = a + i * n;
    for (int k = 0; k < n; k++) {
      double aik = ra[k];
      const double *rb = b + k * n;
      for (int j = 0; j < n; j++) rc[j] += aik * rb[j];
    }
  }
  double mat_sum = 0.0;
  for (int i = 0; i < n * n; i++) mat_sum += c[i];

  const int limit = 20000000;
  uint8_t *is_comp = (uint8_t *)calloc((size_t)(limit + 1), 1);
  for (int p = 2; p * p <= limit; p++) {
    if (!is_comp[p]) {
      for (int m = p * p; m <= limit; m += p) is_comp[m] = 1;
    }
  }
  int primes = 0;
  for (int i = 2; i <= limit; i++) if (!is_comp[i]) primes++;

  const double PI = 3.141592653589793;
  const double SOLAR_MASS = 4.0 * PI * PI;
  const double DAYS_PER_YEAR = 365.24;
  double bx[5] = {0, 4.84143144246472090, 8.34336671824457987, 12.8943695621391310, 15.3796971148509165};
  double by[5] = {0, -1.16032004402742839, 4.12479856412430479, -15.1111514016986312, -25.9193146099879641};
  double bz[5] = {0, -0.103622044471123109, -0.403523417114321381, -0.223307578892655734, 0.179258772950371181};
  double vx[5] = {0, 1.66007664274403694e-3 * DAYS_PER_YEAR, -2.76742510726862411e-3 * DAYS_PER_YEAR, 2.96460137564761618e-3 * DAYS_PER_YEAR, 2.68067772490389322e-3 * DAYS_PER_YEAR};
  double vy[5] = {0, 7.69901118419740425e-3 * DAYS_PER_YEAR, 4.99852801234917238e-3 * DAYS_PER_YEAR, 2.37847173959480950e-3 * DAYS_PER_YEAR, 1.62824170038242295e-3 * DAYS_PER_YEAR};
  double vz[5] = {0, -6.90460016972063023e-5 * DAYS_PER_YEAR, 2.30417297573763929e-5 * DAYS_PER_YEAR, -2.96589568540237556e-5 * DAYS_PER_YEAR, -9.51592254519715870e-5 * DAYS_PER_YEAR};
  double mass[5] = {SOLAR_MASS, 9.54791938424326609e-4 * SOLAR_MASS, 2.85885980666130812e-4 * SOLAR_MASS, 4.36624404335156298e-5 * SOLAR_MASS, 5.15138902046611451e-5 * SOLAR_MASS};
  double px = 0, py = 0, pz = 0;
  for (int i = 0; i < 5; i++) { px += vx[i] * mass[i]; py += vy[i] * mass[i]; pz += vz[i] * mass[i]; }
  vx[0] = -px / SOLAR_MASS; vy[0] = -py / SOLAR_MASS; vz[0] = -pz / SOLAR_MASS;
  const double dt = 0.01;
  for (int step = 0; step < 5000000; step++) {
    for (int i = 0; i < 5; i++) {
      for (int j = i + 1; j < 5; j++) {
        double dx = bx[i] - bx[j], dy = by[i] - by[j], dz = bz[i] - bz[j];
        double d2 = dx * dx + dy * dy + dz * dz;
        double mag = dt / (d2 * sqrt(d2));
        double mj = mass[j] * mag, mi = mass[i] * mag;
        vx[i] -= dx * mj; vy[i] -= dy * mj; vz[i] -= dz * mj;
        vx[j] += dx * mi; vy[j] += dy * mi; vz[j] += dz * mi;
      }
    }
    for (int i = 0; i < 5; i++) { bx[i] += dt * vx[i]; by[i] += dt * vy[i]; bz[i] += dt * vz[i]; }
  }
  double energy = 0.0;
  for (int i = 0; i < 5; i++) {
    energy += 0.5 * mass[i] * (vx[i] * vx[i] + vy[i] * vy[i] + vz[i] * vz[i]);
    for (int j = i + 1; j < 5; j++) {
      double dx = bx[i] - bx[j], dy = by[i] - by[j], dz = bz[i] - bz[j];
      energy -= (mass[i] * mass[j]) / sqrt(dx * dx + dy * dy + dz * dz);
    }
  }
  double elapsed_ms = now_ms() - t0;
  int ops = 512 * 512 * 512 + 20000000 + 5000000;
  long long mat_int = llround(mat_sum);
  long long eng_int = llround(energy * 10000.0);
  int errors = (primes == 1270607 && mat_int == 32882094 && eng_int == -1691) ? 0 : 1;
  printf("{\"bench\":\"cpu_compute\",\"ops\":%d,\"errors\":%d,\"elapsed_ms\":%.2f,\"ops_per_sec\":%.2f,\"primes\":%d,\"mat_sum\":%lld,\"energy_x10k\":%lld}\n",
         ops, errors, elapsed_ms, (double)ops * 1000.0 / elapsed_ms, primes, mat_int, eng_int);
  fflush(stdout);
  free(a); free(b); free(c); free(is_comp);
}
int main(void) {
  bench_cpu_compute();
  return 0;
}
