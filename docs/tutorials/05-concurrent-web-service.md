# 5. Build a Concurrent Web Service

In this capstone lesson, you will put everything together by building a multi-core HTTP JSON job service as a real Jolt project. Clients submit jobs with `POST /jobs`, background worker tasks process them concurrently across CPU cores, and clients query job status with `GET /jobs`.

Along the way, you will use:

- `std/http` for an async HTTP server and client
- `std/json` for compile-time typed JSON parsing and serialization
- `Channel<T>` to move jobs safely from request handlers to background workers
- `Shared<T>` to share job state across tasks without data races
- `TaskGroup` to own and cleanly shut down concurrent worker tasks
- `std/test` with `jolt test` and `jolt test --check-memory` to verify both correctness and zero memory leaks
- `jolt build --release` to compile an optimized standalone binary

## Step 1: Create the project

Create a new directory and initialize a Jolt project:

```bash
mkdir job-service
cd job-service
jolt init
```

This creates `jolt.json` and `src/main.jt`. Verify the manifest in `jolt.json`:

```json
{
  "name": "job-service",
  "version": "0.1.0",
  "entry": "src/main.jt",
  "dependencies": {}
}
```

## Step 2: How Jolt concurrency stays data-race free

Before writing the service, here is how Jolt's four concurrency building blocks work together:

1. **`async` / `await` and tasks:** Calling an `async` function starts a lightweight task scheduled across all available CPU cores. Unlike OS threads, tasks have no giant fixed stack; each task is a compact state machine that suspends cleanly at `await`.
2. **`Channel<T>`:** A bounded queue between tasks. Sending a value **moves** ownership into the channel, and receiving moves it to one worker task. Two tasks never mutate the same job at once, and the fixed capacity provides backpressure so a fast client cannot exhaust RAM.
3. **`Shared<T>`:** A synchronized container for state that multiple tasks must read and update (here, our list of jobs). Multiple tasks can call `.read(...)` at the same time; `.update(...)` grants exclusive write access for the duration of the callback and automatically unlocks when the callback returns.
4. **`TaskGroup`:** Owns a group of running background tasks. Calling `await group.join()` waits until every worker finishes, and dropping the group cancels any remaining tasks so nothing leaks on shutdown.

Because Jolt's ownership checker enforces these rules at compile time, two tasks can never race on the same unsynchronized memory.

## Step 3: Write the HTTP JSON service

Replace `src/main.jt` with the complete job service below. Take a moment to read the types, worker loop, request router, and graceful shutdown in `main`:

