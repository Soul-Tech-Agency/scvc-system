# Errors, HTTP extractors, and pagination

## Errors

```rust
#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("invalid {field}: {message}")]
    Invalid { field: &'static str, message: String },
    #[error("{message}")]
    Rule { code: &'static str, message: String },
}

#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("unexpected repository error")]
    Unexpected(#[source] Box<dyn std::error::Error + Send + Sync>),
}

#[derive(Debug, thiserror::Error)]
pub enum UseCaseError {
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error("unauthenticated")]
    Unauthenticated,
    #[error("missing permission: {0}")]
    Forbidden(&'static str),
    #[error("{message}")]
    FieldRule { code: &'static str, field: &'static str, message: String },
    #[error("missing permission: {permission}")]
    ForbiddenBecause { permission: &'static str, message: String },
    #[error("{message}")]
    StockShortfall { code: &'static str, message: String, field: &'static str, shortfall: Box<StockShortfall>, shows_balances: bool },
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("{message}")]
    Conflict { code: &'static str, message: String },
    #[error("{message}")]
    RateLimited { code: &'static str, message: String },
    #[error("{service} failed")]
    Gateway {
        service: &'static str,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}
```

`AtIndex { index, error }` (ADR 0031 D4, `UseCaseError::at_index`) answers the inner error with `error.index`, the refused item of a batch route (written only when set); it never nests. With the `postgres` feature, `shared_kernel::contention(error)` turns a `RepositoryError` whose sqlx source has SQLSTATE `55P03`, `40P01`, `40001` or `57014` (a `statement_timeout`) into `RepositoryError::Conflict(CONTENTION)` (`"contention"`), for a usecase to answer 409 `contention`; it is applied only before a commit, never to the commit itself.

