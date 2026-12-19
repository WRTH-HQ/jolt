[← `std/fs`](fs.md) · [`std` Index](README.md) · Next: [`std/io`](io.md)

# Module `std/http`

```ts
import {
  FetchOptions,
  HttpError,
  HttpServer,
  Request,
  Response,
  ServeOptions,
  decodeUrlComponent,
  encodeUrlComponent,
  fetch,
  parseQuery,
  serve,
  serveAsync,
} from "std/http";
```

`std/http` provides an async HTTP/1.1 client (supporting both plain HTTP and HTTPS over TLS) and a concurrent HTTP/1.1 server built on [`std/net`](net.md) and Jolt's native event reactor (`epoll`, `kqueue`, and `WSAPoll`). Third-party dependencies require the `net` permission in `jolt.json`.

All fallible client and server calls return `Result<T, HttpError>`, where `HttpError` exposes `kind: "invalid-url" | "network" | "protocol" | "timeout" | "other"` and `message: string`.

## Making requests with `fetch`

```ts
declare function fetch(
  url: string,
  options: FetchOptions? = null,
): Promise<Result<Response, HttpError>>;
```

`fetch` parses `url`, opens a TCP or TLS connection asynchronously, sends the HTTP request, and resolves to a `Response`. The optional `FetchOptions` object accepts `method: string?` (defaults to `"GET"`), `headers: Map<string, string>?`, `body: string?`, `bodyBytes: Bytes?` (for binary uploads), `insecure: boolean?`, `timeoutMs: number?`, and `maxRedirects: number?` (defaults to `10`; set `0` to return `3xx` responses directly). TLS certificate verification is enabled by default; set `insecure: true` only when testing against local self-signed certificates.

A `Response` holds `status: number`, `headers: Map<string, string>`, `body: string`, and `bodyBytes: Bytes`, plus `header(name: string): string?` for case-insensitive lookup and `bytes(): Bytes` for raw binary payloads. On the server side, construct responses with `Response.text(body, status = 200)`, `Response.json(body, status = 200)`, `Response.html(body, status = 200)`, `Response.bytes(body, contentType = "application/octet-stream", status = 200)`, or `Response.redirect(location, status = 302)`.

## URL and query helpers

Use `encodeUrlComponent(value: string): string` and `decodeUrlComponent(value: string): string` for RFC 3986 percent-encoding, and `parseQuery(query: string): Map<string, string>` to decode query strings (with or without a leading `?`). On an incoming `Request`, call `req.queryParams()` or `req.queryParam(name)` to read decoded query parameters directly.

## Serving HTTP with `serve` and `serveAsync`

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

Both `serve` and `serveAsync` bind a listening socket according to `ServeOptions` (`host: string?`, defaulting to `"127.0.0.1"`, and `port: number`; pass `port: 0` to let the OS choose an ephemeral port) and reuse HTTP/1.1 connections via `Connection: keep-alive` until the client or handler closes them. Use `serveAsync` whenever a route handler needs to `await` downstream HTTP requests, sockets, timers, or channels. Each handler receives a `Request` with `method`, `url`, `path`, `query`, `headers`, `body`, `bodyBytes`, `bytes()`, `header(name)`, `queryParams()`, and `queryParam(name)`.

The returned `HttpServer` exposes the actual bound `port: number`, an async `close(): Promise<void>` method that wakes idle keep-alive connections and stops the accept loop cleanly, and `[Symbol.dispose]()` so the server signals shutdown automatically if it leaves scope.

```ts
import { HttpError, Request, Response, fetch, serveAsync } from "std/http";

async function handle(req: Request): Promise<Response> {
  if (req.method === "GET" && req.path === "/ping") {
    const name = req.queryParam("name") ?? "jolt";
    return Response.json(`{"pong":"${name}"}`);
  }
  return Response.text("Not Found", 404);
}

async function main(): Promise<Result<void, HttpError>> {
  const server = try await serveAsync({ host: "127.0.0.1", port: 0 }, (req) => handle(req.clone()));

  const res = try await fetch(`http://127.0.0.1:${server.port}/ping?name=world`, {
    timeoutMs: 5000,
  });
  console.log(`${res.status} ${res.body}`);

  await server.close();
  return Ok();
}
```

For lower-level TCP sockets and raw TLS, see [`std/net`](net.md). For a complete REST API server with authentication and shared state, see [`examples/api_server.jt`](../../examples/api_server.jt).
