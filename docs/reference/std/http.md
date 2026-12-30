# Module `std/http`

Async HTTP/1.0, HTTP/1.1, and HTTP/2 client and server with TLS ALPN, HPACK, automatic `gzip`/`deflate` decoding, chunked streaming, Server-Sent Events (SSE), routing, cookies, multipart forms, static file serving, and RFC 6455 WebSockets. Third-party dependencies require the `net` permission in `jolt.json`.

## Import

```ts
import {
  Cookie,
  CookieOptions,
  FetchOptions,
  Http,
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
} from "std/http";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `HttpError` | Implements `Error`; fields: `kind: "invalid-url" \| "network" \| "protocol" \| "timeout" \| "other"`, `message: string` |
| `FetchOptions` | `{ method?: string?; headers?: Map<string, string>?; body?: string?; bodyBytes?: Bytes?; insecure?: boolean?; timeoutMs?: number?; maxRedirects?: number? }` (defaults: `"GET"`, `maxRedirects: 10`, TLS verified) |
| `HttpClientOptions` | Session options for `HttpClient.connect` (including `protocol: "http2"` for cleartext `h2c`, `insecure`, `timeoutMs`) |
| `ServeOptions` | `{ host?: string?; port: number; tls?: TlsConfig? }` (default `host`: `"127.0.0.1"`; `port: 0` binds an ephemeral port) |
| `TlsConfig` | `{ cert: string; key: string }` (PEM certificate and private key file paths) |
| `SseEvent` | `{ event: string?; data: string; id: string?; retryMs: number? }` |
| `CookieOptions` | `{ path?; domain?; maxAge?; expires?; httpOnly?; secure?; sameSite? }` |
| `MultipartPart` | `{ name: string; filename: string?; contentType: string?; data: Bytes }` |
| `MultipartEncoded` | `{ contentType: string; body: Bytes }` |
| `WsMessage` | `{ kind: "text" \| "bytes"; text: string; data: Bytes }` |

## Functions & Methods

### `Http` (Client & Server entry points)

| Signature | Description |
| --- | --- |
| `Http.fetch(url: string, options: FetchOptions? = null): Promise<Result<Response, HttpError>>` | Performs HTTP/HTTPS request with ALPN `"h2"` negotiation and automatic `gzip`/`deflate` decompression |
| `Http.fetchStream(url: string, options: FetchOptions? = null): Promise<Result<ResponseStream, HttpError>>` | Resolves once headers arrive for incremental chunked or SSE reading |
| `Http.serve(options: ServeOptions, handler: (req: Request) => Response): Promise<Result<HttpServer, HttpError>>` | Starts concurrent HTTP/1.0, HTTP/1.1, and HTTP/2 (`h2c` or TLS ALPN `"h2"`) server with synchronous handler |
| `Http.serveAsync(options: ServeOptions, handler: (req: Request) => Promise<Response>): Promise<Result<HttpServer, HttpError>>` | Starts HTTP/HTTPS server executing async handlers concurrently (including multiplexed HTTP/2 streams) |

### `Request`, `Response`, `ResponseStream`, and `HttpServer`

| Type | Members |
| --- | --- |
| `Request` | `method`, `url`, `path`, `query`, `headers`, `body`, `bodyBytes`, `bytes(): Bytes`, `header(name): string?`, `queryParams(): Map<string, string>`, `queryParam(name): string?` |
| `Response` | `status`, `headers`, `body`, `bodyBytes`, `header(name): string?`, `bytes(): Bytes`, `Response.text(body, status = 200)`, `Response.json(body, status = 200)`, `Response.html(body, status = 200)`, `Response.bytes(body, contentType = "application/octet-stream", status = 200)`, `Response.redirect(location, status = 302)` |
| `ResponseStream` | `status`, `headers`, `header(name)`, `readChunk(): Promise<Result<Bytes?, HttpError>>`, `readEvent(): Promise<Result<SseEvent?, HttpError>>`, `close()`, `ResponseStream.close(own s)`, `[Symbol.dispose]()` |
| `HttpServer` | `port: number`, `close(): Promise<void>`, `HttpServer.close(own s): Promise<void>`, `[Symbol.dispose]()` |

### `HttpClient` (Persistent HTTP/1.1 and HTTP/2 sessions)

| Signature | Description |
| --- | --- |
| `HttpClient.connect(url: string, options?: HttpClientOptions?): Promise<Result<HttpClient, HttpError>>` | Opens keep-alive HTTP/1.1 or multiplexed HTTP/2 (`h2` / `h2c`) session |
| `protocol(): string` | Returns active negotiated protocol (`"http/2"` or `"http/1.1"`) |
| `fetch(path: string, options?: FetchOptions?): Promise<Result<Response, HttpError>>` | Sends request over the session (multiplexed concurrently on HTTP/2) |
| `ping(): Promise<Result<void, HttpError>>` | Checks connection liveness |
| `close(): Promise<void>` / `HttpClient.close(own c): Promise<void>` | Closes session cleanly |

### `HttpListener`, `HttpContext`, and `WebSocket`

| Type | Members |
| --- | --- |
| `HttpListener` | `HttpListener.bind(options)`, `port`, `incoming(): Channel<HttpContext>`, `accept(): Promise<Result<HttpContext?, HttpError>>`, `close()`, `HttpListener.close(own l)` |
| `HttpContext` | `req: Request`, `send(response)`, `writeHead(status, headers)`, `write(text)`, `writeBytes(data)`, `end()`, `startSse(extraHeaders)`, `sendEvent(ev)`, `upgrade(): Promise<Result<WebSocket, HttpError>>`, `close()`, `HttpContext.close(own ctx)`, `[Symbol.dispose]()` |
| `WebSocket` | `WebSocket.connect(url, options?)`, `sendText(text)`, `sendBytes(data)`, `ping(payload)`, `receive(): Promise<Result<WsMessage?, HttpError>>`, `close(code?, reason?)`, `WebSocket.close(own ws, code?, reason?)`, `closeCode` |

### `Url`, `Router`, `Cookie`, `Multipart`, and `Static`

| Type | Members |
| --- | --- |
| `Url` | `Url.encode(value)`, `Url.decode(value)`, `Url.parseQuery(query): Map<string, string>` |
| `Router` | `get`, `post`, `put`, `patch`, `delete`, `route` (supporting `:param` and `*wildcard`), `static(prefix, rootDir)`, `notFound(handler)`; handlers receive `RouteContext` (`request`, `params`, `param(name)`, `header(name)`, `queryParam(name)`); returns `405` with `Allow` on method mismatch |
| `Cookie` | `Cookie.parse(header): Map<string, string>`, `Cookie.serialize(name, value, options?): string` |
| `Multipart` | `Multipart.parse(req): Result<MultipartPart[], HttpError>`, `Multipart.parseBytes(body, boundary)`, `Multipart.encode(parts, boundary?): MultipartEncoded` |
| `Static` | `Static.file(filePath, req)`, `Static.dir(rootDir, req, stripPrefix?)` (MIME types, `ETag`/`304`, byte `Range`/`206`/`416`, `HEAD`, `index.html`, path-traversal protection) |

## Example

```ts
import { Http, HttpClient, Request, Response } from "std/http";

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
