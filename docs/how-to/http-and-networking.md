# HTTP and Networking

Practical recipes for building HTTP/1.1 and HTTP/2 servers and clients, streaming Server-Sent Events (SSE), upgrading to WebSockets, enabling HTTPS/TLS, and working with raw TCP and UDP sockets using [`std/http`](../reference/std/http.md) and [`std/net`](../reference/std/net.md).

All network calls in Jolt are asynchronous and return `Result<T, HttpError>` or `Result<T, NetError>`. Use `try await` inside an `async` function to propagate failures cleanly.

## Serve an HTTP API with a router

Use `Router` with `Http.serve` to match methods, path parameters (`:id`), query strings, and static files. `Http.serve` speaks HTTP/1.0, HTTP/1.1 keep-alive, and cleartext HTTP/2 (`h2c`) on the same port.

```ts
import { Http, Response, Router } from "std/http";

async function main(): Promise<Result<void, Error>> {
  const router = new Router();

  router.get("/health", (_ctx) => Response.json(`{"status":"ok"}`));

  router.get("/users/:id", (ctx) => {
    const id = ctx.param("id") ?? "0";
    const verbose = ctx.queryParam("verbose") === "1";
    return Response.json(`{"id":"${id}","verbose":${verbose}}`);
  });

  router.post("/echo", (ctx) => Response.text(ctx.request.body, 200));

  router.notFound((_ctx) => Response.json(`{"error":"not found"}`, 404));

  const server = try await Http.serve(
    { host: "127.0.0.1", port: 0 },
    (req) => router.handle(req.clone()),
  );
  const res = try await Http.fetch(`http://127.0.0.1:${server.port}/users/42?verbose=1`);
  console.log(`${res.status} ${res.body}`);

  await server.close();
  return Ok();
}
```

Use `Http.serveAsync` instead of `Http.serve` whenever a route handler needs to `await` downstream HTTP calls, sockets, timers, or channels. On HTTP/2 connections, `Http.serveAsync` runs multiple in-flight streams concurrently.

To serve a directory of static assets (with MIME detection, `ETag`, `Range` requests, and path-traversal checks), register `router.static("/assets", "./public")`.

## Make HTTP requests and reuse HTTP/2 connections

Use `Http.fetch` for one-off requests. It follows redirects (up to `maxRedirects`, default `10`), sets `Accept-Encoding: gzip, deflate`, and decompresses responses automatically.

When sending several requests to the same host, open a persistent `HttpClient` session. Over `https://`, `HttpClient` negotiates HTTP/2 via TLS ALPN and falls back to HTTP/1.1 keep-alive automatically. Over `http://`, pass `{ protocol: "http2" }` for cleartext prior-knowledge HTTP/2 (`h2c`).

```ts
import { Http, HttpClient, Request, Response } from "std/http";

async function handle(req: Request): Promise<Response> {
  if (req.method === "POST" && req.path === "/items") {
    return Response.json(`{"received":${req.body.byteLength}}`, 201);
  }
  const tag = req.queryParam("tag") ?? "none";
  return Response.json(`{"tag":"${tag}"}`);
}

async function main(): Promise<Result<void, Error>> {
  const server = try await Http.serveAsync(
    { host: "127.0.0.1", port: 0 },
    (req) => handle(req.clone()),
  );
  const base = `http://127.0.0.1:${server.port}`;

  const headers = new Map<string, string>();
  headers.set("Content-Type", "application/json");
  const created = try await Http.fetch(`${base}/items`, {
    method: "POST",
    headers,
    body: `{"name":"bolt"}`,
    timeoutMs: 5000,
  });
  console.log(`POST ${created.status}: ${created.body}`);

  const client = try await HttpClient.connect(base, { protocol: "http2" });
  const replies = try await Promise.all([
    client.fetch("/items?tag=first"),
    client.fetch("/items?tag=second"),
  ]);
  console.log(`${client.protocol()}: ${replies[0].body}, ${replies[1].body}`);

  await client.close();
  await server.close();
  return Ok();
}
```

Pass `maxRedirects: 0` in `FetchOptions` if you want to inspect `3xx` responses yourself instead of following them.

## Stream Server-Sent Events (SSE) and upgrade WebSockets

`Http.serve` returns one complete `Response` per request. For chunked streaming, SSE pushes, or WebSocket upgrades, bind an `HttpListener` and process each incoming `HttpContext` from `listener.incoming()`.

```ts
import { Http, HttpContext, HttpListener, Response, WebSocket } from "std/http";

async function handleContext(ctx: HttpContext): Promise<void> {
  if (ctx.req.path === "/events") {
    const _s = await ctx.startSse(null);
    const _e1 = await ctx.sendEvent({ event: "tick", data: "1", id: "1", retryMs: null });
    const _e2 = await ctx.sendEvent({ event: "tick", data: "2", id: "2", retryMs: null });
    const _end = await ctx.end();
    return;
  }

  if (ctx.req.path === "/ws") {
    const upgraded = await ctx.upgrade();
    if (!upgraded.ok) {
      return;
    }
    const ws = upgraded.value;
    while (true) {
      const msgRes = await ws.receive();
      if (!msgRes.ok || msgRes.value === null) {
        break;
      }
      if (msgRes.value.kind === "text") {
        const _sent = await ws.sendText(`echo:${msgRes.value.text}`);
      }
    }
    await ws.close();
    return;
  }

  const _ok = await ctx.send(Response.text("ok"));
}

