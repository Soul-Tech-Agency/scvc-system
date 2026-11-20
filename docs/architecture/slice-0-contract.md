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

## 3. Seams between the middleware and the modules

## 4. Data access

## 5. Other decisions and open questions
