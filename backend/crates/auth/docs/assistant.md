# auth: the AI assistant's authorization server

`auth` is the OAuth 2.1 authorization server of the AI assistant (feature [mcp-assistant](../../../../docs/product/features/mcp-assistant.md), [ADR 0001](../../../../docs/adr/0001-mcp-server.md) Decision 2). The MCP server is the protected resource: it introspects every token here and calls the API with it. Slice 1 serves only Claude (decision A2) and only the scope "Somente consultar".

## Flow

1. Claude reads `GET /.well-known/oauth-authorization-server` and opens `GET /oauth/authorize` in the member's browser (authorization code, PKCE `S256` only).
2. `authorize` checks the client and its redirect, stores an `AssistantAuthorization` (10 minutes), and sends the browser to `{app_url}/conectar-assistente?request={id}`. An untrusted client or redirect goes to the same page with `request=invalid` and never back to the client.
3. The logged-in member picks one company and the scope (`consent`) or refuses (`deny`); the answer's `redirect_to` is the client's redirect with `code` (60 seconds, single use) or `error=access_denied`, plus `state` and `iss` (RFC 9207). The frontend only follows it.
4. Claude exchanges the code at `POST /oauth/token` and gets an access token (1 hour) and a refresh token (30 days). The `AssistantConnection` is created here, not at the consent.
5. The MCP server introspects each access token at `POST /oauth/introspect`; `last_used_at` is written there, at most once a minute.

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

