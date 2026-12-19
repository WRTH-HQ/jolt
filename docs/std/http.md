[← `std/fs`](fs.md) · [`std` Index](README.md) · [`std/io` →](io.md)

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

**Permission required for third-party dependencies:** `net`

Async HTTP/1.1 client (with HTTPS/TLS support) and multi-core HTTP server built on top of `std/net` and Jolt's native event reactor (`epoll` / `kqueue` / `WSAPoll`).

---

## Error Type

### Class `HttpError`

| Field | Type | Description |
| --- | --- | --- |
| `kind` | `"invalid-url" \| "network" \| "protocol" \| "other"` | Failure classification. |
| `message` | `string` | Human-readable error details. |

---

## Types & Classes

### Class `Request`

| Member | Type | Description |
| --- | --- | --- |
| `method` | `string` | HTTP verb (e.g. `"GET"`, `"POST"`). |
| `url` | `string` | Raw request target including query string. |
| `path` | `string` | URL path without query string. |
| `query` | `string` | Query string without leading `?`. |
| `headers` | `Map<string, string>` | Request headers. |
| `body` | `string` | Request body text. |
| `header(name: string): string?` | Method | Case-insensitive header lookup. |

### Class `Response`

| Member | Type | Description |
| --- | --- | --- |
| `status` | `number` | HTTP status code (e.g. `200`, `404`). |
| `headers` | `Map<string, string>` | Response headers. |
| `body` | `string` | Response body text. |
| `header(name: string): string?` | Method | Case-insensitive header lookup. |
| `Response.text(body: string, status?: number): Response` | Static | Creates a `text/plain; charset=utf-8` response (default `200`). |
| `Response.json(body: string, status?: number): Response` | Static | Creates an `application/json; charset=utf-8` response (default `200`). |
| `Response.html(body: string, status?: number): Response` | Static | Creates a `text/html; charset=utf-8` response (default `200`). |

### Type `FetchOptions`

```ts
type FetchOptions = {
  method: string?;
  headers: Map<string, string>?;
  body: string?;
  insecure: boolean?;
};
```

Set `insecure: true` only for self-signed development certificates; TLS certificate verification is enforced by default.

### Type `ServeOptions`

```ts
type ServeOptions = {
  host: string?;
  port: number;
};
```

Passing `port: 0` binds an ephemeral OS-assigned port, readable from `server.port`.

### Class `HttpServer`

| Member | Type | Description |
| --- | --- | --- |
| `port` | `number` | Bound listening port. |
| `async close(): Promise<void>` | Method | Gracefully stops accepting requests and waits for the accept loop to exit. |
| `[Symbol.dispose](): void` | Method | Automatically signals shutdown when the server leaves scope. |

---

## Functions

| Signature | Description |
| --- | --- |
| `async fetch(url: string, options?: FetchOptions?): Promise<Result<Response, HttpError>>` | Performs an async HTTP or HTTPS request. |
| `async serve(options: ServeOptions, handler: (req: Request) => Response): Promise<Result<HttpServer, HttpError>>` | Starts an async HTTP server dispatching each connection concurrently. |

---

## Example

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

---

## See Also

- [`std/net`](net.md) — lower-level TCP sockets and TLS
- [`std/json`](json.md) — typed JSON request/response parsing
- [`examples/api_server.jt`](../../examples/api_server.jt)
