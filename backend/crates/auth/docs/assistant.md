# auth: the AI assistant's authorization server

`auth` is the OAuth 2.1 authorization server of the AI assistant (feature [mcp-assistant](../../../../docs/product/features/mcp-assistant.md), [ADR 0001](../../../../docs/adr/0001-mcp-server.md) Decision 2). The MCP server is the protected resource: it introspects every token here and calls the API with it. Slice 1 serves only Claude (decision A2) and only the scope "Somente consultar".

## Flow

1. Claude reads `GET /.well-known/oauth-authorization-server` and opens `GET /oauth/authorize` in the member's browser (authorization code, PKCE `S256` only).
2. `authorize` checks the client and its redirect, stores an `AssistantAuthorization` (10 minutes), and sends the browser to `{app_url}/conectar-assistente?request={id}`. An untrusted client or redirect goes to the same page with `request=invalid` and never back to the client.
3. The logged-in member ticks one or more companies, each with its own scope (`consent`; [ADR 0005](../../../../docs/adr/0005-mcp-multi-company-connection.md)), or refuses (`deny`); the answer's `redirect_to` is the client's redirect with `code` (60 seconds, single use) or `error=access_denied`, plus `state` and `iss` (RFC 9207). The frontend only follows it.
4. Claude exchanges the code at `POST /oauth/token` and gets an access token (1 hour) and a refresh token (30 days). The `AssistantConnection` and its company rows are created here, not at the consent; companies whose membership or enablement ended since the consent are dropped (none left: `invalid_grant`). The same transaction revokes the member's other active connections with the same `client_id`, `redirect_uri`, and `resource` (`replaced`). That transaction takes an advisory lock on the member, `client_id`, `redirect_uri`, and `resource`, reads the replaceable connections again with `FOR UPDATE`, and revokes only those (all four values in the `UPDATE`'s `WHERE`); when they differ from the ones the use case read before (a parallel exchange committed first), the exchange is an `invalid_grant`, rolls back, and leaves its code unused (the code is still single-use for the client, so it must restart the authorization), so parallel exchanges never leave two active connections. A legacy connection (stored before ADR 0005, `redirect_uri` NULL) is never replaced: it stays active next to the new one until it is revoked.
5. The MCP server introspects each access token at `POST /oauth/introspect`; `last_used_at` is written there, at most once a minute. `app` picks the request's company among the active rows (`X-Company-Id`) and writes that row's `last_used_at` (`auth::record_assistant_company_use`).

## Clients and redirects

- Clients are identified by client ID metadata documents (CIMD): `client_id` is an `https` URL on a host of the allow-list, and `authorize` fetches it (gateway `ClientMetadataGateway`: no redirects, 5 s, at most 5 KiB). The document's `client_id` must equal the URL, its `redirect_uris` must hold the requested redirect (the allow-list's loopback any-port rule applies to them too), and its `token_endpoint_auth_method`, when present, must be `none`. Its `client_name` is shown on the consent (control characters dropped, at most 100 characters; the host when missing). The gateway keeps each document in memory per `client_id` for 10 minutes (at most 100 documents) and logs a failed fetch with the host only. Dynamic client registration is not served (the ADR says to build only what Claude uses).
- The redirect allow-list (`AssistantSettings.redirect_uris`, at first `https://claude.ai/api/mcp/auth_callback`, `http://localhost/callback`, `http://127.0.0.1/callback`) is matched exactly; a `http://localhost` or `http://127.0.0.1` entry also matches any port (Claude Code). A client's host must be the host of an `https` entry.
- `resource` (RFC 8707), when sent, must equal the MCP server's URL (`AssistantSettings.resource`); every token is bound to it and introspection answers it as `aud`.

## Scopes