async function acceptLoop(incoming: Channel<HttpContext>): Promise<void> {
  const group = new TaskGroup();
  while (true) {
    const ctx = await incoming.receive();
    if (ctx === null) {
      break;
    }
    group.add(handleContext(ctx));
  }
  await group.join();
}

async function runClient(port: number): Promise<Result<void, Error>> {
  const stream = try await Http.fetchStream(`http://127.0.0.1:${port}/events`);
  while (true) {
    const ev = try await stream.readEvent();
    if (ev === null) {
      break;
    }
    console.log(`sse ${ev.event ?? "message"}: ${ev.data}`);
  }
  stream.close();

  const ws = try await WebSocket.connect(`ws://127.0.0.1:${port}/ws`);
  try await ws.sendText("hello");
  const reply = try await ws.receive();
  if (reply !== null) {
    console.log(`ws: ${reply.text}`);
  }
  await ws.close();
  return Ok();
}

async function main(): Promise<Result<void, Error>> {
  const listener = try await HttpListener.bind({ host: "127.0.0.1", port: 0 });
  const port = listener.port;
  const serverTask = acceptLoop(listener.incoming());

  const clientRes = await runClient(port);
  await listener.close();
  await serverTask;
  try clientRes;
  return Ok();
}
```

Use `stream.readChunk()` on a `ResponseStream` when downloading large binary payloads frame by frame without buffering the whole body in memory.

## Enable HTTPS and TLS

Pass `tls: { cert, key }` with PEM certificate chain and private key paths in `ServeOptions` to terminate TLS directly in Jolt with automatic ALPN `"h2"` and `"http/1.1"` negotiation.

```ts
import { Http, Response } from "std/http";

async function serveHttps(certPath: string, keyPath: string): Promise<Result<void, Error>> {
  const server = try await Http.serve(
    {
      host: "0.0.0.0",
      port: 8443,
      tls: { cert: certPath, key: keyPath },
    },
    (_req) => Response.text("encrypted hello"),
  );
  console.log(`listening on https://0.0.0.0:${server.port}`);
  await server.close();
  return Ok();
}
```

On the client side, `Http.fetch("https://...")`, `HttpClient.connect("https://...")`, and `WebSocket.connect("wss://...")` verify certificates against system trust roots by default. Only pass `{ insecure: true }` when testing against a local self-signed certificate.

For raw encrypted sockets without HTTP, use `Tls.listen(host, port, { cert: certPath, key: keyPath, alpn: ["h2", "http/1.1"] })` and `Tls.connect(host, port)` from `std/net`.

## Build a TCP server and client

Use `TcpListener` and `TcpStream` from `std/net` for custom line or binary protocols. Both implement `[Symbol.dispose]()`, so sockets close automatically when leaving scope.

```ts
import { TcpListener, TcpStream } from "std/net";

async function serveOne(listener: TcpListener): Promise<Result<string, Error>> {
  const conn = try await listener.accept();
  const received = try await conn.read(1024);
  try await conn.write(`echo: ${received}`);
  return Ok(received);
}

async function callServer(port: number): Promise<Result<string, Error>> {
  const client = try await TcpStream.connect("127.0.0.1", port);
  try client.setReadTimeout(5000);
  try await client.write("ping");
  const reply = try await client.read(1024);
  TcpStream.close(client);
  return Ok(reply);
}

async function main(): Promise<Result<void, Error>> {
  const listener = try await TcpListener.bind("127.0.0.1", 0);
  const port = listener.localPort();

  const serverTask = serveOne(listener);
  const clientRes = await callServer(port);
  const serverRes = await serverTask;
  const reply = try clientRes;
  const received = try serverRes;
  console.log(`${received} -> ${reply}`);
  return Ok();
}
```

Calling the static consuming method `TcpStream.close(client)` moves `client` out of scope, turning any accidental use after close into a compile-time error. For binary protocols, use `readBytes` and `writeBytes` instead of `read` and `write`.

## Send and receive UDP datagrams

Use `UdpSocket.bind` from `std/net` for connectionless datagram messaging. `recv` returns a `Datagram` carrying `data: Bytes`, `host`, `port`, and a `text()` helper.

```ts
import { UdpSocket } from "std/net";

async function main(): Promise<Result<void, Error>> {
  const receiver = try await UdpSocket.bind("127.0.0.1", 0);
  const sender = try await UdpSocket.bind("127.0.0.1", 0);
  const targetPort = receiver.localPort();

  try await sender.send("heartbeat", "127.0.0.1", targetPort);
  const dgram = try await receiver.recv(1024);
  console.log(`${dgram.host}:${dgram.port} sent ${dgram.text()}`);

  UdpSocket.close(sender);
  UdpSocket.close(receiver);
  return Ok();
}
```

Use `sendBytes` to transmit raw `Bytes` packets and `setReadTimeout(ms)` to bound how long `recv` waits for a packet.

## Next steps

- Full HTTP API and options: [`std/http` reference](../reference/std/http.md)
- TCP, UDP, DNS, Unix sockets, and TLS API: [`std/net` reference](../reference/std/net.md)
- Structured concurrency and task cancellation: [Concurrency Model](../explanation/concurrency-model.md)
- Step-by-step service walkthrough: [Build a Concurrent Web Service](../tutorials/05-concurrent-web-service.md)
