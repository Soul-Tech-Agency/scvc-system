# Slice #0 contract: party, auth, and app

What `party` (S1), `auth` (S2), and `app` (S3) promise each other, so they can be built in parallel. The rules stay in the module docs: [backend](../../backend/CLAUDE.md), [shared_kernel](../../backend/crates/shared_kernel/CLAUDE.md), [app](../../backend/app/CLAUDE.md), [party](../../backend/crates/party/CLAUDE.md), [auth](../../backend/crates/auth/CLAUDE.md). Scope: [backlog #0](../product/backlog.md).

## 1. lib.rs exports for app

Both modules export the same shape. Routers are `axum::Router` (state `()`, already applied) with absolute paths (`/me`, `/auth/codes`); `app` `merge`s them, never `nest`s. The permission catalog is `Arc<[&'static str]>`, built by `app` from `party::PERMISSIONS` and `auth::PERMISSIONS`. Subscribers come as one `Vec` per module, so later features add subscribers without touching `app`.

```rust
// party
pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()>;
pub const PERMISSIONS: &[&str];                         // company:update, member:*, partner:*
pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];
pub use infra::http::ApiDoc;
pub fn router(pool: PgPool, permission_catalog: Arc<[&'static str]>) -> Router;
pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>>;   // party.UserConfirmed
pub fn purge_unconfirmed_users_usecase(pool: PgPool) -> PurgeUnconfirmedUsersUseCase;
pub use /* usecase */ {PurgeUnconfirmedUsersUseCase, PurgeUnconfirmedUsersRequest, PurgeUnconfirmedUsersResponse};

// auth
pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()>;
pub const PERMISSIONS: &[&str];                         // integration_key:*
pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];
pub use infra::http::ApiDoc;
pub fn router(pool: PgPool, users: Arc<dyn UserDirectory>, permission_catalog: Arc<[&'static str]>, config: AuthConfig) -> Router;
pub fn subscribers(pool: PgPool, config: AuthConfig) -> Vec<Arc<dyn EventSubscriber>>;
    // auth.UserRegistered, auth.UserRemoved, auth.UserPurged, auth.CompanyRemoved
pub fn clean_up_usecase(pool: PgPool) -> CleanUpUseCase;
pub use /* usecase */ {CleanUpUseCase, CleanUpRequest, CleanUpResponse};

#[derive(Clone)]
pub struct AuthConfig { /* private */ }
impl AuthConfig {
    pub fn new(code_secret: Vec<u8>, log_codes: bool) -> Result<Self, DomainError>;   // Debug prints the secret as "[redacted]"
}
```

- `code_secret` is the raw bytes of `AUTH_CODE_SECRET`. `AuthConfig::new` rejects fewer than 32 bytes with `DomainError::Invalid` (field `code_secret`), and `app`'s `Config` checks the same when it reads the environment; `app` turns either error into a configuration error and exits with failure at startup (Maestro decision, 2026-11-21). `log_codes` is `APP_ENV == development`. No `AppEnv` type crosses the boundary.
- Out of slice #0, so not built: `party`'s subscribers for `ContactChangeConfirmed`, `CompanyPurgeConfirmed`, `CompanyExportReady`; `auth`'s for `ContactChangeRequested`, `CompanyPurgeRequested`, `CompanyPurged`.

Job usecases (`System` only; any other caller gets `Forbidden("system")`):

```rust
pub struct PurgeUnconfirmedUsersRequest;
pub struct PurgeUnconfirmedUsersResponse { pub purged: u64 }
impl PurgeUnconfirmedUsersUseCase {
    pub async fn handle(&self, caller: &Caller, request: PurgeUnconfirmedUsersRequest)
        -> Result<PurgeUnconfirmedUsersResponse, UseCaseError>;
}

pub struct CleanUpRequest;
pub struct CleanUpResponse { pub codes: u64, pub sessions: u64 }
impl CleanUpUseCase {
    pub async fn handle(&self, caller: &Caller, request: CleanUpRequest) -> Result<CleanUpResponse, UseCaseError>;
}
```

- Job responses carry counts, not entities (they touch many rows); `app` only logs them. The usecase reads the clock itself (`Utc::now()`).
- `app` calls them with `Caller::system(None)`. Each purged user is its own transaction (`UserPurged` + `ActionPerformed`), so one failure doesn't undo the others.

## 2. Public queries, DTOs, and the UserDirectory port

All queries take `&PgPool`, return `Result<_, RepositoryError>` (`?` turns it into `UseCaseError`), skip removed records, and return an empty `Vec` for empty `ids` without querying. Missing ids are left out silently; order isn't guaranteed. DTOs use kernel value objects (`Email`, `Phone`, `Document`, `Address`, `PartnerType`, `CompanyKind`), never module entities.

```rust
// party, in application/queries/
pub struct Membership { pub owner: bool, pub permissions: BTreeSet<String>, pub kind: CompanyKind }
pub async fn find_membership(pool: &PgPool, company_id: Uuid, user_id: Uuid) -> Result<Option<Membership>, RepositoryError>;
    // None: not a member, membership removed, or company removed. Owner: permissions is empty.

pub struct CompanySummary { pub id: Uuid, pub name: String, pub document: Document, pub kind: CompanyKind }
pub async fn find_companies(pool: &PgPool, ids: &[Uuid]) -> Result<Vec<CompanySummary>, RepositoryError>;

pub enum Contact { Email(Email), Phone(Phone) }
pub struct UserSummary { pub id: Uuid, pub email: Email, pub phone: Phone, pub confirmed: bool }
pub async fn find_user_by_contact(pool: &PgPool, contact: &Contact) -> Result<Option<UserSummary>, RepositoryError>;
    // unconfirmed users included, with confirmed = false

pub struct PartnerSummary { pub id: Uuid, pub name: String, pub types: Vec<PartnerType> }
pub async fn find_partners(pool: &PgPool, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<PartnerSummary>, RepositoryError>;

pub struct PartnerDetails { pub id: Uuid, pub name: String, pub document: Document, pub state_registration: Option<String>, pub address: Option<Address> }
pub async fn find_partner_details(pool: &PgPool, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<PartnerDetails>, RepositoryError>;

pub struct MemberContact { pub user_id: Uuid, pub name: String, pub email: Email, pub phone: Phone, pub owner: bool }
pub async fn find_member_contacts(pool: &PgPool, company_id: Uuid) -> Result<Vec<MemberContact>, RepositoryError>;
    // empty if the company is removed

pub struct UserContact { pub user_id: Uuid, pub name: String, pub email: Email, pub phone: Phone }
pub async fn find_user_contacts(pool: &PgPool, ids: &[Uuid]) -> Result<Vec<UserContact>, RepositoryError>;
```

```rust
// auth, in application/queries/
pub struct AuthenticatedSession { pub session_id: Uuid, pub user_id: Uuid }
pub async fn authenticate_session(pool: &PgPool, token: &str) -> Result<Option<AuthenticatedSession>, RepositoryError>;

pub struct AuthenticatedKey { pub key_id: Uuid, pub company_id: Uuid, pub permissions: BTreeSet<String> }
pub async fn authenticate_key(pool: &PgPool, key: &str) -> Result<Option<AuthenticatedKey>, RepositoryError>;
```

- A malformed token or key is `Ok(None)`, never an error. `Err` is only a database failure (the middleware answers 500).
- Token and key formats are `auth`'s business; `app` passes the raw cookie value and the raw text after `Bearer `.

Port, in `auth`'s `application/ports/user_directory.rs` (`auth` can't use `party::Contact`, so it has its own):

