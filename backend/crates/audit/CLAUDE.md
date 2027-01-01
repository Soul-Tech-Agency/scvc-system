# Module: audit

Records everything that happens in the system: every request that reaches the API, reads included, and every change to data, with who did it, when, and what changed.

**Not this module's responsibility:**
- Producing the records: `app` produces the request records and each module produces its change records (see Audit in `backend/docs/gateways-and-audit.md`)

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
| route | `String` | the route template (e.g., `/partners/{id}`), or the raw path when no route matched |
| params | `serde_json::Value` | the route parameters and the query string, and `left_out`, how many of its parameters were not kept, when any; `app` already records the values of `search`, `document`, and `q` as `[anonymized]` |
| status | `i16` | the HTTP status |
| duration_ms | `i32` | |
| ip | `Option<String>` | personal data |
| user_agent | `Option<String>` | personal data |
| assistant_connection_id | `Option<Uuid>` | the assistant connection that made the request (`RequestHandled.assistant_connection_id`); `None` for a request made by a screen or an integration key, and for every record registered before it existed |
| occurred_at | `DateTime<Utc>` | |
| anonymized_at | `Option<DateTime<Utc>>` | set when its personal data is anonymized |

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
| read_permission | `Option<String>` | the permission a reader needs to see the values at `personal_fields` (e.g., `partner_payment_account:read`); see Protected values. `None` for the records registered before it existed and for every record whose `ActionPerformed` doesn't set it |
| assistant_connection_id | `Option<Uuid>` | the assistant connection that made the change (`ActionPerformed.assistant_connection_id`); `None` when a screen or an integration key made it, and for every record registered before it existed. The actor stays the member; the id is the mark "via assistente" (not personal data: it is never anonymized) |
| occurred_at | `DateTime<Utc>` | |
| anonymized_at | `Option<DateTime<Utc>>` | set when its personal data is anonymized |

### Value objects

- `ActorKind`: `User`, `Integration`, `System`, or `Anonymous`. Stored as `user` / `integration` / `system` / `anonymous`.

## Records are never edited or deleted

- The only changes ever made to a record are anonymization and, when its company is purged, clearing a change record's `before` and `after` (see below). There is no `update`, `remove`, or `purge`, not even when the company is purged.
- One exception, decided by the user (ADR 0015 Erratum 4, E4-3, decision 3a of 2026-11-05): the data migration `20261105190000_mark_employee_payment_amount_personal` marks `/amount` personal, with `read_permission` `employee_payment:read`, on the `finance.employee_payment.register` and `.cancel` records written before finance marked it, and anonymizes that amount where the employee's partner was already purged (its `subject_ids` hold the partner's replacement id in `audit.purged_subjects`, `kind = 'partner'`; `anonymized_at` alone is not enough, a purged actor sets it too). It is idempotent and aborts without changing anything on a record of another shape. Nothing else in those records changes.
- Registering a record does **not** produce an `ActionPerformed`: otherwise every record would create another one, forever. This is the only change to data without an `ActionPerformed`.
- Registering is idempotent by the event id: the same event delivered twice creates one record.

## Anonymization

Personal data is anonymized, never deleted, when its owner is purged. Anonymized values that are not `null` become the text `"[anonymized]"`.

| Event | Source | What happens |
|---|---|---|
| `UserPurged` | `party` | A random UUID is generated for the user. In the records where the user is the actor, `actor_id` becomes that UUID (so the user's records stay grouped, but can no longer be linked to the person), and `ip` and `user_agent` are cleared. In the change records whose `subject_ids` contain the user, the `personal_fields` in `before`/`after` are anonymized and the user's id in `subject_ids` becomes the same random UUID. |
| `PartnerPurged` | `party` | In the change records whose `subject_ids` contain the partner, the `personal_fields` in `before`/`after` are anonymized and the partner's id in `subject_ids` becomes a random UUID. |
| `CompanyPurged` | `party` | In every change record of the company, `before` and `after` are cleared (`NULL`): they hold the company's data, which went to its owner in the company's data export first (see Public queries), and the platform doesn't keep it. Who did what, on which record, and when stay. The actors' ids, IPs, and user agents stay, because those users still exist. |

- Anonymization runs in Rust, not in SQL: for each path in `personal_fields`, it replaces the value with `serde_json::Value::pointer_mut` in `before` and in `after`, skipping paths that don't exist in one of them. Records with an empty `personal_fields` keep `before`/`after` untouched.
- Only values that aren't `null` are replaced: a `null` at a path in `personal_fields` stays `null`, so the record doesn't show a value that never existed (a contract without notes keeps `"notes": null`). Every other value (text, number, boolean, list, or object) is replaced whole. This holds for every anonymization of a change record: `UserPurged`, `PartnerPurged`, and the records that arrive late.
- Anonymization sets `anonymized_at` and runs in a single transaction per event. Only the change records whose `subject_ids` contain the subject are read and rewritten in batches (500 at a time, inside that transaction), because their `before`/`after` are anonymized in Rust; the records where a purged user is the actor (`UserPurged`) and a purged company's change records (`CompanyPurged`) are changed with one `UPDATE` each.
- Each anonymization produces one `ActionPerformed` (action `audit.records.anonymize`, actor `System`, no personal data), so the anonymization itself is on record. Its `entity` is the kind of what was purged (`user`, `partner`, or `company`), its `entity_id` the subject's replacement id (the company's own id for a company), and its `after` holds only two counts: `request_records` and `change_records`, the records this anonymization changed. A change record where a purged user is both a subject and the actor is counted twice. Records that arrive late and are anonymized when they are registered (see below) aren't counted.

