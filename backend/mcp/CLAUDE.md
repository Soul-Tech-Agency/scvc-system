# mcp

The MCP server for the AI assistant (#57, [ADR 0001](../../docs/adr/0001-mcp-server.md), [spec](../../docs/product/features/mcp-assistant.md)). A thin adapter: MCP tool call in, API call out. It calls the API over HTTP only; it never depends on `sqlx`, `shared_kernel`, or a module crate (a test checks the manifest).

## Rules

- Transport: Streamable HTTP, stateless (`rmcp`, no sessions, JSON responses), at the path of `MCP_PUBLIC_URL`.
- Every call to the API carries the member's token and `X-Mcp-Secret: {MCP_INTROSPECTION_SECRET}`; the API refuses an assistant token without it.
- Auth: every MCP request needs `Authorization: Bearer sca_...`. The server introspects it at the API (`POST {API_INTERNAL_URL}/oauth/introspect`, form `token`, `Authorization: Bearer {MCP_INTROSPECTION_SECRET}`, RFC 7662 answer with `active`, `sub`, `company_id`, `connection_id`, `scope`, `aud`) on every request, so a revocation bites on the next call; the only cache is negative: a token the introspection rejected (keyed by its SHA-256, at most 10,000 entries) is refused without a new call for 60 s. Inactive, or `aud` not equal to `MCP_PUBLIC_URL`: 401 with `WWW-Authenticate: Bearer resource_metadata="<url>", error="invalid_token"`. No token: the same without `error`.
- Protected resource metadata (RFC 9728) at `/.well-known/oauth-protected-resource{path}` and at the root: `resource` is `MCP_PUBLIC_URL` exactly; `authorization_servers` is `API_PUBLIC_URL`.
- Tools: `whoami`, `list_read_operations`, `read`. Reads come from the embedded `openapi.json` (GET, JSON answer), minus the deny-list in `src/catalog.rs`: `staff_*`, `/employees*`, `/time-punches`, `/time-sheets*`, `finance_employee_payment_*` (A5), `auth_*`, `audit_*`, `data_export_*`, payment accounts, `party_member_*`, files and downloads, `fiscal_profile_get`, `party_company_list`, `party_user_get`, `procurement_purchase_request_person_names`, `app_*`. Any `*payment_account*` field is dropped from every answer.
- Employees' data, everywhere (A5, conservative reading): before each `read`, the server fetches the company's employee partners, removed ones included, from the API's internal `GET /assistant/employees` (`{ data: [{ id, name, document }] }`, with the member's token and `X-Mcp-Secret`, not counted in the API's limits; no cache across calls; any failure refuses the read). A read whose path or query names an employee is refused: an id in any UUID spelling (compared after parsing), a value containing an employee's name as whole words (case and accents folded: "Ana" refuses "Ana Souza", not "Santana"), or a value whose digits equal an employee's document. In every answer: an object or array item whose `id` is an employee is dropped; a field whose value is an employee's id is dropped, and with an `x_id` field every `x_*` sibling too (name, document, type), keeping the amounts; a `*name` or `*_by` field equal to an employee's name (case and accents folded), a `document`/`*_document` whose digits equal one's document, and an array string equal to an employee's id or name are dropped. A lookup answer without a `data` list refuses the read. Partners of type `employee` are also dropped from `party_partner_list`, and `type=employee` is refused.
- Minimization: list answers (`data` is an array) lose `document`, `phone`, `email`, `address` (and `*_document`, `*_phone`, `*_email`, `*_address`), `street`, `zip`, `state_registration`. One record by id keeps what the screen shows. Any token-shaped value (`sca_`, `scr_`, `scc_` anywhere in a text, `<uuid>.<secret>`) blocks the answer.
- Limits (both here and in the API, same values; the API's counter is the authority, and the introspection doesn't count there): 60 tool calls per minute per member (in the company) and per company, in memory; an API body or answer over 1 MiB gives "Peça uma página menor."; the API's 429 gives "Muitas solicitações do assistente. Tente novamente em instantes." Failed authentications (a malformed `Authorization` or an `sca_` token the introspection rejects, cached or not) count per client IP (the TCP peer): after 60 in a minute, that IP's requests with a malformed `Authorization` get 429 with `Retry-After: 60`. A well-formed `sca_` token is always introspected, so a valid one is never blocked by its IP (Claude's connectors share egress IPs); its member and company limits apply.
- A panic in a tool is answered as a tool error in pt-BR, never a hung request.
- Logs: tool, connection id, status, duration, and the API's `X-Request-Id`. Never arguments, answers, or tokens (`Identity`'s `Debug` redacts the token). The `Bearer` scheme is case-insensitive.

## Deploy

- The limits here are in memory, per instance: with several instances, or after a restart, each counts on its own. The API's counter is the authority.
- The per-IP limit uses the TCP peer address. Requests with no `Authorization` header always get the 401 that starts OAuth and never count. Behind a reverse proxy every client shares the proxy's address, so one client's failed attempts can block the others' requests with a malformed `Authorization` (never a valid token) for a minute.

## Configuration

| Variable | What |
|---|---|
| `BIND_ADDRESS` | `ip:port` to listen on |
| `MCP_PUBLIC_URL` | the MCP URL Claude connects to, e.g. `https://mcp.example.com/mcp` (also the token audience and the allowed `Host`) |
| `API_INTERNAL_URL` | the API on the internal network |
| `API_PUBLIC_URL` | the API's public URL, the authorization server |
| `MCP_INTROSPECTION_SECRET` | shared with the API, authenticates the introspection call |