```rust
pub enum Contact { Email(Email), Phone(Phone) }
pub struct DirectoryUser { pub id: Uuid, pub email: Email, pub phone: Phone, pub confirmed: bool }

#[async_trait]
pub trait UserDirectory: Send + Sync {
    async fn find_by_contact(&self, contact: &Contact) -> Result<Option<DirectoryUser>, UseCaseError>;
}
```

`app`'s `PartyUserDirectory` maps `auth::Contact` to `party::Contact`, calls `party::find_user_by_contact`, and maps `UserSummary` field by field to `DirectoryUser`.

## 3. Seams between the middleware and the modules

`auth` owns the cookie and defines the two extension types; `app` fills them. Both are exported from `auth`'s `lib.rs`:

```rust
pub const SESSION_COOKIE: &str = "session";
pub fn expired_session_cookie() -> HeaderValue;          // session=; Max-Age=0; same attributes

#[derive(Clone, Copy)]
pub struct CurrentSession { pub id: Uuid }               // only when a session cookie authenticated

#[derive(Clone, Default)]
pub struct ClientInfo { pub ip: Option<String>, pub user_agent: Option<String> }   // every request
```

**Who does what**

| Step | Owner |
|---|---|
| Set the cookie on `POST /auth/sessions` (`HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=2592000`) | `auth` handler |
| Clear it on `DELETE /auth/sessions/current`, on `DELETE /auth/sessions/{id}` when `id` is the current session, and on `DELETE /auth/sessions` (end all) | `auth` handler, with `expired_session_cookie()` |
| Read the cookie, call `authenticate_session`, insert `Caller` and `CurrentSession` | `app` middleware |
| Cookie that doesn't authenticate: 401 `unauthenticated` **plus** `expired_session_cookie()`, so the browser drops it and the next `/auth/codes` works | `app` middleware |
| Compute the IP (`CLIENT_IP_HEADER`: with `x-forwarded-for`, its **last** address, the one the proxy appended, since earlier ones can be forged by the client; with `cf-connecting-ip`, its value; parsed as `IpAddr`, else the connection address) and the `User-Agent`; insert `ClientInfo` before the rate limit | `app` middleware (it reuses `ClientInfo` for the rate limit and `RequestHandled`) |
| `Authorization: Bearer` present: the key is used and the cookie ignored (no `CurrentSession`, no CSRF check) | `app` middleware |
| A key whose company `find_companies` doesn't return (removed): 401 | `app` middleware |
| Rate limit: `POST /users` shares the `/auth/*` limiter (20 per minute per IP, 429 `too_many_requests`) | `app` middleware (user decision, 2026-11-20) |
| The limiter's key is the IPv4 address, or the IPv6 address's /64 prefix (one client usually holds a whole /64) | `app` middleware (Maestro decision, 2026-11-21) |
| 405 Method Not Allowed answers with the kernel's `ErrorBody` (`method_not_allowed`, "Requisição inválida."), like the unknown-route 404 | `app` (Maestro decision, 2026-11-21) |

