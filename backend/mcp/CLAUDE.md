# mcp

The MCP server for the AI assistant (#57, [ADR 0001](../../docs/adr/0001-mcp-server.md), [spec](../../docs/product/features/mcp-assistant.md)). A thin adapter: MCP tool call in, API call out. It calls the API over HTTP only; it never depends on `sqlx`, `shared_kernel`, or a module crate (a test checks the manifest).

## Rules

- Transport: Streamable HTTP, stateless (`rmcp`, no sessions, JSON responses), at the path of `MCP_PUBLIC_URL`.
- Auth: every MCP request needs `Authorization: Bearer sca_...`. The server introspects it at the API (`POST {API_INTERNAL_URL}/oauth/introspect`, form `token`, `Authorization: Bearer {MCP_INTROSPECTION_SECRET}`, RFC 7662 answer with `active`, `sub`, `company_id`, `connection_id`, `scope`, `aud`) on every request, with no cache, so a revocation bites on the next call. Inactive, or `aud` not equal to `MCP_PUBLIC_URL`: 401 with `WWW-Authenticate: Bearer resource_metadata="<url>", error="invalid_token"`. No token: the same without `error`.
- Protected resource metadata (RFC 9728) at `/.well-known/oauth-protected-resource{path}` and at the root: `resource` is `MCP_PUBLIC_URL` exactly; `authorization_servers` is `API_PUBLIC_URL`.
- Tools: `whoami`, `list_read_operations`, `read`. Reads come from the embedded `openapi.json` (GET, JSON answer), minus the deny-list in `src/catalog.rs`: `staff_*`, `/employees*`, `/time-punches`, `/time-sheets*`, `finance_employee_payment_*` (A5), `auth_*`, `audit_*`, `data_export_*`, payment accounts, `party_member_*`, files and downloads, `fiscal_profile_get`, `party_company_list`, `party_user_get`, `app_*`.
- Employees' data, everywhere (A5, conservative reading): before each `read`, the server lists the company's partners of type `employee` (`GET /partners?type=employee`, up to 20 pages, no cache across calls; a 403 or more pages refuse the read). A read whose path or query names an employee is refused. In every answer: an object or array item whose `id` is an employee is dropped; a field whose value is an employee's id is dropped, and with an `x_id` field every `x_*` sibling too (name, document, type), keeping the amounts; a `*name` field equal to an employee's name and a `document`/`*_document` equal to one's document are dropped. Partners of type `employee` are also dropped from `party_partner_list`, and `type=employee` is refused.
- Minimization: list answers (`data` is an array) lose `document`, `phone`, `email`, `address` (and `*_document`, `*_phone`, `*_email`, `*_address`), `street`, `zip`, `state_registration`. One record by id keeps what the screen shows. Any token-shaped value (`sca_`, `scr_`, `scc_`, `<uuid>.<secret>`) blocks the answer.
- Limits (both here and in the API, same values; the API's counter is the authority, and the introspection doesn't count there): 60 tool calls per minute per member (in the company) and per company, in memory; an API body or answer over 1 MiB gives "Peça uma página menor."; the API's 429 gives "Muitas solicitações do assistente. Tente novamente em instantes."
- Logs: tool, connection id, status, duration, and the API's `X-Request-Id`. Never arguments, answers, or tokens.

## Configuration

| Variable | What |
|---|---|
| `BIND_ADDRESS` | `ip:port` to listen on |
| `MCP_PUBLIC_URL` | the MCP URL Claude connects to, e.g. `https://mcp.example.com/mcp` (also the token audience and the allowed `Host`) |
| `API_INTERNAL_URL` | the API on the internal network |
| `API_PUBLIC_URL` | the API's public URL, the authorization server |
| `MCP_INTROSPECTION_SECRET` | shared with the API, authenticates the introspection call |

## Pending

- The introspection endpoint and its secret are this server's proposal to S2/S3; the API side isn't built yet.
