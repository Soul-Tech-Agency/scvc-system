# Errors, HTTP, pagination, and OpenAPI

## Errors

Errors are only `shared_kernel` types, written with `thiserror`. Modules never define error enums.

| Error | Use for | HTTP |
|---|---|---|
| `DomainError::Invalid { field, message }` | invalid data in a value object or entity | 422 `invalid` |
| `DomainError::Rule { code, message }` | a broken business rule (`code` e.g. `insufficient_stock`) | 422, the rule's `code` |
| `UseCaseError::Unauthenticated` | a `&Caller` usecase that needs a user got an anonymous caller | 401 `unauthenticated` |
| `UseCaseError::Forbidden(_)` | a missing permission (returned by `require`) | 403 `forbidden`, the generic message |
| `UseCaseError::ForbiddenBecause { permission, message }` | a refusal the screen must explain (e.g. an owner-only part of an update, ADR 0022) | 403 `forbidden`, with `message` |
| `UseCaseError::FieldRule { code, field, message }` | a broken business rule tied to one input field; built with `UseCaseError::from(rule).on_field("field")` from a `DomainError::Rule` | 422, the rule's `code`, with `field` |
| `UseCaseError::NotFound(entity)` | a record, or a reference to another module, that doesn't exist in the company | 404 `not_found` |
| `UseCaseError::Conflict { code, message }` | a conflict the usecase detects (e.g., a ticket resent with other data) | 409, the conflict's `code` |
| `UseCaseError::RateLimited { code, message }` | a per-user limit the usecase detects | 429, the limit's `code` |
| `UseCaseError::Detailed(Box<Detailed>)` | a refusal with run-time paths or several items (ADR 0035; see `crates/shared_kernel/docs/errors-and-http.md`); its `DetailedStatus` gives the status: `NotFound` → 404 (a 404 with its own text and field), `Conflict` → 409, `Gone` → 410 (`upload_expired`), `UnprocessableEntity` → 422, `ServiceUnavailable` → 503 (`render_busy`: the document renderer is busy) | its `status`, its own `code`, with the fields it sets |
| `UseCaseError::Gateway { service, source }` | an external service failed | 502 `gateway_error` |
| `RepositoryError::Conflict(_)` | a unique or foreign key violation, or a version mismatch | 409 `conflict` |
| `RepositoryError::Unexpected(source)` | any other database error | 500 `internal` |

- Entities and value objects return `DomainError`, repositories `RepositoryError`, and usecases `UseCaseError`; `?` converts.
- The authentication layer answers one code of its own, outside the table: 400 `assistant_company_required` ("Informe a empresa desta solicitação."), when an assistant request doesn't name its company with `X-Company-Id` and the connection needs it (see item 10 in `app/docs/middleware.md`).
- The router answers a route it doesn't serve (unknown, or not mounted because a feature flag is off or a gateway is missing) with 404 `route_not_found` ("Endereço não encontrado."), never `not_found`, which stays for records (see `app/docs/middleware.md`).
- The scale app (`desktop/scale-app`) depends on that answer: on its presence route it reads 404 `route_not_found` (and 404 `not_found`, 405) as "no route yet" and keeps importing (ADR 0008, amendment 2026-12-10). Any change to the router's fallback status or code is checked against `desktop/scale-app/crates/core/src/answer.rs` first.
- A repository returns `Option` when the record may not exist, and the usecase turns `None` into `NotFound`.
- In `infra/database`, a unique or foreign key violation becomes `RepositoryError::Conflict`, and any other sqlx error becomes `Unexpected`, keeping it as the source. Its own text is only "unexpected repository error", so a log line of a failure that goes on names what is under it: `error = %root_cause(&error)` (`shared_kernel`). It gives the code of a database error and the kind and place of a JSON one, never their text, which may quote a value.
- `message` is shown to users, so it is in pt-BR (`"Saldo insuficiente."`); `code` and `field` are English snake_case.

## Pagination

Every `list` is paginated.

- The `Request` has a `PageRequest` (`page` from 1; `per_page` from 1 to 100, default 20; anything else is `DomainError::Invalid`). Repository `list` methods take it and return `Page<Entity>` (`items`, `total`).
- The `Response` is `{ data: Vec<Entity>, meta: PageMeta }`, with `page`, `per_page`, and `total` in `meta`.
- Every list has a deterministic order that ends with a unique column (by default `created_at DESC, id DESC`); otherwise rows repeat or vanish between pages.

