[← `std/fs`](fs.md) · [`std` Index](README.md) · Next: [`std/io`](io.md)

# Module `std/http`

```ts
import {
  Cookie,
  CookieOptions,
  FetchOptions,
  HttpClient,
  HttpClientOptions,
  HttpContext,
  HttpError,
  HttpListener,
  Multipart,
  MultipartEncoded,
  MultipartPart,
  Request,
  Response,
  ResponseStream,
  RouteContext,
  Router,
  ServeOptions,
  SseEvent,
  Static,
  TlsConfig,
  Url,
  WebSocket,
  WsMessage,
  WsOptions,
  fetch,
  fetchStream,
  serve,
  serveAsync,
} from "std/http";
```

`std/http` provides an async HTTP/1.0, HTTP/1.1, and HTTP/2 client (supporting plain HTTP, HTTPS over TLS with ALPN `"h2"` negotiation, automatic `gzip` and `deflate` decompression, chunked response streaming, and Server-Sent Events), a concurrent HTTP/1.1 and HTTP/2 server (both cleartext `h2c` and native TLS with ALPN `"h2"`), an HTTP `Router`, `Cookie`, `Multipart`, and `Static` file helpers, and an RFC 6455 WebSocket client and server built on [`std/net`](net.md) and Jolt's native event reactor (`epoll`, `kqueue`, and `WSAPoll`). Third-party dependencies require the `net` permission in `jolt.json`.

All fallible client and server calls return `Result<T, HttpError>`, where `HttpError` exposes `kind: "invalid-url" | "network" | "protocol" | "timeout" | "other"` and `message: string`.

## Making requests with `fetch` and `fetchStream`

```ts
declare function fetch(
  url: string,
  options: FetchOptions? = null,
): Promise<Result<Response, HttpError>>;

declare function fetchStream(
  url: string,
  options: FetchOptions? = null,
): Promise<Result<ResponseStream, HttpError>>;
```

`fetch` parses `url`, opens a TCP or TLS connection asynchronously, negotiates HTTP/2 automatically via TLS ALPN (`"h2"`, falling back to HTTP/1.1 when the server prefers it), advertises `Accept-Encoding: gzip, deflate` unless overridden in `headers`, transparently decompresses `gzip` and `deflate` response bodies via [`std/compress`](compress.md), and resolves to a `Response`. The optional `FetchOptions` object accepts `method: string?` (defaults to `"GET"`), `headers: Map<string, string>?`, `body: string?`, `bodyBytes: Bytes?` (for binary uploads), `insecure: boolean?`, `timeoutMs: number?`, and `maxRedirects: number?` (defaults to `10`; set `0` to return `3xx` responses directly). TLS certificate verification is enabled by default; set `insecure: true` only when testing against local self-signed certificates.

A `Response` holds `status: number`, `headers: Map<string, string>`, `body: string`, and `bodyBytes: Bytes`, plus `header(name: string): string?` for case-insensitive lookup and `bytes(): Bytes` for raw binary payloads. On the server side, construct responses with `Response.text(body, status = 200)`, `Response.json(body, status = 200)`, `Response.html(body, status = 200)`, `Response.bytes(body, contentType = "application/octet-stream", status = 200)`, or `Response.redirect(location, status = 302)`.

When consuming large downloads or incremental Server-Sent Events without buffering the entire body in memory, call `fetchStream`. It resolves as soon as the response headers arrive, returning a `ResponseStream` with `status`, `headers`, `header(name)`, `readChunk(): Promise<Result<Bytes?, HttpError>>` (decoding `Transfer-Encoding: chunked` frame by frame), `readEvent(): Promise<Result<SseEvent?, HttpError>>` (parsing `event`, `data`, `id`, and `retry` fields), `close()`, and automatic RAII cleanup via `[Symbol.dispose]()`.

## Persistent HTTP/1.1 and HTTP/2 with `HttpClient`

When sending multiple requests to the same origin, open a persistent session with `HttpClient.connect(url, options)`. Over `https://`, `HttpClient` negotiates `"h2"` via TLS ALPN and automatically falls back to HTTP/1.1 keep-alive when the server selects `"http/1.1"`. Over `http://`, it defaults to HTTP/1.1 keep-alive, or pass `{ protocol: "http2" }` in `HttpClientOptions` to use cleartext prior-knowledge HTTP/2 (`h2c`). Inspect the active version with `client.protocol()` (`"http/2"` or `"http/1.1"`).

