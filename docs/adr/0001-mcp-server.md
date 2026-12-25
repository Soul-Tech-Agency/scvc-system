# ADR 0001: MCP server for the AI assistant

**Amended by:** [ADR 0004](0004-mcp-full-access.md) (full access, 2026-10-28), [ADR 0005](0005-mcp-multi-company-connection.md) (several companies per connection, accepted 2026-10-28) · **Status:** accepted (2026-10-26, user; [decisions](../delivery/decisions.md), "2026-10-26 (afternoon, user): MCP assistant (#57)"), not built · **Author:** Software Architect · **Backlog:** #57 · **Behavior spec:** [mcp-assistant](../product/features/mcp-assistant.md) (Product Owner; its questions Q-1 to Q-10 are referenced below)

Rules this proposal keeps: [authorization](../../backend/docs/authorization.md), [http](../../backend/docs/http.md), [gateways and audit](../../backend/docs/gateways-and-audit.md), [middleware](../../backend/app/docs/middleware.md), [integration keys](../../backend/crates/auth/docs/integration-keys.md), [production data](../../backend/docs/production-data.md).

## Context

The user wants their own Claude to act for a member of a company: read data for analyses and reports, and create, edit, and (later) remove records, e.g. register employees from photos of their documents and add past punches from the paper time-clock notebook. MCP (Model Context Protocol) is how Claude (claude.ai, Desktop, Code) connects to outside systems.

Facts that shape the design:

- The API is the only place with business rules. Every change goes through a usecase that takes an `Actor` (company, owner flag, permissions) and builds an `ActionPerformed`; the middleware adds what crosses routes: authentication, the company kind check, timeouts, rate limits, CSRF, and `RequestHandled`.
- Callers today are `User` (session cookie + `X-Company-Id`), `Integration` (bearer key `<id>.<secret>`, fixed permissions, one company, never owner), and `System`.
- The users are farm and grain-merchant staff, not technical: nothing can require installing software or editing config files.
- A connector added in claude.ai is called from Anthropic's servers, so the MCP server must be reachable from the internet, and every user's calls arrive from Anthropic's addresses.
- The rate limits are in memory, per instance; the API runs one instance.

## Decisions accepted (user, 2026-10-26)

- **A1** a separate MCP server (Decision 1); **A2** only Claude as a client at first.
- **A3** every write is a preview that returns the diff and a confirmation token, then an apply that accepts only that token; the token is held and checked by the API, so the client's tool approval (including "always allow") is never the gate (Decision 4).
- **A4** limits per member **and** per company (Decision 6).
- **A5** the `staff` module (employees and time clock) and every other place with employees' personal data stay out of the assistant, reads included, until the legal item in Decision 7 is resolved. The owner's notice covers the rest.
- The rest of this ADR's recommendations, as written.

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
- **Consent screen** in the frontend (`/conectar-assistente`, pt-BR): the member is logged in with the normal session (passwordless codes, unchanged), picks **one company** they belong to and what the assistant may do (PO Q-1 c: "Somente consultar" by default; slice 2 adds the write scope of its modules; "Funcionários e ponto" waits for slice 4, after the legal blocker in Decision 7), sees the client's name and redirect host, and confirms. Posting the consent is a normal cookie request, under CSRF.
- **Company enablement (PO Q-5 a):** a member can connect only when the company's owner has enabled the assistant for the company (a company setting, owner-only to change, with the notice that the company's data goes to the member's AI provider; the notice says employees' data is not shared, Decision 7). Disabling it revokes every connection of the company.
- **Tokens:** opaque, prefixed (`sca_` access, `scr_` refresh) so the authentication layer tells them from integration keys and logs can be scanned for leaks. Access token 1 hour; refresh token 30 days, **rotated on every use**, and reuse of a spent refresh token revokes the whole connection (theft detection). Stored only as SHA-256 hashes, as keys are; the secret is shown once to the client. The MCP server stores no token; the client (Claude) does.
- **Audience:** each token carries the MCP server's resource URI (RFC 8707 `resource`), and the API accepts an assistant token only from the MCP server's calls with that audience. The API and the MCP server are one resource split in two processes, same issuer, same operator; this is not the "token passthrough" the spec forbids (a token issued for another service being forwarded).
- **Storage (all additive, in `auth`):** `auth.assistant_clients` (registered clients), `auth.assistant_connections` (user, company, client, scopes, created, last refresh, revoked), `auth.assistant_codes` (authorization codes, 60 s, single use), `auth.assistant_tokens` (hashes, kind, expiry). Cleanup through the existing jobs pattern.
- **Revocation (PO AC-6, AC-7):** the member revokes their connections on a screen ("Assistentes conectados"); the owner sees and revokes every connection of the company. `CompanyRemoved` revokes the company's connections, `CompanyPurged`/`UserPurged` delete them, the owner disabling the assistant revokes them. Losing membership or a permission needs no event: permissions are read on every request (below).