| Scope | Shown as | Permissions |
|---|---|---|
| `read` | Somente consultar (default) | the `:read` permissions listed in `AssistantScope::Read` (`enterprise/value_objects/assistant_scope.rs`) |
| `partners_titles` | Consultar e cadastrar parceiros e contas | **retired**: not offered on new requests (`AssistantScope::OFFERED` is `read` and `full`), but stored connections keep it with the same permissions: everything `read` has, plus `partner:create`, `partner:update`, `title:create`, `title:update` (slice 2: creations and edits only; every write goes through a preview, see `docs/assistant-confirmations.md`) |
| `full` | Acesso completo | the member's permissions now (the whole catalog; `AssistantScope::permissions` is empty and `follows_the_member` is true, exported as `auth::assistant_scope_follows_the_member`), and the owner flag only when the member is owner now; every write goes through a preview and a confirmation, and purges stay closed (ADR 0004, Decision 2) |

- Never in `read` or `partners_titles` (`NEVER_GRANTED`, exported as `auth::ASSISTANT_NEVER_GRANTED`; `full` is not filtered by it): `integration_key:*`, `partner_payment_account:*`, `member:*`, `employee:*`, `time_punch:*` (decision A5), `employee_payment:*` (A5), the audit's `request_record:*` and `change_record:*`, `payroll:*` (ADR 0017 Decision 12; the aggregate `payroll_summary:read` is in `read`), `payroll_guide:*` (its operations are `closed`), `salary:*` and `title_without_salary:*` (#158: the assistant's own filter leaves the payroll out of its answers, so nothing else is hidden from it, `Actor::hides_pay`), `shareholder_account:*` (ADR 0042 D8.5, QA [Security] L-1: only a `full` connection whose member holds it reaches the sócio's position), `fiscal_profile:*` (as before the permission existed, only a `full` connection reaches the profile), `printable_form:*` and `printable_form_template:*` (ADR 0035 A2.9: every `printable_forms` route refuses an assistant, and its operations are `closed`), and `price:*` (#97: only a `full` connection whose member holds `price:negotiate` has it). A test checks those scopes against it.
- The list is explicit, so a new module's permission is never given to the assistant until it is added here. The app's test that every catalog `:read` permission is either in a scope or in `NEVER_GRANTED` belongs to the integration (`app`).
- The scope is per company: each row of a connection has its own, and the effective power in a company is that row's scope (ADR 0005, Decision 1).
- A `read` or `partners_titles` row acts with the member's permissions now ∩ the scope's permissions, and is never owner; the member's permissions include the implied ones before the cut (Implied permissions in `backend/docs/authorization.md`; Q163-b: a member with only `camera:watch` reaches `camera:read`'s list and get) (`app`'s authentication, S3); a `full` connection acts with the member's permissions now, and is owner only when the member is (ADR 0004, Decision 2).

## Entities

### AssistantAuthorization

| Field | Rules |
|---|---|
| id | UUID v7; the `request` of the consent page |
| client_id, client_name, redirect_uri, resource | from the request and the client's document |
| state | optional; at most 500 characters, no control characters |
| code_challenge | 43 base64url characters (S256) |
| scopes | the scopes asked; none means `read` |
| created_at, expires_at | 10 minutes |
| decision | `None` while pending; the member and the time; a `Grant` when allowed: the companies (1 to 50, distinct, each with a scope the request asked), the code's SHA-256, its expiry (60 s), and, once used, when and the connection it opened |

A request is decided once. A code is redeemed once, with the same `client_id` and `redirect_uri` and the PKCE verifier; a second use, later or at the same time, revokes the connection the first opened (`token_reuse`), and only that one. A code with no company row (an unused code of the retired `partners_titles` scope at the migration) is an `invalid_grant`.

### AssistantConnection

The member, the client, the `redirect_uri` (NULL for connections stored before ADR 0005), the resource, `created_at`, `last_used_at`, `last_refreshed_at`, `revoked_at` with `revoked_reason`, and its company rows (`ConnectionCompany`): `id` (the opaque `row_id`), the company, the scope, `added_at`, `last_used_at`, and, once removed, `removed_at`, `removed_by`, `removed_reason`. A company is active for a connection when the connection is not revoked and its row is not removed. Removing the last active row revokes the connection (`no_company`) in the same transaction, which locks the connection (`SELECT ... FOR UPDATE`), so concurrent removals give one revoke. A revoked connection never works again; connecting again makes a new one. Companies are added only by connecting again.

- `revoked_reason`: `member` (the member on the screen), `owner` (one-company connections revoked by an owner before ADR 0005; not written any more), `assistant` (the assistant on its own connection), `oauth_revoke` (RFC 7009), `token_reuse` (a spent refresh token or a reused code), `member_or_company` (refresh failure before ADR 0005), `user_removed`, `no_company`, `replaced`. Rows revoked before ADR 0005 keep NULL.
- `removed_reason`: `member`, `owner`, `membership_lost`, `company_disabled`, `company_removed`. Only a definitive answer removes a row (not a member, the assistant disabled); a repository or `party` error removes nothing.
- **Legacy mirror (rollback only):** `assistant_connections.company_id`/`.scope` and `assistant_codes.company_id`/`.scope` are nullable and mirror the first active row (by `added_at`, `id`). Only the inserts, the mirror update (each removal repoints it to the next active row, or sets both to NULL when none is left), and the purge touch them; nothing reads them for authorization (a test sets them to another company and to NULL and the token's companies do not change). Code of the release before ADR 0005 decodes them as `NOT NULL`, so a NULL mirror fails closed. Dropping them needs the user's approval.

### AssistantToken

Opaque, `sca_` (access, 1 hour) or `scr_` (refresh, 30 days) plus 32 random bytes in base64url; only the SHA-256 is stored. A refresh rotates the pair: the old refresh token is spent, and using a spent one revokes the token's own connection (`token_reuse`, theft detection), as does a concurrent double use; never another connection of the member or the client. The old access token lives until it expires. The rotation locks the connection (`FOR UPDATE`) and refuses a connection revoked meanwhile (`invalid_grant`, nothing spent or issued). A deadlock or serialization failure (SQLSTATE `40P01`, `40001`) in an exchange, a rotation, or a purge becomes `RepositoryError::Conflict(RETRY_CONFLICT)`: nothing was written, it never counts as a reused code or token (no revoke), and `POST /oauth/token` answers `503` `temporarily_unavailable` so the client retries the same request.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| start_authorization | anyone | see Flow and Clients; parameter errors go back to the client as `unsupported_response_type`, `invalid_request`, `invalid_scope`, or `invalid_target`; a retired `partners_titles` named in the request is dropped and the remaining offered scopes (`read`, `full`) are offered, and a request left with no offered scope (for example `partners_titles` alone) is refused with `invalid_scope`; connections already stored with `partners_titles` keep working with the same permissions |
| get_authorization | a user | the pending request, the user's companies with `owner` and `assistant_enabled` (port `AssistantCompanyDirectory`), `multi_company`, and the member's active connection this consent would replace (same client, redirect, resource; the latest), with its active companies' names |
| decide (consent, deny) | a user | consent: 1 to 50 distinct companies (more than one only with `multi_company`; 422 `invalid`, field `companies`), each a company the user is a member of (403 otherwise) with the assistant enabled (409 `assistant_disabled`; one refuses the whole consent) and a scope the request asked; one `allow` action per company |
| token | anyone | `authorization_code`: see Flow 4; `refresh_token` checks each active row (definitive answers only) and removes those that fail (`membership_lost`, `company_disabled`); the connection is revoked only when none is left (`invalid_grant`); a `party` error answers 500 and changes nothing; errors are OAuth's `invalid_request` and `invalid_grant`; the token answer's `scope` lists the active rows' scopes, space-separated |
| revoke_token | anyone | RFC 7009: revokes the token's connection (`oauth_revoke`); an unknown token or another client changes nothing; always 200 |
| list_connections | `own`: the user; `company`: the owner | `own`: every connection of the member not revoked, in any company, with every row (removed ones included) and the companies' names; `company`: the connections with an active row in the active company, filtered in SQL, each with only that row and the count of its other active rows (never their ids, names, or scopes); last used first (in `company`, the row's last use), never used last |
| remove_connection | the connection's member (or the assistant on its own connection), or the owner | the member revokes the whole connection (`member`, `assistant`); an owner who is not its member removes only his company's row (`owner`); another connection for the assistant, or a connection without an active row in the owner's company: 404 |
| remove_company | the connection's member, or the owner | removes one row by its `row_id`: the member any active row (`member`), the owner only his company's (`owner`, checked in SQL); never an assistant caller (404) |
| revoke_of (CompanyAssistantDisabled, CompanyRemoved, UserRemoved) | `System` | removes the company's rows (`company_disabled`, `company_removed`) and revokes the connections left without an active row (`no_company`), locking them first; or revokes the user's connections (`user_removed`); one `ActionPerformed` with the count |
| purge_of (CompanyPurged, UserPurged) | `System` | company: deletes its rows, repoints the mirrors, deletes the connections left with no row at all (with their tokens), its confirmations, and its company rows of the requests' codes (repointing each code's mirror); a request is deleted only when its code has no company left. The connections step runs again after the codes are locked (a new statement, so a new snapshot), catching a connection an exchange committed in between (the first pass's snapshot cannot see it); the lock order stays the exchange's (connections, then the code), since inverting it would deadlock every racing pair. Symmetrically, the exchange re-reads its code's companies after locking the code and opens rows (and writes actions) only for the companies still there, so a purge committed just before it leaves no row; none left is an `invalid_grant` with the code unused. A purge and an exchange of the same member can still deadlock in a rare interleaving: Postgres detects it and aborts one, which heals itself (the purge's inbox entry is rolled back and the event is delivered again; the exchange answers a retryable `503 temporarily_unavailable`, see Tokens); user: deletes the connections, tokens, and requests; one `ActionPerformed` with the count |
| remove one company (`auth::remove_assistant_connection_company`) | `System` | for `app` when a request's company answers definitively that the member left or the assistant was disabled (see `docs/integration.md`) |
| clean up | `System`, in the existing `clean_up` job | deletes requests older than 24 hours and tokens expired over 24 hours ago |