## HTTP

- Routes: register `POST /partners` (201); list `GET /partners?page=1&per_page=20&<filters>`; get `GET /partners/{id}`; update `PATCH /partners/{id}` with only the fields that change; remove `DELETE /partners/{id}`; purge `POST /partners/{id}/purge`; any other usecase `POST /partners/{id}/<action>`, unless the module's `CLAUDE.md` says otherwise. Everything else answers 200.
- Resources are plural kebab-case (`/participant-aliases`). The company never goes in the path: it is the active company, resolved by `app`.
- A free-text search filter is always named `search`, and a filter by CPF or CNPJ `document`: the audit records their values as `[anonymized]` (see `app/docs/middleware.md`, RequestHandled).
- Bodies are `{ "data": ... }`, plus `"meta"` for lists; errors are `{ "error": { "code", "message", "field" } }`, with `field` only for `invalid`. JSON fields are snake_case, dates ISO 8601 with offset, quantities integers.
- Handlers get the caller with the kernel's `Actor` or `Caller` extractor, read input only with the kernel's `ApiJson` (or `IdempotentJson`, for a register that can be sent again: `crates/shared_kernel/docs/register-retries.md`), `ApiQuery`, and `ApiPath` (so malformed input gets the same error body), and return `Result<_, UseCaseError>`. File uploads are the one exception: axum's `Multipart`, with its errors turned into 400 `bad_request`.
- Every route is documented in the OpenAPI spec (see OpenAPI).

## Money

Decided by the user (2026-10-26), for every module:

- Money is an integer number of cents (`i64`, stored as `BIGINT`), never floating point; the API receives and returns cents. Prices (per saca, per unit, per km) are money too.
- **Cap:** every money field a request carries, in any module, is at most R$ 100.000.000.000,00 (100 bilhões, `10^13` cents) in absolute value (`-10^13` where a negative value is allowed), checked by `shared_kernel::value_objects::capped_money`. Above it the field answers 422 `invalid` on that field, "Informe um valor de até R$ 100.000.000.000,00.", and nothing is saved. A module's own smaller limit (e.g. a quote's unit price, `crates/procurement/docs/requests-and-quotes.md`) still holds and keeps its own message.
- The cap is for typed input only. Figures the system computes from inputs (a quantity times a price, a contract's margin, totals) are never refused for it: they follow their module's rules for a result too large (`null`, or capped at the largest `BIGINT`).
- Sums over many records (list totals, reports, balances) are computed as `NUMERIC` or `i128`, so they never overflow into a 500.

## OpenAPI

The API's contract is an OpenAPI spec generated from the code with `utoipa`; the frontend generates its types from it.

- Every handler has `#[utoipa::path]` with its method, path, parameters, request body, every response it can give (the success, and each error status with the kernel's `ErrorBody`), the security it needs, and a `tag` with the module's name.
- Every operation has an explicit `operation_id`, unique across the whole API and stable: `<module>_<entity>_<usecase>` in snake_case, where `<entity>` is the entity whose Usecases table in the module's `CLAUDE.md` lists the usecase, and `<usecase>` is the usecase's name in that table (`party_user_register`, `party_user_request_contact_change`, `party_partner_list`, `auth_login_code_confirm_contact_change`, `audit_change_record_list`). When two routes serve the same usecase, the second adds what tells it apart (`auth_session_remove` and `auth_session_remove_current`). `app`'s own routes have no Usecases table and use `app_<resource>_<action>` (`app_health_get`, `app_permission_list`). utoipa's default, the function's name, repeats across modules and breaks the frontend's generated types; `app` has a test that fails when two operations share an id.
- Request and response types derive `ToSchema` (and `IntoParams` for query strings and paths) next to `Serialize`/`Deserialize`, in `infra/http`. Enums keep their snake_case values; money and quantities are integers, ids `uuid`, times `date-time`, and dates `date`.
- Each module's `infra/http` has a `#[derive(OpenApi)] pub struct ApiDoc` listing its paths and schemas, exported in `lib.rs`; `app` merges them (see `app/docs/openapi.md`).
- The spec is committed in `backend/openapi.json`. After changing a route or a request or response type, regenerate it with `cargo run -p app -- export-openapi`. A spec out of date is a defect.
