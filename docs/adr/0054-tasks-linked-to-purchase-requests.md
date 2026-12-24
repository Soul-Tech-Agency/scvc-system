# ADR 0054: A task linked to purchase requests, and what a task gains

**Status:** **proposed** (2026-12-24). Number confirmed by the Maestro. The user answered Q-1 to Q-3 of the spec on 2026-12-24, all as recommended. Waits for Code Review, QA [Security] and the Database Architect, and for the user's approval of the screen; no code before both.
**Backlog:** #147.
**Spec:** [tasks-with-quotes](../product/features/tasks-with-quotes.md). **Related:** [ADR 0016](0016-document-attachments.md) (file names, viewing), [ADR 0021](0021-tasks-employee-responsibles.md) (who is a responsible), [ADR 0029](0029-chunked-resumable-upload.md) (upload in parts), [procurement](../../backend/crates/procurement/CLAUDE.md), [tasks](../../backend/crates/tasks/CLAUDE.md), [file storage](../../backend/crates/shared_kernel/docs/file-storage.md), [production data](../../backend/docs/production-data.md).
**Base:** `main` at e8d151a7.

## Context

- `procurement` has the whole path: a `PurchaseRequest` (one item, a quantity, a unit), its `Quote`s, the choice, the optional approval, the purchase and the expense that `finance` reports back. A quote holds only the store and two unit prices.
- `tasks` has the task, its responsibles and its observations. Files exist only on observations, photos and videos only.
- The user asked for quotes inside the task **without a second quotes model**.
- `choose` exists only while the company requires approval (`approval_not_required` otherwise) and locks the request. Without approval, choosing and buying are one step, so "Escolhida" before the purchase has no place today.
- A price is `null` for whoever lacks `quote:read`, and a responsible usually lacks it.
- A module reads another only through a port, with no foreign key and no join across schemas.

## D1. The purchase request points to the task

`procurement.purchase_requests` gains a nullable `task_id`. A task has any number of requests; a request has at most one task.

- Set only on `register`; it never changes. A request made in Compras has none, and nothing links one afterwards in this round, so naming a task can never open the prices of a request that already exists.
- The caller must be able to open the task (`task:read`, or being its responsible); otherwise 403 `forbidden`, also for an id that does not exist. For who may open tasks, a task of another company is 404 `not_found`.
- `procurement` checks it through a new port, `TaskDirectory`, that `app` implements with a new public query of `tasks`. `tasks` does not know `procurement`, so there is no cycle.
- The task's screen reads `GET /purchase-requests?task_id=`. The request answers `task: { id, number, title } | null`; a task the reader can't open gives only its number.
- `register` also takes an optional first `quote`, saved in the same transaction, so a refused quote leaves no empty request and no spent number.

| Rejected | Why |
|---|---|
| quotes in `tasks` | a second model, the one thing the user excluded; the purchase would need a copy |
| `tasks` keeps the request's id | registering from the task would write in two modules, or need an event and a moment without a link |
| a link table owned by `app` | `app` holds no business data, and each side would need a port to it |
| one request per task | a task with two things to buy would need two tasks |
| several items per request | changes the number, the choice, the approval and the expense of #40 for a case that two linked requests solve |

## D2. What a quote gains

| Column of `procurement.quotes` | Type | Rule |
|---|---|---|
| `link` | `TEXT NULL` | `http` or `https`, a host, no user or password, at most 2,000 characters, no control characters |
| `model` | `TEXT NULL` | up to 200 characters |
| `quantity` | `NUMERIC(15,3) NULL`, `CHECK (> 0)` | `NULL` means the request's quantity, so changing the request moves it; the request's unit always applies |
| `freight` | `BIGINT NOT NULL DEFAULT 0`, `CHECK (>= 0)` | cents for the whole quote, with the limit of a unit price |
| `notes` | `TEXT NULL` | up to 2,000 characters |

`total() = round_half_up(quantity × (product + service)) + freight`, the quantity being the quote's own when it has one. The invariants stay (fits in cents, above zero, not both prices zero), so freight alone is not a quote. `lowest`, the choice, the approval, the notices and "Pago" already work on the total and do not change. A quote that exists gets freight 0 and `NULL`s: its total is the same, and a test proves it on a copy of the old rows.

