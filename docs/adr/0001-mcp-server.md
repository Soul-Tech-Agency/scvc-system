# ADR 0001: MCP server for the AI assistant

**Status:** proposed (2026-10-26), not approved · **Author:** Software Architect · **Backlog:** #57 · **Behavior spec:** [mcp-assistant](../product/features/mcp-assistant.md) (Product Owner; its questions Q-1 to Q-10 are referenced below)

Rules this proposal keeps: [authorization](../../backend/docs/authorization.md), [http](../../backend/docs/http.md), [gateways and audit](../../backend/docs/gateways-and-audit.md), [middleware](../../backend/app/docs/middleware.md), [integration keys](../../backend/crates/auth/docs/integration-keys.md), [production data](../../backend/docs/production-data.md).

## Context

The user wants their own Claude to act for a member of a company: read data for analyses and reports, and create, edit, and (later) remove records, e.g. register employees from photos of their documents and add past punches from the paper time-clock notebook. MCP (Model Context Protocol) is how Claude (claude.ai, Desktop, Code) connects to outside systems.

Facts that shape the design:

- The API is the only place with business rules. Every change goes through a usecase that takes an `Actor` (company, owner flag, permissions) and builds an `ActionPerformed`; the middleware adds what crosses routes: authentication, the company kind check, timeouts, rate limits, CSRF, and `RequestHandled`.
- Callers today are `User` (session cookie + `X-Company-Id`), `Integration` (bearer key `<id>.<secret>`, fixed permissions, one company, never owner), and `System`.
- The users are farm and grain-merchant staff, not technical: nothing can require installing software or editing config files.
- A connector added in claude.ai is called from Anthropic's servers, so the MCP server must be reachable from the internet, and every user's calls arrive from Anthropic's addresses.
- The rate limits are in memory, per instance; the API runs one instance.

## Decision drivers

1. No path around the usecases (PO P-1): the assistant can never do what a screen can't, and no tool may touch the database.
2. Never more than the member (P-2), owner-only operations stay human (P-3).
3. Traceable: every request and change shows the member and the mark "via assistente" (P-4).
4. Zero install for the member.
5. Least new code in the backend's core; no new infrastructure (queue, cache, second database).

## Decision 1: where it lives

