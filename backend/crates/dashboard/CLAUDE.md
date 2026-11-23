# Module: dashboard

## Responsibility

The home dashboard's saved layouts (#27, `docs/product/features/home-dashboard.md` AC-28 to AC-36, and `docs/architecture/dashboard-contract.md` section 6, at the repository root): each member's layout per company, and the company's default layout. It stores only the layout: no metric value ever goes through it (AC-41).

**Not this module's responsibility:**
- The metric values: each source's summary route in its own module (`weighing`, `finance`, `inventory`), read by the frontend (contract D1)
- The built-in default layout, shown when nothing is saved: the frontend's (contract D5)
- Computing formulas and charts: the frontend, over the summaries (contract D6); this module never evaluates a formula
- The metric catalog (labels, units, permissions): the frontend's registry (contract section 6.4)

## Glossary

| Business term (pt-BR) | Code name |
|---|---|
| Painel inicial | the dashboard |
| Painel do membro | a `SavedLayout` with `Scope::Member(user_id)` |
| Painel padrão da empresa | a `SavedLayout` with `Scope::Company` |
| Padrão embutido | `Source::None`: nothing saved, the frontend's built-in layout |
| Card | `Card` |
| Tipo de card (número, lista, barras, pizza, fórmula) | `CardType` |
| Métrica | `MetricRef` (its `metric` key) |
| Fórmula | `Formula` and its `Expression` tree |
| Restaurar padrão | `reset` |

## Entities