### Records that arrive late

Events don't arrive in order, so a record about a person can arrive after that person was purged (e.g., the record of the request that purged them). So `audit` keeps who was purged in `audit.purged_subjects`: `subject_hash` (SHA-256 of the purged user's, partner's, or company's id, so the purged ids aren't kept in plain text), `kind` (`user`, `partner`, or `company`), `replacement_id` (the random UUID that replaces a user's or partner's id), and `purged_at`.

- On `UserPurged`, `PartnerPurged`, and `CompanyPurged`, the subject is recorded there first, in the same transaction as the anonymization.
- Before registering any record, `audit` checks its `actor_id`, each id in `subject_ids`, and its `company_id` against that table, and anonymizes the new record by the same rules when any of them was purged.

## Protected values

Some records hold data more sensitive than the audit itself, which only the members with the subject's own read permission may see (a partner's PIX keys, bank accounts, and holders' documents; later, salaries or biometric photos). Their `ActionPerformed` names that permission in `read_permission` (see `backend/docs/gateways-and-audit.md`).

- `get` and `list` show such a record to a reader without that permission (`Actor::has`, so the owner always has it) with every value at its `personal_fields`, in `before` and in `after`, replaced by the text `"[restricted]"`. Everything else in the record stays: the action, the entity, the ids, who did it, the other fields of `before` and `after`. A `null` at a marked path stays `null`, and a path missing from a state is skipped, as in Anonymization.
- Only the answer changes: the stored record is never rewritten. A reader with the permission, and the owner, see it as stored (anonymized values included), but for the other company's line of a movement (below).
- The employee-payment register and cancel records are protected by `employee_payment:read` whenever they were written (see the exception in Records are never edited or deleted).
- A record without `read_permission` (every record registered before it existed: the column is `NULL`) shows as stored to anyone with `change_record:read`, as before, but for the other company's line of a movement (below).
- **Through an assistant connection** (`Caller::assistant_connection_id`), a record whose `read_permission` starts with `partner_contract:` always has its personal values `"[restricted]"`, whatever the member's permissions, the owner included (ADR 0019 D2-2: a sócio's sale is not the assistant's business). Every other protected record follows the member's permissions, as on a screen.
- Through an assistant connection, the change records of finance documents (`finance.document.*`) and the request records under `/documents` are left out whole: not in the lists nor their `meta.total`, and `get` answers 404.
- **To an integration key**, an employee's absence (`staff.employee.absence_register` and `.absence_remove`) always has its kind and days `"[restricted]"`, whatever the key's permissions, as in the sheet it reads (AC-13 of `docs/product/features/expected-hours.md`).
- **For people only.** To an integration key and through an assistant connection, whatever the permissions, the owner's included, and in old records too, these values are always `"[restricted]"`, as the answers of the records themselves keep them for people: the grain merchant's ticket copied on a harvest record (`ticket` of every `farming.harvest_record.*`), and why the company took its grain, who received it and who said so (`reason`, `recipient_id` and `answered_by` of every `finance.company_withdrawal.*` and of the `company_withdrawal` in `finance.sale.cancel`), why a purchase of farm inputs or its receipt was undone, or its rest closed or reopened (`reason` of `finance.input_purchase.undo`, `.close_rest` and `.reopen_rest`, and of `finance.input_receipt.undo`), why more came than was bought (`excess_reason` of `finance.input_receipt.register`), why a broker's debit was declined (`reason` of `finance.broker_debit.decline`), why the months of withheld taxes were corrected (`note` of `finance.purchase_withholding.recompute_competence`), and the farm whose sócio an owner chose (`farm_name` of `finance.settings.set_farm`). Who made the change stays, as in every record.
- **The guides of a month's correction** (`guides`, before and after, of `finance.purchase_withholding.recompute_competence`) are `"[restricted]"` to a reader without `title:read`, as the bills they are.
- **The other company's line of a movement (backlog #92):** `get` and `list` show every `inventory.movement.*` record, old ones included and to every reader (the owner too), with the `product_id`, `owner_id`, and `harvest_id` of each of its `lines` whose `company_id` isn't the record's company replaced by `"[restricted]"`, in `before` and in `after`. A `null` stays `null`; a line without a readable `company_id` counts as another company's. The entries of its `negative_balances` follow the same rule, and there the `quantity` is hidden too: it is that company's balance, while a line's is the movement's own. No filter of `list` reads `before` or `after`, so a hidden id finds no record.
- **A person's pay (backlog #158).** To a reader for whom `Actor::hides_pay` is true (sees the bills, not each person's pay; nobody until the switch goes live), `get` and `list` show a record of pay with every value of `before` and `after` as `"[restricted]"`: who, when, the action, the entity, the names of the fields and the `null`s stay, and so does the record in the list and in `meta.total`. A record is of pay when its action or its `read_permission` says so (`payroll.*`, `finance.employee_payment.*`, `staff.employee.salary_*`; `payroll:read`, `employee_payment:read`) or, old ones included, when any id in it (`entity_id`, `before` or `after`, at any depth) is one that `PayDirectory` answers. A bill, a settlement, an entry or a document that no longer exists is taken as pay, whatever it was: nothing says any longer. A failing port fails the read. The owner, the assistant (its own filter leaves these records out) and who reads the audit without `title:read` read as before.
- The company's data export (`export_company`) goes to its owner, so it keeps `before` and `after` as stored, personal values included, but for what a movement holds of another company, hidden as above.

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
| get / list | owner or `request_record:read` | only records of the actor's company; `list` ordered by `occurred_at DESC, id DESC`; filters: a period, `actor_id`, `route`, `method`, `status` |
| update / remove / purge | — | not exposed |