On HTTP/2 sessions, multiple calls to `client.fetch(path, options)` multiplex concurrently across streams on the single connection with RFC 7541 HPACK header compression and automatic flow-control window updates. Call `client.ping()` to check liveness and `await client.close()` to shut down cleanly.

## URL, routing, cookies, multipart, and static files

Use `Url.encode(value: string): string` and `Url.decode(value: string): string` for RFC 3986 percent-encoding, and `Url.parseQuery(query: string): Map<string, string>` to decode query strings (with or without a leading `?`). On an incoming `Request`, call `req.queryParams()` or `req.queryParam(name)` to read decoded query parameters directly.

Use `Router` to dispatch requests by HTTP method (`get`, `post`, `put`, `patch`, `delete`, `route`) with static segments, named parameters (`:id`), and trailing wildcards (`*rest`), or mount a directory directly with `router.static(prefix, rootDir)`. Each handler receives a `RouteContext` with `request`, `params`, `param(name)`, `header(name)`, and `queryParam(name)`. Unmatched methods on a known path return `405 Method Not Allowed` with an `Allow` header; customize `404` responses with `router.notFound(handler)`.

Use `Cookie.parse(header)` to parse incoming `Cookie` headers into a `Map<string, string>` and `Cookie.serialize(name, value, options)` to format `Set-Cookie` headers with `path`, `domain`, `maxAge`, `expires`, `httpOnly`, `secure`, and `sameSite`.

Use `Multipart.parse(req): Result<MultipartPart[], HttpError>` (or `Multipart.parseBytes(body, boundary)`) to parse `multipart/form-data` uploads into `{ name, filename, contentType, data }`, and `Multipart.encode(parts, boundary?): MultipartEncoded` to build `{ contentType, body }` for outbound uploads.

Use `Static.file(filePath, req)` or `Static.dir(rootDir, req, stripPrefix?)` to serve static files with automatic MIME-type detection, `ETag` / `If-None-Match` (`304 Not Modified`), byte `Range` (`206 Partial Content` / `416`), `HEAD` support, `index.html` fallback, and path-traversal protection (`403 Forbidden`).

## Serving HTTP and HTTPS with `serve` and `serveAsync`

```ts
declare function serve(
  options: ServeOptions,
  handler: (req: Request) => Response,
): Promise<Result<HttpServer, HttpError>>;

declare function serveAsync(
  options: ServeOptions,
  handler: (req: Request) => Promise<Response>,
): Promise<Result<HttpServer, HttpError>>;
```

Both `serve` and `serveAsync` bind a listening socket according to `ServeOptions` (`host: string?`, defaulting to `"127.0.0.1"`, `port: number`, and optional `tls: TlsConfig?` with PEM `{ cert, key }` file paths; pass `port: 0` to let the OS choose an ephemeral port). Without `tls`, the server accepts HTTP/1.0, HTTP/1.1 (`Connection: keep-alive`), and cleartext HTTP/2 (`h2c`) on the same port. With `tls`, it terminates TLS via `TlsListener` and negotiates `"h2"` or `"http/1.1"` automatically via ALPN. Use `serveAsync` whenever a route handler needs to `await` downstream HTTP requests, sockets, timers, or channels — on HTTP/2 connections, `serveAsync` executes multiple in-flight streams concurrently. Each handler receives a `Request` with `method`, `url`, `path`, `query`, `headers`, `body`, `bodyBytes`, `bytes()`, `header(name)`, `queryParams()`, and `queryParam(name)`.

The returned `HttpServer` exposes the actual bound `port: number`, an async `close(): Promise<void>` method that wakes idle connections and stops the accept loop cleanly, and `[Symbol.dispose]()` so the server signals shutdown automatically if it leaves scope.