Actions: `auth.assistant_authorization.register|allow|deny`, `auth.assistant_connection.register|refresh|revoke|remove|remove_company`, `auth.company_assistant_disabled`, `auth.company_removed`, `auth.user_removed`, `auth.company_purged`, `auth.user_purged`, `auth.assistant_clean_up`. No code, token, or verifier goes into an action or a log. Each action about a connection carries only the company it concerns: `allow`, `register`, `refresh`, `revoke`, and `remove` are one action per active company, each under that company; `remove_company` (with the `row_id` and the reason) and the `revoke` it may cause go under the removed company. No action, error, or owner view names another company of the connection.

## Routes

| Route | Takes | Answers |
|---|---|---|
| `GET /.well-known/oauth-authorization-server` | — | RFC 8414 metadata: `S256`, auth method `none`, `client_id_metadata_document_supported: true`, scopes |
| `GET /oauth/authorize` | query | 303 |
| `POST /oauth/token` | form, at most 16 KB | the tokens, or `{ error, error_description }` (400, a longer body included) |
| `POST /oauth/revoke` | form, at most 16 KB | 200, or the same 400 |
| `POST /oauth/introspect` | form `token`, `Authorization: Bearer <introspection secret>` | RFC 7662 `{ active, sub, connection_id, companies: [{ company_id, scope }], company_id, scope, aud, client_id, exp, token_type }`: `companies` are the active rows; `company_id` and `scope` only when there is exactly one (so an MCP of the previous release refuses a multi-company token); `{ active: false }` otherwise, also with no active row; a wrong secret gets 401 |
| `GET /auth/assistant/authorizations/{id}` | the `Caller` | `{ data: { id, client: { id, name, redirect_host }, companies: [{ id, name, owner, assistant_enabled }], scopes, expires_at, multi_company, replaces_connection: { companies: [{ company_id, company_name, scope }] } \| null } }` |
| `POST /auth/assistant/authorizations/{id}/consent` | the `Caller`, `{ companies: [{ company_id, scope }] }` or, for one release, `{ company_id, scope }` | `{ data: { redirect_to } }` |
| `POST /auth/assistant/authorizations/{id}/deny` | the `Caller` | `{ data: { redirect_to } }` |
| `GET /assistant-connections?view=own\|company` | the `Actor` | `{ data: [...], meta, connector_url }`. `connector_url` (nullable) is `AssistantSettings.resource`, the public address a member gives Claude to add the connector; no other setting is answered. Without the settings the route does not exist (404). Each item: `{ id, client_name, user_id, scope, created_at, last_used_at, revoked_at }`, plus, in `own`, `companies: [{ row_id, company_id, company_name, scope, added_at, last_used_at, removed_at, removed_reason }]` (`company_name` null when the company no longer exists; `scope` at the top only when every active row shares it), and, in `company`, `row_id` and `other_companies` (the owner's row's `scope` and `last_used_at`) |
| `DELETE /assistant-connections/{id}` | the `Actor` | the connection revoked (`own` shape), or the owner's row removed (`company` shape) |
| `DELETE /assistant-connections/{id}/companies/{row_id}` | the `Actor` | the row removed, in the caller's shape; 409 when removed at the same time |