### ChangeRecord

| Usecase | Who can | Rules |
|---|---|---|
| register | `System` only | called by the `ActionPerformed` subscriber; idempotent by event id; see Records that arrive late |
| get / list | owner or `change_record:read` | only records of the actor's company; `list` ordered by `occurred_at DESC, id DESC`; filters: a period, `actor_id`, `action`, `entity`, `entity_id`, `request_id`; a record whose `read_permission` the reader lacks has its personal values as `"[restricted]"`, a movement's line of another company its ids, and a record of a person's pay every value (see Protected values) |
| update / remove / purge | — | not exposed; only anonymization changes a record |

Records without a company are for the platform's admins only, never for a company's members; the platform admin is approved but not built, so they aren't exposed by the API yet (see Records without a company). Reading the audit is audited too, like any other request.

Two more usecases, both `System` only:
- `AnonymizeRecordsUseCase`: called by the `UserPurged`, `PartnerPurged`, and `CompanyPurged` subscribers (see Anonymization).
- `EnsurePartitionsUseCase`: called by `app` at startup and daily; creates the missing partitions of the current month and the next two.

## Routes

| Usecases | Routes |
|---|---|
| request record list, get | `GET /request-records`, `GET /request-records/{id}` |
| change record list, get | `GET /change-records`, `GET /change-records/{id}` |