```ts
import { HttpClient, HttpError, Request, Response, fetch, serveAsync } from "std/http";

async function handle(req: Request): Promise<Response> {
  if (req.method === "GET" && req.path === "/ping") {
    const name = req.queryParam("name") ?? "jolt";
    return Response.json(`{"pong":"${name}"}`);
  }
  return Response.text("Not Found", 404);
}

async function main(): Promise<Result<void, HttpError>> {
  const server = try await serveAsync({ host: "127.0.0.1", port: 0 }, (req) => handle(req.clone()));
  const base = `http://127.0.0.1:${server.port}`;

  const res = try await fetch(`${base}/ping?name=world`, { timeoutMs: 5000 });
  console.log(`${res.status} ${res.body}`);

  const client = try await HttpClient.connect(base, { protocol: "http2" });
  const replies = try await Promise.all([
    client.fetch("/ping?name=one"),
    client.fetch("/ping?name=two"),
  ]);
  console.log(`${replies[0].body} ${replies[1].body}`);

  await client.close();
  await server.close();
  return Ok();
}
```

## Streaming responses, SSE, and WebSockets

For endpoints that stream chunked responses, push Server-Sent Events, or upgrade connections to WebSockets, bind an `HttpListener` instead of `serve`. `HttpListener.bind(options)` accepts connections concurrently and delivers each parsed `HttpContext` over `listener.incoming()` (a `Channel<HttpContext>`) or directly through `await listener.accept()`. Closing the listener via `await listener.close()` stops accepting new connections and closes the incoming channel so worker loops drain cleanly.

Each `HttpContext` owns its incoming `req: Request` and the live client connection, offering four response styles on the same port:

- Complete responses via `send(response)` for regular REST routes.
- Incremental chunked streaming via `writeHead(status, headers)`, `write(text)` or `writeBytes(data)`, and `end()`.
- Server-Sent Events via `startSse(extraHeaders)` and `sendEvent({ event, data, id, retryMs })`.
- RFC 6455 WebSocket upgrades via `upgrade()`, which validates `Sec-WebSocket-Key`, sends `101 Switching Protocols`, and transfers the socket to a `WebSocket`.

On the client side, `WebSocket.connect(url, options)` connects to `ws://` and `wss://` endpoints and verifies the server's `Sec-WebSocket-Accept` handshake. Both client and server `WebSocket` instances expose `sendText(text)`, `sendBytes(data)`, `ping(payload)`, `receive(): Promise<Result<WsMessage?, HttpError>>` (handling masking, 16-bit and 64-bit payload lengths, fragmented continuation frames, and automatic `pong` replies to incoming pings, returning `Ok(null)` when the peer closes), `close(code, reason)`, and `closeCode`.

```ts
import {
  HttpContext,
  HttpError,
  HttpListener,
  Response,
  WebSocket,
  fetchStream,
} from "std/http";

async function handleContext(ctx: HttpContext): Promise<void> {
  if (ctx.req.path === "/events") {
    const _s = await ctx.startSse(null);
    const _e = await ctx.sendEvent({ event: "status", data: "ready", id: "1", retryMs: null });
    const _end = await ctx.end();
    return;
  }
  if (ctx.req.path === "/ws") {
    const wsRes = await ctx.upgrade();
    if (!wsRes.ok) {
      return;
    }
    const ws = wsRes.value;
    const msgRes = await ws.receive();
    if (msgRes.ok && msgRes.value !== null && msgRes.value.kind === "text") {
      const _w = await ws.sendText(`echo:${msgRes.value.text}`);
    }
    await ws.close();
    return;
  }
  const _ok = await ctx.send(Response.text("ok"));
}

async function serveIncoming(incoming: Channel<HttpContext>): Promise<void> {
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

async function runClient(port: number): Promise<Result<void, HttpError>> {
  const sse = try await fetchStream(`http://127.0.0.1:${port}/events`);
  const ev = try await sse.readEvent();
  if (ev !== null) {
    console.log(`${ev.event ?? "message"}: ${ev.data}`);
  }
  sse.close();

  const ws = try await WebSocket.connect(`ws://127.0.0.1:${port}/ws`);
  try await ws.sendText("hello");
  const reply = try await ws.receive();
  if (reply !== null) {
    console.log(reply.text);
  }
  await ws.close();
  return Ok();
}

async function main(): Promise<Result<void, HttpError>> {
  const listener = try await HttpListener.bind({ host: "127.0.0.1", port: 0 });
  const port = listener.port;
  const serverTask = serveIncoming(listener.incoming());
  const clientRes = await runClient(port);
  await listener.close();
  await serverTask;
  try clientRes;
  return Ok();
}
```

For lower-level TCP sockets, UDP datagrams, and raw TLS streams, see [`std/net`](net.md). For a complete REST API server with authentication and shared state, see [`examples/api_server.jt`](../../examples/api_server.jt).
