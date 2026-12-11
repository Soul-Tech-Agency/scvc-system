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
    #[error("{message}")]
    Detailed { code: &'static str, message: String, field: Option<Cow<'static, str>>, keys: Box<ErrorKeys> },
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

`StockShortfall` (ADR 0031 D3) is additive too: a stock route's refusal for a balance (`insufficient_stock`, `negative_balance_unconfirmed`) carries `StockShortfall { index, line, product_id, owner_id, harvest_id, unit, current, resulting }`, rendered as `error.balance` (`ErrorBalance`, an optional field of `ErrorDetail`, written only when set); `current` and `resulting` are `null` when `shows_balances` is false.

`Detailed` (ADR 0041 §6c) is additive too: a 422 refusal with its own `code` and `message`, an optional **dynamic** `field` path (`Cow<'static, str>`, so a usecase can name a line, `Cow::Owned(format!("allocations[{i}].quantity"))`, or a fixed field, `Cow::Borrowed("version")`), and `ErrorKeys { title_id: Option<Uuid>, contract_id: Option<Uuid>, over_contract: Vec<OverContract> }` (`ErrorKeys::default()` is empty), where `OverContract { contract_id: Uuid, number: String, excess: i64 }` is one contract taken past its quantity (`excess` in grams, > 0), in the request's line order. They are rendered as `error.title_id`, `error.contract_id` and `error.over_contract` (`[{ contract_id, number, excess }]`, `ErrorOverContract`), each written only when set (an empty `over_contract` is omitted), so every other body is unchanged. `title_id` is the receivable that blocks `title_has_settlements`; `contract_id` the covered or blocking part's contract (`sale_invoiced_value_change`, `title_has_settlements`); `over_contract` answers `allocation_over_contract` and `purchase_over_contract`. `AtIndex` around a `Detailed` adds `index` as for any other error.

`FieldRule` and `ForbiddenBecause` (ADR 0022, S3) are additive: `DomainError`, `Rule`, and `Forbidden` keep their shape and their bodies. `UseCaseError::on_field(field)` turns a `Domain(Rule)` into a `FieldRule` on that field and leaves any other error as it is, so an entity keeps returning `Rule` and the usecase, which knows the input, names the field.

With the `postgres` feature, the kernel implements `From<sqlx::Error> for RepositoryError` (modules can't, because of the orphan rule), so `?` converts sqlx errors in `infra/database`: a unique or foreign key violation becomes `Conflict` with the constraint's name, and any other error becomes `Unexpected`, keeping it as the source.

With the `http` feature, `UseCaseError` implements axum's `IntoResponse` (modules can't, because of the orphan rule). The body is `{ "error": { "code": "...", "message": "...", "field": "..." } }`, with `field` only for `Invalid`, `FieldRule`, `StockShortfall` and `Detailed` (when set). For 500 and 502, the details go only to the log. The body's type is `ErrorBody { error: ErrorDetail { code, message, field: Option<String>, reason: Option<String>, index: Option<usize>, balance: Option<ErrorBalance>, harvest_id: Option<Uuid>, title_id: Option<Uuid>, contract_id: Option<Uuid>, over_contract: Option<Vec<ErrorOverContract>> } }`, every optional key written only when set, which derives `ToSchema`, so every module's OpenAPI can reference it. `reason` is a machine sub-code a route sets on its own (ADR 0018 Amendment 3, addition 4: the verdict of `signature_not_verified`); it is written only when set, so every other body is unchanged. `ErrorBody::new(code, message)` builds one without `field` or `reason`, `with_field` and `with_reason` add them, and `http::error_response(status, code, message)` turns one into a response, for errors that aren't a `UseCaseError` (`app`'s 404 `route_not_found` for a route it doesn't serve, 405, 429, and 503).

| Error | Status | `code` | `message` |
|---|---|---|---|
| `DomainError::Invalid` | 422 | `invalid` | its own |
| `DomainError::Rule` | 422 | its own | its own |
| `UseCaseError::Unauthenticated` | 401 | `unauthenticated` | Faça login para continuar. |
| `UseCaseError::Forbidden` | 403 | `forbidden` | Você não tem permissão para esta ação. |
| `UseCaseError::ForbiddenBecause` | 403 | `forbidden` | its own |
| `UseCaseError::FieldRule` | 422 | its own, with `field` | its own |
| `UseCaseError::StockShortfall` | 422 | its own, with `field` and `balance` | its own |
| `UseCaseError::Detailed` | 422 | its own, with `field`, `title_id`, `contract_id`, `over_contract` when set | its own |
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
