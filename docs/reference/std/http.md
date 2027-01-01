# Module `std/http`

Async HTTP/1.0, HTTP/1.1, and HTTP/2 client and server with TLS ALPN, HPACK, automatic `gzip`/`deflate` decoding, chunked streaming, Server-Sent Events (SSE), routing, cookies, multipart forms, static file serving, and RFC 6455 WebSockets. Third-party dependencies require the `net` permission in `jolt.json`.

## Import

```ts
import {
  Cookie,
  Http,
  HttpError,
  Multipart,
  Request,
  Response,
  ResponseStream,
  RouteContext,
  Router,
  SseEvent,
  Static,
  Url,
  Ws,
} from "std/http";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `HttpError` | Implements `Error`; fields: `kind: "invalid-url" \| "network" \| "protocol" \| "timeout" \| "other"`, `message: string` |
| `Http.FetchOptions` | `{ method?: string?; headers?: Map<string, string>?; body?: string?; bodyBytes?: Bytes?; insecure?: boolean?; timeoutMs?: number?; maxRedirects?: number? }` (defaults: `"GET"`, `maxRedirects: 10`, TLS verified) |
| `Http.ClientOptions` | Session options for `Http.connect` (including `protocol: "http2"` for cleartext `h2c`, `insecure`, `timeoutMs`) |
| `Http.ServeOptions` | `{ host?: string?; port: number; tls?: Http.TlsConfig? }` (default `host`: `"127.0.0.1"`; `port: 0` binds an ephemeral port) |
| `Http.TlsConfig` | `{ cert: string; key: string }` (PEM certificate and private key file paths) |
| `SseEvent` | `{ event: string?; data: string; id: string?; retryMs: number? }` |
| `Cookie.Options` | `{ path?; domain?; maxAge?; expires?; httpOnly?; secure?; sameSite? }` |
| `Multipart.Part` | `{ name: string; filename: string?; contentType: string?; data: Bytes }` |
| `Multipart.Encoded` | `{ contentType: string; body: Bytes }` |
| `Ws.Message` | `{ kind: "text" \| "binary"; text: string; data: Bytes }` |
| `Ws.Options` | `{ headers?: Map<string, string>?; insecure?: boolean? }` |

## Functions & Methods

### `Http` (Client & Server entry points)

| Signature | Description |
| --- | --- |
| `Http.fetch(url: string, options: Http.FetchOptions? = null): Promise<Result<Response, HttpError>>` | Performs HTTP/HTTPS request with ALPN `"h2"` negotiation and automatic `gzip`/`deflate` decompression |
| `Http.fetchStream(url: string, options: Http.FetchOptions? = null): Promise<Result<ResponseStream, HttpError>>` | Resolves once headers arrive for incremental chunked or SSE reading |
| `Http.connect(url: string, options: Http.ClientOptions? = null): Promise<Result<Http.Client, HttpError>>` | Opens persistent keep-alive HTTP/1.1 or multiplexed HTTP/2 (`h2` / `h2c`) session |
| `Http.serve(options: Http.ServeOptions, handler: (req: Request) => Response): Promise<Result<Http.Server, HttpError>>` | Starts concurrent HTTP/1.0, HTTP/1.1, and HTTP/2 (`h2c` or TLS ALPN `"h2"`) server with synchronous handler |
| `Http.serveAsync(options: Http.ServeOptions, handler: (req: Request) => Promise<Response>): Promise<Result<Http.Server, HttpError>>` | Starts HTTP/HTTPS server executing async handlers concurrently (including multiplexed HTTP/2 streams) |
| `Http.listen(options: Http.ServeOptions): Promise<Result<Http.Listener, HttpError>>` | Binds a streaming HTTP listener yielding `Http.Context` exchanges for SSE and WebSocket upgrades |

### `Request`, `Response`, `ResponseStream`, and `Http.Server`

| Type | Members |
| --- | --- |
| `Request` | `method`, `url`, `path`, `query`, `headers`, `body`, `bodyBytes`, `bytes(): Bytes`, `header(name): string?`, `queryParams(): Map<string, string>`, `queryParam(name): string?` |
| `Response` | `status`, `headers`, `body`, `bodyBytes`, `header(name): string?`, `bytes(): Bytes`, `Response.text(body, status = 200)`, `Response.json(body, status = 200)`, `Response.html(body, status = 200)`, `Response.bytes(body, contentType = "application/octet-stream", status = 200)`, `Response.redirect(location, status = 302)` |
| `ResponseStream` | `status`, `headers`, `header(name)`, `readChunk(): Promise<Result<Bytes?, HttpError>>`, `readEvent(): Promise<Result<SseEvent?, HttpError>>`, `close()`, `ResponseStream.close(own s)`, `[Symbol.dispose]()` |
| `Http.Server` | `port: number`, `close(): Promise<void>`, `Http.Server.close(own s): Promise<void>`, `[Symbol.dispose]()` |

### `Http.Client` (Persistent HTTP/1.1 and HTTP/2 sessions)

| Signature | Description |
| --- | --- |
| `protocol(): string` | Returns active negotiated protocol (`"http/2"` or `"http/1.1"`) |
| `fetch(path: string, options?: Http.FetchOptions?): Promise<Result<Response, HttpError>>` | Sends request over the session (multiplexed concurrently on HTTP/2) |
| `ping(): Promise<Result<void, HttpError>>` | Checks connection liveness |
| `close(): Promise<void>` | Closes session cleanly |

### `Http.Listener`, `Http.Context`, and `Ws`

| Type | Members |
| --- | --- |
| `Http.Listener` | `port`, `incoming(): Channel<Http.Context>`, `accept(): Promise<Http.Context?>`, `close()` |
| `Http.Context` | `req: Request`, `send(response)`, `writeHead(status, headers)`, `write(text)`, `writeBytes(data)`, `end()`, `startSse(extraHeaders)`, `sendEvent(ev)`, `upgrade(): Promise<Result<Ws.Socket, HttpError>>`, `close()`, `[Symbol.dispose]()` |
| `Ws` / `Ws.Socket` | `Ws.connect(url, options?)`, `sendText(text)`, `sendBytes(data)`, `ping(payload)`, `receive(): Promise<Result<Ws.Message?, HttpError>>`, `close(code?, reason?)`, `Ws.Socket.close(own ws, code?, reason?)`, `closeCode` |

### `Url`, `Router`, `Cookie`, `Multipart`, and `Static`

| Type | Members |
| --- | --- |
| `Url` | `Url.encode(value)`, `Url.decode(value)`, `Url.parseQuery(query): Map<string, string>` |
| `Router` | `get`, `post`, `put`, `patch`, `delete`, `route` (supporting `:param` and `*wildcard`), `static(prefix, rootDir)`, `notFound(handler)`; handlers receive `RouteContext` (`request`, `params`, `param(name)`, `header(name)`, `queryParam(name)`); returns `405` with `Allow` on method mismatch |
| `Cookie` | `Cookie.parse(header): Map<string, string>`, `Cookie.serialize(name, value, options?: Cookie.Options?): string` |
| `Multipart` | `Multipart.parse(req): Result<Multipart.Part[], HttpError>`, `Multipart.parseBytes(body, boundary)`, `Multipart.encode(parts, boundary?): Multipart.Encoded` |
| `Static` | `Static.file(filePath, req)`, `Static.dir(rootDir, req, stripPrefix?)` (MIME types, `ETag`/`304`, byte `Range`/`206`/`416`, `HEAD`, `index.html`, path-traversal protection) |

## Example

```ts
import { Http, Request, Response } from "std/http";

async function handle(req: Request): Promise<Response> {
  if (req.method === "GET" && req.path === "/ping") {
    const name = req.queryParam("name") ?? "jolt";
    return Response.json(`{"pong":"${name}"}`);
  }
  return Response.text("Not Found", 404);
}

async function main(): Promise<Result<void, Error>> {
  const server = try await Http.serveAsync(
    { host: "127.0.0.1", port: 0 },
    (req) => handle(req.clone()),
  );
  const base = `http://127.0.0.1:${server.port}`;

  const res = try await Http.fetch(`${base}/ping?name=world`, { timeoutMs: 5000 });
  console.log(`${res.status} ${res.body}`);

  const client = try await Http.connect(base, { protocol: "http2" });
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