**In `auth`'s handlers**

- Handlers take `Option<Extension<CurrentSession>>` and `Option<Extension<ClientInfo>>`, so the router also works in tests without `app`'s middleware.
- Usecase requests carry them as plain data: `RegisterSessionRequest { contact, code, ip: Option<String>, user_agent: Option<String> }` and `RemoveSessionRequest { id }`, `RemoveAllSessionsRequest {}`, `ListSessionsRequest { current_session_id: Option<Uuid>, page }`.
- `DELETE /auth/sessions/current`: the handler reads `CurrentSession`; the usecase first runs `caller.require_user()?` (so an integration key gets 403), and a missing session id is `Unauthenticated`.
- The session token goes only into `Set-Cookie`, never into a body. `auth` truncates `user_agent` to 512 characters before storing it.
- Session list items have `current: bool`. The same `current_session_id` field serves `ConfirmContactChangeUseCase` in #2 (ends every session but the current one).

**Routes `auth` adds where its doc is silent:** `DELETE /auth/sessions` ends all of the user's sessions, the current one included ("sair de todos os dispositivos"); `GET /auth/sessions` lists; `DELETE /auth/sessions/{id}` ends one. Integration keys follow the standard routes at `/integration-keys`.

## 4. Data access

**Decision: runtime queries with `FromRow`, no `query!` macros.** Reason: agents compile without a database most of the time, and a shared `.sqlx` offline cache would conflict across parallel worktrees.