```ts
import { Http, Request, Response } from "std/http";
import { Json } from "std/json";
import { Signal } from "std/os";
import { Time } from "std/time";

type CreateJob = {
  title: string;
};

type Job = {
  id: i32;
  title: string;
  status: string;
};

type JobList = {
  count: number;
  jobs: Job[];
};

class JobStore {
  public nextId: i32 = 1;
  public jobs: Job[] = [];
}

async function runWorker(
  workerId: i32,
  queue: Channel<i32>,
  store: Shared<JobStore>,
): Promise<void> {
  for await (const jobId of queue) {
    // Simulate async work running concurrently on worker cores.
    await Time.sleep(15);

    store.update((s) => {
      for (const job of s.jobs) {
        if (job.id === jobId) {
          job.status = `done (worker ${workerId})`;
        }
      }
    });
  }
}

async function runWorkers(
  workerCount: i32,
  queue: Channel<i32>,
  store: Shared<JobStore>,
): Promise<void> {
  const group = new TaskGroup();
  for (let i: i32 = 1; i <= workerCount; i += 1) {
    group.add(runWorker(i, queue, store));
  }
  await group.join();
}

async function handleRequest(
  req: Request,
  store: Shared<JobStore>,
  queue: Channel<i32>,
): Promise<Response> {
  if (req.method === "GET" && req.path === "/health") {
    return Response.json(`{"status":"ok"}`);
  }

  if (req.method === "POST" && req.path === "/jobs") {
    const parsed = Json.parse<CreateJob>(req.body);
    if (!parsed.ok) {
      return Response.json(`{"error":"invalid-json"}`, 400);
    }

    const title = parsed.value.title.trim();
    if (title === "") {
      return Response.json(`{"error":"title-required"}`, 400);
    }

    const created = store.update((s) => {
      const id = s.nextId;
      s.nextId += 1;
      const job: Job = { id, title, status: "queued" };
      s.jobs.push(job.clone());
      return job;
    });

    await queue.send(created.id);
    return Response.json(Json.stringify(created), 202);
  }

  if (req.method === "GET" && req.path === "/jobs") {
    const body = store.read((s) => {
      const list: JobList = { count: s.jobs.length, jobs: s.jobs.clone() };
      return Json.stringify(list);
    });
    return Response.json(body);
  }

  return Response.json(`{"error":"not-found"}`, 404);
}

async function main(): Promise<Result<void, Error>> {
  const store = new Shared(new JobStore());
  const queue = new Channel<i32>(64);

  // Bind the HTTP port first so any bind error exits before starting workers.
  const server = try await Http.serveAsync(
    { host: "127.0.0.1", port: 8080 },
    (req) => handleRequest(req.clone(), store, queue),
  );

  // Start two background workers managed by a TaskGroup.
  const workers = runWorkers(2, queue, store);

  console.log(`Job service listening on http://127.0.0.1:${server.port}`);
  console.log("Press Ctrl+C to stop.");

  const shutdown = Signal.onShutdown();
  const _sig = await shutdown.wait();
  await shutdown.close();

  // Stop accepting new HTTP requests, drain the channel, and join all workers.
  await server.close();
  queue.close();
  await workers;
  console.log("Shutdown complete.");
  return Ok();
}
```

Check the file with the compiler:

```bash
jolt fmt
jolt check
```

A few details to notice in `src/main.jt`:

- `Json.parse<CreateJob>(req.body)` validates the JSON structure directly against the `CreateJob` type and returns `Result<CreateJob, JsonError>`.
- `store` (`Shared<JobStore>`) and `queue` (`Channel<i32>`) are handle types that copy cheaply when passed to multiple tasks.
- Inside `store.read(...)`, `s.jobs.clone()` returns an owned snapshot so nothing borrowed ever escapes the lock.
- On `Ctrl+C`, `server.close()` stops new requests, `queue.close()` tells the `for await` loops inside each worker to exit after finishing queued work, and `await workers` waits for `TaskGroup.join()` to finish cleanly.

## Step 4: Run and test it manually

Start the server in one terminal:

```bash
jolt run
```

```text
Job service listening on http://127.0.0.1:8080
Press Ctrl+C to stop.
```

In a second terminal, send requests with `curl`:

```bash
curl -s http://127.0.0.1:8080/health
echo
curl -s -X POST http://127.0.0.1:8080/jobs \
  -H "Content-Type: application/json" \
  -d '{"title":"generate-report"}'
echo
curl -s http://127.0.0.1:8080/jobs
echo
```

You should see responses similar to:

```text
{"status":"ok"}
{"id":1,"title":"generate-report","status":"queued"}
{"count":1,"jobs":[{"id":1,"title":"generate-report","status":"done (worker 1)"}]}
```

Press `Ctrl+C` in the server terminal to trigger the graceful shutdown.

## Step 5: Write automated tests and check memory safety

In Jolt, tests live alongside your source code in `*.test.jt` files. Test files are excluded from normal `jolt build` executables and are discovered automatically by `jolt test`.

Create `src/service.test.jt`. It tests both JSON schema validation (synchronously with `test`) and the full concurrent HTTP + `Channel` + `TaskGroup` pipeline on an ephemeral port `port: 0` (asynchronously with `testAsync`):

```ts
import { Http, Request, Response } from "std/http";
import { Json } from "std/json";
import { expect, test, testAsync } from "std/test";
import { Time } from "std/time";

type CreateJob = {
  title: string;
};

type Job = {
  id: i32;
  title: string;
  status: string;
};

type JobList = {
  count: number;
  jobs: Job[];
};

class JobStore {
  public nextId: i32 = 1;
  public jobs: Job[] = [];
}

async function runWorker(
  queue: Channel<i32>,
  store: Shared<JobStore>,
): Promise<void> {
  for await (const jobId of queue) {
    await Time.sleep(5);
    store.update((s) => {
      for (const job of s.jobs) {
        if (job.id === jobId) {
          job.status = "done";
        }
      }
    });
  }
}

async function runWorkers(
  workerCount: i32,
  queue: Channel<i32>,
  store: Shared<JobStore>,
): Promise<void> {
  const group = new TaskGroup();
  for (let i: i32 = 0; i < workerCount; i += 1) {
    group.add(runWorker(queue, store));
  }
  await group.join();
}

async function handleRequest(
  req: Request,
  store: Shared<JobStore>,
  queue: Channel<i32>,
): Promise<Response> {
  if (req.method === "GET" && req.path === "/health") {
    return Response.json(`{"status":"ok"}`);
  }

  if (req.method === "POST" && req.path === "/jobs") {
    const parsed = Json.parse<CreateJob>(req.body);
    if (!parsed.ok) {
      return Response.json(`{"error":"invalid-json"}`, 400);
    }
    const created = store.update((s) => {
      const id = s.nextId;
      s.nextId += 1;
      const job: Job = { id, title: parsed.value.title, status: "queued" };
      s.jobs.push(job.clone());
      return job;
    });
    await queue.send(created.id);
    return Response.json(Json.stringify(created), 202);
  }

  if (req.method === "GET" && req.path === "/jobs") {
    const body = store.read((s) => {
      const list: JobList = { count: s.jobs.length, jobs: s.jobs.clone() };
      return Json.stringify(list);
    });
    return Response.json(body);
  }

  return Response.json(`{"error":"not-found"}`, 404);
}