`Detailed(Box<Detailed>)` (ADR 0035 D12, Amendment 1, A2.11) is additive: a refusal whose paths are built at run time, or that carries several of them. `Detailed { status: DetailedStatus, code, message, field: Option<String>, details: Vec<PathMessage>, fields: Vec<Option<String>>, block, excess_mm: Option<String>, conflicting_template_id: Option<Uuid>, page_count: Option<u32>, duplicates: Vec<ErrorDuplicateTitle>, registered: Vec<ErrorRegistered>, title_id: Option<Uuid>, contract_id: Option<Uuid>, purchase_id: Option<Uuid>, input_purchase_id: Option<Uuid>, ticket_id: Option<Uuid>, over_contract: Vec<ErrorOverContract> }` (`duplicates`: the titles of finance's `possible_duplicate_title`, `{ id, description, amount, due_on }`; `registered`: what the same code found for a purchase opened from a note, `{ kind, id, label, date, amount, reason }`), where `DetailedStatus` is `NotFound` (404), `Conflict` (409), `Gone` (410, ADR 0029's `upload_expired`), `UnprocessableEntity` (422) or `ServiceUnavailable` (503, `render_busy`) and `PathMessage { path, message, offset: Option<usize> }`. Build it with `Detailed::new(status, code, message)` plus `with_field`, `with_details`, `with_page_count`, `with_title`, `with_contract`, `with_purchase`, `with_input_purchase`, `with_ticket`, `with_registered`, `with_over_contract` (or set the public fields); `?` or `.into()` turns it into a `UseCaseError`. It is boxed so `UseCaseError` stays small. Each field is written only when set (`details` and `fields` only when not empty): `details` lists every refused item of `invalid` (and `field` the first one's path), `fields` the value paths of `form_overflow` (`null` the page itself), `block` and `excess_mm` the first block that doesn't fit of `template_overflow`, `conflicting_template_id` the active template holding the name of `template_name_in_use`, `page_count` the pages of `document_too_long`. `ErrorDetail` gains the same six optional fields and implements `Default`, so a route that builds one by hand ends with `..ErrorDetail::default()`. Inside `AtIndex` it keeps its fields and adds `index`. ADR 0041 §6c: `title_id` is the receivable that blocks (`title_has_settlements`, `sale_split_locked`), `contract_id` the contract of the refused part of a sale, and `over_contract` the contracts `allocation_over_contract` takes past their quantity (`ErrorOverContract { contract_id, number, excess }`, `excess` in grams, above 0); each is written only when set. `purchase_id` is the purchase that holds the note of `invoice_has_purchase` (#154, AC-41), and `ticket_id` the scale ticket of `invoice_has_ticket` (#184, AC-12), only for who may read it.

The period close (ADR 0045 D9) adds optional fields to `ErrorDetail`, each written only when set: `scope: Option<PeriodScope>` (`account`, `month` or `intercompany`), `month: Option<String>` (`yyyy-MM`) and `account_id: Option<Uuid>` for `period_closed`; `open_accounts: Option<Vec<ErrorOpenAccount>>` (`{ id, name }`) for `month_accounts_open`; `differences: Option<i64>` and `difference_cents: Option<i64>` for `period_not_reconciled`. `ErrorBody::new` leaves them all `None`; a route sets them on `body.error`. `UseCaseError::PeriodClosed { message, scope, month, account_id }` (and `RepositoryError::PeriodClosed`, which converts into it) fills `scope`, `month` and `account_id` (only for `account`) under code `period_closed`. `UseCaseError::CloseRefused { code, message, month, differences, difference_cents, open_accounts }` (ADR 0045 R11.3) answers 422 with its own code and fills the ones set: `month` for `period_close_order` and `statement_incomplete_period`, `differences` (`Option<u16>`, saturating at 65535, widened to the `Option<i64>` of `ErrorDetail`) and `difference_cents` for `period_not_reconciled`, `open_accounts` (`ErrorOpenAccount { id, name }`, defined in `error.rs` and re-exported by `http`) for `month_accounts_open`. Outside the kernel, build an `ErrorDetail` from `ErrorBody::new(code, message).error`, never as a struct literal, so a new optional field doesn't break the build.

`StockShortfall` (ADR 0031 D3) is additive too: a stock route's refusal for a balance (`insufficient_stock`, `negative_balance_unconfirmed`) carries `StockShortfall { index, line, product_id, owner_id, harvest_id, unit, current, resulting }`, rendered as `error.balance` (`ErrorBalance`, an optional field of `ErrorDetail`, written only when set); `current` and `resulting` are `null` when `shows_balances` is false.

`FieldRule` and `ForbiddenBecause` (ADR 0022, S3) are additive: `DomainError`, `Rule`, and `Forbidden` keep their shape and their bodies. `UseCaseError::on_field(field)` turns a `Domain(Rule)` into a `FieldRule` on that field and leaves any other error as it is, so an entity keeps returning `Rule` and the usecase, which knows the input, names the field.

With the `postgres` feature, the kernel implements `From<sqlx::Error> for RepositoryError` (modules can't, because of the orphan rule), so `?` converts sqlx errors in `infra/database`: a unique or foreign key violation becomes `Conflict` with the constraint's name, and any other error becomes `Unexpected`, keeping it as the source.

With the `http` feature, `UseCaseError` implements axum's `IntoResponse` (modules can't, because of the orphan rule). The body is `{ "error": { "code": "...", "message": "...", "field": "..." } }`, with `field` only for `Invalid` and `FieldRule`. For 500 and 502, the details go only to the log. The body's type is `ErrorBody { error: ErrorDetail { code, message, field: Option<String>, reason: Option<String> } }`, which derives `ToSchema`, so every module's OpenAPI can reference it. `reason` is a machine sub-code a route sets on its own (ADR 0018 Amendment 3, addition 4: the verdict of `signature_not_verified`); it is written only when set, so every other body is unchanged. `ErrorBody::new(code, message)` builds one without `field` or `reason`, `with_field` and `with_reason` add them, and `http::error_response(status, code, message)` turns one into a response, for errors that aren't a `UseCaseError` (`app`'s 404 `route_not_found` for a route it doesn't serve, 405, 429, and 503).

| Error | Status | `code` | `message` |
|---|---|---|---|
| `DomainError::Invalid` | 422 | `invalid` | its own |
| `DomainError::Rule` | 422 | its own | its own |
| `UseCaseError::Unauthenticated` | 401 | `unauthenticated` | Faça login para continuar. |
| `UseCaseError::Forbidden` | 403 | `forbidden` | Você não tem permissão para esta ação. |
| `UseCaseError::ForbiddenBecause` | 403 | `forbidden` | its own |
| `UseCaseError::FieldRule` | 422 | its own, with `field` | its own |
| `UseCaseError::StockShortfall` | 422 | its own, with `field` and `balance` | its own |
| `UseCaseError::Detailed` | 404, 409, 410, 422 or 503 (its `status`) | its own, with the fields it sets | its own |
| `UseCaseError::PeriodClosed` | 422 | `period_closed`, with `scope`, `month` and `account_id` | its own |
| `UseCaseError::CloseRefused` | 422 | its own, with `month`, `differences`, `difference_cents` and `open_accounts` when set | its own |
| `UseCaseError::NotFound` | 404 | `not_found` | Registro não encontrado. |
| `UseCaseError::Conflict` | 409 | its own | its own |
| `UseCaseError::RateLimited` | 429 | its own | its own |
| `UseCaseError::Gateway` | 502 | `gateway_error` | Serviço externo indisponível. Tente novamente em instantes. |
| `RepositoryError::Conflict` | 409 | `conflict` | Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente. |
| `RepositoryError::Unexpected` | 500 | `internal` | Erro interno. Tente novamente. |
| input rejected by an extractor | 400 | `bad_request` | Requisição inválida. |
| no active company (`Actor` extractor) | 400 | `company_required` | Selecione uma companhia. |

## HTTP extractors (feature `http`)

- `ApiJson<T>`, `ApiQuery<T>`, and `ApiPath<T>` work like axum's `Json`, `Query`, and `Path`, but a rejection answers 400 `bad_request` with the error body.
- `Option<ApiJson<T>>` is for an optional body: an empty body (with or without a `Content-Type`) is `None`; any other body is read as `ApiJson<T>`, with the same 400 and the route's body limit.
- `IdempotentJson<T>` is `ApiJson<T>` plus the optional `Idempotency-Key` header (see `crates/shared_kernel/docs/register-retries.md`).
- `Caller` and `Actor` implement `FromRequestParts`, reading what `app`'s middleware puts in the request extensions. `Caller` is always there. `Actor` is there only when the request has an active company; without it, the extractor answers 401 `unauthenticated` for an anonymous caller and 400 `company_required` otherwise.
- `http::CompanyRejection` (`MalformedHeader` or `NotAMember`) is what `app` puts in the extensions instead of an `Actor` when the `X-Company-Id` header can't give one. Only the `Actor` extractor answers it (400 `bad_request` or 403 `forbidden`), so a route that takes only the `Caller` ignores the header.
- `http::ActorUse` is a flag `app` puts in the extensions next to an `Actor`; the `Actor` extractor sets it when it hands the `Actor` to a handler (`is_used()`), so `app` knows the request acted on a company (see RequestHandled in `app/docs/middleware.md`). Cloning it shares the flag.

## Pagination

```rust
pub struct PageRequest {
    page: u32,
    per_page: u32,
}

impl PageRequest {
    pub fn new(page: Option<u32>, per_page: Option<u32>) -> Result<Self, DomainError>;
    pub fn page(&self) -> u32;
    pub fn per_page(&self) -> u32;
    pub fn limit(&self) -> i64;
    pub fn offset(&self) -> i64;
}

pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
}

pub struct PageMeta {
    pub page: u32,
    pub per_page: u32,
    pub total: i64,
}

impl PageMeta {
    pub fn new(request: &PageRequest, total: i64) -> Self;
}
```

`page` defaults to 1 and `per_page` to 20; `page` below 1 or `per_page` outside 1–100 is `DomainError::Invalid`.