- `sqlx::query_as::<_, XRow>(SQL).bind(..)` and `sqlx::query(SQL)`, with private `#[derive(FromRow)]` row structs in `infra/database`. Never `query!`, `query_as!`, or `query_scalar!`; no `.sqlx/` folder, no `SQLX_OFFLINE`, no `cargo sqlx prepare`. `sqlx::migrate!()` is fine (it reads files, not the database).
- SQL is a `&'static str`. Optional filters use `($1::text IS NULL OR ...)`, not string building, so `AssertSqlSafe` stays in the kernel's `inbox` only.
- Kernel enums are stored as `TEXT` and read as `String`, converted with `as_str()` / `FromStr`; value objects are rebuilt with their constructors. No `sqlx::Type` derives on kernel types. A stored value that fails to convert is `RepositoryError::Unexpected`.
- `TEXT[]` (partner types, nothing else in this slice) is read as `Vec<String>`.
- Errors: `is_unique_violation()` becomes `RepositoryError::Conflict(constraint name)`; anything else `Unexpected`.
- A uniqueness the user should see with its own code (e-mail, phone, or document in use) is checked by the usecase through a repository `exists_*` method before writing, returning the rule error; the unique index stays as the race guard (generic 409).
- Because SQL isn't checked at compile time, every `Pg*Repository` and every public query has `#[sqlx::test]` tests against the local Postgres (`DATABASE_URL`), run only at validation. They apply the crate's own migrations through a `pub(crate) static MIGRATOR: Migrator = sqlx::migrate!();` that `migrate` also uses.

## 5. Other decisions and open questions

**Coordination**

- S1 owns `crates/party`, S2 `crates/auth`, S3 `app`. Each adds its own crate to the workspace `members` and any new shared dependency to `[workspace.dependencies]`, reusing the versions there; the Maestro resolves the one-line `Cargo.toml` and `Cargo.lock` conflicts.
- S1's and S2's first commit is the `lib.rs` surface of sections 1–3 with `todo!()` bodies, so the Maestro can merge it early and S3 compiles against it.
- Events in this slice (kernel, from S0a): `UserRegistered`, `UserConfirmed`, `UserRemoved`, `UserPurged`, `CompanyRemoved`, `PartnerPurged`, `LoginCodeRequested`, `ActionPerformed`, `RequestHandled`. `LoginCodeRequested`, `PartnerPurged`, and `ActionPerformed` have no subscriber until #2–#4, so they wait in the outbox: expected, not a defect.

**HTTP and OpenAPI**

- Schema names are unique across the workspace: `<Action><Entity>Body` for request bodies, `<Entity>Data` for an item, `<Entity>Response` (`{ data }`) and `<Entity>ListResponse` (`{ data, meta }`). Entity names don't repeat between `party` and `auth`, so merged specs don't overwrite each other.
- Security scheme names, declared by `app`: `session` and `integration_key`. Anonymous routes (`POST /users`, `POST /auth/codes`, `POST /auth/sessions`) declare `security(())`; user-only routes `session`; company routes both. Each module's `ApiDoc` lists the kernel's `ErrorBody` and `PageMeta`; `app` adds `X-Company-Id`.
- `GET /companies` items have `owner: bool` (for the company picker).
- `System`-only usecases check `matches!(caller.kind(), CallerKind::System)` and otherwise return `Forbidden("system")`.

**Rule error codes** (decided by the user, 2026-11-20). Users read "empresa", never "companhia".

| Code | Kind | When | Message |
|---|---|---|---|
| `last_owner` | `Rule` | a member change would leave the company without an owner | A empresa precisa ter pelo menos um dono. |
| `sole_owner` | `Rule` | user `remove`/`purge` while the only owner of one or more companies, removed ones included (until purged) | Você é o único dono da empresa {nome}. Defina outro dono antes de excluir sua conta. With several, all names: "das empresas {A}, {B} e {C}". |
| `email_in_use`, `phone_in_use`, `document_in_use` | `Rule` | sign-up (`POST /users`), one code per field taken, checked in that order | **placeholder** until the Maestro sends the text: "Este e-mail já está cadastrado." / "Este telefone já está cadastrado." / "Este CPF ou CNPJ já está cadastrado." |
| `document_in_use` | `Rule` | company register | Já existe uma empresa com este CPF ou CNPJ. |
| `document_in_use` | `Rule` | partner register and update | Já existe um parceiro com este CPF ou CNPJ. |
| `name_in_use` | `Rule` | integration key register and update | Já existe uma chave com este nome. |
| `invalid_code` | `Rule` | as in `auth`'s doc | (from the doc) |