test("parses valid CreateJob payloads and rejects malformed JSON", () => {
  const good = Json.parse<CreateJob>(`{"title":"index-docs"}`);
  expect(good.ok).toBe(true);
  if (good.ok) {
    expect(good.value.title).toBe("index-docs");
  }

  const bad = Json.parse<CreateJob>(`{"wrong":123}`);
  expect(bad.ok).toBe(false);
});

testAsync("queues and processes concurrent HTTP JSON jobs", async () => {
  const store = new Shared(new JobStore());
  const queue = new Channel<i32>(16);
  const workers = runWorkers(2, queue, store);

  const serverRes = await Http.serveAsync(
    { host: "127.0.0.1", port: 0 },
    (req) => handleRequest(req.clone(), store, queue),
  );
  expect(serverRes.ok).toBe(true);
  if (!serverRes.ok) {
    queue.close();
    await workers;
    return;
  }

  const server = serverRes.value;
  const base = `http://127.0.0.1:${server.port}`;

  // Submit two jobs concurrently with Promise.all.
  const posts = await Promise.all([
    Http.fetch(`${base}/jobs`, {
      method: "POST",
      body: `{"title":"build-index"}`,
    }),
    Http.fetch(`${base}/jobs`, {
      method: "POST",
      body: `{"title":"send-digest"}`,
    }),
  ]);

  expect(posts.ok).toBe(true);
  if (posts.ok) {
    expect(posts.value[0].status).toBe(202);
    expect(posts.value[1].status).toBe(202);
  }

  // Wait for both workers to drain queued jobs cleanly.
  await server.close();
  queue.close();
  await workers;

  const doneCount = store.read((s) => {
    let n: i32 = 0;
    for (const job of s.jobs) {
      if (job.status === "done") {
        n += 1;
      }
    }
    return n;
  });
  expect(doneCount).toBe(2);
});
```

Run the test suite:

```bash
jolt test
```

Now run it again with `--check-memory` to verify that every single allocation (every HTTP buffer, JSON string, job object, channel, shared cell, and task block) is freed with zero leaks and zero use-after-free bugs:

```bash
jolt test --check-memory
```

You should see:

```text
src/service.test.jt
ok   parses valid CreateJob payloads and rejects malformed JSON
ok   queues and processes concurrent HTTP JSON jobs
2 tests, 0 failed
1 file, 0 failed
```

## Step 6: Build an optimized release binary

Compile the service into a single optimized native binary:

```bash
jolt build --release -o job-service
```

Run the compiled executable directly:

```bash
./job-service
```

You now have a standalone, multi-core HTTP JSON service binary with zero garbage-collector pauses and verified memory safety.

## What you learned

You built a full Jolt project using `std/http`, `std/json`, `Channel<T>`, `Shared<T>`, and `TaskGroup`, verified concurrent behavior and zero memory leaks with `jolt test --check-memory`, and built an optimized standalone native binary with `jolt build --release`.

## Where to go next

Now that you have completed all five tutorials, pick the guide that fits what you want to build next:

- **How-to guides (task-focused recipes):**
  - [HTTP and Networking](../how-to/http-and-networking.md) for routing, TLS, streaming SSE, WebSockets, and TCP/UDP
  - [Files, JSON, and CLI Tools](../how-to/files-json-and-cli.md) for filesystem access and argument parsing
  - [Testing and Debugging](../how-to/testing-and-debugging.md) for deterministic async replay, sanitizers, and benchmarks
  - [Packages and Workspaces](../how-to/packages-and-workspaces.md) for dependency permissions and monorepos
  - [Cross-Compilation and C FFI](../how-to/cross-compile-and-c-ffi.md) for targeting other OS/CPU platforms and calling C libraries
- **Explanation (deeper concepts):**
  - [Concurrency Model](../explanation/concurrency-model.md) for how Jolt's work-stealing scheduler and cancellation work
  - [Memory and Ownership](../explanation/memory-and-ownership.md) for the full ownership model
- **Reference (lookup):**
  - [Standard Library Reference](../reference/std/README.md) for all 19 built-in `std/*` modules
  - [Errors and Concurrency Reference](../reference/errors-and-concurrency.md) for every concurrency primitive and rule
