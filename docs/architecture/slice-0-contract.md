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

## 4. Data access

## 5. Other decisions and open questions