Privilege escalation (granting a permission one lacks, a `Restricted` member touching an owner) is 403 `forbidden`.

**User decisions (2026-11-20)**

- Out of #0: `GET /companies?removed=true` (#22), member `register` (#1), contact change (#2), notifications (#3), audit (#4), company purge and export (#14/#22), so also the purge request in company `get`.
- Sign-up says which field is taken (table above).
- Member `get`/`list` items: `name` and `email` for anyone with `member:read`; `phone` only for callers who can manage members, as `Option` (absent otherwise), in the same schema. **Open:** the exact permission; the Maestro will send it. Until then S1 leaves `phone` always `None`.

**Still open (waiting for the Maestro):** the sign-up texts of `email_in_use`, `phone_in_use`, `document_in_use`, and the permission that shows a member's phone.

## 6. Kernel technical decisions (S0a/S0b, 2026-11-20)

Answers to Backend Dev A's questions. Items marked **change** are work for the kernel owner.

| # | Question | Decision |
|---|---|---|
| a | `[lints.cargo] unused_dependencies = "allow"` in `party`, `auth`, `app` | OK as a scaffold. Each crate's owner removes the table in the task where the crate's code first compiles against its deps; `backend-qa` rejects a crate that still has it at the end of the slice. |
| b | `rand` 0.10 (`OsRng` is now `rand::rngs::SysRng`) | Keep 0.10. `SysRng` is the operating system's generator that `auth`'s doc means by `OsRng`. |
| c | `EventEnvelope::new` returns `Self`, payload serialization failure becomes `null` | Keep `Self` (the signature the docs fix). Event payloads are plain structs whose serialization can't fail; each event has a round-trip test. A `null` payload would fail decoding and end as a failed event, not be lost. |
| d | `CallerKind` JSON | Frozen as is: `{"type":"anonymous"}`, `{"type":"user","id":"<uuid>"}`, `{"type":"integration","id":"<uuid>"}`, `{"type":"system"}`. It is stored in the outbox and read by `audit`, so it only grows (new variants), never changes. |
| e | Validation the docs don't spell out | Accepted: `Phone` (no `+`: 10 or 11 Brazilian digits; `+55`: 10 or 11 after the code; other `+`: E.164, 8 to 15 digits); `Document` accepts only `.` `-` `/` and space as mask; `Address` error fields `address.<field>`; `Permission` resource in snake_case. **Change:** `Address` state is trimmed and uppercased before the check (`sp` → `SP`), like `Document` uppercases. |
| f | Handler without `Caller` → 500; `ApiJson` without a JSON `Content-Type` → 400 | Both accepted. |
| g | `sqlx::Error` → `RepositoryError` and the `DomainError` helpers | **Change:** expose it as `impl From<sqlx::Error> for RepositoryError` (feature `postgres`), so modules write `?`; the private `repository_error` goes. Keep `DomainError::invalid` and `DomainError::rule`. |
| h | A corrupted outbox row blocks `claim` | **Change:** `claim` selects `id, event_type, payload` as `serde_json::Value` and decodes each row on its own. A row that doesn't decode gets, in the same transaction, `failed_at = now()`, `last_error = 'undecodable envelope'`, and is left out of the result; it is logged at `error` with id and type only. The signature stays `Result<Vec<EventEnvelope>, RepositoryError>`. |
| i | sqlx TLS | Add `tls-rustls-ring-webpki` to the workspace `sqlx` features: pure Rust (no OpenSSL in the image), with bundled root certificates. Whether TLS is used is then only `sslmode` in `DATABASE_URL`. **User decision:** Postgres runs on the production server; whenever the connection leaves the host, `sslmode=verify-full`. Checked in sqlx 0.9.1's source: with this feature, `verify-full` checks the chain and the hostname (webpki), and `sslrootcert=<path>` (or `PGSSLROOTCERT`) adds a private CA's PEM to the bundled roots. webpki matches the hostname only against the certificate's SAN (not the CN), and an IP in the URL needs an IP SAN. |