## Decision 3: authorization

The assistant gets an `Actor` built by the same Caller and Actor layer, never a special path:

- The authentication layer resolves an assistant token to `(user_id, company_id, connection_id, scopes)`. The layer then calls `party::find_membership(user_id, company_id)` exactly as for `X-Company-Id` (the header is ignored, as for keys). No membership: 401, and the connection is revoked.
- **Permissions = (the member's permissions now) ∩ (the scopes' permissions)**, and **`owner` is always `false`**, for the owner too (an owner's permissions are the whole catalog). So `require_owner()` usecases (purges, the company purge, ownership) fail with 403 by construction (P-3), and the member's lost permission bites on the next call (P-2).
- Never in any scope, as for integration keys: `integration_key:*`, `partner_payment_account:create|update|delete`; plus `member:*` (adding members sends messages to people; out until decided), and every `staff` permission (A5). The scope catalog lives in `auth` as a constant mapping scope → permissions, checked by a test against every module's `PERMISSIONS`.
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

Deny-list for reads: downloads and files (`/company-exports/*`, attachments, the certificate), integration keys, sessions, the audit itself, the payment accounts (until the user decides otherwise), and, **by module**, every operation of `staff` (operationId prefix `staff_`; A5). A test lists the routes of each denied module from `openapi.json` and fails when any of them is reachable through `list_read_operations` or `read`. Employees' data outside `staff` is also denied: see Decision 7. Pagination is the API's (`per_page` ≤ 100, PO AC-10); the tool never loops over pages on its own: the model asks for the next page, so one tool call is one bounded request.

**Writes (slice 2 on): typed and hand-curated, input schemas taken from the OpenAPI.** A test fails when a tool's route or schema no longer matches `openapi.json`. Slice 2's modules and tasks are **to be defined after the user answers PO Q-11** ([mcp-assistant](../product/features/mcp-assistant.md)); `staff`, `EmployeePayment`, and partners of type Funcionário are never among them (A5, PO AC-8a). Sketch of the PO's recommendation, not decided: creations and edits of `party` partners (not Funcionário) and of `finance` manual payables and receivables, e.g. `party_preview_partners`, `finance_preview_payables`, `finance_preview_receivables`, all applied by `apply_confirmed`. Every write, single or batch, is a pair (PO AC-13, AC-24 to AC-27):

| Tool | Does |
|---|---|
| `<module>_preview_<task>` | reads what it needs, builds the batch (the exact API writes: `operation_id`, path parameters, body), registers it with the API (`POST /assistant/confirmations`), and returns the diff (each item: created, or before → after for an update) and the `confirmation` token; writes nothing in the module |
| `apply_confirmed` | `{ confirmation, items }` → runs the items, one API call each, and reports each one |

A task whose later write needs an id made by an earlier write of the same batch can't be previewed exactly, so it isn't offered (e.g. registering a partner and then something for it); the model runs it as two previews. Not offered in slice 2: removals, anything owner-only.

**Confirmation token (A3).** The API is the gate, not the MCP server and not the client:

- **Where it lives:** `app.assistant_confirmations` (`id`, `token_hash`, `batch_sha256`, `user_id`, `company_id`, `connection_id`, `tool`, `item_count`, `created_at`, `expires_at`) and `app.assistant_confirmation_items` (`confirmation_id`, `index`, `item_sha256`, `state` pending | running | done | failed, `status`, `response`, `finished_at`), in the `app`-owned schema, additive. Cleanup of expired rows after 24 h through the existing jobs pattern.
- **Issue:** `POST /assistant/confirmations` (assistant callers only) takes the batch, canonicalizes it (RFC 8785 JSON canonicalization of the item list), computes `batch_sha256` and each `item_sha256`, refuses a batch over 100 items whole (nothing registered), stores the row bound to the caller's member, company, and connection, and returns an opaque token (`scc_` prefix, 256 random bits, stored as SHA-256 only), valid **10 minutes**.
- **Check on every write:** for an assistant caller the middleware refuses **every** non-`GET` route without `Assistant-Confirmation: <token>; item=<index>` (except `POST /assistant/confirmations`). It looks up the token's hash and requires: same member, company, and connection as the caller; not expired; the request's canonical (`operation_id`, path parameters, body) hashes to the stored `item_sha256`; and the item is `pending`, which it moves to `running` with one conditional `UPDATE ... WHERE state = 'pending'`. Then the usecase runs as usual and the answer is stored in the item (`done` with the response, or `failed` with the code). The MCP server sends `batch_sha256` of the items it got from the model; a mismatch refuses the whole apply before any call.
- **Refusals** (tool error, pt-BR, nothing written): changed batch ("O lote mudou depois da prévia. Gere uma nova prévia."; since 2026-12-24, with an item of it already saved, "O lote mudou depois da prévia e parte dele já foi gravada. Confira o que foi gravado e gere uma nova prévia só do que falta."), expired ("A confirmação expirou. Gere uma nova prévia."), used ("Esta confirmação já foi usada."), another member, company, or connection (same as an unknown token). *(Amended 2026-12-24: expired is only for an item not started, and used only for a request that is none of the finished items; the order is in `backend/crates/auth/docs/assistant-confirmations.md`.)*
- **Single use and idempotency:** each item runs at most once. A repeated item with the same token (a network retry, the client re-sending, the model re-running the apply) gets the stored answer back, not a second run; a concurrent repeat finds it `running` and gets 409. An item left `running` by a crash is reported as "não confirmado; confira na tela" and never retried with that token. Once every item is `done` or `failed`, nothing runs with the token, and each item keeps answering its stored answer *(amended 2026-12-24)*. So the generic `Idempotency-Key` of the earlier draft is not needed: the confirmation item is the key. Business duplicate rules still belong in each usecase, for the screens too.
- **The client's approval is not the gate.** Annotations (`destructiveHint`) and MCP elicitation, where Claude supports them, only help the member see the change; with "always allow" on, the model still can't write a batch the API didn't preview. What the gate doesn't cover: the model shows the member a diff and applies it without them reading it; this is covered by "via assistente" in the audit and every slice-2 write being reversible on the screens.

**Rules for every write tool:**

- **One item, one usecase call.** A batch is N independent API calls, run one at a time, and the answer lists each item's result (created, or its code and pt-BR message), as PO AC-14 asks. No batch endpoint in the business routes.
- **Annotations:** reads `readOnlyHint: true`; previews `readOnlyHint: true` (they write only the confirmation); `apply_confirmed` `readOnlyHint: false`, `idempotentHint: true`, `destructiveHint: true`.
- **Errors:** the API's `{ code, message }` becomes a tool result with `isError: true` and the pt-BR message, so the model can explain it. 401 from the API becomes the MCP 401 that triggers reconnecting; 403 and 404 pass through as tool errors.
- **Versioning:** tool names and inputs only grow (new optional fields); a removed or renamed tool lives one release as deprecated. `openapi.json` stays the contract both sides check.

## Decision 5: audit

PO Q-6 a: the member is the actor, plus a mark.

- `Caller` gains an optional `assistant_connection_id: Option<Uuid>`, set only by the authentication layer for assistant tokens. `ActionPerformed::new` copies it, and `RequestHandled` records it, as an optional field (`#[serde(default, skip_serializing_if = "Option::is_none")]`). Existing stored JSON and outbox events stay valid; no usecase changes.
- `audit` stores it in a new nullable column on its request and change records (additive), and its screens show "via assistente".
- The MCP server logs only: tool name, connection id, request id, status, duration. Never tool inputs or outputs, tokens, or documents.
- The API sees the MCP server's IP, not Anthropic's or the member's; the request records keep that IP (the member's own IP is not knowable here).

