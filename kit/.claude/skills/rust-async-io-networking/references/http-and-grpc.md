# HTTP and gRPC: only what affects latency

hyper, axum and tonic in outline, limited to the settings and behaviours that change request
latency. Checked on 2026-11-27 against docs.rs for hyper 1.13.0, axum 0.8.9 and tonic 0.14.9
and the crates.io API, and again on 2026-12-07 (hyper 1.13.1, same methods and defaults). No
example in this file was compiled; the method names are from the
documentation of those versions. How to build services with these crates is outside this
skill.

HTTP is the wrong tool for a path with a budget in microseconds: every request carries header
parsing, framing and at least one task hand-off. It is the right tool for
control planes, administration, and services whose budget is in milliseconds. This file is
for the second kind.

## The stack

| Crate | Version | Role |
|---|---|---|
| `hyper` | 1.13.1 (2026-12-07), MSRV 1.63 | HTTP/1 and HTTP/2 protocol implementation, used through connection-level builders (`server::conn::http1`, `http2`) |
| `h2` | 0.4.21 | The HTTP/2 implementation under hyper |
| `axum` | 0.8.9 (2026-04-14), MSRV 1.80 | Routing and extraction on hyper and tower; `axum::serve` runs the accept loop |
| `tonic` | 0.14.9 (2026-10-29), MSRV 1.88 | gRPC over HTTP/2 on hyper. Its repository is now `grpc/grpc-rust` (the old `hyperium/tonic` address redirects) |
| `tower` | 0.5.3 | The `Service` trait and middleware (time-outs, limits, load shedding) |

axum and tonic run on Tokio. Everything in `references/tokio-runtime.md` applies to handlers:
no blocking calls, bounded queues, a deadline on every outbound call.

## Settings that matter

**`TCP_NODELAY`**

- tonic sets it by default on both sides: `Server::tcp_nodelay` and `Endpoint::tcp_nodelay`
  are documented as "Enabled by default". The server setting "is ignored when using
  `serve_with_incoming`": with your own listener you set it yourself.
- `axum::serve` does not document setting it. The documented way is
  `ListenerExt::tap_io` on the listener, calling `set_nodelay(true)` on each accepted stream.
- With hyper's connection builders you own the socket: set it after `accept` and `connect`.

**HTTP/1** (`hyper::server::conn::http1::Builder`)

- `keep_alive` (default true): connection reuse. A client that opens a connection per
  request pays a TCP handshake, and with TLS a TLS handshake, every time.
- `writev`: vectored writes or one flattened buffer. `max_buf_size`: the per-connection
  buffer limit (about 400 KB by default). `pipeline_flush` is documented as experimental.
- One request at a time per connection: concurrency needs a connection pool, and the pool
  size is a queue (bound it; measure the wait for a connection).

**HTTP/2** (`hyper::server::conn::http2::Builder`, the client builder, and tonic's
pass-through methods)

- `initial_stream_window_size`, `initial_connection_window_size`: flow-control windows.
  tonic documents the connection default as 65 535 bytes. A response or stream larger than
  the window waits for window updates from the peer; for large messages raise the windows or
  enable `adaptive_window` (tonic: `http2_adaptive_window`, default false).
- `max_concurrent_streams`: streams per connection. Requests beyond the peer's limit wait
  in the client.
- `keep_alive_interval` and `keep_alive_timeout` (tonic: `http2_keepalive_interval`,
  `http2_keepalive_timeout`): HTTP/2 pings that detect a dead connection sooner than TCP
  does.
- `max_send_buf_size`: the write buffer per stream.
- **All streams of a connection share one TCP stream.** A lost segment delays every stream
  on it, because TCP delivers in order. Several connections, or a transport without that
  coupling, are the answers when a measurement shows it.

**Limits and shedding** (tonic `Server`, tower in general)

- `timeout(d)`: a deadline on every handler. A request without a deadline occupies its slot
  for as long as a slow dependency likes.
- `concurrency_limit_per_connection(n)`: a bound on in-flight requests per connection.
- `load_shed(true)` (default disabled): when the service is not ready, answer with an error
  at once instead of queueing. Queueing under overload turns every request into a late one.

## What to measure

- **Latency at the client, as a distribution, at a fixed request rate** with coordinated
  omission accounted for (`references/measuring-and-review.md`). A closed-loop load
  generator that waits for each reply hides exactly the stalls you are looking for.
- **Time to first byte and time to last byte separately**; flow-control stalls show in the
  difference.
- **Handler time against total time.** The gap is queueing: in the runtime (`tokio-metrics`
  scheduled time), in a connection pool, or in a concurrency limit.
- **Allocations per request**, when the service is hot enough to care
  (`.claude/skills/rust-memory-allocators/references/hidden-allocations.md`).

## Sources

- docs.rs: hyper 1.13.0 (`server::conn::http1::Builder`, `server::conn::http2::Builder`,
  `client::conn::http2::Builder`), axum 0.8.9 (`serve`, `serve::ListenerExt`), tonic 0.14.9
  (`transport::Server`, `transport::Endpoint`).
- crates.io API for versions, dates, minimum Rust versions and repository addresses.