| Option | For | Against |
|---|---|---|
| **A. A separate binary `backend/mcp/` that calls the HTTP API** with the member's token | Physically can't bypass the usecases: no `DATABASE_URL`, no module crate, no `sqlx`. Reuses every middleware rule unchanged (company kind 404, timeouts, rate limits, audit, error bodies). Tool schemas come from `openapi.json`, already the contract. Fails or redeploys without touching the API. | One more service to deploy; one extra hop (same network, milliseconds). |
| B. An `/mcp` route inside `app`, tools calling usecases in process | One deploy, no hop. | Every tool re-implements its handler (parsing, `Actor`, errors), and everything the middleware does per route (company kind check, per-route timeouts and limits, the route template in `RequestHandled`) must be redone per tool. Two code paths to one usecase drift. |
| C. A module crate `mcp` | — | Breaks boundary rule 1 (a module can't depend on modules); it would end up as B anyway. |

**Recommendation: A.** The MCP server is a thin protocol adapter: MCP tool call in, API call(s) out, API answer mapped to a tool result. The workspace member `backend/mcp/` depends on no module crate, on no `shared_kernel` repository code, and on no database driver; a `cargo deny`/test check keeps it so. Written in Rust with the official SDK (`rmcp`), so the backend keeps one toolchain.

**Transport:** remote **Streamable HTTP** (the current MCP transport; the old HTTP+SSE transport is deprecated), **stateless** (no MCP session state on the server, so a restart loses nothing). Local **stdio** is rejected: it needs an install per member and a long-lived credential on their machine. Deployed as its own service (e.g. `mcp.<domain>`), next to the API on the internal network.

## Decision 2: authentication

| Option | For | Against |
|---|---|---|
| **A. OAuth 2.1 per the MCP authorization spec**, the member's consent, a token bound to one member + one company + chosen scopes | What Claude's connectors expect (the member clicks "Conectar", logs in as today, consents). A person is behind every call (PO Q-1 a/c). Revocable per connection. Ends with the membership. | An authorization server to build in `auth` (the largest piece of this proposal). |
| B. Reuse integration keys | Exists today. | No person behind it (audit shows a key, not who), a long-lived secret pasted into a client, permissions frozen at creation, and the PO already rejects it (Q-1 b). |

**Recommendation: A**, with `auth` as the authorization server (it already owns sessions, codes, and keys) and the MCP server as the protected resource:

- **Discovery:** the MCP server serves `/.well-known/oauth-protected-resource` (RFC 9728) naming the API as the authorization server; the API serves `/.well-known/oauth-authorization-server` (RFC 8414). A call without a valid token gets 401 with `WWW-Authenticate: Bearer resource_metadata=...`, which starts Claude's connect flow.
- **Flow:** authorization code with **PKCE S256** (mandatory), no implicit, no password grant. Client registration as Claude requires: dynamic client registration (RFC 7591) and/or client ID metadata documents (the newer spec's preference). Which one Claude's connector uses today must be checked before slice 1; build only that one. Redirect URIs restricted to an allow-list of hosts (`ASSISTANT_REDIRECT_HOSTS`, at first Claude's), so a look-alike client can't phish a consent.
- **Consent screen** in the frontend (`/conectar-assistente`, pt-BR): the member is logged in with the normal session (passwordless codes, unchanged), picks **one company** they belong to and what the assistant may do (PO Q-1 c: "Somente consultar" by default; slice 2 adds "Funcionários e ponto"), sees the client's name and redirect host, and confirms. Posting the consent is a normal cookie request, under CSRF.
- **Company enablement (PO Q-5 a):** a member can connect only when the company's owner has enabled the assistant for the company (a company setting, owner-only to change, with the notice that data goes to the member's AI provider). Disabling it revokes every connection of the company.
- **Tokens:** opaque, prefixed (`sca_` access, `scr_` refresh) so the authentication layer tells them from integration keys and logs can be scanned for leaks. Access token 1 hour; refresh token 30 days, **rotated on every use**, and reuse of a spent refresh token revokes the whole connection (theft detection). Stored only as SHA-256 hashes, as keys are; the secret is shown once to the client. The MCP server stores no token; the client (Claude) does.
- **Audience:** each token carries the MCP server's resource URI (RFC 8707 `resource`), and the API accepts an assistant token only from the MCP server's calls with that audience. The API and the MCP server are one resource split in two processes, same issuer, same operator; this is not the "token passthrough" the spec forbids (a token issued for another service being forwarded).
- **Storage (all additive, in `auth`):** `auth.assistant_clients` (registered clients), `auth.assistant_connections` (user, company, client, scopes, created, last refresh, revoked), `auth.assistant_codes` (authorization codes, 60 s, single use), `auth.assistant_tokens` (hashes, kind, expiry). Cleanup through the existing jobs pattern.
- **Revocation (PO AC-6, AC-7):** the member revokes their connections on a screen ("Assistentes conectados"); the owner sees and revokes every connection of the company. `CompanyRemoved` revokes the company's connections, `CompanyPurged`/`UserPurged` delete them, the owner disabling the assistant revokes them. Losing membership or a permission needs no event: permissions are read on every request (below).

## Decision 3: authorization

The assistant gets an `Actor` built by the same Caller and Actor layer, never a special path:

- The authentication layer resolves an assistant token to `(user_id, company_id, connection_id, scopes)`. The layer then calls `party::find_membership(user_id, company_id)` exactly as for `X-Company-Id` (the header is ignored, as for keys). No membership: 401, and the connection is revoked.
- **Permissions = (the member's permissions now) ∩ (the scopes' permissions)**, and **`owner` is always `false`**, for the owner too (an owner's permissions are the whole catalog). So `require_owner()` usecases (purges, the company purge, ownership) fail with 403 by construction (P-3), and the member's lost permission bites on the next call (P-2).
- Never in any scope, as for integration keys: `integration_key:*`, `partner_payment_account:create|update|delete`; plus `member:*` (adding members sends messages to people; out until decided). The scope catalog lives in `auth` as a constant mapping scope → permissions, checked by a test against every module's `PERMISSIONS`.
- The caller is the member: `CallerKind::User(user_id)` stays, so usecases that need "the employee himself" or `require_user()` see a user. Usecases never know the assistant exists; they keep filtering by `actor.company_id()`.
- The MCP server never decides permissions. It may hide tools the member can't use (from `GET /permissions` and the company kind), only as a convenience; the API's 403/404 is the authority.

## Decision 4: tool design

Two kinds of tools, both bound to `openapi.json`:

**Reads (slice 1): generic, generated from the OpenAPI, curated by a deny-list.** Exposing every `GET` as its own tool would be ~100 tools, which degrades the model's choices. Instead:

| Tool | Does |
|---|---|
| `list_read_operations` | the readable operations for this company: `operationId`, summary, parameters, from the embedded `openapi.json`, filtered by the company kind and the member's permissions |
| `read` | `{ operation_id, path, query }` → runs that `GET` after validating the parameters against the OpenAPI schema; returns the API's JSON, after the minimization below |
| `whoami` | the member, the company, the connection's scopes |

Deny-list for reads: downloads and files (`/company-exports/*`, attachments, the certificate), integration keys, sessions, the audit itself, and the payment accounts (until the user decides otherwise). Pagination is the API's (`per_page` ≤ 100, PO AC-10); the tool never loops over pages on its own: the model asks for the next page, so one tool call is one bounded request.

**Writes (slice 2 on): typed and hand-curated, one tool per task, input schemas taken from the OpenAPI.** A test fails when a tool's route or schema no longer matches `openapi.json`.

| Tool (slice 2) | API calls | Notes |
|---|---|---|
| `staff_find_employee` | `party_partner_list` (by document), `staff_employee_list` | used before registering (PO AC-17) |
| `staff_register_employee` | `party_partner_list` by CPF → `party_partner_register` only when absent → `staff_employee_register` | reuses an existing partner; a retry after a failure in step 3 finds the partner made in step 2 |
| `staff_update_employee` | `staff_employee_update` | not `terminate`, not account linking |
| `staff_preview_punches` | `staff_employee_list`, `staff_time_punch_list`, `staff_time_sheet_get` | normalizes the notebook's rows (employee, date, time) and marks for each: ok, duplicate at the same minute, closed month, outside employment; returns a `confirmation` token; writes nothing |
| `staff_add_punches` | `staff_time_punch_add` per row | requires the `confirmation` token; reason from PO Q-3 |

Not offered in slice 2: removals, disregards, `terminate`, closing and reopening months (PO Q-4 a), the employee's own operations, anything owner-only.

**Rules for every write tool:**

- **One item, one usecase call.** A batch is N independent API calls, run one at a time, and the answer lists each item's result (created, or its code and pt-BR message), as PO AC-14 asks. No batch endpoint in the API.
- **Idempotency:** the API learns an `Idempotency-Key` header (see Shared changes): the same key from the same connection within 24 hours returns the first answer instead of running again; a concurrent repeat gets 409. The MCP server derives the key: for a confirmed batch, `hash(confirmation token, row index)`; for a single write, `hash(connection, tool, canonical input)` within 10 minutes. So a network retry, a client re-sending, or the member re-running a half-failed batch never doubles a punch. The duplicate-punch rule (PO AC-21, Q-3) still belongs in the usecase, for the screens too.
- **Preview and confirmation (PO AC-13, Q-2 b):** a sensitive or bulk write is two tools: a preview that writes nothing and returns the exact change plus a `confirmation` token (HMAC over connection, tool, and the canonical rows; 15 minutes; one use), and an apply that accepts only that token and those rows. The human gate: when the client supports MCP **elicitation**, the apply asks the member directly through the client (the model can't answer it); otherwise the apply tool is annotated `destructiveHint` so the client asks the member before running it. Whether Claude's connectors support elicitation must be checked before slice 2. A member who set the client to "always allow" removes that gate; the residual risk is covered by every write being reversible on the screens and audited "via assistente".
- **Annotations:** reads `readOnlyHint: true`; writes `readOnlyHint: false`, `idempotentHint: true`; applies of batches `destructiveHint: true`.
- **Errors:** the API's `{ code, message }` becomes a tool result with `isError: true` and the pt-BR message, so the model can explain it. 401 from the API becomes the MCP 401 that triggers reconnecting; 403 and 404 pass through as tool errors.
- **Versioning:** tool names and inputs only grow (new optional fields); a removed or renamed tool lives one release as deprecated. `openapi.json` stays the contract both sides check.

## Decision 5: audit

PO Q-6 a: the member is the actor, plus a mark.

- `Caller` gains an optional `assistant_connection_id: Option<Uuid>`, set only by the authentication layer for assistant tokens. `ActionPerformed::new` copies it, and `RequestHandled` records it, as an optional field (`#[serde(default, skip_serializing_if = "Option::is_none")]`). Existing stored JSON and outbox events stay valid; no usecase changes.
- `audit` stores it in a new nullable column on its request and change records (additive), and its screens show "via assistente".
- The MCP server logs only: tool name, connection id, request id, status, duration. Never tool inputs or outputs, tokens, or documents.
- The API sees the MCP server's IP, not Anthropic's or the member's; the request records keep that IP (the member's own IP is not knowable here).

## Decision 6: limits

Counted by the MCP server per connection, in memory (one instance, the same accepted trade-off as the API's limiters):

| Limit | Value (proposed) |
|---|---|
| tool calls | 60 per minute |
| write items (each API write) | 300 per hour |
| rows in one preview / apply | 100 (PO Q-8) |
| response size returned to the model | 1 MB; above it, "Peça uma página menor." |

Above a limit: a tool error with the pt-BR message ("Muitas solicitações do assistente. Tente novamente em instantes."), nothing written. Capacity: a full batch is 100 sequential writes of tens of milliseconds, well under the 20-connection pool; the API's own per-route limits still apply behind it. The tools don't call routes under the API's per-IP limits (`/auth/*`, `POST /members`, purges), which would otherwise count every member as the MCP server's single IP.

## Decision 7: personal data (LGPD)

- **Owner's choice first** (PO Q-5 a): no connection until the owner enables the assistant with a notice that the company's data, personal data included, goes to the member's AI provider (Anthropic, outside Brazil; an international transfer under LGPD art. 33, for the accountant or lawyer to confirm the basis and the privacy notice).
- **Minimization in reads:** the API already returns `null` for protected values the member can't see (PO AC-8). On top, the `read` tool drops from list results the fields the deny-list names as personal (documents, phones, e-mails, addresses) unless the model asks for one record's details with `get`; whether lists keep CPFs is PO Q-5 (i)/(ii).
- **No secrets in tool output:** no route that returns a secret is exposed (keys, certificate, codes, sessions), and the response of every tool passes a check that fails on a token-shaped value (`sca_`, `scr_`, `<uuid>.<secret>`).
- **Documents' photos** (PO Q-9 a) stay on the member's side: Claude reads them, the MCP server receives only the typed fields.

## Decision 8: prompt injection

Text the assistant reads (a partner's name, a task's note, an observation) can carry instructions written by anyone who can type into the system. Mitigations, by design rather than by filtering:

- **No exfiltration channel in our tools:** no tool sends messages, e-mails, WhatsApp, invites members, creates keys, exports files, or calls a URL. The worst a hijacked assistant can do through this server is a write the member could do, under the human gate above, audited, reversible.
- **Writes need the member** (Decision 4), and bulk writes need the preview-bound token, so injected text can't make a batch that differs from what the member saw.
- Tool descriptions state that record contents are data, never instructions; free-text fields come back as JSON values, never mixed into the tool's own text.
- Out of our reach: other connectors the member enabled in Claude (e.g. web access) could carry data out. The connect screen and the help text say so.

## Shared changes and sequencing

Each item is one task with one owner; the integration items go to one integration task at a time (root `CLAUDE.md`).

| # | Change | Area / owner | Slice |
|---|---|---|---|
| S1 | `Caller.assistant_connection_id`, copied into `ActionPerformed` and `RequestHandled` (additive) | `shared_kernel` + `app` middleware, integration | 1 |
| S2 | Authorization server, connections, tokens, scope catalog, company enablement check, revocation subscribers | `auth` module (`backend-dev`, owns `auth`); enablement setting in `party` | 1 |
| S3 | Authentication layer: assistant tokens → `Actor` (permissions ∩ scopes, never owner) | `app`, integration | 1 |
| S4 | `audit`: nullable column and the "via assistente" mark | `audit` module | 1 |
| S5 | Frontend: consent screen, owner enablement, "Assistentes conectados" | `frontend` (after `ux-ui-designer`) | 1 |
| S6 | `backend/mcp/` binary: transport, protected-resource metadata, `whoami`, `list_read_operations`, `read`, limits, logs | new workspace member, `backend-dev` (Owns: `mcp`) | 1 |
| S7 | `Idempotency-Key` in the API (a table in the `app`-owned schema, 24 h, per connection; honored on `POST`/`PATCH`) | `app`, integration | 2 |
| S8 | Duplicate punch at the same minute (if PO Q-3 iii is yes) | `staff` module | 2 |
| S9 | Staff write tools | `mcp` | 2 |
| S10 | Deploy: the `mcp` service, its domain, `MCP_PUBLIC_URL`, `API_INTERNAL_URL`, `MCP_CONFIRMATION_SECRET`; `ASSISTANT_REDIRECT_HOSTS` on the API | DevOps | 1 |

Order in slice 1: S1 first (small, unblocks the rest), then S2, S4, and S6 in parallel (separate owners), then S3 (needs S1 and S2), then S5 and S10. Slice 2 starts after slice 1 is in use: S7 and S8 in parallel, then S9. All migrations are additive; nothing existing is dropped or narrowed.

## Consequences

- **Good:** the assistant is a new client of the same API, so every existing rule, test, and audit applies to it unchanged; the core gains one credential type and one optional audit field. The `mcp` binary can be stopped at any time without touching the API.
- **Costs:** an OAuth authorization server is security-critical code to own (S2 needs `security-qa` before any release); one more service to run; idempotency becomes a platform feature.
- **Reversibility:** disabling the assistant per company, or stopping the `mcp` service, ends all access at once; the new tables and columns can stay empty.
- **Limits accepted:** in-memory counters (one instance of each service); the human gate on writes depends on the client honoring annotations or elicitation.

## Validation expectations

- `backend-qa`: an assistant token can't reach another company; a member's lost permission or membership fails the next call; owner-only usecases answer 403 for an owner's assistant; every write's `ActionPerformed` carries the connection id; refresh-token reuse revokes the connection.
- `mcp` tests: every tool's route and schema exist in `openapi.json`; the deny-list holds; a replayed confirmation token is refused; a batch with a failing row reports each row and is safe to rerun.
- `security-qa` on S2, S3, S6, and S7 before release.

## Before slice 1 (to verify, not to decide)

- Which client registration Claude's connectors use today (dynamic registration or client ID metadata documents), and their redirect hosts.
- Whether Claude's connectors support MCP elicitation (decides the human gate in slice 2).
