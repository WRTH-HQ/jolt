[← `std/fs`](fs.md) · [`std` Index](README.md) · Next: [`std/io`](io.md)

# Module `std/http`

```ts
import {
  fetch,
  serve,
  Request,
  Response,
  FetchOptions,
  ServeOptions,
  HttpServer,
  HttpError,
} from "std/http";
```

`std/http` provides an async HTTP/1.1 client (supporting both plain HTTP and HTTPS over TLS) and a concurrent HTTP server built on [`std/net`](net.md) and Jolt's native event reactor (`epoll`, `kqueue`, and `WSAPoll`). Third-party dependencies require the `net` permission in `jolt.json`.

All fallible client and server calls return `Result<T, HttpError>`, where `HttpError` exposes `kind: "invalid-url" | "network" | "protocol" | "other"` and `message: string`.

## Making requests with `fetch`

```ts
declare function fetch(
  url: string,
  options: FetchOptions? = null,
): Promise<Result<Response, HttpError>>;
```

`fetch` parses `url`, opens a TCP or TLS connection asynchronously, sends the HTTP request, and resolves to a `Response`. The optional `FetchOptions` object accepts `method: string?` (defaults to `"GET"`), `headers: Map<string, string>?`, `body: string?`, and `insecure: boolean?`. TLS certificate verification is enabled by default; set `insecure: true` only when testing against local self-signed certificates.

A `Response` holds `status: number`, `headers: Map<string, string>`, and `body: string`, plus `header(name: string): string?` for case-insensitive lookup. On the server side, you can construct responses concisely using `Response.text(body, status = 200)`, `Response.json(body, status = 200)`, or `Response.html(body, status = 200)`.

## Serving HTTP with `serve`

```ts
declare function serve(
  options: ServeOptions,
  handler: (req: Request) => Response,
): Promise<Result<HttpServer, HttpError>>;
```

`serve` binds a listening socket according to `ServeOptions` (`host: string?`, defaulting to `"127.0.0.1"`, and `port: number`; pass `port: 0` to let the OS choose an available ephemeral port). Each incoming request is dispatched concurrently to `handler`, receiving a `Request` with `method`, `url`, `path`, `query`, `headers`, `body`, and case-insensitive `header(name)`.

The returned `HttpServer` exposes the actual bound `port: number`, an async `close(): Promise<void>` method that stops the accept loop cleanly, and `[Symbol.dispose]()` so the server automatically signals shutdown if it leaves scope.

```ts
import { fetch, serve, Response, HttpError } from "std/http";

async function main(): Promise<Result<void, HttpError>> {
  const server = try await serve({ host: "127.0.0.1", port: 0 }, (req) => {
    if (req.method === "GET" && req.path === "/ping") {
      return Response.json("{\"pong\":true}");
    }
    return Response.text("Not Found", 404);
  });

  const res = try await fetch(`http://127.0.0.1:${server.port}/ping`);
  console.log(`${res.status} ${res.body}`);

  await server.close();
  return Ok();
}
```

For lower-level TCP sockets and raw TLS, see [`std/net`](net.md). For a complete REST API server with authentication and shared state, see [`examples/api_server.jt`](../../examples/api_server.jt).