**S1 is forward-fix only from the first quote saved with a freight or its own quantity.** The version before S1 would ignore both and compute a lower total, and a purchase chosen there would keep the wrong amount. The publish guide of S1 says so.

The server never requests a link: no title, picture or price is fetched, so there is no request forgery through it. The screens open it with `rel="noopener noreferrer"` and show its host.

## D3. "Escolhida" is a mark, not a status

New table `procurement.request_marks`, one row per request at most: `request_id` (primary key, cascade), `company_id`, `quote_id`, `reason` (nullable), `marked_by`, `marked_at`.

- `POST /purchase-requests/{id}/mark` takes `quote_id` and `reason`; `POST /purchase-requests/{id}/unmark` takes nothing. Both follow the request's `version` and are allowed in `Waiting`, `Quoting` and `Rejected`, where quotes still change.
- The mark changes no status and locks nothing. Removing its quote removes it.
- `choose` and `buy` are unchanged. The screen sends the marked quote and its reason; the reason is still required above the lowest total (Q-2). After either, the `Choice` is what counts, and the mark stays as history.

Rejected: a new status `chosen` (every filter, export and transition of #40 would change, and it would lock the quotes); allowing `choose` without approval (it means "send to approval", and the notices depend on it).

## D4. The responsible's right to prices (Q-1, decided by the user 2026-12-24)

`procurement` grants, only on a request whose `task_id` names a task the caller is responsible for **now**: read with prices; register the linked request; register and update a quote; mark and unmark; send a file to a quote, and remove the files he sent. Everything else keeps its permission: removing a quote, `choose`, `approve`, `buy`, `cancel`, the undos, the expense.

- The right comes from `TaskDirectory` on each call, never from the client or a stored copy, with ADR 0021's meaning of responsible (a member, or the employee whose current record is linked to the account). An integration key never has it.
- The general list keeps requiring `purchase_request:read`. Only the list with `task_id` accepts a responsible, and only of that task.
- `store-names` and `person-names` stay behind their permissions: they would show the company's other purchases.
- Without the right and the permission, the answer is 403 `forbidden` also for an id that does not exist.
- The task's status does not matter: the responsible of a concluded task still reads its quotes.

**Who can open the prices.** Whoever has `task:update`, an integration key included, can name anyone a responsible, themself too, and so open the prices of that task's requests without `quote:read`. The user was told so and accepted it (2026-12-24). What bounds it:

- It opens only the requests linked to that task, one task at a time, and never the general list.
- Naming is audited already: `tasks.task.register` and `tasks.task.update` keep the responsibles before and after, with the actor. Each write made under the right records its own action with the responsible as the actor, as any other.
- Buying, approving and recording the expense never come from it.

**The assistant and the export follow the same rule.**

- The assistant goes through the same usecases as the screen and has no check of its own. A connection narrowed to a scope is cut to it: the right counts there only when the scope itself carries the permission the act would need (`quote:read` to read, `quote:create` or `quote:update` to write). A tool that answers a task never carries a price; prices come only from the procurement operations.
- The company's export has no caller's right to apply: the owner who asked for the purge is the only one who downloads it, and he has `quote:read`. A list exported from a screen, present or future, shows a price only to who could read it there, by this same rule.

```rust
#[async_trait]
pub trait TaskDirectory: Send + Sync {
    async fn find(&self, company_id: Uuid, task_ids: &[Uuid]) -> Result<Vec<TaskSummary>, UseCaseError>;
    async fn is_responsible(&self, company_id: Uuid, task_id: Uuid, user_id: Uuid) -> Result<bool, UseCaseError>;
}
```

## D5. Files: each module keeps its own

- `tasks.task_files` (up to 20 per task) and `procurement.quote_files` (up to 5 per quote). A quote's file belongs to `procurement`, because the quote also lives without a task.
- Columns: `id`, `company_id`, the parent's id, `kind` (`photo`, `pdf`, `word`, `excel`), `content_type`, `size_bytes`, `sha256`, `original_name` (`OriginalName`), `uploaded_by`, `uploaded_at`, `removed_by`, `removed_at` (set together). Keys: `tasks/<company_id>/<id>` and `procurement/<company_id>/<id>`, with `.preview` for a photo.
- Sending goes in parts (ADR 0029), with two new purposes, `tasks_task_file` and `procurement_quote_file`; there is no new single-request route. **S2 waits for #81 on `main`.**
- The file's name is kept through `OriginalName`, as ADR 0016 does, because a list of "PDF 1, PDF 2" does not tell quotes apart. It is personal data in the audit and is never in a key, a header or a log.
- Files of a quote may be added in any status but `Canceled`: the store's invoice comes after the purchase.
- A photo is reduced on the device and loses its location. A PDF is served as `attachment` and opened by the screen from a `blob:`, as in ADR 0016. Office files are only downloaded (Q-3).

**Word and Excel in the kernel.** `MediaType` gains `Docx` and `Xlsx` (20 MB). Both are ZIP files, so the first bytes are not enough: after the upload is staged, the kernel reads the ZIP directory and only the entry `[Content_Types].xml`. The caps are 2,000 entries and 1 MB expanded for that entry, counted on the bytes that come out and never on the size the file declares. No other entry is expanded. It accepts the main content types of a plain document or workbook and refuses macro-enabled types, any `vbaProject.bin` whatever its folder or case, two entries with the same name (`[Content_Types].xml` above all, compared without case), encrypted files and everything else. The XML is read without DTDs or external entities. Nothing is rendered or converted. DOC and XLS are refused: the old format carries macros and needs another parser.

S2 carries a test for each hostile file, built by the test itself, with a bound on memory and time: a `[Content_Types].xml` that expands to gigabytes, one that declares a small size and expands past the cap, a directory with far more entries than the cap, `[Content_Types].xml` twice (a plain one and a macro one, in both orders), a DOCM renamed to DOCX and an XLSM renamed to XLSX, and a truncated ZIP. Each is refused as `invalid` and leaves no file stored. `PHOTO_OR_VIDEO_REFUSED` and the policies that exist do not change.

## D6. Steps, comments and the timeline (`tasks`)

| Table | Holds |
|---|---|
| `tasks.task_steps` | `id`, `company_id`, `task_id`, `text` (200), `position`, `done_by` and `done_at` (set together), `created_by`, `created_at`; at most 50 per task |
| `tasks.task_comments` | `id`, `company_id`, `task_id`, `text` (2,000), `author_id`, `created_at`, `edited_at`, `version` |
| `tasks.task_events` | `id`, `company_id`, `task_id`, `from_status`, `to_status`, `changed_by`, `changed_at`; written in the transaction of `change_status`, only inserted |

- Steps have their own routes and lock nothing of the task, so ticking one never conflicts with an edit.
- `GET /tasks/{id}/timeline` answers `{ kind, at, author, ... }` from comments, observations, files (sent, removed) and events, merged in one query, newest first, by cursor on `(at, kind, id)`, 30 per page. Whoever gets the task gets it.
- The creation comes from `tasks.created_at`. A task concluded before the release has no event: the conclusion is answered from `concluded_on`, with the date only and no author. The older changes live only in the audit, another module, and are not copied.
- Purchases are not in the timeline: they show in the task's Cotações, which already has their state. Mixing them would need `tasks` to read `procurement`.

Rejected: comments as observations without a situation (the situation feeds the sector's score, the day's report and the export).

## D7. Creating with only a title

`tasks.tasks.area_id` loses its `NOT NULL`. It widens, so no row can break it. `area` becomes nullable in the answers of tasks, runs' filters are unaffected, and the summary gains a line without an area. `responsibles` not sent means the caller; sent and empty stays `invalid`. An integration key must still send them. A `sector_id` still needs its area.

It touches no row, so it needs no approval of the user's (Maestro, 2026-12-24). What reads the area today must change in the same slice, or a task without one breaks or disappears:

- `TaskRow.area_id` and the entity's `area_id` become optional; so do the export's rows.
- The export's `tarefas.csv` and its attachments join `tasks.areas` with an inner `JOIN`: they become `LEFT JOIN`, or the purge's export would silently leave out the task and its photos. A test exports a task without an area, with an observation and a photo.
- `require_active_area` runs only when there is an area. An observation on a task without area and without sector keeps no area.

The down migration refuses while a task has no area.

**S4 is forward-fix only from the first task saved without an area.** The code before S4 reads `area_id` as required: one such row makes it answer an error on the task, on every list and summary page that has it, and it drops the task from the export. Once S4 is in production, the previous version is never put back; a fault is fixed by a new release. The publish guide of S4 says so, and the previous version must be stopped before the new one takes requests.

## D8. The notice is computed, not sent

`tasks.task_responsibles` gains the nullable `assigned_at`, `assigned_by` and `seen_at`.

- **New:** `assigned_at` is set, `seen_at` is not, someone else assigned it, and the task is open. Rows that exist keep `NULL`, so nothing old becomes new.
- **Due:** the open tasks of the caller with the situation `due_today` or `overdue`, as today.
- `GET /tasks/mine/notice` answers `{ new, due_today, overdue, total }`, each task once in `total`. `POST /tasks/{id}/seen` marks it; a `GET` never writes.
- `update` must keep the rows of responsibles that stay. It may not delete and insert all of them, or everyone would be told again.

No event, job, message or notification center: the counts are always right, even after a deadline moves. Rejected: a stored notification per event (needs a job at midnight, reading state and cleanup, for three numbers).

## D9. What every slice carries

- **Permissions:** no new one. Files, comments and steps follow the task (`task:update`, or being a responsible) and the quote (`quote:*`, or D4).
- **Audit:** `tasks.task_file.*`, `tasks.task_step.*`, `tasks.task_comment.*`, `procurement.quote_file.*`, `procurement.purchase_request.mark` and `.unmark`. Personal fields: comment and step texts, model, link, notes, the mark's reason, file names.
- **Export:** `tarefas/` gains `comentarios.csv`, `passos.csv`, `mudancas_de_situacao.csv`, `arquivos.csv` and the files; `compras_internas/` gains the quote's columns, the mark, the task's id, `arquivos.csv` and the files. `procurement` becomes a source with stored entries.
- **Purge:** `procurement` starts deleting its folder, files before rows, as `tasks` does.
- **Assistant:** new operations for marks, steps, comments and the notice, classed as their neighbours; the file routes are `closed`. The employee privacy rule of ADR 0021 applies to the timeline's names and to steps.
- **Migrations:** all additive, except the dropped `NOT NULL` of D7, which widens. Each starts with the 5 s lock timeout. Production only rolls forward; S1 (D2) and S4 (D7) also forbid going back to the previous version.

## Routes

| Route | Slice |
|---|---|
| `POST /purchase-requests` with `task_id` and `quote`; `GET /purchase-requests?task_id=`; the quote's new fields in `POST` and `PATCH` | S1 |
| `POST /purchase-requests/{id}/mark`, `/unmark` | S1 |
| `POST /tasks/{id}/files` and `POST /purchase-requests/{id}/quotes/{quote_id}/files` (with `upload_id`), and `GET`, `GET .../preview`, `DELETE` on each file | S2 |
| `POST /tasks/{id}/comments`, `PATCH /tasks/{id}/comments/{comment_id}` | S3 |
| `POST /tasks/{id}/steps`, `PATCH` and `DELETE /tasks/{id}/steps/{step_id}` | S3 |
| `GET /tasks/{id}/timeline` | S3 |
| `GET /tasks/mine/notice`, `POST /tasks/{id}/seen` | S4 |

The contract fragment (`.openapi.yaml`) is written once the reviews and the user approve the design, before S1's code.

## Consequences

- One path for every purchase: approvals, notices, "Falta lançar" and the expense work for a task's quotes with no change in `finance`.
- `procurement` gains a dependency on a port of `tasks`, and one read per call on a linked request.
- Quoting in a task spends a purchase request number, even if nothing is bought. The request can be canceled, as today.
- Who opens Pedidos de compra sees the requests born in tasks too.

## Points for the reviewers

1. **Security:** D4 on every route and in the assistant, a former responsible, who can open the prices, and the ZIP reading of D5.
2. **Database:** the row-preserving update of D8, the timeline's indexes (`(task_id, created_at)` on each source), the lock taken by D7, and the forward-fix points of D2 and D7.
3. **Code Review:** `register` with a first quote, against the number's lock and the version.
