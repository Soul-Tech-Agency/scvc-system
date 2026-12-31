# party: purging a company

## Entities

### CompanyPurgeRequest

An owner's request to purge the company (see Purging a company).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | at most one request `AwaitingCode`, `Scheduled`, or `Exporting` per company |
| requested_by | `Uuid` | the owner who asked |
| channel | `Channel` (shared_kernel) | where the confirmation code goes: the owner's e-mail or WhatsApp |
| status | `CompanyPurgeStatus` | `AwaitingCode`, `Scheduled`, `Canceled`, or `Exporting` |
| purge_at | `Option<DateTime<Utc>>` | set when it becomes `Scheduled`: 24 hours after the confirmation (the `occurred_at` of `CompanyPurgeConfirmed`) |
| canceled_by | `Option<Uuid>` | the owner who canceled it; `None` for a request not canceled, or canceled because whoever asked is no longer an owner |
| owner_ids | `Vec<Uuid>` | the company's active owners when it was asked, set in `new`: who gets the .zip (user, 2026-11-27, B20; ADR 0059). A user whose account is purged is taken out; empty on a request from before this rule |
| created_at | `DateTime<Utc>` | set in `new` |

### Value objects

- `CompanyPurgeStatus`: `AwaitingCode`, `Scheduled`, `Canceled`, or `Exporting`. Stored as `awaiting_code` / `scheduled` / `canceled` / `exporting`.

## Usecases

### Company

| Usecase | Who can | Rules |
|---|---|---|
| request_purge | owner only | `RequestCompanyPurgeUseCase`; also for a removed company the user owns; see Purging a company |
| cancel_purge | owner only | `CancelCompanyPurgeUseCase`; any owner, not only the one who asked; also for a removed company the user owns; see Purging a company. Only the owner on the system's screen: the AI assistant (MCP) may NOT cancel a scheduled company purge (user, 2026-11-27, Phase 0 review, row P-029 answered NO; backlog #112): the operation is `closed` to it; the rejected provisional rule (Maestro, 2026-10-28: the assistant may cancel it, a write that prevents a deletion) no longer stands |
| confirm_purge | `System` only | `ConfirmCompanyPurgeUseCase`, called by the `CompanyPurgeConfirmed` subscriber |
| start_scheduled_purges | `System` only | `StartScheduledCompanyPurgesUseCase`, run every minute by `app` |
| purge | `System` only | `PurgeCompanyUseCase`, called by the `CompanyExportReady` subscriber: deletes the company, its logo, its members, its partners with their payment accounts, its registers' idempotency keys, and its purge request; publishes `CompanyPurged` |

## Routes

| Usecases | Routes |
|---|---|
| company request_purge, cancel_purge (the active company) | `POST /company/purge` (202), `POST /company/purge/cancel` |
| company request_purge, cancel_purge (a removed company the user owns) | `POST /companies/{id}/purge` (202), `POST /companies/{id}/purge/cancel` |

- `POST /company/purge` and `POST /companies/{id}/purge` send a code, so, like `POST /me/contact-changes`, they share the per-IP budget of `/auth/*` and `POST /users` (429 `too_many_requests`) and the `Origin` check (403 `forbidden`), both applied by `app`.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `purge_already_scheduled` | 422 | Já existe um pedido para apagar esta companhia. | company `request_purge` while the company has a request `Scheduled` or `Exporting` |
| `purge_not_cancelable` | 422 | A exportação da companhia já começou e o pedido não pode mais ser cancelado. | company `cancel_purge` of a request `Exporting` |
| `company_purge_day_limit` | 429 | Cada pessoa pede para apagar companhias no máximo 3 vezes em 24 horas. Tente de novo mais tarde. | company `request_purge` by who already asked for 3 purges in the last 24 hours |

## Purging a company

The platform doesn't keep a purged company's data: the owners it had when the purge was requested get a .zip with all of it, and only then is it deleted. A code confirms the request, and any owner can cancel it for 24 hours.

