# ADR 0014: Platform admin, slice 1 (the admin caller and TOTP, the `/admin` API boundary, the backup status)

**Status:** accepted (2026-11-05; proposed 2026-11-04 by the Software Architect, amended 2026-11-05 with the QA [Security] conditions: review of `2d69ecef` approved with conditions, 0 critical, 0 high, 1 medium, 6 low, 5 info, see "Security review conditions"; QA [Security] approved `91ada56e`; user answers of 2026-11-05 applied, see "Questions for the user"), not built; Decision 3 amended by Amendment 1 (2026-12-30, proposed), at the end · **Spec:** [platform-admin](../product/features/platform-admin.md) (#23, branch `build/po-platform-admin` `bd429e89`, slice 1: AC-1 to AC-14; decisions D1 to D6) · **User decisions:** D1 to D6 of the spec (2026-11-04) · **Design:** `frontend/docs/design/screens/admin/` (`build/design-platform-admin` `3e38cd22`) · **Related:** [ADR 0001](0001-mcp-server.md) and [ADR 0004](0004-mcp-full-access.md) (how a caller that isn't a plain member is modelled), [authorization](../../backend/docs/authorization.md), [middleware](../../backend/app/docs/middleware.md), [caller and actor](../../backend/crates/shared_kernel/docs/caller-and-actor.md), [auth codes and security](../../backend/crates/auth/docs/codes-and-security.md), [auth login and sessions](../../backend/crates/auth/docs/login-and-sessions.md), [audit](../../backend/crates/audit/CLAUDE.md), [production data](../../backend/docs/production-data.md), [deploy](../deploy/easypanel.md) (the `backup`, `backup-role`, and `backup-files` services of `build/deploy-backup-r2`, as of delta 1 `5e471caf`)

## Context

The platform owner wants an area above companies: who the companies and owners are, whether backups run, and later support requests (D2, D6). Today every caller acts inside a company (`User` with `X-Company-Id`, `Integration`, the assistant's token, all ending in an `Actor`) or is `System`. Facts that shape the design:

- Login is one factor (a code by e-mail or WhatsApp). The admin area shows every owner's contacts, so a stolen e-mail must not be enough (D1: TOTP, asked again every 12 hours).
- Admins never read company data (D3). The safest form of "never" is one the compiler and the router enforce, not one each usecase remembers.
- The admin list is changed only in the server's console (D1, AC-4): no API flaw may create an admin.
- Backups are made by compose services the API doesn't control (D4, D5): `backup` (connecting as the read-only database role `backup`, created by the one-shot `backup-role` service) writes `scvc/scvc_<ISO time>.sql.gz.enc` daily, the upload being its last step; `backup-files` syncs to `files/current/` and leaves a marker `files/runs/<stamp>.ok|failed` per run. Each can ping an external dead man's switch (`BACKUP_HEARTBEAT_URL`, `BACKUP_FILES_HEARTBEAT_URL`), but neither exposes anything the API can query, so the API reads their state from the bucket. Old database copies are removed only by the `backup` script (never by an R2 lifecycle rule on `scvc/`), and `scvc/` and `files/deleted/` carry a 28-day R2 bucket lock.
- The API runs one instance; its rate limits are in memory (accepted trade-off, ADR 0001 Decision 6).
- Production data: every change here is additive (new tables, new nullable columns, new enum values).

## Decision 1: the admin caller

`shared_kernel` gains `CallerKind::Admin(Uuid)` (the admin's user id; serialized `{"kind": "admin", "id": ...}`, the existing `tag`/`content` shape) and `Caller::require_admin() -> Result<Uuid, UseCaseError>` (`Forbidden("admin")` for any other kind).

The structural guarantees (D3), each one checked by a test:

1. **No `Actor` for an admin.** There is no `Actor::admin` constructor, and the admin gate (Decision 4) never builds an `Actor` nor reads `X-Company-Id`. Every company usecase takes `&Actor`, so none can run with an admin caller: it doesn't compile.
2. **An admin isn't a user to the `&Caller` usecases.** `Caller::user_id()` returns `None` and `require_user()` returns `Forbidden("user")` for `Admin`, as for an integration. So `/me`, `/companies`, `/auth/*` can't be reached through an admin caller either; the admin uses those routes with his normal session, as a `User`, like anyone.
3. **The admin caller exists only on `/admin/*`.** Only the admin gate builds it, and only for routes of the admin router. Company routers never see it.
4. **Admin usecases start with `caller.require_admin()?`**, after the gate already checked: the gate is the boundary, the usecase check is the second lock.
5. **No company data reaches an admin usecase.** The admin usecases live in the module that owns the data (directory in `party`, backups in the new `platform` module); they read other modules only through ports, and no port added here returns business data (Decision 6).

This follows ADR 0001's rule that a new kind of caller is a new `Caller`, not a special path in usecases; unlike the assistant (which is the member, `CallerKind::User`, plus a mark), the admin is not a member of anything, so it is its own kind.

`CallerKind` is matched in about a hundred files; adding a variant forces an arm wherever a match is exhaustive. Those arms are mechanical (`Admin` behaves as "not a user, not System") and belong to the integration task B0 (below).

**B0 rule, deny by default (security L-5):** every new `Admin` arm denies (the same answer as for an integration or an unknown caller), with exactly three exceptions: `Caller::require_admin`, the audit mapping (`ActorKind::Admin`, Decision 5), and the serialization of `CallerKind`. An `Admin` arm is never merged into a `System` arm (no `System | Admin` pattern, no `_ =>` that lets `Admin` reach a `System` branch). Tests:

- Each module's `only_the_system_passes_require_system` test (party, notification, tasks, procurement, and every other module that has one) adds the `Admin` case and expects the refusal.
- A `shared_kernel` test checks that `require_user`, `user_id()`, `require_system`, and every `Actor` constructor refuse an `Admin` caller, and that `require_admin` passes only `Admin`.
- The Code Reviewer checks the B0 diff for `System | Admin` and for wildcard arms that now cover `Admin`.

## Decision 2: the admin list (`party`) and the console commands (`app`)

**Table `party.platform_admins`** (D1): `id`, `user_id`, `granted_at`, `grant_reason` (10 to 500 characters), `revoked_at` (nullable), `revoke_reason` (nullable), `version`. A partial unique index on `user_id` where `revoked_at IS NULL`: at most one active grant per user; history is kept (a re-grant is a new row).

- `party` usecases `GrantPlatformAdminUseCase`, `RevokePlatformAdminUseCase`: `System` only (`Caller::system`), never mounted on a route. Each records `party.platform_admin.grant` / `.revoke` (actor `System`, no company, `subject_ids` the user, `/reason` a personal field).
- Granting needs a user who is confirmed and not removed. Removing or purging a user revokes his active grant in the same transaction (`revoke_reason` `user_removed` / `user_purged`), so a returning e-mail can never inherit the power.
- Public query `party::find_platform_admin(user_id) -> Option<PlatformAdmin>` (active grant of a confirmed, not removed user), read by the gate on every admin request: revoking is immediate (AC-2).
- Public query `party::find_platform_admin_contacts() -> Vec<UserContact>` for the late-backup notice (Decision 7).

**Console commands of the binary** (like `requeue-failed`; run in the EasyPanel console of the `api` service, which is the root of trust: whoever has it has the database anyway):

| Command | Does |
|---|---|
| `grant-admin --email <e> \| --phone <p> --reason "<text>"` | finds the user by a **proven** contact only (security L-3: an e-mail or phone that was never proven is nobody's login channel, so it never matches; the user must be confirmed and not removed); prints the matched user's name and masked e-mail and phone and asks "Conceder acesso administrativo a este usuário? (s/N)", stopping with nothing saved unless the answer is yes; for an already active admin, asks "Já é administrador. Trocar o aplicativo autenticador? (s/N)" and, on yes, re-enrolls (the recovery path, Decision 3); generates the TOTP secret, prints the `otpauth://` URI, the base32 secret, and a QR code drawn in the terminal; reads a current 6-digit code from stdin (3 tries); only when it verifies: enrolls the factor in `auth` (Decision 3; verified and saved in one call; a re-enrolment replaces the old factor and ends his elevations), then grants in `party` (skipped for an active admin; order per Erratum 2, D-1), and prints "Acesso administrativo concedido". A wrong code three times saves nothing |
| `revoke-admin --email \| --phone --reason` | finds the user by a proven contact only (L-3), as `grant-admin`; shows the masked match and asks `s/N` (Erratum 2, D-6); revokes in `party`, deletes the factor and ends the elevations in `auth`; also deletes a leftover factor of a user without an active grant |
| `list-admins` | active admins: name, masked e-mail and phone, granted at, factor confirmed, last elevation; never a secret |

- The secret is written to the command's stdout only (an interactive `docker exec` session, which doesn't go to the container's logs), never through `tracing`. The `api` service's logs never carry it. Note (security I-1): the deploy runbook (D1) tells the operator to clear the terminal and its scrollback after `grant-admin` and never to paste the output anywhere; EasyPanel's own 2FA stays a prerequisite (Risks).
- The two writes are two transactions in two modules, orchestrated by `app` (only `app` depends on both): the factor first, then the grant (Erratum 2, D-1). If the grant fails, the factor opens nothing (gate step 2 finds no admin: 404), and a rerun of `grant-admin` replaces it (or `revoke-admin` removes it). No partial state gives access.
- No API route grants, revokes, or resets (AC-4); a test lists `openapi.json` and fails on any `/admin` write other than the ones of this ADR.

## Decision 3: TOTP in `auth`

**Algorithm:** RFC 6238 with the parameters every authenticator app reads: HMAC-SHA1, 6 digits, 30-second step. Secret: 20 random bytes from `OsRng` (160 bits, RFC 4226's recommended length). Accepted steps: the current one, one before, and one after (clock drift of ±30 s); compared in constant time. The server's clock must be NTP-synced (checklist item in the deploy doc).

**Storage, `auth.admin_factors`:** `id`, `user_id`, `secret_sealed` (`BYTEA`), `created_at`, `confirmed_at`, `last_used_step` (`BIGINT`, nullable), `replaced_at` (nullable). One live factor per user (partial unique index where `replaced_at IS NULL`). A reset marks the old one replaced and inserts a new one; a revoke or a purge deletes them.

**Encryption at rest:** AES-256-GCM with the key in `ADMIN_TOTP_KEY` (base64 of exactly 32 random bytes, a key of its own, never `CERTIFICATE_KEY`). The sealed value follows `fiscal`'s format: a format version byte, a key id byte (for a later rotation), the 12-byte random nonce, the ciphertext. Associated data: `auth.admin_factor` + the factor's id + the user's id, so a sealed secret copied to another row doesn't open. Decrypted only to verify a code, never returned, logged, audited, or exported. Losing the key loses only the factors: each admin is re-enrolled by running `grant-admin` again.

- **Fail closed when a sealed secret doesn't open (security L-4):** an unknown format version byte, an unknown key id, or a failed authentication tag (wrong key, tampered or moved row) is a server error (500 `internal`), never a pass. It is logged as an error with the factor id and the reason class only (never the secret, the sealed bytes, or the code). It is **not** recorded as a wrong try and doesn't count toward any cap (the user typed nothing wrong). The code screen shows the generic error; the admin asks the operator, who re-enrolls him with `grant-admin`.
- The startup refuses an `ADMIN_TOTP_KEY` that isn't base64 of exactly 32 bytes; every seal draws a fresh 12-byte nonce from `OsRng` (a test seals the same secret twice and gets two different nonces).
- **Rotation and leak response (runbook, D1):** rotation = set a new `ADMIN_TOTP_KEY` (with the next key id), restart, run `grant-admin` again for each admin (the re-enrolment seals with the new key and ends his elevations). After a suspected leak of the key: rotate the key at once, re-enroll every admin, which ends every live elevation, and check the admin request records since the suspected leak. Slice 1 keeps one key at a time (no dual-key reading); the key id byte keeps the door open.

**Enrolment:** only in the console (Decision 2), confirmed by a first code there, so `confirmed_at` is set at creation. There is no enrolment screen: an attacker holding an admin's session can never register his own authenticator.

**Recovery:** no recovery codes. A lost authenticator is solved by running `grant-admin` again in the console (it re-enrolls an active admin), which the platform owner reaches with his EasyPanel access (itself protected outside the system). Recovery codes would be one more long-lived secret to store, show, and steal, for a population of one to three people who already hold the console. (User decision 2026-11-05, Q-1 (a): a lost authenticator is solved by rerunning `grant-admin` from the EasyPanel console; the design, `admin-verify.md`, already assumes this.)

**Replay protection:** a code is accepted only for a step greater than `last_used_step`, written with one conditional `UPDATE ... WHERE id = $1 AND replaced_at IS NULL AND (last_used_step IS NULL OR last_used_step < $2)`; zero rows updated is a refusal. So a code (seen over a shoulder, or replayed from a captured request) works once, also across sessions, and parallel submissions of the same code give one elevation.

**Wrong tries and lockout** (AC-3): each try is recorded in `auth.admin_factor_attempts` (`user_id`, `factor_id`, `attempted_at`, `success`) under a lock of its own per admin, separate from the login's (Amendment 1).

- At most **5 wrong tries in 15 minutes** per admin: then 429 `too_many_attempts` ("Muitas tentativas. Tente de novo mais tarde.") without checking the code, until the oldest of them is 15 minutes old.
- The wrong tries count **only for the second factor** (AC-3, Amendment 1): they add nothing to the login's delays, locks, or warning, and login tries add nothing to them.
- **The elevation's own refusal counts only TOTP tries** (security L-2, option (a)): the elevation answers 429 `too_many_attempts` after 5 wrong TOTP tries in 15 minutes or **20 wrong TOTP tries in 24 hours**; wrong login codes never count here. So an anonymous outsider can't lock the admin out of `/admin`: he would need the admin's session to make TOTP tries. A guesser holding a stolen session gets at most 20 tries a day against 3 valid codes in 10⁶ per try: about 6·10⁻⁵ per day. (Not an oracle: the admin is logged in, as for the contact change.)
- **A correct code erases nothing:** a successful try is recorded as a success row; the earlier wrong rows stay and keep counting in both windows until they age out. Tests: 4 wrong + 1 right + 1 wrong is the 5th wrong in 15 minutes (429 on the next); 20 wrong login codes leave the elevation working; 20 wrong TOTP codes block the elevation and leave the login by code working.
- The cleanup job deletes tries older than 24 hours.
- Accepted consequence: someone with an admin's stolen session can spend 20 TOTP tries and block his elevation for 24 hours. His login by code and his other sessions keep working, and the console can still act.

**Errors:** a wrong, reused, or out-of-window code: 422 `invalid_admin_code`, "Código inválido." (AC-3; a code of its own, because `invalid_code`'s message speaks of codes sent by message).

## Decision 4: the 12-hour elevation and the `/admin` boundary

**The elevation is separate from the session** and bound to it: `auth.admin_elevations` (`id`, `session_id`, `user_id`, `factor_id`, `created_at`, `expires_at` = created + 12 h, `ended_at`). No second cookie: the elevation lives on the server, keyed by the session, so the normal `session` cookie (`HttpOnly`, `Secure`, `SameSite=Lax`) stays the only credential in the browser, and another device needs its own code.

**A successful elevation rotates the session's credential (security M-1).** A session can be up to 30 days old, and a copy of its cookie taken before the elevation (a device, a browser profile, a backup) must not inherit the elevation. So `POST /admin/second-factor`, when the code verifies, in **one transaction** with the elevation insert:

1. issues a new session token (`auth`'s usual generation) and moves the session row to the new token's hash, so the old token no longer resolves to any session (the session keeps its id, expiry, and device; "sair de todos os dispositivos" and logout still find it);
2. inserts the elevation bound to that rotated session;
3. the response sets the `session` cookie again with the new token (`HttpOnly`, `Secure`, `SameSite=Lax`, same path and max-age as at login) and `Cache-Control: no-store`.

If the transaction fails, nothing changes (no elevation, the old token still valid) and the answer is 500. A wrong code rotates nothing. Rotation on `DELETE /admin/second-factor` is not done in slice 1 (optional in the review). Tests: after a successful elevation, the pre-elevation cookie gets 401 on every route, `/admin/*` included (the stale-cookie rule, Erratum 2, L-3); the new cookie works everywhere; two parallel successful submissions give one elevation and one rotation (the replay `UPDATE` of Decision 3 refuses the second).

An elevation is live when: not ended, not expired, its session is live (not ended, not expired), and its `factor_id` is the user's live factor (a reset or revoke kills it). Public query `auth::find_admin_elevation(session_id, user_id) -> Option<AdminElevation>` checks all of it in one query. It ends on logout, "sair de todos os dispositivos", `DELETE /admin/second-factor`, a re-enrolment, a revoke, `UserRemoved`, and `UserPurged`. Never extended: after 12 hours the code is asked again, even mid-use (AC-3).

**Routes of the elevation** (`auth`, `infra/http/admin`):

| Route | Does |
|---|---|
| `POST /admin/second-factor` `{ code }` | checks the code (Decision 3), rotates the session token and creates the elevation in one transaction (M-1 above); 200 `{ second_factor_expires_at }` with a new `Set-Cookie: session=...`; records `auth.admin_elevation.register` (actor `User`, no company); a wrong try records `auth.admin_elevation.attempt` (the code never) |
| `DELETE /admin/second-factor` | ends it ("Sair da administração") |

And, behind the elevation like every admin route, `GET /admin/me` (`auth`, `require_admin`): 200 `{ name, second_factor_expires_at }` (the name through `auth`'s `UserDirectory`). It is the frontend's entry check (`admin-verify.md`): 404 not an admin, 403 `second_factor_required` ask the code, 200 draw the area. Names follow the design (`build/design-platform-admin` `3e38cd22`).

**The admin gate** (`app`, a layer on the admin router only, after Authentication and CSRF, in place of Caller and Actor there):

1. **Browser session only, exactly (security L-1):** the gate passes only when the Authentication layer resolved the caller **from the `session` cookie** and the request carries **no `Authorization` header with a bearer at all** (valid or not). Anything else answers **404 `not_found`**: anonymous, an integration key, an assistant `sca_` token, any other bearer, and also a request with a cookie plus a bearer (where the middleware would use the key, item 7). The Authentication layer records in the request extensions which credential resolved the caller; the gate reads that mark, never the mere presence of a cookie.
2. `party::find_platform_admin(user_id)` finds no active admin: **404 `not_found`** (AC-1), the kernel's body, the same answer as an unknown route.
3. The two `/admin/second-factor` routes: `Caller` `User(user_id)` plus the session id in the extensions; the handler takes them.
4. Every other `/admin/*` route: `auth::find_admin_elevation` must find a live elevation, else **403 `second_factor_required`** ("Digite o código do seu aplicativo autenticador."), which the frontend turns into the code screen. With it: `Caller` `Admin(user_id)`, no `Actor`, `X-Company-Id` ignored.
5. A database error in 2 or 4: 500, never a pass.

The order matters: an active admin's answers (403 `second_factor_required`) differ from a non-admin's (404), which tells only the admin himself that he is one.

**Mounting:** each module exposes a separate `admin_router()` next to its company router; `app` nests them under `/admin` behind the gate, without the `COMPANY_KINDS` check (there is no company). A handler in an admin router takes the kernel's new `AdminCaller` extractor, which answers 404 unless the `Caller` is `Admin`, so a route mounted in the wrong router fails closed. A test walks the router: every `/admin/*` route except `/admin/second-factor` answers 404 to a non-admin session, 403 `second_factor_required` to an admin without elevation, and 404 to an integration key, to an assistant token, to an elevated admin's cookie sent together with an integration key, and to an elevated admin's cookie sent together with an assistant `sca_` token (L-1); `/admin/second-factor` follows the same step 1 and 2 answers.

**What else stays as is:** CORS and CSRF (`Origin` in `ALLOWED_ORIGINS` on every write: the cookie is the credential), the response headers (`Cache-Control: no-store`), the 30-second timeout, `RequestHandled` for every request.

**The assistant:** every `/admin` operation is classified `closed` in `backend/assistant-operations.txt` (the class gate's test forces a line for each), on top of step 1, so the MCP server can neither list nor call them.

**`/me`** gains `platform_admin: bool` (true only for an active admin), so the frontend shows the "Área administrativa" link in the user menu only to him without every user probing `/admin/me` (design question 2, user decision 2026-11-05). It reveals the area only to its own admin.

**Rate limits:**

| Routes | Limit |
|---|---|
| `POST /admin/second-factor` | the shared budget of `/auth/*` (20 per minute per IP), plus Decision 3's 5 wrong per 15 minutes and 20 per 24 hours per user |
| every other `/admin/*` | 120 requests per minute per admin (in memory, like the others); above it 429 `too_many_requests` ("Muitas tentativas. Aguarde um minuto."). It caps a stolen elevated session's scraping of the directory: at `per_page` 100, about 12,000 rows a minute is far above the platform's size, so the cap is a brake and the audit is the record |

## Decision 5: audit of admin actions

There is no company, so admin records are **company-less records** of the existing `audit` tables, the place the audit already reserves for the platform's admins ("Records without a company are for the platform's admins only", audit Pending 1). No company's audit ever shows them, because company reads filter by `company_id`.

- **Requests:** every `/admin/*` request is a `RequestHandled` with actor `Admin(user_id)` and no company (AC-8), denied ones included (a non-admin's 404 is recorded as that user's, so probing leaves a trail). `search` and `document` are already recorded as `[anonymized]`.
- **Changes:** every admin change is an `ActionPerformed` with origin the admin `Caller` (actor `Admin`, no company): in slice 1, `platform.restore_test.register`. The console's grant, revoke, and reset are `System` (Decision 2).
- **Storage, additive and cheap:** `audit.request_records` and `audit.change_records` keep `actor_kind = 'user'` and `actor_id` = the admin's user id, and gain a nullable `BOOLEAN` column `platform_admin` (true for an admin caller, `NULL` otherwise). The domain's `ActorKind` gains `Admin`, read from the pair, and the API shows `actor_kind: "admin"`. Not a new text value in `actor_kind`: its `CHECK` constraints sit on large partitioned tables, and widening them means re-adding the constraint, which scans every partition under an exclusive lock; an `ADD COLUMN` without default is instant. A purged admin is anonymized like any user (his `actor_id` is a user id).
- **Reading them:** not in slice 1. The admin's view of company-less records is spec slice 3 ("records without a company"); until then they are read in the database by the operator (audit Pending 1 stays open for the listing).

## Decision 6: the directory of companies and owners (`party`)

Owned by `party`, which owns companies, members, users, and purge requests. Usecase `ListCompanyDirectoryUseCase` (`&Caller`, `require_admin`), route `GET /admin/companies` (`party_company_directory_list`).

- **Query:** `search` (name, document digits, an owner's e-mail or phone), `status` (`active`, `purge_scheduled`, `removed`), `kind`, `page`, `per_page` (≤ 100); ordered by name.
- **Item (the narrow read model, AC-6, AC-7):** `id`, `name`, `document`, `kind`, `status`, `created_at`, `removed_at`, `purge_at`, `assistant_enabled`, `member_count` (current members), `owners: [{ user_id, name, email, email_proven, phone, phone_proven }]`, `last_activity_at`. Nothing else: no partners, no members other than owners, no settings, no purge requester, no business data. A DTO of its own, never the company's `get`, so a field added to companies later doesn't leak here. A test asserts the item's JSON keys exactly.
- **Status:** `removed` when `deleted_at` is set; else `purge_scheduled` when a purge request is `scheduled`; else `active`. A purged company no longer exists in `party` and isn't listed.
- **Last activity, through a port:** `party` declares `CompanyActivity::last_request_at(company_ids) -> HashMap<Uuid, DateTime<Utc>>`; `app` implements it with a new `audit` query `find_last_request_at(company_ids, since)`: the newest `occurred_at` per company in `audit.request_records` within the last 90 days (one bounded `LATERAL ... ORDER BY occurred_at DESC LIMIT 1` per id of the page, on the `(company_id, occurred_at)` index; the time bound prunes old partitions). No activity in 90 days is `null` ("Sem atividade nos últimos 90 dias"). The port returns only times, never records.
- Reading the directory changes nothing, so it records no `ActionPerformed`; its requests are recorded (Decision 5).

## Decision 7: the backup status (new module `platform`)

A new module crate `platform` (the platform's own operations, not a company's; `COMPANY_KINDS` is irrelevant because it has only admin and caller-only routes). Slice 1: the backup status, the restore tests, the late alerts, the support contact. Later "system health" items land here; support requests (slice 2) get their own module.

**Reader:** gateway `BackupBucketGateway::list(prefix) -> Vec<ObjectInfo { key, size, last_modified }>` (`infra/gateways/r2.rs`, the S3 `ListObjectsV2` call, paginated, at most 10 pages of 1,000 keys, 10-second timeout), with a fake. It only lists; it never reads, writes, or deletes an object.

**What it reads:**

| Backup | Listing | Last copy | Copies kept | Size |
|---|---|---|---|---|
| Banco de dados | `{BACKUP_S3_PREFIX}/` (default `scvc/`) | newest object whose key matches `scvc_*.sql.gz.enc` and size > 0, by `last_modified` | number of such objects | that object's size |
| Arquivos | `{BACKUP_FILES_S3_PREFIX}/runs/` (default `files/runs/`) | newest marker ending in `.ok`, its time from the key's stamp (`last_modified` if it doesn't parse); the newest marker overall gives the last run's result (a `.failed` newer than the last `.ok` shows "A última execução falhou em ...") | number of `.ok` markers kept (each successful daily run within `BACKUP_FILES_KEEP_DAYS`: the days from which a deleted or replaced file can still be brought back); this is what "Cópias guardadas" means for files | `null` in slice 1 (listing `files/current/` costs a call per thousand files; the deploy task may add `bytes=` to the marker's content later, which needs a read permission the API doesn't use) |

**Response of `GET /admin/backups`** (the design's shape): `{ checked_at, database: Backup, files: Backup, alert_recipients: [{ name, email, phone }], last_alert_at }`, `Backup` = `{ status: on_time | late | unreachable | not_configured, last_backup_at, late_since, last_run_failed_at, size_bytes, copies, bucket, prefix, restore_test_due, last_worked_test_on }` (the restore-test fields are per backup, Q-3 (b)); `late_since` is `last_backup_at` + 26 h; `size_bytes` and `copies` are `null` when unknown and the screen hides the row. `alert_recipients` are the active admins (`party::find_platform_admin_contacts`), shown only to admins. The destination shown is `bucket` and `prefix` (AC-9); the keys, the endpoint's account id, and the passphrases never leave the API.

**Job vs on request:** both, over one stored snapshot.

- `platform.backup_snapshots` (one row per backup: `backup` `database|files`, `checked_at`, `reachable`, `last_success_at`, `last_run_failed_at`, `copies`, `size_bytes`): written by every check.
- **Job "Backup status", every hour** (advisory lock, as `System`): checks both, writes the snapshot, then the alert rule below.
- **On request:** `GET /admin/backups` returns the snapshot; when it is older than 10 minutes it checks first (one check at a time, through the same advisory lock; a second request waits up to the check's timeout or gets the stored one). The panel shows `checked_at` ("Consultado às 14:05").
- Cost: two listing calls per check, about 50 a day: R2's free tier and its class-A operation price make it negligible.

**Late:** a backup is late when its `last_success_at` is older than **26 hours** (a daily schedule plus 2 hours of slack, AC-10) or it has no success at all. A listing that fails is `reachable = false`: the panel shows "Não foi possível consultar o destino do backup." and the alert treats it as late (AC-11).

**Alerts and de-duplication:** after each hourly check, for each backup late or unreachable, `platform` inserts into `platform.backup_alerts` (`backup`, `alert_date` = the Brasília date, `reason` `late|unreachable`, `last_success_at`, `created_at`) with a unique `(backup, alert_date)`; only when the row is new, it publishes `BackupLateDetected` (`backup`, `reason`, `last_success_at: Option`, `alert_date`) in the same transaction. So at most one notice per backup per Brasília day while it stays late (AC-10), a restart doesn't resend, and a day's notice is never lost (outbox). `notification` sends template `BackupLate` to every active admin (`RecipientDirectory.platform_admins()`, a new port method backed by `party::find_platform_admin_contacts`), by e-mail and WhatsApp: "O backup de {banco de dados|arquivos} está atrasado desde {dd/mm/aaaa HH:mm}. Confira o serviço no EasyPanel."; without any success known: "O backup de {…} não pôde ser conferido. Confira o serviço no EasyPanel." (text for the PO to confirm). No notice on recovery in slice 1. The job runs only when the reader is configured; without it the panel says "Destino do backup não configurado." and nothing alerts (development).

**Restore tests (AC-12; recorded in the database and naming what was tested, user decision 2026-11-05, Q-3 (b)):** `platform.restore_tests` (`id`, `backup` `database|files` **NOT NULL**, `tested_on` `DATE`, `result` `worked|failed`, `notes` ≤ 1,000 characters, `recorded_by` the admin's user id, `created_at`; index on `(backup, result, tested_on DESC)`). `POST /admin/restore-tests` `{ backup, tested_on, result, notes }` (`backup` required: a missing or unknown value is 422 `invalid` with `field: "backup"`, see Erratum; `tested_on` from 2026-01-01 and not in the future; `require_admin`; records `platform.restore_test.register`, actor `Admin`, no company, `/notes` personal) and `GET /admin/restore-tests` (paginated, newest first, each item with its `backup` and the recorder's name through a `party` port; optional `backup` filter). In `GET /admin/backups`, each `Backup` carries `last_worked_test_on` (the newest `worked` test of that backup) and `restore_test_due: true` when that backup has no `worked` test in the last 90 days ("Faça um teste de restauração." on that backup's card); a test of one backup never satisfies the other. Recorded tests are never edited or removed (a mistake is a new entry).

**Nothing runs a backup (AC-13):** no route triggers, restores, or changes a backup; the panel shows the console commands as text. No route returns a credential.

**The read-only token:** a separate R2 API token, permission "Object Read only", restricted to the backup bucket. R2 has no list-only permission: this token can also download objects, which are encrypted with passphrases the API never has. So a full API compromise yields encrypted copies, not data; the write token stays only in the `backup` services. (User decision 2026-11-05, Q-2 (a): the panel's token is "Object Read only", scoped to the backup bucket.) That claim rests entirely on the passphrase vault, so the token is narrowed further (security L-6, deploy doc D1):

- the token is created scoped to the backup bucket only (no account-wide or other-bucket permission);
- its client IP address filter is limited to the server's egress IP, like the write token (the deploy doc already makes this mandatory for the write token; same for this one);
- the deploy doc writes down a rotation procedure: create the new read-only token, set `BACKUP_STATUS_*` on `api`, redeploy, check the panel reads, then revoke the old token in Cloudflare; rotate at once after any suspected leak of the `api` env.

**Object keys are untrusted input:** the gateway and the snapshot logic parse keys, sizes, and marker stamps defensively (bounded length, the expected pattern or the item is skipped, a stamp that doesn't parse falls back to `last_modified`), and never echo a key or a raw listing error in a response or a user-facing message (logged with the bucket and prefix only).

**Support contact (AC-14):** `GET /support-contact` (`platform`; public, no caller needed: it is a contact the platform publishes anyway; limited by the per-IP budget of `/auth/*`), `{ whatsapp, email }` from env, each `null` when unset; the frontend hides what is `null`, and hides the link when both are. One place to configure, no frontend rebuild. Shown as "Falar com o suporte" in the user menu of the app (Q1) and also on `/entrar` and `/confirmar` (design question 5 (B), user decision 2026-11-05), where it is fetched without a session.

## New environment variables

On the `api` service (all optional; missing ones turn the feature off, never on):

| Variable | Rule |
|---|---|
| `ADMIN_TOTP_KEY` | base64 of exactly 32 random bytes (`openssl rand -base64 32`); anything else stops the startup. Without it the admin router isn't mounted (every `/admin/*` is 404) and `grant-admin` refuses. In the password vault |
| `BACKUP_STATUS_ACCESS_KEY_ID`, `BACKUP_STATUS_SECRET_ACCESS_KEY` | the read-only R2 token (Decision 7); both or neither |
| `BACKUP_S3_ENDPOINT`, `BACKUP_S3_BUCKET`, `BACKUP_S3_PREFIX`, `BACKUP_FILES_S3_PREFIX` | the same values the backup services use, passed to the `api` too by the compose (no new value to type) |
| `SUPPORT_WHATSAPP` | the support's phone: `+` followed by digits, or a Brazilian national number; validated with the kernel's `Phone` (Erratum 2, L-2) |
| `SUPPORT_EMAIL` | validated with the kernel's `Email` |

The `api` service must never receive `BACKUP_S3_ACCESS_KEY_ID`, `BACKUP_S3_SECRET_ACCESS_KEY`, `BACKUP_ENCRYPTION_PASSPHRASE`, `BACKUP_FILES_ENCRYPTION_PASSPHRASE`, `BACKUP_POSTGRES_PASSWORD` (the read-only `backup` role's password), or the heartbeat URLs (`BACKUP_HEARTBEAT_URL`, `BACKUP_FILES_HEARTBEAT_URL`: whoever holds them can fake a healthy ping): `app`'s env contract test fails if the compose maps any of them to `api`.

## Migration (all additive)

`party.platform_admins`; `auth.admin_factors`, `auth.admin_factor_attempts`, `auth.admin_elevations`; `audit` `platform_admin BOOLEAN` on both record tables (nullable, no default: instant on the partitioned tables); `platform` schema with `backup_snapshots`, `backup_alerts`, `restore_tests` (`backup` NOT NULL, a new table), `inbox` (if it ever consumes), `notification`'s template value `backup_late` (a text value added; if a `CHECK` lists templates, it is widened, a small table). Nothing existing is dropped or narrowed.

## Options considered

| Topic | Chosen | Rejected, and why |
|---|---|---|
| Admin caller | `CallerKind::Admin`, no `Actor` | a "super `Actor`" with every permission: every company usecase would accept it, the opposite of D3; a flag on `CallerKind::User`: every `require_user()` usecase would accept the admin |
| Second factor | TOTP enrolled in the console | a second code on the other channel (depends on Evolution staying connected; an attacker who owns the e-mail often owns the phone's WhatsApp Web too); WebAuthn (better, but more frontend and server code; can be added beside TOTP later) |
| Elevation | server row bound to the session | a second cookie or a signed token: another credential to steal and revoke; a check on the session's age: forces a new login every 12 hours and adds no second factor |
| Recovery | console reset | recovery codes (Decision 3) |
| Admin audit | company-less records, `platform_admin` column | a separate admin log table: a second audit to keep, anonymize, and partition; a new `actor_kind` value: rewrites `CHECK`s on large partitioned tables |
| Directory | in `party`, activity by port | in a new module reading `party` tables (breaks boundary rule 3); a copy fed by events (a second source of truth for contacts, more personal data in more places) |
| Backup status | hourly job + on-request refresh over a snapshot | on request only (no alerts without someone opening the panel); job only (stale panel after fixing a backup) |
| Lateness source | the bucket listing | the services' logs (no API access, D4); the heartbeat pings (they go to an external monitor the API doesn't read; it stays as an independent second channel, D1) |

## Slices and parallelization

Order follows the root `CLAUDE.md`: `ux-ui-designer` designs `/admin` (code screen, directory, backups) while the backend runs.

| # | Change | Owner | Needs |
|---|---|---|---|
| B0 | `CallerKind::Admin`, `require_admin`, `AdminCaller` extractor, the `Admin` arms; `BackupLateDetected` in the kernel and its catalog | `backend-dev`, Integration (`shared_kernel`) | — |
| B1 | `party`: `platform_admins`, grant/revoke usecases, revoke on user remove/purge, `find_platform_admin`, `find_platform_admin_contacts`, the directory usecase and route, the `CompanyActivity` port | `backend-dev`, Owns: `party` | B0 |
| B2 | `auth`: factors, sealing, attempts and their own two limits, elevations, the three routes, `find_admin_elevation`, enroll/reset/remove usecases for the console, cleanup on logout, `UserRemoved`, `UserPurged`, and the cleanup job | `backend-dev`, Owns: `auth` | B0 |
| B3 | `audit`: `platform_admin` column, `ActorKind::Admin` mapping, `find_last_request_at` | `backend-dev`, Owns: `audit` | B0 |
| B4 | `platform` (new crate): gateway and fake, snapshots, job usecase, alerts, restore tests (`backup` required, due per backup), `GET /support-contact` (public) | `backend-dev`, Owns: `platform` | B0 |
| B5 | `notification`: template `BackupLate`, `RecipientDirectory.platform_admins()` | `backend-dev`, Owns: `notification` | B0 |
| B6 | `app`: env vars, the admin router and gate, the rate limits, the console commands, the job, the port adapters, `/me` `platform_admin`, the assistant classification (`closed`), `openapi.json` | `backend-dev`, Integration | B1 to B5 approved |
| D1 | compose: pass `BACKUP_S3_ENDPOINT`, `BACKUP_S3_BUCKET`, both prefixes, and `BACKUP_STATUS_*` to `api` (never the write token, the passphrases, `BACKUP_POSTGRES_PASSWORD`, or the heartbeat URLs); `ADMIN_TOTP_KEY`, `SUPPORT_*`; the deploy doc: the read-only token (step 4 of "Backups" already creates it as "Object Read only" on the backup bucket; state its IP filter explicitly and add its rotation, L-6); "Alerta de backup parado" keeps the external heartbeat as a second channel next to the panel (reword its "until the panel shows..."); grant the first admin, then clear the terminal and scrollback (I-1); a lost authenticator = rerun `grant-admin` (Q-1); `ADMIN_TOTP_KEY` rotation and leak response (L-4); NTP | DevOps, on top of `build/deploy-backup-r2` (delta 1 `5e471caf`) | B6 |
| F1 | `frontend/src/features/admin/` and `src/app/admin/`: own layout (no company switcher), code screen, Companhias, Backups (restore-test form with a required "Banco de dados" / "Arquivos" choice; the 90-day reminder per backup card, Q-3) | `frontend-dev`, Owns: `admin` | design, B6 |
| F2 | shell: "Área administrativa" link in the user menu, only when `/me` `platform_admin` (Q2); "Falar com o suporte" in the user menu (Q1) and on `/entrar` and `/confirmar` (Q5), from public `GET /support-contact`; `schema.ts` | `frontend-dev`, Integration | B6 |

B1 to B5 run in parallel (at most 3 `backend-dev` at once: B1, B2, B4 first; B3 and B5 are small). Then `security-qa` on the whole change before release.

## Risks

- **The console is the root of trust.** Whoever has the EasyPanel console can grant an admin; this is accepted (it also has the database). EasyPanel's own login should have 2FA (deploy checklist).
- **Session theft plus code theft** (a phished TOTP code typed into a fake page) gives one 12-hour elevation. Mitigations: the elevation dies with the session ("sair de todos os dispositivos"), revocation is immediate, every request is recorded. WebAuthn would close it; not in slice 1.
- **Copied session cookie** (security M-1): closed by rotating the session token on a successful elevation (Decision 4); a cookie copied before the elevation is dead afterwards.
- **Lockout by a session thief** (Decision 3): 20 wrong TOTP codes block the admin's elevation for 24 hours, not his login by code (Amendment 1); the console can still act. An outsider without the session can't touch the elevation (L-2, option (a)).
- **`ADMIN_TOTP_KEY` lost or leaked:** lost means re-enrolling every admin; leaked plus a database copy gives the secrets (the backups contain the sealed secrets, so the key must not live next to the backup passphrases in the same vault entry). A sealed secret that doesn't open fails closed (Decision 3); the runbook has the rotation and leak response (L-4).
- **The read-only token can download** the encrypted backups (Decision 7; accepted by the user, Q-2 (a), 2026-11-05).
- **Directory scraping by an elevated session:** contacts of every owner. Bounded by the per-admin limit, the 12-hour elevation, and the audit; the panel is the product's purpose (D2), so it can't be removed.
- **Rollback:** an older binary can't decode an event whose actor is `{"kind": "admin"}` (it would fail in the outbox and wait for a newer version). Production only rolls forward; the failed events are re-queued after the fix.
- **Clock drift** beyond ±30 s refuses every code: NTP on the server.
- **Lateness rests on names:** a renamed file pattern in the backup image makes the panel say "late"; that fails safe (an alert, not silence).

## What `security-qa` must check

1. No route creates, revokes, or resets an admin or a factor (`openapi.json` and the routers); the console commands write the secret only to stdout, never to `tracing`, events, the audit, or a response.
2. The gate: non-admin session, integration key, assistant token, anonymous → 404 on every `/admin/*`; admin without elevation → 403 `second_factor_required` on every route but `/admin/second-factor`; `X-Company-Id` never builds an `Actor` there; a revoked admin's next request → 404; an elevation from another session, an expired one, one of a replaced factor, or one whose session ended → refused.
3. No company usecase is reachable with an `Admin` caller (no `Actor` constructor; `require_user` refuses it), and an admin calling company routes with a company he isn't a member of gets the normal refusal (AC-5).
4. TOTP: constant-time compare; replay of a used code refused, also across sessions and in parallel; the window is ±1 step; 5 wrong in 15 minutes and the 20-per-24-hours cap enforced under the per-user lock; the code never in logs or the audit.
5. Sealing: AES-256-GCM, random nonce per seal, associated data binds the row; a sealed secret moved to another row fails; the key's format checked at startup; nothing returns the secret.
6. CSRF on every `/admin` write (Origin), `Cache-Control: no-store` on every admin answer.
7. Directory: the item's keys are exactly those of Decision 6; no business data; `search` anonymized in the request records; pagination capped.
8. Backups: the API env has no write token or passphrase (env contract test); the gateway only lists; no credential, endpoint account id, or passphrase in any response; restore-test notes are personal fields.
9. Audit: every admin request recorded with the admin as actor and no company, refused ones included; company audit lists never show them.
10. Dependencies added (`totp` or hand-written RFC 6238, `qrcode` for the console, the S3 client), audited.
11. M-1: a successful elevation rotates the session token in the same transaction; the pre-elevation cookie is refused afterwards (test).
12. L-1: the gate passes only a cookie-resolved caller with no bearer; cookie plus integration key and cookie plus `sca_` token answer 404 (router test).
13. L-2: the elevation's 429 counts only TOTP tries; wrong login codes don't block it; a correct code erases no earlier wrong try.
14. L-3: `grant-admin` and `revoke-admin` match only proven contacts; `grant-admin` shows the masked match and asks `s/N`.
15. L-4: a sealed secret that doesn't open is a 500, logged without secret or code, not counted as a wrong try; fresh nonce per seal; runbook rotation and leak response.
16. L-5: no `Admin` arm passes except `require_admin`, audit, and serialization; `require_system` tests refuse `Admin`; the kernel test.
17. L-6: the deploy doc scopes the read token to the backup bucket (and the server IP where possible) with a rotation procedure; object keys parsed defensively and never echoed.

## Consequences

- **Good:** the D3 rule is enforced by types and routing, not by discipline; the admin area is off unless `ADMIN_TOTP_KEY` is set; the backup panel needs no change in the backup services and works when they are down; everything is additive.
- **Costs:** a new caller kind touches many matches once (B0); a new crate (`platform`); the TOTP and the gate are security-critical code (`security-qa` before release).
- **Reversibility:** removing `ADMIN_TOTP_KEY` closes the area at once; the new tables and the audit column can stay empty.

## Alignment with the design (`build/design-platform-admin` `3e38cd22`)

- **Confirmed as proposed:** `GET /admin/me` (with `second_factor_expires_at`), 403 `second_factor_required`, `POST /admin/second-factor` (plus `DELETE` to leave), `GET /admin/companies` (`search`, `kind`, `status`), `GET /admin/backups` (shape in Decision 7, extended with `not_configured`, `late_since`, `last_run_failed_at`, `restore_test_due`), `GET|POST /admin/restore-tests`, `GET /support-contact` (public), `/me` `platform_admin`, and no enrolment screen or recovery codes.
- **Wrong TOTP codes:** 422 `invalid_admin_code` "Código inválido."; 429 `too_many_attempts` "Muitas tentativas. Tente de novo mais tarde." after 5 wrong TOTP codes in 15 minutes or 20 wrong TOTP codes in 24 hours (Decision 3; wrong login codes never block the elevation). The screen shows the API's message as it comes, as designed.
- **"Cópias guardadas" for files:** the successful daily runs kept (Decision 7); the files' size is `null` in slice 1, so its row is hidden.
- **The manual-backup commands** shown by the panel (as text, AC-13) are the wrapper scripts of `build/deploy-backup-r2` delta 1: `docker exec scvc-backup sh /backup-db.sh once` for the database (never the image's `backup.sh`, which skips the size and retention guards) and `docker exec scvc-backup-files sh /backup-files.sh once` for the files. Both must end in `once`: without it the script runs its schedule loop and never returns. The `... once force` variants are for the operator after a check and are not shown by the panel.
- **The lost authenticator:** "the operator runs `grant-admin` again" from the EasyPanel console, as designed and decided (Q-1): the command re-enrolls an active admin after a confirmation (Decision 2).
- **Menu entries (Q1, Q2, Q5):** "Falar com o suporte" and, for admins only, "Área administrativa" in the user menu; the support contact also on `/entrar` and `/confirmar`.

## Alignment notes for the PO

- **AC-5:** today a user who sends `X-Company-Id` of a company he isn't a member of gets 403 `forbidden` (middleware, item 9), not 404. "As for any user" is what this ADR keeps; the AC's "404" should read "the same refusal as any user (403)".
- **AC-2:** the console also asks the first code before saving (enrolment confirmed in the console); the setup is still printed once.
- **AC-10, AC-11:** the unreachable case uses its own sentence when no success is known (Decision 7); please confirm the texts.
- **AC-9:** the files backup shows no size in slice 1 (Decision 7).
- **AC-12 (Q-3 (b)):** the form requires "Banco de dados" or "Arquivos", and the 90-day reminder is per backup; please reflect it in AC-12.
- **AC-14 (Q1, Q5):** "Falar com o suporte" sits in the user menu (not the help menu) and also on `/entrar` and `/confirmar`; please reflect it in AC-14.
- **Privacy notice (security I-4):** the notice should say that the platform's admins see company owners' contacts and documents (the D2 directory). A PO and LGPD item, no code.
- **AC-3 (security L-2):** wrong TOTP codes count only toward the elevation's own limits, 5 in 15 minutes and 20 in 24 hours (Decision 3, Amendment 1). AC-3's wording says so.
- Pending items: slice 1 resolves none of `auth` Pending 1, `audit` Pending 1, `party` Pending 1 (they are slices 3 and 4); the module docs get new topic files when built (`party/docs/platform-admins.md`, `auth/docs/admin-factor.md`, `platform`'s `CLAUDE.md`, plus the middleware, jobs, env, caller, events, and notification docs).

## Security review conditions (2026-11-05)

QA [Security] reviewed `2d69ecef`: approved with conditions. Where each finding is addressed:

| Finding | Addressed in |
|---|---|
| M-1 (Medium) elevation reused an old session token | Decision 4, "A successful elevation rotates the session's credential"; route table; Risks; check 11 |
| L-1 browser session only, exactly | Decision 4, gate step 1 and the router test; check 12 |
| L-2 outsider blocks the elevation | Decision 3, "Wrong tries and lockout" (option (a)); Risks; PO note on AC-3; check 13 |
| L-3 grant to a proven identity | Decision 2, `grant-admin` and `revoke-admin`; check 14 |
| L-4 unreadable sealed secret, key rotation | Decision 3, "Encryption at rest"; D1; Risks; check 15 |
| L-5 B0 `Admin` arms deny | Decision 1, "B0 rule"; check 16 |
| L-6 narrow the R2 read token | Decision 7, "The read-only token"; D1; check 17 |
| I-1 console output of `grant-admin` | Decision 2 note; D1 |
| I-2 no recovery codes | supports Q-1 (a), chosen by the user 2026-11-05 |
| I-3 `/me` `platform_admin` | accepted as designed (Decision 4) |
| I-4 privacy notice | Alignment notes for the PO |
| I-5 alert rule | confirmed as designed (Decision 7) |

The final `security-qa` gate checks M-1 and L-1 to L-5 implemented and tested, L-6 in the deploy doc, and the new dependencies audited (checks 10 to 17).

## Questions for the user (resolved 2026-11-05)

The user answered "todas como recomendado" (2026-11-05; `docs/delivery/decisions.md`, canonical product text in `docs/product/features/platform-admin.md`).

- **Q-1 (recovery codes):** (a) none; a lost authenticator is reset by rerunning `grant-admin` from the EasyPanel console (recommended). **Decided: (a)** (spec Q3). Rejected: (b) 10 single-use recovery codes printed at the grant.
- **Q-3 (the restore test names the backup; design question 4):** (b) yes, "Banco de dados" or "Arquivos", recorded in the database, with the 90-day reminder per backup (recommended). **Decided: (b)** (spec Q4); applied in Decision 7 (`backup` NOT NULL, `restore_test_due` and `last_worked_test_on` per `Backup`). Rejected: (a) no backup named, as the first AC-12 said; and keeping the restore-test record outside the database (files only).
- **Q-2 (the read token):** (a) a token "Object Read only" restricted to the backup bucket, which could download the encrypted copies but never decrypt them (recommended). **Decided: (a).** Rejected: (b) no API access to R2, with the backup services pushing their status (custom images, delays slice 1).
- **Spec Q1, Q2, Q5 (shell, not architecture):** "Falar com o suporte" in the user menu; "Área administrativa" in the user menu, admins only; the support contact also on `/entrar` and `/confirmar`. Applied in Decisions 4 and 7 and in F2.

## Erratum (2026-11-05, after acceptance)

Precisions from the implementation; none changes a decision.

1. **Cleanup retention (B2):** the cleanup job also deletes elevations that ended or expired, and factors that were replaced, once they are 30 days old (the 24-hour rule for tries in Decision 3 stays). `list-admins` still shows the last elevation time: B2 delta 1 keeps it on the factor, so the cleanup doesn't erase it.
2. **Restore-test validation:** a missing or unknown `backup` on `POST /admin/restore-tests` answers 422 `invalid` with `field: "backup"` (`DomainError::Invalid`, [http](../../backend/docs/http.md)), not `validation`.
3. **Envelope:** every response follows [http](../../backend/docs/http.md): `GET /admin/me`, `POST /admin/second-factor`, `GET /admin/backups`, and `GET /support-contact` answer `{ "data": { ... } }` with the shapes of Decisions 4 and 7 inside `data`; lists carry `meta`. `DELETE /admin/second-factor` answers 204 with no body.
4. **`tested_on` floor:** a restore test's `tested_on` is between 2026-01-01 and today (Brasília); anything else is 422 `invalid` with `field: "tested_on"`.
5. **Refused files run (`build/deploy-backup-r2` `815abc46`):** when a files run is refused because another one holds the lock, `backup-files` writes `files/runs/<started>.locked` (body `status=locked`) instead of `.failed`. The panel treats `.locked` as neither a failure nor a good copy. It doesn't set `last_run_failed_at`, doesn't count among "Cópias guardadas", and is skipped when finding "the newest marker overall", so only `.ok` and `.failed` decide the last run's result. Markers with any other suffix are skipped, as before.

## Erratum 2 (2026-11-05, B6 review)

What the B6 review settled (`inbox/reports/cr-arch-admin-b6.md`, "ADR deviations"); the body above is aligned where noted.

1. **D-1, grant order:** `grant-admin` saves the factor first, then the grant. `auth`'s enroll verifies the code and saves the factor in one call, so "nothing saved until the code verifies" needs this order. A factor without a grant opens nothing (gate step 2 answers 404); a rerun takes the reset path and replaces it. Decision 2 amended.
2. **D-4, admin flag in the audit:** the `platform_admin` flag of the request record (Decision 5) is set from gate step 2 (active grant confirmed), so an active admin's denied requests (403 `second_factor_required`, 429, and the `/admin/second-factor` requests) are recorded as admin. The handler's `Caller` is `Admin` only after the elevation (step 4). A non-admin never carries the flag.
3. **D-5, bearer on `/admin`:** a bearer is never resolved on `/admin/*` (L-1 answers 404 to any bearer, valid or not; checking it would add a database read and a 401 path). So a leaked key probing `/admin` is recorded as anonymous (with its IP), not under its company: an exception to the middleware rule "a key's requests show in its company".
4. **D-6, `revoke-admin`:** it shows the masked match and asks `s/N`, like `grant-admin` (L-3), and it also deletes a leftover factor of a user who has no active grant. Decision 2 amended.
5. **D-3, console use cases:** not a deviation. B2's "enroll/reset/remove usecases for the console" are what the three commands of Decision 2 call; there are no other commands.
6. **L-2, `SUPPORT_WHATSAPP`:** it accepts `+` followed by digits, or a Brazilian national number (the kernel's `Phone`); "E.164 digits" was wrong. Env table amended.
7. **L-3, pre-elevation cookie:** after the rotation (M-1) the old cookie gets 401 everywhere, `/admin/*` included, by the stale-cookie rule, not 404 on `/admin`. This is not an oracle: the answer is the same for any dead session, admin or not. Decision 4's test amended.
8. **L-1, router walk:** the router test iterates the operation list (`openapi.json`). On top of it, a source test that allows `/admin` routes only in the modules' `admin_router()` is **required** (Maestro decision 2026-11-05), so a route mounted outside the admin router can't escape the walk; B6 delta 1 adds it.
9. **D-2, QR code:** B6 delta 1 adds the `qrcode` crate with default features off and prints a text QR in the terminal, as Decision 2 says. AC-2 stays as is; the dependency is audited under check 10.

## Amendment 1 (2026-12-30): second-factor tries and the login's lock-out protection (#90)

**Status:** proposed (Software Architect). In code: the tables, the browser's cookie, and the counting, which nothing calls yet. **Amends:** Decision 3, "Wrong tries and lockout". **Rules and values:** decided by the user on 2026-11-27, in [auth, Lock-out protection](../../backend/crates/auth/docs/codes-and-security.md#lock-out-protection-r-01); acceptance criteria AC-3 to AC-10 of [login-lockout-protection](../product/features/login-lockout-protection.md). No value changes here. This amendment says how the rules are built, and reads two of them more narrowly (A3).

Decision 3 counted wrong second-factor codes toward the login's cap of 20 wrong tries per user in 24 hours. Backlog #90 removes that cap, because a stranger can fill it and lock a person out. Nothing is left to count them in.

Below, a **try** is a request to confirm a code, right or wrong. Its **source** is who sends it: the browser, when it has already signed in to the account being tried, and otherwise the internet address (A4).

### A1. Second-factor tries count only for the second factor

**Decided.** A TOTP try is recorded in `auth.admin_factor_attempts` and counted only there, under a lock of its own (`auth.admin_factor_attempts:{user_id}`). Decision 3's limits stay: 5 wrong in 15 minutes and 20 wrong in 24 hours per admin, then 429 `too_many_attempts` without checking the code. TOTP tries and login tries never add to each other. Neither feature is built, so #23 and #90 can be built in any order.

**Why.** Only someone who holds the admin's live session can make a TOTP try. A stranger can't fill this cap, which is the problem #90 solves, and it holds a thief to 20 tries a day.

**Refused:**
- Adding TOTP tries to the login's delays: a stolen session would slow down the admin's login, and the warning (A5) would say "Ninguém entrou" when someone has.
- A delay instead of the cap: one try every 30 seconds is 2,880 a day, about 0.9% a day of hitting one of the 3 valid codes, against 0.006% with the cap.
- Counting per session: several stolen sessions would multiply the tries, and the console already gives the admin his access back.

### A2. The counts live in PostgreSQL, one row per try

```sql
CREATE TABLE auth.login_activity (
  id          UUID PRIMARY KEY,
  kind        TEXT NOT NULL CHECK (kind IN ('login_try', 'confirmation_try', 'code_request')),
  account_key TEXT NULL,
  source_key  TEXT NULL,
  user_id     UUID NULL,
  occurred_at TIMESTAMPTZ NOT NULL,
  CHECK (kind = 'code_request' OR account_key IS NOT NULL)
);
CREATE INDEX login_activity_account_idx ON auth.login_activity (account_key, occurred_at);
CREATE INDEX login_activity_source_idx ON auth.login_activity (source_key, occurred_at);
CREATE INDEX login_activity_user_idx ON auth.login_activity (user_id, occurred_at);
```

| Column | Holds |
|---|---|
| `kind` | `login_try` (`POST /auth/sessions`), `confirmation_try` (the two signed-in confirmations), `code_request` (`POST /auth/codes`) |
| `account_key` | keyed hash of the contact typed; for a browser that already signed in to the account, of the contact and that browser; for a signed-in confirmation, of the user's id. Empty on a code request |
| `source_key` | keyed hash of the browser or of the address; empty when there is no source (A4) |
| `user_id` | the user found, when there is one: for the warning (A5) and the purge. Empty on a code request |

The keyed hash is HMAC-SHA256 with `AUTH_CODE_SECRET` over a label, a line break, and the value (labels `account`, `account-browser`, `confirmation`, `address`, `browser`). A code's own hash covers 6 digits only, so the two never meet. Changing the secret restarts the counts.

**Every refusal leaves the same row**, for an unknown contact, no usable code, or a wrong code; otherwise the count would tell who has an account. The transaction that uses a right code deletes that try's row.

**Two people at once.** The row is inserted and committed first, and only then the rows are counted, as two statements and never inside one transaction. Each request then counts itself and every row committed before its own, so at most 30 tries of a source are compared before it locks, however many arrive together, and no database lock is taken. (A burst right at the limit may have a few more refused than one by one.) Inside one transaction they would not see each other.

**The lock is not stored.** A source is locked while any of its tries of the last hour was the 30th or later within the hour before that try. The 30th is still compared; one that finds more than 30, its own included, is refused as locked. Tries refused by the lock are not recorded, so it ends 1 hour after the 30th wrong try even if someone insists, and one source can't fill the table. In the same way, a code request past the 20 in 24 hours is not recorded.

**Cleanup and restarts.** The daily `auth` job deletes rows older than 24 hours; `UserPurged` deletes the user's. A restart loses nothing, and the counts would hold with more than one API process. (Production runs one. Its limit of 20 requests a minute is in memory and restarts with it.) A deploy gives waiting requests 30 seconds to end and cuts the rest; their tries are already counted.

**A wait holds nothing.** It starts after the last database call, each of which has already returned its connection, and it is the async timer of `answer_floor::wait_out`, so no worker is blocked. At most 256 requests wait at the same time (a `Semaphore`). Past that, a refusal comes at the usual 1 second, and nobody is refused because of it. One address can hold about 10, with 20 requests a minute and waits of 30 seconds.

**Refused:**
- Counting in memory, like the 20 a minute: every deploy would release everyone.
- One row per key with a counter: it can't tell the last hour from the hour before.
- `auth.login_code_attempts`: it requires a user and a code, so it can't hold a try for a contact without an account. Making the columns optional would loosen the table.
- Redis: one more service to run and back up, for a few rows a day.

### A3. The delay

**Decided.**
- **Only a refusal waits.** From the 6th wrong try on an account in the last hour, and from the 11th of a source, the answer comes after 2, 4, 8, 16, and then always 30 seconds: `min(2^(n - free), 30)` for the n-th try, with `free` 5 or 10. When both delays apply, the longer one is used. It runs from the start of the request, and never goes under the 1 second that every login refusal already takes (SEC-04). A login refused by the lock waits 30 seconds.
- **The right code is answered at once**, however many wrong tries the account has had. Only a locked source doesn't get it through, because then no code is compared.
- **The account is the contact typed**, whether it has an account or not. A browser that already signed in to the account counts only its own tries there.
- **After a login**, the browser starts again from zero on that account: a new one becomes known, with a count of its own, and a known one has its earlier wrong tries there deleted. The other sources' tries stay until they are an hour old.
- **What the person is told** is the same as today: 422 `invalid_code`, the same text, no new header. The screen explains the wait by its own clock: after 3 seconds, "Conferindo o código. Isso pode levar até 30 segundos."; after a refusal that took 10 seconds or more, "A resposta demora quando há muitas tentativas com código errado. Se o seu código está certo, espere 1 hora ou tente por outra internet, como a do celular."
- **The two signed-in confirmations** (contact change and company purge) wait the same way for a wrong code. A locked source gets 429 `too_many_attempts` at once: the person is inside their own account, so it tells nothing about anyone else. A contact other than the one the code went to still counts nothing.
- The three routes get a request limit of 50 seconds instead of 30, the same as one part of an upload and under the proxy's 60.

**Why.** What limits guessing is the code itself: 5 tries for each, and 5 codes an hour for each contact. Those 25 tries take under 9 minutes with every delay applied. Holding back the right code too would stop nobody, and it would let a stranger make the owner wait 30 seconds from another address.

**The two narrower readings.** The rule says that "each further confirmation waits" and that the count restarts "at a login of that account". Here only wrong confirmations wait, and a login restarts the count of the browser that signed in. AC-4 of the spec is worded to match.

**Refused:**
- 429 with `Retry-After` on the login: it tells a stranger how many tries the contact has had, and it refuses the owner's right code because of someone else's tries.
- Waiting before comparing: the same harm to the owner, with no gain against guessing.
- Counting by the user found instead of the contact typed: a person's e-mail and phone would share a count, which tells a stranger that both belong to the same person.
- Clearing the whole account's count at a login: the stranger's delay would vanish, telling him that the account exists and that its owner has just signed in.

### A4. Address, browser, and the cookie

**The address** is `auth::ClientIp`, which `app` already resolves behind the proxy (`TRUSTED_PROXY_HOPS`). Its key is the IPv4 address or the /64 network of an IPv6 address, the same as in the limit of 20 a minute: `client_key` moves from `rate_limit.rs` to `shared_kernel`, and both use it.

**An address that isn't a client's** (loopback, private, link-local, unique-local, unspecified, or none) is no source: only the rules per account and per contact apply. Outside loopback, the log gets a warning. Behind the proxy, such an address is the proxy's own, so with a wrong setting 30 wrong tries would lock everyone out.

**The browser** is known to an account when it brings the `device` cookie and that user has a session, active or not, opened with it. Then it is the source, instead of the address.

| Case | What happens |
|---|---|
| A whole office behind one address | each browser that already signed in has its own count. Only browsers new to the account share the address's 30 wrong tries an hour and 20 code requests in 24 hours |
| A phone that changes address | recognized by its cookie on any network; a new phone counts on the address it is using |
| A computer shared by several people | one cookie, known for each person who signed in on it |
| A cookie made up by the sender | no session has it, so the address counts |

**The cookie.** `device=<43 characters>; HttpOnly; Secure; SameSite=Lax; Path=/auth; Max-Age=5184000` (60 days). Only a successful `POST /auth/sessions` sets it: it keeps a well-formed value that the browser sent, or makes a new one. The value is 32 random bytes and says nothing about the person. The server keeps only its SHA-256, in a new `auth.sessions.device_hash`. It opens nothing: a stolen one gives its holder only a count of his own.

**Personal data (LGPD).**
- Purpose: protecting the login, nothing else. It is a strictly necessary cookie, so it needs no consent banner, but the privacy notice must name it (an item for the PO).
- The tries keep keyed hashes, never the contact or the address in clear, for 24 hours (48 at most, because the job runs once a day).
- The browser's hash lives and dies with its session row, deleted 30 days after the session ends. So a browser is recognized for 30 to 60 days after its last login.
- `UserPurged` deletes the user's tries, warnings, and sessions.
- The cookie, its hash, the contact, and the address of a try never go to the log, the audit, an event, or an API answer. (The audit's request record keeps the address, as today.)

**Refused:**
- Counting on the address and on the browser at the same time: a stranger in the same office would lock the owner's own browser, against AC-7.
- Trusting any cookie: a new one on each try would never be locked.
- Recognizing the browser by its characteristics (model, screen, fonts): more personal data, and easy to copy.
- A cookie for every visitor: it follows people who never signed in, and protects nobody.
- A plain hash of the address: there are only 4 billion IPv4 addresses, so it can be undone by trying them all.

### A5. The warning to the owner

**Decided.**
- **Event:** `LoginTriesDetected { user_id }`, from `auth`, not sensitive. After a refused login, `auth` publishes it when the user has 6 or more wrong **login** tries in the last hour, over the e-mail and the phone together, and wasn't warned in the last 24 hours.
- **Once a day:** `auth.login_notices (user_id UUID PRIMARY KEY, notified_at TIMESTAMPTZ NOT NULL)`, with an upsert that only succeeds when the earlier warning is 24 hours old. The event and its audit record (`auth.login_notice.register`) go in the same transaction, so two parallel tries give one warning. The daily job deletes rows older than 24 hours.
- **Template:** `login_tries` in `notification`, sent by e-mail to a proven e-mail, otherwise by WhatsApp to a proven phone. With neither, only the inbox entry is recorded.
- **Text**, as the user decided: subject "Tentativas de entrada na sua conta"; body "Alguém tentou entrar na sua conta do {app_name} com códigos errados. Ninguém entrou: sem o código, não é possível acessar a conta. Se foi você, não precisa fazer nada. Nunca passe seus códigos para ninguém." It never carries a code, an address, or a place.

**Why.** The count is by user, so 3 tries on the e-mail and 3 on the phone are seen as one attack. It only decides the warning, never a delay, so a stranger learns nothing from it.

**Refused:**
- Counting the signed-in confirmations and the second factor: "Ninguém entrou" would be false, because whoever makes those tries is already in.
- Only the bell inside the system: the person may be signed out, and the user decided e-mail or WhatsApp for this one.
- Letting `notification` remember the day: `auth` would publish an event for every wrong try.

### A6. Order of the checks, and the other callers

`POST /auth/sessions`: 20 requests a minute per address (429 `too_many_requests`; not a try, nothing was compared) → session cookie and `Origin`, as today → contact parsed (422 `invalid`, not a try) → user found or not, browser known or not → is the source locked? → the try is recorded and counted → 5 tries per code → comparison → right: 201 at once; wrong: warning if due, wait, 422.

`POST /auth/codes`: the same up to the contact → 20 requests in 24 hours for the source → 1 a minute and 5 an hour for the contact → code sent → 202 at 1 second, always the same. Every request with a valid contact counts, sent or not. If only sent codes counted, asking for one's own code afterwards would tell whether the earlier contacts have accounts.

**Why this order.** The limit in memory costs nothing and protects the database, so it stays first. The lock comes before the code, so a locked source can't spend the 5 tries of someone's code.

**The caps per user.**
- The 20 wrong tries go away in every flow.
- The 20 codes go away for sign-up and login codes, and **stay for contact change and company purge codes**, counted over those two purposes only. An event asks for them, with no address in it. Without the cap, a signed-in person could make the system send WhatsApp messages to other people's phones at 20 a minute. No stranger can spend it, so it locks nobody out. With 5 tries per code, it also holds a stolen session to 100 tries a day on these two confirmations.

**The assistant and the integration keys.** These routes are closed to the assistant. Keys and assistant tokens are checked before them and are 256-bit secrets, so nobody guesses one. A wrong one answers 401 and counts nothing here, so an integration left with an old key can't lock the office's login.

**The browser suite.** It runs on the loopback address, so the rules per address don't apply to it. Each test signs up a new person, and the longest run of wrong codes is 3, below the 5 without delay. It needs no change and no exception. The rules per address are tested in the API, with `X-Forwarded-For` and one trusted proxy.

**Refused:**
- Counting as tries the requests that the 20 a minute already refused: nothing was compared, and a screen that repeats itself would lock its own office.
- A variable that turns the protection off for tests: sooner or later it is set in production.

### A7. Migrations, going back, and the switch

**Migrations**, all with `SET LOCAL lock_timeout = '5s'`, numbered above the last one of each module (`20261104120000` in `auth`, `20261219120000` in `notification`):
1. `auth`: creates `auth.login_activity` and `auth.login_notices`.
2. `auth`: `ALTER TABLE auth.sessions ADD COLUMN device_hash TEXT NULL`.
3. `notification`: adds `login_tries` to `deliveries_template_check`. No row changes, but it loosens a check, so it waits for the user's yes.

**Going back.** An older `api` refuses to start when it finds a migration it doesn't know. So the migrations ship in a first release with the new rules switched off. From then on, going back to that release needs only the code; before it, the way is forward. `auth.login_code_attempts` keeps being written, so the old cap finds its count. Dropping it is a separate task that needs the user's yes.

**The switch** is one constant, `LOCKOUT_PROTECTION_ACTIVE: bool = false` in `auth`, like `COMPANY_NEGATIVE_ACTIVE`. While it is false, the caps per user apply as today. Turning it on, in a later release, replaces all of them at once.

**Refused:**
- An environment variable: it could be turned off without a review, and going back one release does the same job.
- Turning the rules on one by one: there would be days with neither the old cap nor the new lock.

### What this leaves open

- **A stranger can still leave a contact without a working code, for a few hours.** He asks for the 5 codes of the hour and spends each with 5 wrong tries, below the lock of 30. The cap of 20 requests holds one address to 4 hours a day for one contact. Today, about 25 requests stop the whole account for 24 hours. The limits per contact and the 5 tries per code are unchanged by the user's decision.
- **Guessing from many addresses gets easier**: from 20 tries a day per account to 600 for each contact, about 0.06% a day against 0.002% today. It takes 6 addresses, and the owner gets 120 codes a day and the warning. A single IPv6 line often has 256 networks of the size counted here, so one person can have the 6.
