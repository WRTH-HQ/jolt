#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static double wall_now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}

int main(int argc, char **argv) {
  if (argc < 2) {
    return 2;
  }
  double t0 = wall_now_ms();
  pid_t pid = vfork();
  if (pid == 0) {
    execvp(argv[1], argv + 1);
    _exit(127);
  }
  int status = 0;
  struct rusage ru;
  wait4(pid, &status, 0, &ru);
  double wall_ms = wall_now_ms() - t0;
  double user_ms = ru.ru_utime.tv_sec * 1000.0 + ru.ru_utime.tv_usec / 1000.0;
  double sys_ms = ru.ru_stime.tv_sec * 1000.0 + ru.ru_stime.tv_usec / 1000.0;
  fprintf(
      stderr,
      "RSS_KB=%ld USER_MS=%.3f SYS_MS=%.3f WALL_MS=%.3f MINFLT=%ld MAJFLT=%ld VCSW=%ld IVCSW=%ld\n",
      ru.ru_maxrss,
      user_ms,
      sys_ms,
      wall_ms,
      ru.ru_minflt,
      ru.ru_majflt,
      ru.ru_nvcsw,
      ru.ru_nivcsw);
  return WIFEXITED(status) ? WEXITSTATUS(status) : 1;
}