## Decision 6: limits

Counted in the API's authentication layer for assistant callers, where member and company are known (the MCP server can't tell them from an opaque token), in memory (one instance, the same accepted trade-off as the API's limiters). Each limit applies twice, with the same value: **per member** (all of a member's connections in that company) **and per company** (all its members' connections together); the first one reached refuses. Each batch item counts as one write. The counters see only assistant callers: a company that spends its budget stops its assistants, never its screens.

| Limit | Value |
|---|---|
| tool calls (API requests from the MCP server) | 60 per minute; a write under a confirmation that exists and is the caller's counts only in the next line (amended 2026-12-24) |
| write items (each confirmed item run) | 300 per hour |
| items in one confirmation | 100 (PO Q-8), refused at issue |
| response size returned to the model | 1 MB, checked by the MCP server; above it, "Peça uma página menor." |

Above a limit: 429 from the API, a tool error with the pt-BR message ("Muitas solicitações do assistente. Tente novamente em instantes."), nothing written; a refused item isn't run, and `apply_confirmed` answers it and the rest of the batch `unconfirmed`, since an earlier send may have written them; the whole batch can be sent again with the same token (amended 2026-12-24). Capacity: a full batch is 100 sequential writes of tens of milliseconds, well under the 20-connection pool; the API's own per-route limits still apply behind it. The tools don't call routes under the API's per-IP limits (`/auth/*`, `POST /members`, purges), which would otherwise count every member as the MCP server's single IP.

## Decision 7: personal data (LGPD)

- **Owner's choice first** (PO Q-5 a): no connection until the owner enables the assistant with a notice that the company's data, personal data of partners included, goes to the member's AI provider (Anthropic, outside Brazil; an international transfer under LGPD art. 33).
- **Employees' data is out (A5).** The owner can't consent for third parties, so the notice doesn't cover employees. Out of the assistant's scope, reads and writes: the `staff` module (employees, time clock), and the employees' data held elsewhere: partners of type `PartnerType::Employee` in `party` (the `read` tool drops them from partner lists and refuses their details) and `finance`'s employee payments (denied by route). A test per place.
- **Blocker for adding them (legal, pending):** a lawyer confirms the art. 33 basis for sending employees' personal data to the AI provider, likely the standard contractual clauses of Resolução CD/ANPD nº 19/2024 in the vendor contract, and the privacy notice to the employees. Until then no task, scope, or deny-list change may bring `staff` or employees' data in. When it is resolved: the time sheet's "Ajustado por" shows "{nome} (via assistente)" (labor record: what the employee sees matches the audit), and `staff` gets its own scope and tools.
- **Minimization in reads:** the API already returns `null` for protected values the member can't see (PO AC-8). On top, the `read` tool drops from list results the fields the deny-list names as personal (documents, phones, e-mails, addresses) unless the model asks for one record's details with `get`; whether lists keep CPFs is PO Q-5 (i)/(ii).
- **No secrets in tool output:** no route that returns a secret is exposed (keys, certificate, codes, sessions), and the response of every tool passes a check that fails on a token-shaped value (`sca_`, `scr_`, `<uuid>.<secret>`).
- **Documents' photos** (PO Q-9 a) stay on the member's side: Claude reads them, the MCP server receives only the typed fields.

## Decision 8: prompt injection

Text the assistant reads (a partner's name, a task's note, an observation) can carry instructions written by anyone who can type into the system. Mitigations, by design rather than by filtering:

- **No exfiltration channel in our tools:** no tool sends messages, e-mails, WhatsApp, invites members, creates keys, exports files, or calls a URL. The worst a hijacked assistant can do through this server is a write the member could do, under the human gate above, audited, reversible.
- **Writes need a preview** (Decision 4): the API runs only items it previewed, bound to the member, so injected text can't make a write that differs from the diff the member saw.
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
| S7 | Confirmations: the two `app` tables, `POST /assistant/confirmations`, the write check in the middleware, the limits per member and per company | `app`, integration | 2 |
| S8 | Slice 2's write tools (`<module>_preview_<task>`, `apply_confirmed`), for the modules Q-11 names; and, if its tasks need one, a usecase change in that module | `mcp`; that module's owner | 2 |
| S9 | Deny-list of employees' data: `staff` by module, `PartnerType::Employee` partners, `finance` employee payments | `mcp` | 1 |
| S10 | Deploy: the `mcp` service, its domain, `MCP_PUBLIC_URL`, `API_INTERNAL_URL`; `ASSISTANT_REDIRECT_HOSTS` on the API | DevOps | 1 |

Order in slice 1: S1 first (small, unblocks the rest), then S2, S4, and S6 in parallel (separate owners), S9 with S6 (same owner), then S3 (needs S1 and S2), then S5 and S10. The slice-1 limits (calls per minute) go in S3. Slice 2 starts after slice 1 is in use: S7, then S8. All migrations are additive; nothing existing is dropped or narrowed.

## Consequences

- **Good:** the assistant is a new client of the same API, so every existing rule, test, and audit applies to it unchanged; the core gains one credential type and one optional audit field. The `mcp` binary can be stopped at any time without touching the API.
- **Costs:** an OAuth authorization server is security-critical code to own (S2 needs `security-qa` before any release); one more service to run; the write check sits in the API's middleware for every assistant write.
- **Reversibility:** disabling the assistant per company, or stopping the `mcp` service, ends all access at once; the new tables and columns can stay empty.
- **Limits accepted:** in-memory counters (one instance of each service); the preview binds the write but can't prove the member read the diff.

## Validation expectations

- `backend-qa`: an assistant token can't reach another company; a member's lost permission or membership fails the next call; owner-only usecases answer 403 for an owner's assistant; every write's `ActionPerformed` carries the connection id; refresh-token reuse revokes the connection.
- `backend-qa` (S7): an assistant write without a token, with a changed body, an expired, used, or another member's or company's or connection's token is refused and writes nothing; a repeated item returns the stored answer and runs once; concurrent repeats give one run and one 409; the limits trip per member and per company.
- `mcp` tests: every tool's route and schema exist in `openapi.json`; no `staff_` operation, employee partner, or employee payment is reachable (S9); a batch with a failing row reports each row and is safe to rerun.
- `security-qa` on S2, S3, S6, S7, and S9 before release.

## Before slice 1 (to verify, not to decide)

- Which client registration Claude's connectors use today (dynamic registration or client ID metadata documents), and their redirect hosts.
- Whether Claude's connectors support MCP elicitation (only a display aid now; the gate is the API's confirmation).