- The period is `from` and `to`, ISO 8601 times with an offset, both included and both optional. `to` before `from` answers 422 `invalid` on `to`. The text filters (`route`, `action`, `entity`) match the whole value, trimmed, up to 200 characters without control characters; `method` is letters only, in any case; `status` is a code from 100 to 599.
- `get` and `list` embed `actor_name`, the name of the user or integration key who did it, through the `ActorDirectory` port; `null` for `System`, `Anonymous`, and an actor the port doesn't know (a purged user, whose `actor_id` is a random UUID).
- The request record list leaves out the IP, the user agent, and the parameters; the record itself (`get`) has them.
- Every request and change record (list and `get`) carries `assistant_connection_id`, `null` unless the assistant made it; a non-null value is the mark "via assistente". There is no filter by it.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `ActorDirectory` | `user_names(ids)`: the names of the users that exist and aren't removed; `integration_key_names(company_id, ids)`: the names of the company's integration keys, revoked ones included | `party::find_user_contacts` and `auth::find_integration_keys` |
| `PayDirectory` | `pay_among(company_id, ids, bills)`: of `ids`, those that show a person's pay in the company; of `bills`, the ids of bills, settlements, entries and documents, also those that no longer exist | `finance::find_pay_in_history` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `export_company(company_id)` | The company's change records for its data export, one file per month of `occurred_at` in Brasília time, oldest month first: `auditoria/alteracoes-AAAA-MM.csv`, with `id`, `occurred_at` (with seconds), `request_id`, `actor_kind` (in the screens' words: Pessoa, Chave de integração, Sistema, Sem login), `actor_id`, `action` and `entity` (the stored codes), `entity_id`, `before` and `after` as JSON text (as stored, anonymized values included, but for what a movement holds of another company: see Protected values), and `assistant_connection_id` (last column, empty unless the assistant made the change), oldest first, in the format of `crates/data_export/docs/contents-and-format.md`. A month without change records has no file; a company without any gets one file with the header only, `auditoria/alteracoes.csv`. Request records aren't exported. It reads every month from one snapshot | none: `data_export` uses `export_company_page`, which holds one month at a time |
| `export_company_page(company_id, page)` | The same files, one month per page, so memory holds one month at a time: page 1 is the month of the company's first change record, and each next page the next calendar month (a month without records is an empty page), with `has_more` while a later month has records; a company without records gets the header-only file on page 1. Page 0 is an error | `data_export`, through its `CompanyDataSource` port |
| `count_export_rows(company_id)` | How many rows the company's change records count for before its export is built: their number or, when it is more, the KB of `before` and `after` of its largest month in Brasília time | `data_export`, through its `CompanyDataSource` port |
| `entity_changes(company_id, entity, entity_id, action_prefix, page)` | One page of the company's change records of one entity whose `action` starts with `action_prefix` (matched with `left(action, length($prefix)) = $prefix`, so `_` and `%` are literal), newest first (`occurred_at DESC, id DESC`), at most 100 per page, with the total. Each item holds only `action`, the actor (`CallerKind`), `by_assistant` (`assistant_connection_id` is set), `before` and `after` as stored, and `at`; never the IP, the user agent, or other request data | `app`, for `fiscal::TaxRuleHistory` |
| `changes_by_others(company_id, actions, shapes, since, except_user_id, limit)` | The company's newest changes (at most 100) whose `action` is one of `actions` and whose `after` contains (`@>`) one of `shapes`, without what that user did, and how many there are in all; the same items as `entity_changes` | `app`, for `inventory::StockChangeDirectory` |
| `latest_changes_by_author(company_id, entity, actions, except, since, limit)` | The company's changes to the entities of a kind, one `LatestChange` per entity and author (`entity_id`, `actor`, `after`, `at` of his newest change, and `registered`, whether he registered it in the period), newest first, at most 100, and how many there are in all. Grouped before the limit, so repeating a change never pushes another one out. A change from a `before` that contains `except.0` to an `after` that contains `except.1` doesn't count. It reads by `entity`, so `change_records_entity_idx` serves it | `app`, for `party::PaymentAccountChangeDirectory` |

- Each page of `export_company_page` reads its month from one snapshot (`REPEATABLE READ, READ ONLY`), and the pages are separate transactions. Records are only added, and anonymization keeps the rows, so a month already handed out loses nothing. But a record registered between two pages (events arrive late) with an `occurred_at` in a month already handed out is not in the export, and an anonymization (`UserPurged`, `PartnerPurged`) between two pages shows only in the months handed out after it.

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

All tables live in the `audit` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

| Table | Description |
|---|---|
| `audit.request_records` | partitioned by month on `occurred_at`; primary key `(id, occurred_at)`; indexes on `(company_id, occurred_at)` and `(actor_id)`; `assistant_connection_id` is a nullable `UUID`, added later (`NULL` in the older rows) |
| `audit.change_records` | partitioned by month on `occurred_at`; primary key `(id, occurred_at)`; indexes on `(company_id, occurred_at)`, `(entity, entity_id)`, `(actor_id)`, and a GIN index on `subject_ids`; `read_permission` is a nullable `TEXT`, added later (`NULL` in the older rows); `assistant_connection_id` is a nullable `UUID`, added later (`NULL` in the older rows) |
| `audit.purged_subjects` | who was purged; primary key `subject_hash` (see Records that arrive late) |
| `audit.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`); also what makes registering idempotent, since a partitioned table can't have a unique id alone |

- Partitioning: `PARTITION BY RANGE (occurred_at)`, with the partitions created by `EnsurePartitionsUseCase`.
- Volume: every request becomes a row, so these tables grow fast. Partitions make it cheap to archive old months later.

## Retention

Records are kept indefinitely. A retention period was not approved (user, 2026-11-27): no job deletes or archives them until a lawyer or the accountant confirms the periods in writing, and then the user decides. Nothing archives or deletes them (a purged company's change records keep only who did what and when; see Anonymization). The monthly partitions keep archiving possible later (detaching an old month and moving it out), without changing the tables or the records.

## Records without a company

Only the platform admin (approved 2026-11-27) sees them; their reads are slice 3 of `docs/product/features/platform-admin.md` (at the repository root), not exposed until built.

## Pending (do not implement until defined)

Nothing for now.