1. **Request** (`POST /company/purge`, owner only), with the `channel` for the code (`email` or `whatsapp`); `email` for an owner without e-mail is `DomainError::Invalid` on `channel` ("Você não tem e-mail cadastrado. Receba o código pelo WhatsApp."); from slice 5 of `docs/product/features/accounts-without-email.md`, so is `email` for an owner whose e-mail is unproven (see Proven e-mail in `docs/users.md`), with "Seu e-mail ainda não foi confirmado. Receba o código pelo WhatsApp." (decided 2026-10-27); from slice 6, `whatsapp` for an owner whose phone is unproven (see Proven phone in `docs/users.md`) is `DomainError::Invalid` on `channel`, with "Seu celular ainda não foi confirmado. Receba o código por e-mail.". It saves a `CompanyPurgeRequest` as `AwaitingCode`, with the company's owners of that moment (`owner_ids`), replacing the company's previous one awaiting a code (with one `Scheduled` or `Exporting`, it is `DomainError::Rule` with code `purge_already_scheduled`, "Já existe um pedido para apagar esta companhia."), and publishes `CompanyPurgeRequested`, with the owner's own e-mail or phone as `destination`. It answers 202 with the request. One person asks for at most 3 purges (`PURGE_REQUESTS_A_DAY`) in 24 hours, of any companies, the canceled ones included; asking again for the code of the same one doesn't count. Above that, nothing is saved nor sent, and it answers `company_purge_day_limit`.
2. **Confirmation:** `auth` sends a `CompanyPurge` code there, and the owner confirms it in `auth` (see Company purge confirmation in `crates/auth/docs/confirmations.md`), which publishes `CompanyPurgeConfirmed`. `ConfirmCompanyPurgeUseCase` schedules the request if it is still `AwaitingCode`, of that user, who is still one of the company's owners (the company itself may be removed; see A removed company below): `Scheduled`, with `purge_at` 24 hours after the event's `occurred_at` (the confirmation), publishing `CompanyPurgeScheduled`; `notification` tells every owner. Otherwise, it records only the inbox entry.
3. **The 24 hours:** the company works as usual for every member, and what they register then also goes into the .zip. Company `get` returns the scheduled request, so the frontend shows every member a banner ("Esta companhia será apagada em {dd/mm/aaaa} às {HH:mm}.") and every owner a button to cancel. Any owner cancels it (`POST /company/purge/cancel`): `Canceled`, with `canceled_by`, publishing `CompanyPurgeCanceled`; `notification` tells every owner. A request still `AwaitingCode` can be canceled too, without a message.
4. **Start:** `StartScheduledCompanyPurgesUseCase` takes the `Scheduled` requests whose `purge_at` has passed. If whoever asked is no longer an owner, the request becomes `Canceled` (without `canceled_by`), publishing `CompanyPurgeCanceled`. Otherwise, in one transaction: it removes the company, as company `remove` does (publishing `CompanyRemoved`, so its integration keys are revoked and nobody opens it again), sets the request to `Exporting`, and publishes `CompanyExportRequested`, with the request's `owner_ids` (or, when empty, the current owners' ids), for `data_export` to build the .zip. An owner removed or demoted in the 24 hours still gets the file, and one who became an owner in them doesn't. From here it can't be canceled: a cancel is `DomainError::Rule` with code `purge_not_cancelable` ("A exportação da companhia já começou e o pedido não pode mais ser cancelado.").
5. **Purge:** on `CompanyExportReady`, `PurgeCompanyUseCase` first deletes the company's folder of the file storage (`party/<company_id>/`, the logo's files); if that fails, nothing else is deleted and the event is tried again. Then it deletes the company, its logo's row, its members, its partners, and its purge request, and publishes `CompanyPurged`; every module then deletes its data, and `app`, last, the company's events that would stay in the outbox (see `app/docs/outbox-dispatcher.md`). The purge never runs without that event: if the export fails, the company stays removed until it succeeds.

- **A removed company** (with company `remove`) can't be the active company anymore, but its owners can still ask for its purge. Company `list` with `removed=true` shows it to them, and `POST /companies/{id}/purge` and `POST /companies/{id}/purge/cancel` work as above, for a user who is one of its owners (a company's members are kept when it is removed). Its 24 hours have no banner, since nobody uses the company, and at the start it is already removed, so the start only sets the request to `Exporting` and publishes `CompanyExportRequested`.
- Each step records an `ActionPerformed`: `party.company_purge_request.register`, `.confirm`, `.cancel`, and `.start` (with `requested_by`, and `canceled_by` when set, in `subject_ids`), and `party.company.purge`.
- The start job handles each due company on its own: a company changed at the same time is left for the next run, and any other error is logged at `error` level with the company's id and doesn't stop the others.

## Tables

All tables live in the `party` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `party.company_purge_requests` | purge requests; `owner_ids` is `UUID[]`, default empty; a partial unique index on `company_id` among the requests `awaiting_code`, `scheduled`, or `exporting`; `CHECK` constraints tying `purge_at` and `canceled_by` to the status; an index on `company_id` (`company_purge_requests_company_idx`), for loading a company's request and the purge; an index on `purge_at` among the `scheduled` ones, for the job |
