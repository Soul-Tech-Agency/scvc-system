# Startup, server, and deploy

## Startup

1. Read the configuration from the environment; a missing or invalid required variable stops the startup with a clear message.
2. Create the `PgPool` (at most `DATABASE_MAX_CONNECTIONS` connections, 20 by default and never below 10: the dispatcher's `LISTEN` and every job run's advisory lock each hold one, and the requests need the rest), run `app`'s migrations, then each module's `migrate`.
3. Build the permission catalog: every module's `PERMISSIONS`, concatenated. `GET /permissions` serves it to logged-in users, as codes only (`{ "data": ["company:update", ...] }`); the pt-BR labels live in the frontend.
4. Build the adapters and gateways, each module's router and subscribers, and the merged OpenAPI spec. The gateways shared by several parts are built once, before connecting to the database (`gateways::Gateways`): one kernel `FileStorage` (`S3FileStorage`, or the local folder in development; see Environment variables in `app/CLAUDE.md` and `crates/shared_kernel/docs/file-storage.md`), used by `data_export`'s router, subscribers, and jobs, and by `tasks`' router and its `CompanyPurged` subscriber; and `fiscal::FiscalGateways` (the NF-e engine and the certificate cipher), used by `fiscal`'s router and the notes-in-processing job; and, with the cameras on, `monitoring::MediaMtxGateway` (the media server's Control API over the tailnet, through `MEDIA_PROXY_URL`), used by `monitoring`'s router, its `CompanyRemoved` subscriber, and the stream watch.
   - The NF-e engine needs the ICP-Brasil root certificates bundled in `crates/fiscal/certs/icp-brasil` at build time. Without them, production stops the startup with a message saying so; development starts with a warning in the log, without `fiscal`'s routes (they answer 404 `not_found`) and without the notes-in-processing job. `fiscal`'s migrations, subscribers, and the certificate expiry job run either way.
5. Start the dispatcher and the jobs, then serve; with the cameras on, also serve the internal media listener (`MEDIA_INTERNAL_BIND_ADDRESS`, see The internal media listener in `app/docs/middleware.md`), a second server with the same timeouts and the same graceful shutdown. With the cameras off, `monitoring`'s migrations, its `CompanyRemoved`/`CompanyPurged` subscribers, its export source, and the stream event cleanup job still run; its routes aren't mounted (404), and there is no internal listener and no stream watch. On `SIGTERM`, stop accepting requests, finish the ones in progress for at most 30 seconds, then close the connections still open (an upload still arriving or a slow .zip download is cut there; a photo or video cut this way stores nothing, and the device sends it again), and stop the dispatcher and the jobs.

The server (`server.rs`, hyper's HTTP/1.1 server; the proxy in front speaks HTTP/1.1 to the API, and nothing uses HTTP/2) closes a connection whose request headers don't arrive whole within 10 seconds, so a slow client can't hold connections open. The same 10 seconds also close a connection left idle between two requests, so the proxy's idle timeout for its connections to the API must be shorter; otherwise the proxy may send a request on a connection the API is closing and answer 502.

Hyper answers some malformed requests itself, before the router: a request whose headers pass its size limit (431) and one it can't parse (400). Those answers carry no error body, no `X-Request-Id` and none of the response headers in `app/docs/middleware.md`, and aren't recorded in `RequestHandled`; this is accepted.

How long a request may take once its headers arrived is the Timeout layer's (see `app/docs/middleware.md`).

**Deploy:**
- Traefik's `serversTransport.forwardingTimeouts.idleConnTimeout` (90 seconds by default) must be below the API's 10-second header-read timeout, e.g., 5 seconds.
- The API's port is never published: only Traefik reaches it, on the internal network. A client that reached the API directly could write its own `X-Forwarded-For` and `CF-Connecting-IP`.
- The orchestrator's stop grace period (the time between `SIGTERM` and `SIGKILL`) must be at least 40 seconds: it covers the 30-second deadline for the connections, plus stopping the dispatcher and the jobs. A job run or a dispatcher batch still in progress is awaited without a bound, so a long one may still meet the `SIGKILL`. That is safe: a job's work and a batch are transactional, so a killed one rolls back and runs again later (an event goes back to the queue, and its subscribers' inboxes make the second delivery harmless).

Run with a command (`requeue-failed`, see `app/docs/outbox-dispatcher.md`; `export-openapi`, see `app/docs/openapi.md`), the binary runs it and exits instead of serving.

Logs use `tracing`. `GET /health` answers 200 when `SELECT 1` works; it sits outside the middleware, so health checks are never audited.
