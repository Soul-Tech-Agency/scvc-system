# Module: audit

Records everything that happens in the system: every request that reaches the API, reads included, and every change to data, with who did it, when, and what changed.

**Not this module's responsibility:**
- Producing the records: `app` produces the request records and each module produces its change records (see Audit in `backend/CLAUDE.md`)

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Registro de requisição | `RequestRecord` |
| Registro de alteração | `ChangeRecord` |
| Quem fez | `actor_kind` / `actor_id` |
| Anonimizar | anonymize |

## Entities

### RequestRecord

One request that reached the API. Fed by the `RequestHandled` event.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | the id of the `RequestHandled` event |
| request_id | `Uuid` | |
| company_id | `Option<Uuid>` | `None` for requests without an active company (sign-up, login, the user's own profile) |
| actor_kind | `ActorKind` | `User`, `Integration`, or `Anonymous` |
| actor_id | `Option<Uuid>` | the user's or integration key's id; `None` for `Anonymous` |
| method | `String` | the HTTP method |
| route | `String` | the route template (e.g., `/partners/{id}`), or the fixed marker `[unmatched]` when no route matched (decided 2026-11-22, board question 8: never the raw path, which may hold personal data); records registered before keep what they hold (see Records are never edited or deleted) |
| params | `serde_json::Value` | the route parameters and the query string; `app` already records the values of `search` and `document` as `[anonymized]` |
| status | `i16` | the HTTP status |
| duration_ms | `i32` | |
| ip | `Option<String>` | personal data |
| user_agent | `Option<String>` | personal data |
| occurred_at | `DateTime<Utc>` | |
| anonymized_at | `Option<DateTime<Utc>>` | set when its personal data is anonymized, stored truncated to the month (the 1st at 00:00 UTC; decided 2026-11-22: the exact time could tie the record to the purge); the API returns only `anonymized` (`bool`), never the time |

### ChangeRecord

One change to data. Fed by the `ActionPerformed` event.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | the id of the `ActionPerformed` event |
| request_id | `Option<Uuid>` | the request that caused the change; `None` for internal jobs |
| company_id | `Option<Uuid>` | `None` for changes outside a company (sign-up, the user's own profile) |
| actor_kind | `ActorKind` | `User`, `Integration`, `System`, or `Anonymous` (sign-up and access codes) |
| actor_id | `Option<Uuid>` | the user's or integration key's id; `None` for `System` and `Anonymous` |
| action | `String` | e.g., `inventory.movement.register` |
| entity | `String` | e.g., `movement` |
| entity_id | `Uuid` | |
| before | `Option<serde_json::Value>` | the state before the change; `None` for `register` |
| after | `Option<serde_json::Value>` | the state after the change; `None` for `purge` |
| personal_fields | `Vec<String>` | JSON Pointer paths (RFC 6901) of the values in `before`/`after` that hold personal data, e.g., `/name`, `/participants/0/name` |
| subject_ids | `Vec<Uuid>` | the ids of the people the data is about (users, partners) |
| occurred_at | `DateTime<Utc>` | |
| anonymized_at | `Option<DateTime<Utc>>` | set when its personal data is anonymized, stored truncated to the month (the 1st at 00:00 UTC; decided 2026-11-22: the exact time could tie the record to the purge); the API returns only `anonymized` (`bool`), never the time |

### Value objects

- `ActorKind`: `User`, `Integration`, `System`, or `Anonymous`. Stored as `user` / `integration` / `system` / `anonymous`.

## Records are never edited or deleted

- The only changes ever made to a record are anonymization and, when its company is purged, clearing a change record's `before` and `after` (see below). There is no `update`, `remove`, or `purge`, not even when the company is purged.
- Registering a record does **not** produce an `ActionPerformed`: otherwise every record would create another one, forever. This is the only change to data without an `ActionPerformed`.
- Registering is idempotent by the event id: the same event delivered twice creates one record (`INSERT ... ON CONFLICT (id, occurred_at) DO NOTHING`, with `occurred_at` taken from the event's envelope, so a redelivery hits the same key).

## Anonymization

Personal data is anonymized, never deleted, when its owner is purged. Anonymized values become the text `"[anonymized]"`.

| Event | Source | What happens |
|---|---|---|
| `UserPurged` | `party` | Each record about the user gets a random UUID of its own (version 4, so it carries no time; see What is replaced), kept nowhere (decided 2026-11-22: records of a purged user are not grouped; see Records that arrive late). In the records where the user is the actor, `actor_id` becomes that record's UUID, and `ip` and `user_agent` are cleared. Also cleared: `ip` and `user_agent` of the `Anonymous` request records of the user's sign-up and login, found by the `request_id` of the change records whose `subject_ids` contain the user (decided 2026-11-22, board question 18). In the change records whose `subject_ids` contain the user, the `personal_fields` in `before`/`after` are anonymized and the user's id in `subject_ids` becomes the record's random UUID (the same one as its `actor_id`, when the user is both). Records of users purged before this rule, grouped under one UUID, are re-anonymized once so that each gets its own UUID, found by that user's `replacement_id` while the column still exists. |
| `PartnerPurged` | `party` | In the change records whose `subject_ids` contain the partner, the `personal_fields` in `before`/`after` are anonymized and the partner's id in `subject_ids` becomes a random UUID, one per record. Partners purged before this release, grouped under one UUID, are re-anonymized once like users (decided 2026-11-22), by the same startup run; clearing sign-up and login requests stays for users only. |
| `CompanyPurged` | `party` | In every change record of the company, `before` and `after` are cleared (`NULL`): they hold the company's data, which went to its owner in the company's data export first (see Public queries), and the platform doesn't keep it. Who did what, on which record, and when stay. The actors' ids, IPs, and user agents stay, because those users still exist. |

- **What is replaced** (approved 2026-11-22, board question 20, as built): the purged id is replaced by the random UUID (always `Uuid::new_v4()`, never v7: a v7 id would reveal when the record was anonymized and keep a purged user's records together by time) in `actor_id`, in `subject_ids`, in `entity_id`, and in every string inside `before`/`after` that is exactly that id. Ids inside free text and inside a request record's `params` stay as they are. So every module puts in `subject_ids` every user or partner whose id it writes in `before`/`after` (see Audit in `backend/CLAUDE.md`).
- Anonymization runs in Rust, not in SQL: for each path in `personal_fields`, it replaces the value with `serde_json::Value::pointer_mut` in `before` and in `after`, skipping paths that don't exist in one of them. Records with an empty `personal_fields` keep `before`/`after` untouched.
- Anonymization sets `anonymized_at` (to the month, see the entities) and runs in several transactions per event: first the subject goes into `purged_subjects`; then batches of at most 500 records, one transaction each, take the records that still carry the purged id (anonymizing replaces it, so the batches resume after a failure without a cursor); a last transaction writes the inbox entry and the `ActionPerformed`. A batch that finds records but rewrites none of them is logged (a warning with counts only, no ids) and stops that step for the subject instead of failing or looping: the event still finishes, and nothing is deleted.
- Each anonymization produces one `ActionPerformed` (action `audit.records.anonymize`, actor `System`, no personal data), so the anonymization itself is on record.

### Records that arrive late

Events don't arrive in order, so a record about a person can arrive after that person was purged (e.g., the record of the request that purged them). So `audit` keeps who was purged in `audit.purged_subjects`: `subject_hash` (SHA-256 of the purged user's, partner's, or company's id, so the purged ids aren't kept in plain text), `kind` (`user`, `partner`, or `company`), and `purged_at`.

- **True anonymization** (decided 2026-11-22, board question 15): a late record of a purged user or partner gets a new random UUID (v4) of its own in place of the purged id, with no link to the other records of that subject; no replacement id is kept for it (rejected: one replacement id for all of them, which is pseudonymization). The `replacement_id` column stops being written and read; dropping it is a later task with the user's approval (see Changing what is already in production in `backend/CLAUDE.md`).

- On `UserPurged`, `PartnerPurged`, and `CompanyPurged`, the subject is recorded there first, in a transaction of its own, before the anonymization batches (see Anonymization).
- Before registering any record, `audit` checks its `actor_id`, each id in `subject_ids`, and its `company_id` against that table, and anonymizes the new record by the same rules when any of them was purged.
- Accepted (decided 2026-11-22, audit questions from Dev C): an `Anonymous` sign-up or login request record that arrives after the user's purge stays as it is, because nothing links it to the user.
- Users purged before the rule that clears their sign-up and login IP and browser (board question 18): those are cleared too, wherever the records can still be linked to the user (decided 2026-11-22).
- The one-time re-anonymization of records grouped under one UUID (users and partners, see `UserPurged` and `PartnerPurged` in Anonymization) rewrites existing data with the user's explicit approval (2026-11-22): it runs once, automatically, when the release starts; it is idempotent, in batches, and deletes nothing. Every exact `anonymized_at` already stored is truncated to the month once, by the migration `20261124025000_truncate_anonymized_at` (approved 2026-11-22; the migration in git is the record of it, with no `ActionPerformed`); rows the ungroup re-anonymizes keep the month too.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
request_record:read
change_record:read
```

## Usecases

### RequestRecord

| Usecase | Who can | Rules |
|---|---|---|
| register | `System` only | called by the `RequestHandled` subscriber; idempotent by event id; see Records that arrive late |
| get / list | owner or `request_record:read` | only records of the actor's company; `list` ordered by `occurred_at DESC, id DESC`; without `from` and `to`, the last 90 days (see Reading the audit); filters: a period, `actor_id`, `route`, `method`, `status`, `request_id`; each record with `actor_name` (see The actor's name) |
| update / remove / purge | — | not exposed |

### ChangeRecord

| Usecase | Who can | Rules |
|---|---|---|
| register | `System` only | called by the `ActionPerformed` subscriber; idempotent by event id; see Records that arrive late |
| get / list | owner or `change_record:read` | only records of the actor's company, and the records of transfers between companies that reach it (see Records of two companies); `list` ordered by `occurred_at DESC, id DESC`; without `from` and `to`, the last 90 days (see Reading the audit); filters: a period, `actor_id`, `action`, `entity`, `entity_id`, `request_id`; each record with `actor_name` (see The actor's name) |
| update / remove / purge | — | not exposed; only anonymization changes a record |

Records without a company are for the platform's admins only, never for a company's members; there is no platform admin yet, so they aren't exposed by the API (see Pending). Reading the audit is audited too, like any other request.

More usecases, all `System` only:
- `AnonymizeRecordsUseCase`: called by the `UserPurged`, `PartnerPurged`, and `CompanyPurged` subscribers (see Anonymization).
- `EnsurePartitionsUseCase`: called by `app` at startup and daily; creates the missing partitions of the current month and the next two.
- `UngroupPurgedUsersUseCase`: re-anonymizes, once, the records of the users and partners purged before 2026-11-22 that are grouped under one `replacement_id` (see Anonymization), one `ActionPerformed` per user or partner, and also clears the IP and browser of those users' sign-up and login requests still linked by `request_id` (see Records that arrive late); it rewrites existing records, approved by the user (2026-11-22), so `app` runs it once at startup (see Jobs in `app/CLAUDE.md`). It walks the grouped users and partners in order (`purged_at`, `subject_hash`) with a cursor; one whose batch rewrites nothing is logged and skipped, keeps its `replacement_id` and gets no `ActionPerformed`, so the next startup tries it again, and the ones after it are still processed. A failure is logged and the startup goes on (decided 2026-11-22); the next startup retries.

### Reading the audit

- **Masking** (decided 2026-11-22, board question 17): a reader who isn't the company's owner gets, in `get` and `list`, every value at a path of `personal_fields` in `before`/`after` (contacts, documents, names of partners and users...) and a request record's `ip` and `user_agent` replaced with `"[masked]"`; the stored record doesn't change. The owner sees them. `actor_name` stays visible to every reader (see The actor's name).
- **Default period** (decided 2026-11-22, board question 19): a `list` without `from` and without `to` covers the last 90 days (now minus 90 days to now), so the count stays cheap and partitions are pruned; with either one given, the other stays open as today (confirmed 2026-11-22). Rejected: a count capped at "10.000+".

### Records of two companies

Decided (2026-11-22, board question 23): the change record of a transfer between companies (`inventory`; see Transfer between companies in `crates/inventory/CLAUDE.md`) is listed in the audit of the origin company and of the destination company. How it reaches both is the backend's choice: one record, with `other_company_id` set to the destination. `list` and its count read it as two branches joined by `UNION ALL`, each served by its own index: the company's own records (`company_id`) and the records that reach it (`other_company_id`, excluding those whose `company_id` is the same company, so none is counted twice), each ordered and limited before the outer order, limit, and offset; the masking above applies in each company by its own owner. Only records written from this rule on reach the destination; earlier ones stay in the origin company's audit only (decided 2026-11-22).

### The actor's name

Decided (2026-11-22, U2): `get` and `list` of both records return `actor_name`, resolved when reading, never stored: no new personal data is kept in a record.

- For a `User` actor: the user's current name, for users who are or were members of the company and aren't purged; for an `Integration` actor: the integration key's current name, revoked keys included. Read through a port (a name directory, implemented by `app` over `party` and `auth`), with one call per page of records for each company the records belong to (see the last item).
- `null` for `System`, `Anonymous`, a purged user (whose `actor_id` was already replaced by a random UUID, see Anonymization), and any id the directory doesn't find.
- Anyone who may read the records sees the actors' names, even without `member:read`.
- For a transfer between companies read from the destination company, the user is looked up among the members (current or past) of the origin company, the record's own company (decided 2026-11-22, audit questions from Dev C; rejected: `null` for the destination reader).

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `export_company(company_id)` | the company's change records for its data export, in `auditoria/alteracoes.csv`: `occurred_at`, `request_id`, `actor_kind`, `actor_id`, `action`, `entity`, `entity_id`, and `before` and `after` as JSON text, oldest first, in the format of `crates/data_export/CLAUDE.md`; request records aren't exported | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes:** `ActionPerformed`, only for anonymizations (see Anonymization).

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `RequestHandled` | `app` | registers a `RequestRecord` |
| `ActionPerformed` | every module | registers a `ChangeRecord` |
| `UserPurged` | `party` | anonymizes (see Anonymization) |
| `PartnerPurged` | `party` | anonymizes (see Anonymization) |
| `CompanyPurged` | `party` | clears the company's change records (see Anonymization) |

## Tables

All tables live in the `audit` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `audit.request_records` | partitioned by month on `occurred_at`; primary key `(id, occurred_at)`; indexes on `(company_id, occurred_at, id)`, `(actor_id)`, and `(request_id)` |
| `audit.change_records` | partitioned by month on `occurred_at`; primary key `(id, occurred_at)`; `other_company_id` (nullable) is the destination company of a transfer between companies (see Records of two companies), from `ActionPerformed.other_company_id`; indexes on `(company_id, occurred_at, id)`, `(other_company_id, occurred_at, id) WHERE other_company_id IS NOT NULL` (in a migration of its own, after the column's), `(entity, entity_id)`, `(actor_id)`, and a GIN index on `subject_ids` |
| `audit.purged_subjects` | who was purged; primary key `subject_hash` (see Records that arrive late); `CHECK` on `kind` (`user`, `partner`, `company`); `replacement_id` is no longer written (`NULL` for new rows); a `CHECK` keeps it `NULL` for `company`; on a user or partner purged before 2026-11-22 it still holds the id their records were grouped under, until `UngroupPurgedUsersUseCase` gives each record its own UUID and sets it to `NULL` |
| `audit.inbox` | events already processed by the purge subscribers (see Events in `backend/CLAUDE.md`); registering a record doesn't use it (see Records are never edited or deleted) |

- Partitioning: `PARTITION BY RANGE (occurred_at)`, one partition per calendar month in UTC, created by `EnsurePartitionsUseCase` from 2026-11 up to the current month + 2: it reads the existing partitions from the catalog, creates only the missing ones, with `lock_timeout`, and never a `DEFAULT` partition. Indexes are declared on the partitioned parents, so every partition inherits them.
- Volume: every request becomes a row, so these tables grow fast. Partitions make it cheap to archive old months later.

## Retention

Records are kept forever, for now: nothing archives or deletes them (a purged company's change records keep only who did what and when; see Anonymization). The monthly partitions keep archiving possible later (detaching an old month and moving it out), without changing the tables or the records.

## Pending (do not implement until defined)

1. **Records without a company:** decided: only the platform's admins see them (sign-up, login, a user's own profile). There is no platform admin yet: its proposal is in `docs/product/features/platform-admin.md` (at the repository root), not approved yet. Until then, these records aren't exposed.
2. **Retention (PENDENTE — decisão do Luan; B4.17, backlog #49; rules review of 2026-11-23):** records are kept forever, for now (see Retention). Proposed: change records 5 years, request records 1 year (request records hold IP and browser, personal data; access logs must be kept at least 6 months under the Marco Civil da Internet, art. 15, to be confirmed by the company's lawyer), removed by whole monthly partitions by a job in `app`, with one `ActionPerformed` per run, like `notification`'s `purge_old`. Removing records drops production data, so it needs the user's explicit approval (see Changing what is already in production in `backend/CLAUDE.md`). Options and impact in `docs/product/decisoes-para-o-luan.md` (at the repository root), B4.17. Until decided, nothing is removed.