### SavedLayout

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new`; kept when the layout is replaced; the audit's `entity_id` |
| company_id | `Uuid` | the active company |
| scope | `Scope` | `Member(user_id)` (the logged-in user) or `Company` (the default) |
| layout | `Layout` | the layout document (see Layout document) |
| version | `i32` | 1 on `new`; +1 on each replacement (see Concurrency) |
| created_at | `DateTime<Utc>` | set in `new` |
| updated_at | `DateTime<Utc>` | set on each save |

At most one per `(company_id, user_id)` and one per company. A layout is a preference, so `reset` and the subscribers delete it (`DELETE`), never soft-delete.

### Layout document (version 1)

Stored as JSON and read back by every later version (Stored JSON in `backend/CLAUDE.md`): fields and values are only added, and a new shape is a new `schema_version` that the code reads next to the old one. The shape and the limits are the contract's section 6.3:

| Element | Rule |
|---|---|
| `schema_version` | `1` |
| `cards` | at most 40; each `id` a UUID, unique in the layout |
| `type` | `number`, `list`, `bar`, `pie`, or `formula` |
| `title` | string or `null`; trimmed, empty becomes `null`; at most 60 characters (AC-30) |
| `x`, `y`, `w`, `h` | integers on a 12-column grid: `0 <= x`, `1 <= w <= 12`, `x + w <= 12`, `0 <= y <= 500`, `1 <= h <= 24`; overlap is not checked |
| `metrics` | at most 20 metric references; `[]` on a `formula` card |
| metric reference | `metric` (key matching `^[a-z0-9_]+(\.[a-z0-9_]+){1,4}$`), optional `product_id` and `account_id` (UUIDs), optional `per` (`product` or `account`); keys are not checked against a catalog and ids are not checked for existence |
| `formula` | only on a `formula` card, which requires it: `format` (`number`, `brl`, `sacas`, `kg`, `t`, `percent`), `decimals` 0 to 2, `expression` |
| expression | `{ "const": "2.5" }` (a decimal string matching `^-?\d{1,15}(\.\d{1,6})?$`, never a JSON number), `{ "metric": <metric reference without per> }`, or `{ "op": "add" \| "sub" \| "mul" \| "div", "left", "right" }`; at most 50 nodes and depth 10 |

- Unknown fields, at any level, are refused, and so is a value of the wrong JSON type (a number with decimals for `x`, a number for `const`). An optional field may be absent or `null`; the stored document leaves out absent ids and `per`, and writes `title: null`.
- Any refusal is `DomainError::Invalid` with field `layout` and the message "Painel inválido: {onde}.", where `{onde}` names the element: `schema_version`, `cards`, `card {n}` (1-based), or `card {n}, {field}` (e.g., `card 3, w`, `card 2, metrics[0].metric`, `card 1, formula.expression`). Text provisional (2026-11-23), to be approved by the user.
- The JSON is parsed in `application/document.rs` (shape) into the `enterprise` types, whose `Layout::new` checks the limits.
- A card `title` may not hold control characters (`char::is_control`, e.g. U+0000, a line break) nor bidi format characters (U+202A to U+202E, U+2066 to U+2069): `card {n}, title` (QA [Security] LOW-1, 2026-11-23).
- **Limits are only ever relaxed, never tightened.** Every stored row is parsed and validated again when it is read, so a stricter rule would turn saved layouts into read errors (Stored JSON in `backend/CLAUDE.md`). A stricter rule needs a new `schema_version`, with the old one still read as it was.

## This module's permissions

None: `PERMISSIONS = []`. Every member owns their layout; the company default is owner-only (`actor.require_owner()`, Q19).

## Company kinds

`COMPANY_KINDS = [Farm, GrainMerchant]`.

## Usecases

Every usecase on a layout first refuses a caller that is not a user, with `UseCaseError::Forbidden("user")` (`caller.require_user()`): dashboards are for people only, so integration keys get 403 on every route (AC-45).

| Usecase | Route | Who can | Rules |
|---|---|---|---|
| `GetDashboardUseCase` | `GET /dashboard` | any member | the member's layout (`source: member`), else the company default (`company`), else `none` with `layout`, `version`, and `updated_at` `null` |
| `SaveDashboardUseCase` | `PUT /dashboard` | any member | body `{ "layout", "version" }`; `version` `null` (or absent): the member has no saved copy yet, insert it; `n`: replace the copy at version `n` (see Concurrency); answers the saved `DashboardData` |
| `ResetDashboardUseCase` | `DELETE /dashboard` | any member | "Restaurar padrão" (AC-32): deletes the member's copy (none: nothing recorded) and answers what `GET /dashboard` now returns |
| `GetCompanyDashboardUseCase` | `GET /dashboard/default` | owner only | the company default, or `none` |
| `SaveCompanyDashboardUseCase` | `PUT /dashboard/default` | owner only | the same version rule; members without their own copy see it on their next load (AC-33) |
| `ResetCompanyDashboardUseCase` | `DELETE /dashboard/default` | owner only | deletes the default; answers `none` |
| `RemoveMemberLayoutUseCase` | — | `System` only | called by the `MemberRemoved` subscriber (see Events) |
| `PurgeUserLayoutsUseCase` | — | `System` only | called by the `UserPurged` subscriber |
| `PurgeCompanyLayoutsUseCase` | — | `System` only | called by the `CompanyPurged` subscriber |

- `/dashboard` acts on the logged-in user's layout in the active company, like `/me` and `/company`: no id in the path. `PUT` (a whole-document replace with a version) is this module's exception to the standard routes.
- The request body is at most 64 KiB (`DefaultBodyLimit` on the router); a larger one, an unknown field, or a missing `layout` is 400 `bad_request`.
- Every response is sent with `Cache-Control: no-store`. `updated_at` is sent with the Brasília offset, to the second (as the summaries' `as_of`); it is stored to the microsecond, for the `MemberRemoved` guard.
- **409** (AC-34): `UseCaseError::Conflict` with code `dashboard_changed` and "Seu painel foi alterado em outra janela. Recarregue para ver a versão atual.", for the member's layout and the company default alike. Nothing is written.

## Concurrency

`save` runs in one transaction: it locks the current row (`SELECT ... FOR UPDATE`), then:
- `version` `null` and no row: `INSERT ... ON CONFLICT DO NOTHING`; 0 rows (another tab inserted first) is the 409.
- `version` `n` and a row at version `n`: `UPDATE ... SET version = n + 1 WHERE ... AND version = n`; 0 rows is the 409.
- any other combination (a row exists for `null`, no row or another version for `n`): the 409.

## Audit

AC-36: one `ActionPerformed` per change, written with it.

| Action | Entity | `before` / `after` | `subject_ids` |
|---|---|---|---|
| `dashboard.layout.save` | `layout` (the row's `id`) | the previous `{ layout, version }` (none on the first save) / the new one | the user |
| `dashboard.layout.reset` | `layout` | the deleted `{ layout, version }` / none | the user |
| `dashboard.company_layout.save` | `company_layout` | as `layout.save` | none |
| `dashboard.company_layout.reset` | `company_layout` | as `layout.reset` | none |
| `dashboard.member_removed` | `member` (the user's id) | none / `{ "deleted_layouts": n }` | the user |
| `dashboard.user_purged` | `user` (the user's id) | none / `{ "deleted_layouts": n }` | the user |
| `dashboard.company_purged` | `company` (the company's id) | none / `{ "deleted_layouts": n }` | none |

No `personal_fields`: a layout holds metric keys, ids, constants, and titles the user typed (AC-36 treats them as not personal; contract section 10 notes it for QA [Security]).

## Events

**Publishes:** none (only `ActionPerformed`).

**Consumes** (AC-35), each idempotent through the inbox:

| Event | Subscriber | What it does |
|---|---|---|
| `MemberRemoved` | `dashboard.MemberRemoved` | deletes the member's layout of that company: `WHERE company_id AND user_id AND updated_at <= occurred_at`, so a layout saved after a re-admission survives an old event that arrives late |
| `UserPurged` | `dashboard.UserPurged` | deletes every member layout of the user, in every company |
| `CompanyPurged` | `dashboard.CompanyPurged` | deletes the company's member layouts and its default. Waiting for its publisher: `party`'s company `purge` is not built yet (the event exists in the kernel; decided 2026-11-23 by the Maestro) |

Each records its `ActionPerformed` (counts only) even when nothing was deleted. Dashboards are not in the company's data export (Q20), so this module has no `export_company`.

## Ports

None.

## Tables

All tables live in the `dashboard` schema and follow Table design in `backend/CLAUDE.md`. No foreign keys to other modules.

| Table | Description |
|---|---|
| `dashboard.member_layouts` | each member's layout: primary key `(company_id, user_id)`, `id` unique, `layout` `JSONB`, `version`, `created_at`, `updated_at`; index `member_layouts_user_idx (user_id)` for `UserPurged` |
| `dashboard.company_layouts` | each company's default: primary key `company_id`, `id` unique, `layout` `JSONB`, `version`, `created_at`, `updated_at` |
| `dashboard.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

Two tables, not one with a nullable `user_id` (Table design: few nullable columns).

## Pending (do not implement until defined)

None of this module's own. See `docs/architecture/dashboard-contract.md` section 10 (B3.14, B3.12, B1.1, Q-N4) for open items that don't change it.