- The `/oauth/*` routes are outside `/auth/*` on purpose: Claude's servers call them from shared IPs, so the per-IP limit of `/auth/*` must not count them, and they carry no cookie (no CSRF). `app` limits `GET /oauth/authorize` to 30 per minute per IP and `POST /oauth/introspect` to 600 per minute per IP and 6,000 overall (see Rate limit in `app/docs/middleware.md`).
- The connections list gives `user_id`, not the name; the owner's screen names members from `GET /members`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `assistant_disabled` | 409 | O assistente foi desativado nesta companhia. Escolha outra. | consent in a company where the owner has not enabled the assistant |
| `invalid` (field `companies`) | 422 | Escolha de 1 a 50 empresas para o assistente. / Cada empresa aparece uma vez só. / Escolha uma empresa para o assistente. | no company, more than 50, a repeated one, or more than one while `multi_company` is off |
| `assistant_authorization_gone` | 422 | Este pedido não vale mais. Volte ao Claude e toque em Conectar de novo. | a request decided or expired between reading and deciding (normally answered 404 before) |

## Settings (`AssistantSettings`, built by `app`)

`issuer` (the API's public URL), `app_url` (the frontend's), `resource` (the MCP server's URL, `MCP_PUBLIC_URL`), `redirect_uris` (`ASSISTANT_REDIRECT_URIS`), `introspection_secret` (`MCP_INTROSPECTION_SECRET`, at least 32 characters; only its SHA-256 is kept in memory), `multi_company` (`ASSISTANT_MULTI_COMPANY`, parsed by `app`, default false): whether a consent may name more than one company; it gates only the creation of multi-company connections, so turning it off leaves existing ones working.

## Tables

| Table | Description |
|---|---|
| `auth.assistant_authorizations` | requests, with who decided and when |
| `auth.assistant_codes` | 1:1 with an allowed request: code hash (unique), expiry, use; `company_id` and `scope` are the legacy mirror (nullable) |
| `auth.assistant_code_companies` | the companies of an allowed request, each with its scope (`read`, `full`) |
| `auth.assistant_connections` | connections, with `redirect_uri`, `revoked_reason`, and `ever_multi_company` (set when a second company row is inserted, never cleared, so a purge that deletes rows keeps it; returned by `authenticate_assistant_token`); `company_id` and `scope` are the legacy mirror (nullable); partial index `(user_id, client_id)` on active ones for the replacement lookup |
| `auth.assistant_connection_companies` | the company rows of a connection (one active row per connection and company); removed rows and revoked connections stay until `CompanyPurged` or `UserPurged` |
| `auth.assistant_tokens` | token hashes (unique), kind, expiry, spent; deleted with their connection |

## Rollback (migration `20261028180000`)

The up migration copies each connection's company and scope into one row (same `created_at` and `last_used_at`) and each unused `read` or `full` code into `assistant_code_companies`, sets `ever_multi_company` from the row counts (false for every connection by construction, since each gets one row; kept as a defensive step), and checks the counts. Unused codes of the retired `partners_titles` scope get no row, so they are dropped: exchanging one is an `invalid_grant` and the member consents again. The down migration runs in one transaction and refuses while any connection has more than one row, or any connection or code has a NULL mirror; that includes **revoked** connections left with no company (`no_company`), whose mirror is NULL: they block the down until they are purged (`UserPurged`, `CompanyPurged`) or their mirror is set to a company they had. Otherwise it drops the two tables, `ever_multi_company`, `redirect_uri`, and `revoked_reason`, and keeps the mirror columns nullable.