## Open

- **Legal blocker** (Decision 7): the art. 33 basis for employees' data. Blocks any `staff` scope or tool.
- **Slice 2's modules and tasks:** the user's answer to PO Q-11 (recommended: `party` partners, not Funcionário, and `finance` manual payables/receivables, creations and edits); S8 waits for it.
- **Employees' data outside `staff`:** `PartnerType::Employee` partners and `EmployeePayment` are out, aligned with PO AC-8a; any other place the PO finds is added to S9.

## Amendment (2026-10-27, slice 2 build)

- The confirmations live in `auth` (`auth.assistant_confirmations`, `auth.assistant_confirmation_items`), not in `app`; `app`'s middleware calls `auth::claim_confirmed_item` and `auth::finish_confirmed_item`. Rules: `backend/crates/auth/docs/assistant-confirmations.md`.
- An item is `{ method, path (with its query), body }`, not `operation_id` and path parameters: the middleware knows the method and the URI. `item_sha256` hashes its canonical JSON; `batch_sha256` hashes the array of item hashes; every write carries `Assistant-Confirmation: <token>; item=<index>; batch=<batch_sha256>`.
- Slice 2's write scope is `partners_titles` ("Consultar e cadastrar parceiros e contas"); the tools are `party_preview_partners`, `finance_preview_titles`, and `apply_confirmed`.