- Never in `read` or `partners_titles` (`NEVER_GRANTED`, exported as `auth::ASSISTANT_NEVER_GRANTED`; `full` is not filtered by it): `integration_key:*`, `partner_payment_account:*`, `member:*`, `employee:*`, `time_punch:*` (decision A5), `employee_payment:*` (A5), and the audit's `request_record:*` and `change_record:*`. A test checks those scopes against it.
- The list is explicit, so a new module's permission is never given to the assistant until it is added here. The app's test that every catalog `:read` permission is either in a scope or in `NEVER_GRANTED` belongs to the integration (`app`).
- A `read` or `partners_titles` connection acts with the member's permissions now ∩ the scope's permissions, and is never owner (`app`'s authentication, S3); a `full` connection acts with the member's permissions now, and is owner only when the member is (ADR 0004, Decision 2).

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
| decision | `None` while pending; the member and the time; a `Grant` when allowed: company, scope, the code's SHA-256, its expiry (60 s), and, once used, when and the connection it opened |

A request is decided once. A code is redeemed once, with the same `client_id` and `redirect_uri` and the PKCE verifier; a second use, later or at the same time, revokes the connection the first opened.

### AssistantConnection

The member, the company, the client, the scope, the resource, `created_at`, `last_used_at`, `last_refreshed_at`, `revoked_at`. A revoked connection never works again; connecting again makes a new one.

### AssistantToken

Opaque, `sca_` (access, 1 hour) or `scr_` (refresh, 30 days) plus 32 random bytes in base64url; only the SHA-256 is stored. A refresh rotates the pair: the old refresh token is spent, and using a spent one revokes the whole connection (theft detection), as does a concurrent double use. The old access token lives until it expires.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| start_authorization | anyone | see Flow and Clients; parameter errors go back to the client as `unsupported_response_type`, `invalid_request`, `invalid_scope`, or `invalid_target`; a retired `partners_titles` named in the request is dropped and the remaining offered scopes (`read`, `full`) are offered, and a request left with no offered scope (for example `partners_titles` alone) is refused with `invalid_scope`; connections already stored with `partners_titles` keep working with the same permissions |
| get_authorization | a user | the pending request and the user's companies with `owner` and `assistant_enabled` (port `AssistantCompanyDirectory`) |
| decide (consent, deny) | a user | consent: a member of the company (403 otherwise), the assistant enabled there (409 `assistant_disabled`), a scope the request asked |
| token | anyone | `authorization_code` checks the company is still enabled for the member; `refresh_token` checks the same and otherwise revokes the connection (reason `member_or_company`); errors are OAuth's `invalid_request` and `invalid_grant` |
| revoke_token | anyone | RFC 7009: revokes the token's connection; an unknown token or another client changes nothing; always 200 |
| list_connections | `own`: the user; `company`: the owner | active connections of the active company, last used first, never used last |
| remove_connection | the connection's member, or the owner | revokes it |
| revoke_of (CompanyAssistantDisabled, CompanyRemoved, UserRemoved) | `System` | revokes the company's or the user's connections, by `company_id` or `user_id` in one statement; one `ActionPerformed` with the count |
| purge_of (CompanyPurged, UserPurged) | `System` | deletes the connections, their tokens, and the requests; one `ActionPerformed` with the count |
| revoke one (`auth::revoke_assistant_connection`) | `System` | for `app` when the member lost the membership |
| clean up | `System`, in the existing `clean_up` job | deletes requests older than 24 hours and tokens expired over 24 hours ago |

Actions: `auth.assistant_authorization.register|allow|deny`, `auth.assistant_connection.register|refresh|revoke|remove`, `auth.company_assistant_disabled`, `auth.company_removed`, `auth.user_removed`, `auth.company_purged`, `auth.user_purged`, `auth.assistant_clean_up`. No code, token, or verifier goes into an action or a log.

## Routes

| Route | Takes | Answers |
|---|---|---|
| `GET /.well-known/oauth-authorization-server` | — | RFC 8414 metadata: `S256`, auth method `none`, `client_id_metadata_document_supported: true`, scopes |
| `GET /oauth/authorize` | query | 303 |
| `POST /oauth/token` | form | the tokens, or `{ error, error_description }` (400) |
| `POST /oauth/revoke` | form | 200 |
| `POST /oauth/introspect` | form `token`, `Authorization: Bearer <introspection secret>` | RFC 7662 `{ active, sub, company_id, connection_id, scope, aud, client_id, exp, token_type }`, or `{ active: false }`; a wrong secret gets 401 |
| `GET /auth/assistant/authorizations/{id}` | the `Caller` | `{ data: { id, client: { id, name, redirect_host }, companies: [{ id, name, owner, assistant_enabled }], scopes, expires_at } }` |
| `POST /auth/assistant/authorizations/{id}/consent` | the `Caller`, `{ company_id, scope }` | `{ data: { redirect_to } }` |
| `POST /auth/assistant/authorizations/{id}/deny` | the `Caller` | `{ data: { redirect_to } }` |
| `GET /assistant-connections?view=own\|company` | the `Actor` | `{ data: [{ id, client_name, user_id, scope, created_at, last_used_at, revoked_at }], meta }` |
| `DELETE /assistant-connections/{id}` | the `Actor` | the connection, revoked |

- The `/oauth/*` routes are outside `/auth/*` on purpose: Claude's servers call them from shared IPs, so the per-IP limit of `/auth/*` must not count them, and they carry no cookie (no CSRF). `app` limits `GET /oauth/authorize` to 30 per minute per IP and `POST /oauth/introspect` to 600 per minute per IP and 6,000 overall (see Rate limit in `app/docs/middleware.md`).
- The connections list gives `user_id`, not the name; the owner's screen names members from `GET /members`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `assistant_disabled` | 409 | O assistente foi desativado nesta companhia. Escolha outra. | consent in a company where the owner has not enabled the assistant |
| `assistant_authorization_gone` | 422 | Este pedido não vale mais. Volte ao Claude e toque em Conectar de novo. | a request decided or expired between reading and deciding (normally answered 404 before) |

## Settings (`AssistantSettings`, built by `app`)

`issuer` (the API's public URL), `app_url` (the frontend's), `resource` (the MCP server's URL, `MCP_PUBLIC_URL`), `redirect_uris` (`ASSISTANT_REDIRECT_URIS`), `introspection_secret` (`MCP_INTROSPECTION_SECRET`, at least 32 characters; only its SHA-256 is kept in memory).

## Tables

| Table | Description |
|---|---|
| `auth.assistant_authorizations` | requests, with who decided and when |
| `auth.assistant_codes` | 1:1 with an allowed request: company, scope, code hash (unique), expiry, use |
| `auth.assistant_connections` | connections |
| `auth.assistant_tokens` | token hashes (unique), kind, expiry, spent; deleted with their connection |
