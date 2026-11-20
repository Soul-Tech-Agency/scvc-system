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
    pub fn new(code_secret: Vec<u8>, log_codes: bool) -> Self;   // Debug prints the secret as "[redacted]"
}
```

- `code_secret` is the raw bytes of `AUTH_CODE_SECRET`; `app` refuses to start when it has fewer than 32 bytes. `log_codes` is `APP_ENV == development`. No `AppEnv` type crosses the boundary.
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
| Compute the IP (`CLIENT_IP_HEADER` rules, parsed as `IpAddr`, else the connection address) and the `User-Agent`; insert `ClientInfo` before the rate limit | `app` middleware (it reuses `ClientInfo` for the rate limit and `RequestHandled`) |
| `Authorization: Bearer` present: the key is used and the cookie ignored (no `CurrentSession`, no CSRF check) | `app` middleware |
| A key whose company `find_companies` doesn't return (removed): 401 | `app` middleware |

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
