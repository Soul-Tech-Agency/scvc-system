# ADR 0054: A task linked to purchase requests, and what a task gains

**Status:** **approved** (2026-12-24), revision 3: by the Maestro, and the screen, its texts and rules by the user (`docs/delivery/decisions.md`, "Three approvals"). Number confirmed by the Maestro. The user answered Q-1 to Q-3 of the spec on 2026-12-24, all as recommended. Code Review, QA [Security] and the Database Architect each answered "approved with changes" on revisions 1 and 2, and all the changes asked are here (see Reviews).
**Backlog:** #147. **Spec:** [tasks-with-quotes](../product/features/tasks-with-quotes.md). **Related:** [ADR 0016](0016-document-attachments.md) (file names, viewing), [ADR 0021](0021-tasks-employee-responsibles.md) (who is a responsible), [ADR 0029](0029-chunked-resumable-upload.md) (upload in parts), [procurement](../../backend/crates/procurement/CLAUDE.md), [tasks](../../backend/crates/tasks/CLAUDE.md), [file storage](../../backend/crates/shared_kernel/docs/file-storage.md), [production data](../../backend/docs/production-data.md).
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
- `procurement` checks it through a new port, `TaskDirectory` (D4), implemented by `app`. `tasks` does not know `procurement`, so there is no cycle. `procurement` checks the string `task:read`; an `app` test proves it is in `tasks::PERMISSIONS`.
- **The list by task.** The task's screen reads `GET /purchase-requests?task_id=` with `per_page=100`. With `task_id`, each item also carries `quotes` (as in `get`) and `mark`, and the order is year and sequence, ascending. Without it the list is unchanged. The request answers `task: { id, number, title } | null`; whoever can't open the task gets its `title` as `null`.
- Index: `purchase_requests_task_idx ON procurement.purchase_requests (company_id, task_id) WHERE task_id IS NOT NULL`. The list by task is its own statement, so a generic plan still uses it.
- **`register` with a first quote.** It takes an optional `quote`, saved in the same transaction, so a refused quote leaves no empty request and no spent number. It needs `purchase_request:create` and `quote:create`, or the right of D4 on `task_id`; without a `task_id` that right never applies. The port and every validation but D4's limit run before the transaction, so the number's lock is never held during a port call. The audit is one `procurement.purchase_request.register`, whose `after` holds the quote.
- **A repeated submit.** The route has no idempotency today and gains none: after an answer that never came, the screen reloads the task's items before it lets the form be sent again. A duplicate that still happens is visible in the task and can be canceled. `POST .../quotes` is protected by `version`, which the screen always sends.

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
| `link` | `TEXT NULL` | `http` or `https`, a host, no user or password, at most 2,000 characters |
| `model` | `TEXT NULL` | up to 200 characters |
| `quantity` | `NUMERIC(15,3) NULL`, `CHECK (> 0)` | `NULL` means the request's quantity, so changing the request moves it; the request's unit always applies |
| `freight` | `BIGINT NOT NULL DEFAULT 0`, `CHECK (>= 0)` | cents for the whole quote, with the limit of a unit price |
| `notes` | `TEXT NULL` | up to 2,000 characters, line breaks allowed |

`total() = round_half_up(quantity × (product + service)) + freight`, the quantity being the quote's own when it has one. The zero check is on the rounded goods and labor, before the freight, so freight alone is not a quote; the fit check is on the sum, with checked arithmetic. `lowest`, the choice, the approval and the notices already work on the total and do not change: `lowest` stays the lowest of the item, any model, and it is what makes the reason required. The comparison inside a model is only on the screen, from the same totals (spec AC-4). In a `PATCH`, `null` clears `link`, `model`, `quantity` and `notes`. A quote that exists gets freight 0 and `NULL`s: its total is the same, and a test proves it on a copy of the old rows.

**S1 is forward-fix only from the first quote saved with a freight or its own quantity.** The version before S1 would ignore both, compute a wrong total, lower or higher, and pick the wrong lowest quote; a purchase chosen there would keep the wrong amount. The publish guide of S1 says so, and releases the API before the frontend, because the older API ignores `task_id` and `quote` without an error.

**Links.** The quote's link is parsed and stored in its normalized form; spaces, backslashes, control and direction-changing characters are refused. The server never requests a link: no title, picture or price is fetched, so there is no request forgery through it. One frontend component makes every link, those found in free text included: it parses the address, accepts only `http` and `https` without user or password, never builds HTML from text, shows the host in its ASCII form and opens with `rel="noopener noreferrer"`.

## D3. "Escolhida" is a mark, not a status

New table `procurement.request_marks`: `request_id` (primary key, references `purchase_requests`, `ON DELETE CASCADE`), `quote_id` (`NOT NULL`, references `quotes`, `ON DELETE CASCADE`, indexed), `reason` (nullable), `marked_by` (`NULL` for an integration key), `marked_at`. No `company_id`, as in `request_choices`: the company is the request's. The mark is part of the aggregate, which checks that the quote is the request's; `write_parts` writes it with the other parts and deletes it before the quotes. Test: a quote of another request, or of another company, is refused.

- `POST /purchase-requests/{id}/mark` takes `quote_id` and `reason`; `POST /purchase-requests/{id}/unmark` takes nothing. Both follow the request's `version` and need `quote:update`, or the right of D4.
- `mark` works in `Quoting` and `Rejected` (a `Waiting` request has no quotes). An unknown quote is 404 `not_found`; another status answers the codes of a quote change. Marking the same quote with the same reason, and `unmark` without a mark, write nothing.
- The mark changes no status and locks nothing.
- **When it falls:** its quote is removed; the marked quote's store or total changes, by any edit; another quote is chosen or bought. Nobody then buys, on someone else's choice, a value that person did not see. An edit of the link, model or note keeps it.
- `choose` and `buy` take the same input and rules as today. The screen sends the marked quote and its reason; the reason is still required above the lowest total (Q-2). While there is a choice, the screens show the choice. After `undo-choice`, `undo-buy` or `reject`, a mark that remained counts again.
- On a request with a `task_id`, `choose` and `buy` require `version` (422 `invalid` without it), for the same reason. The assistant sends it too.
- The answer carries `mark: { quote_id, reason, marked_by, marked_by_name, marked_at } | null`.

Rejected: a new status `chosen` (every filter, export and transition of #40 would change, and it would lock the quotes); allowing `choose` without approval (it means "send to approval", and the notices depend on it).

## D4. The responsible's right to prices (Q-1, decided by the user 2026-12-24)

`procurement` grants, only on a request whose `task_id` names a task the caller is responsible for **now**, whatever the task's status: read with prices; register the linked request; register and update a quote; mark and unmark; send a file to a quote, and remove the files he sent. Everything else keeps its permission: removing a quote, `choose`, `approve`, `buy`, `cancel`, the undos, the expense.

- The right comes from `TaskDirectory` on each call, never from the client or a stored copy, with ADR 0021's meaning of responsible (a member, or the employee whose current record is linked to the account). An integration key never has it.
- **Prices are decided per request**, no longer by one flag per answer. The general list uses only `quote:read`, also for his own tasks' requests, and keeps requiring `purchase_request:read`. `get`, the list with `task_id` and the answer of every write use `quote:read` or the right. Whoever does not see prices gets `quotes`, `quotes_count`, `lowest_total`, `mark`, `choice`, `approval` and `expense` as `null`, and 403 on a quote's files. The right opens nothing in `finance` but the word of D10.
- **Order of the checks:** the permission; without it, load the request and check the right (403 `forbidden`, also when it does not exist); only then the version (409) and the status (422).
- `store-names` and `person-names` stay behind their permissions: they would show the company's other purchases.
- Under the right alone, a task takes at most 20 linked requests and a request at most 30 quotes. Who has the permissions has no limit on how many requests and quotes a task takes, as today. The 20 are counted, canceled ones included, inside `register`'s transaction, after an advisory lock per company and task, taken after the number's; the 30 are checked by the aggregate, under its `version`. Test: two registers at the same time with 19 already there.
- **Limit of writes on requests and quotes:** 120 in 10 minutes per user, shared by registering a request, registering and updating a quote, marking and unmarking. `POST /observations` has a limit of its own, also 120 in 10 minutes per user.

**Who can open the prices.** The user was told that whoever can edit a task can open its prices to someone by naming them a responsible, and accepted it (2026-12-24). The ways, all audited:

| Way | Needs | Audit |
|---|---|---|
| naming a responsible on a task that exists, themself too | `task:update`, an integration key included | `tasks.task.update`, before and after |
| choosing the first responsibles | `task:create`, `observation:create`, or being the responsible who records a finding | `tasks.task.register`; a new task has no request yet, so no existing price opens |
| linking an account to the current record of an employee who is a responsible | `employee:create` or `employee:update`, plus `time_punch:update` | `staff.employee.register` or `.update`, with the linked user; nothing is written in `tasks` |
| making an already linked record current again (undoing a termination, moving the admission) | `employee:update`, plus the salary permissions when the employee has a salary; the account must still be a member | `staff.employee.update`, with the dates and the linked user |

The right ends, with no write in `tasks`, when that record ends or the account is unlinked. What bounds it: it opens one task's requests at a time, never the general list; and buying, approving and recording the expense never come from it.

**The assistant follows the same rule.** For a narrowed connection the actor holds only the member's permissions cut to the scope, so the usecase could not tell what the scope lacks from what the member lacks. The kernel's `Actor` gains `scope_allows(permission)`: true for a person's session and for a `full` connection, otherwise whether the scope lists the code, and false when unknown. `app` fills it. The right counts only when `scope_allows` is true for the permission the act would need. The 403 texts of the routes open to a responsible are worded as in `POST /tasks/{id}/status` ("Without `quote:create`: …"), because the confirmation gate leaves such a text to the usecase. The MCP catalog does not: it takes the first permission named in any text and hides the operation. S1 changes `permission()` in `mcp/src/catalog.rs`: a text that starts with "Without `x`" is not a requirement, and every other text is read as today. The gate's whole rule (`Requirement::of`) is not taken: "Missing `x` or `y`" is no requirement for it, so ten more of the operations offered, the shareholder's position and the invoice import among them, would show to people who mostly can't use them. Among the ones that stay hidden, two have a rightful user without the permission, as before S1: `tasks_observation_register` (the task's responsible) and `tasks_attachment_remove` (who sent it); `tasks_observation_list` with `task_id` is the same case. Offering them is another change. Today five operations start with "Without", all of a task's responsible or an observation's author, and a test lists them. Tests: a responsible without permissions, on `read` and on `full`, reading and writing; a scope without `quote:read`; the operations offered to him.

**The export too.** Only owners download the company's export, and they have `quote:read`. A list exported from a screen shows a price only to who could read it there.

**The audit does not hide prices:** whoever has `change_record:read` sees them in the records, as today. The new records set `read_permission("quote:read")`, which hides their personal fields; masking the prices as well would be another item of the backlog.

```rust
#[async_trait]
pub trait TaskDirectory: Send + Sync {
    async fn find(&self, company_id: Uuid, task_ids: &[Uuid]) -> Result<Vec<TaskSummary>, UseCaseError>;
    async fn responsible_for(&self, company_id: Uuid, user_id: Uuid, task_ids: &[Uuid]) -> Result<HashSet<Uuid>, UseCaseError>;
}
```

`app`'s adapter joins two public queries of `tasks` (the summaries and the responsibles) with `staff`'s current records, as `StaffEmployeeDirectory` does.

## D5. Files: each module keeps its own

- `tasks.task_files` (up to 20 per task) and `procurement.quote_files` (up to 5 per quote). A quote's file belongs to `procurement`, because the quote also lives without a task.
- Columns: `id`, `company_id`, the parent's id, `kind` (`photo`, `pdf`, `word`, `excel`), `content_type`, `size_bytes`, `sha256`, `original_name` (`OriginalName`), `uploaded_by`, `uploaded_at`, `removed_by`, `removed_at`. The checks are those of `tasks.attachments`: size above zero, SHA-256 format, kind matching the content type, removal columns together. Indexes: the parent's id, and `company_id`. Keys: `tasks/<company_id>/<id>` and `procurement/<company_id>/<id>`, with `.preview` for a photo.
- **Sending** goes in parts (ADR 0029); there is no new single-request route, and **S2 waits for #81 on `main`**. Two new purposes, `tasks_task_file` with the target `{ task_id }` and `procurement_quote_file` with `{ request_id, quote_id }`. Each module implements `UploadPrecheck` with the route's own checks (the right, the status, the limit), when the upload opens and again when it is attached.
- **The first part.** Today it is sniffed and any ZIP is an archive of up to 50 MB. The two purposes accept photo, PDF and ZIP there, with 20 MB as the limit of the ZIP, which needs a limit per purpose. The session keeps `application/zip`; the route decides between `Docx` and `Xlsx`. S2 has a migration in `app` that widens the check of `upload.sessions` on the purpose; the one on the media type already has `application/zip`.
- **Limits under concurrency:** the insert locks the parent `FOR UPDATE`, counts the files not removed and inserts, in one transaction, as `tasks.attachments` does. The parent of a quote's file is the request's row, locked before the quote, with the status and the quote checked again. The parent's `version` does not change.
- **The same bytes** already on the same task or quote answer 200 with the file that exists and settle the upload, so a lost answer never attaches twice. The comparison runs in the insert's transaction, after the parent's lock and before the count, among the files not removed; the object just stored is then deleted.
- The file's name is kept through `OriginalName`, as ADR 0016 does, because a list of "PDF 1, PDF 2" does not tell quotes apart. It is personal data in the audit and is never in a key, a header or a log.
- Files of a quote may be added in any status but `Canceled`: the store's invoice comes after the purchase.
- **Removing a file** deletes the object, keeps the row and sets `original_name` to `NULL`. Who sent it removes it only while he can still open the task or, for a quote's file, while he has the right of D4 or `quote:update`, or, since 2026-12-26, `quote:create` on a quote he registered. From `AwaitingApproval` on, only `quote:update` removes a quote's file, because it supported the decision.
- **Removing a quote** deletes its file rows in the same transaction, which returns their keys; the objects are deleted after the commit, and a failure is logged and left to the company's purge. The foreign key has no cascade, so no path drops the rows and forgets the objects. The audit keeps the files' metadata.
- A photo is reduced on the device and loses its location. A PDF is served as `attachment` and opened by the screen from a `blob:`, as in ADR 0016. Office files are only downloaded (Q-3, decided). A quote's files and previews go with `Cache-Control: private, no-store`, so a price does not stay in the browser after the right ends.

**Word and Excel in the kernel.** `MediaType` gains `Docx` and `Xlsx`, in a new `MediaKind::Office` (20 MB), so no policy that exists starts to accept them. Both are ZIP files, and the first bytes don't tell them apart. The file is read whole into memory, at most 2 at a time in the process, and checked before it is stored:

1. Before the archive is opened, the check of the declared directory that `fiscal`'s import has, moved to the kernel with its limits as parameters. Office uses 2,000 entries, 1 MB of central directory and no ZIP64; `fiscal` keeps its own (100 entries, 64 KiB, ZIP64 accepted), and its tests do not change. The archive starts at the first byte and ends at its end record, with nothing after.
2. The central directory is walked by our own code, and the names are compared there, without case and with `\` read as `/`: the `zip` crate merges identical names and would never show a duplicate. Two entries with one name, an absolute name, a `..` segment, an encrypted entry, a method other than stored or deflate, or local and central headers that disagree are refused. Name, method and flags must always agree; sizes and CRC only when bit 3 (written as a stream) is not set.
3. Only `[Content_Types].xml` is expanded, capped at 1 MB counted on the bytes that come out, never on the declared size. It is read without DTD or external entities, with the depth and element limits of the NF-e reader.
4. It has exactly one main part, of the plain document or workbook type. Any type, `Default` or `Override`, that names `macroEnabled`, `vbaProject`, `macrosheet` or `activeX` is refused, whatever the part is called. Types are compared without case, after the XML's character references are decoded.

Nothing is rendered or converted. The check proves the type, not that the file is harmless: external references and embedded objects are not inspected, which is one more reason to only download them. DOC and XLS are refused: the old format carries macros and needs another parser. `PHOTO_OR_VIDEO_REFUSED` does not change.

S2 carries a test for each hostile file, built by the test itself, with a bound on memory and time: a `[Content_Types].xml` that expands to gigabytes, and one that declares a small size and expands past the cap; more entries than the cap, and a forged entry count; ZIP64; `[Content_Types].xml` twice with the same name (a plain and a macro one, in both orders) and with names that differ only in case; a DOCM renamed to DOCX and an XLSM renamed to XLSX; a macro part under another name; an encrypted file; data before or after the archive; headers that disagree; a truncated file. Each is refused as `invalid` and leaves no file stored.

## D6. Steps, comments and the timeline (`tasks`)

| Table | Holds |
|---|---|
| `tasks.task_steps` | `id`, `company_id`, `task_id`, `text` (200), `position`, `done_by` and `done_at` (set together), `created_by`, `created_at`; at most 50 per task |
| `tasks.task_comments` | `id`, `company_id`, `task_id`, `text` (2,000), `author_id`, `created_at`, `edited_at`, `version` |
| `tasks.task_events` | `id`, `company_id`, `task_id`, `from_status` (`NULL` on the creation), `to_status`, `changed_by` (`NULL` for an integration key, shown as "Integração"), `changed_at`; written in the transaction that inserts a task (`register`, and the task a finding opens, with a test) or changes its status (`change_status`), only inserted; both statuses with the `CHECK` of `tasks.status` |

- **Steps** have their own routes and lock nothing of the task's `version`, so ticking one never conflicts with an edit. The 50 are counted under `FOR UPDATE` on the task's row. Adding and ticking: a responsible or `task:update`. `text`, `position` and `DELETE`: `task:update`, or the requester while he can open the task; `PATCH` checks per field sent. The requester's is a new right that comes from being someone: the module's docs record it with S3.
- **Comments, steps and files** are written only by a logged-in person, never by an integration key; a key with `task:read` reads the comments, not the steps nor the files. The author corrects a comment only while he can still open the task.
- **`GET /tasks/{id}/timeline`** answers `{ kind, at, author, ... }` from comments, observations, files (sent, removed) and events. Whoever gets the task gets it; no one gains a new reading, because who opens a task already reads its observations.
- **Cursor:** `after` and `limit` (30), with `next_cursor`: an exception to the paging of `backend/docs/http.md`, because entries arrive on top while the person reads. Each source is one branch with the company and task filter, the cursor, the order and `LIMIT 31`, joined by `UNION ALL`. The order is `(at, kind, id)`, all descending, with `kind` compared as `COLLATE "C"`; the cursor keeps microseconds. An observation uses `created_at`. A removed file gives two entries, of different kinds.
- **What came before:** a task created before the release has its creation from `created_at`, with no author ("Tarefa criada"), because only the requester is kept and he may not be who created it. The conclusion without an event shows only when the task is `done` and no event says so, with the date only and no author; for the order it counts as the end of `concluded_on` in Brasília. When such a task leaves `done`, the same transaction writes that conclusion as an event from `done` to `done`, because `concluded_on` is cleared there. The older changes live only in the audit, another module, and are not copied.
- **Indexes:** `task_comments (task_id, created_at, id)`, `task_events (task_id, changed_at, id)`, `task_steps (task_id, position)`, `task_files (task_id, uploaded_at, id)`; the observations' exists.
- S3 can ship before S2: the files' branch enters the query with whichever ships second.
- Purchases and a quote's files are not in the timeline: they show in the task's Cotações, which already has their state. Mixing them would need `tasks` to read `procurement`.

Rejected: comments as observations without a situation (the situation feeds the sector's score, the day's report and the export).

## D7. Creating with only a title

`tasks.tasks.area_id` loses its `NOT NULL`. `responsibles` not sent means the caller; sent and empty stays `invalid`. An integration key must still send them. A `sector_id` still needs its area; the entity alone enforces it, because a new `CHECK` over existing rows would need the user's approval.

It touches no row, so it needs no approval of the user's (Maestro, 2026-12-24). What reads the area today must change in the same slice, or a task without one breaks or disappears:

- `TaskRow.area_id` and the entity's become optional, and with them the label loading, `area_ref`, `require_active_area` and `require_sector_of_area`, `update`, and the summary's grouping, order and answer.
- **Contract:** `area` is `{ id, name } | null`; the summary's line without an area has both `null`. `GET /tasks` gains `without_area=true`. `PATCH` sets or changes the area; `area_id: null` answers 422 `invalid`.
- **Export:** `tarefas.csv` and the attachments join `tasks.areas` with an inner `JOIN`: they become `LEFT JOIN`, or the purge's export would silently leave out the task and its photos. A photo without area goes in the folder `sem-area`, as `sem-setor` does. A test exports a task without area, with an observation and a photo.
- **Observations:** an action recorded on a task without area opens a task without area. "Escolha o setor." stays only for an observation with neither a sector nor a task.
- **Frontend:** the task list, Minhas tarefas, the task, its form and the month's summary read `area.name` directly. The version that accepts `null` ships in a release before the API can create one, or a tab opened before the release would break.

The down migration locks the table, and refuses while a task has no area. The up migration changes `tasks.tasks` before `task_responsibles`, the order the code locks them in.

**S4 is forward-fix only from the first task saved without an area.** The code before S4 reads `area_id` as required: one such row makes the whole query fail, that is, the task and its changes, every list page that has it, every month's summary while it is open, and the observation lists and the daily report that load it. The export does not fail: it silently leaves out the task and its photos without a sector.

## D8. The notice is computed, not sent

`tasks.task_responsibles` gains the nullable `assigned_at`, `assigned_by` and `seen_at`.

- **New:** `assigned_at` is set, `seen_at` is not, `assigned_by IS DISTINCT FROM` the caller, and the task is open. `assigned_at IS NULL` means "assigned before this release": never new.
- **Without login (proposed default, 2026-12-27, until the user answers):** an employee without login when the task is given to him gets no `assigned_at`, so a login he gets later doesn't show the older tasks as "Nova". Who is removed and added again is told again.
- **Addition (2026-12-27), for AC-30:** a task answers `is_new`, whether it is new to the caller, because the "Nova" badge of each task can't come from the counts below. It says nothing about the other responsibles.
- **Due:** the open tasks of the caller with the situation `due_today` or `overdue`, as today.
- `GET /tasks/mine/notice` answers `{ new, due_today, overdue, total }`, each task once in `total`. `POST /tasks/{id}/seen` marks it; a `GET` never writes. It changes only the caller's own row, not the task's `version`, and records `tasks.task.seen`. `seen_at` is never answered to anyone else nor exported.
- **Every write of a task** (`register`, the task a finding opens, `update`, `change_status`) goes through one function that compares the people and never deletes all rows, as today's does on each of them. It deletes who left, inserts who came (`assigned_at` now, `assigned_by` the actor's user, `NULL` for an integration key) and changes only `position` for who stays. People are compared after ADR 0021's normalization: a row that goes from `user_id` to `partner_id` for the same person is updated in place and keeps the three columns. The use case normalizes the stored people before the transaction and passes the pairs `user_id` → `partner_id`; the repository never calls the port. When the person has both rows, the employee's stays with its three columns and the member's is deleted. The order is delete, update, insert.
- Tests: `change_status` and an edit of the title keep the three columns; a member who became a linked employee does not become "Nova"; an assignment by an integration key is "Nova"; a task with a member and an employee, linked afterwards, is edited without an error and keeps one row.
- The version before S4 deletes and inserts these rows, so a task it writes loses its notice: one more reason for S4's rule in D7.

No event, job, message or notification center: the counts are always right, even after a deadline moves. Rejected: a stored notification per event (needs a job at midnight, reading state and cleanup, for three numbers).

## D9. What every slice carries

- **Permissions:** no new one. Files, comments and steps follow the task (`task:update`, or being a responsible, with D6's rule for steps) and the quote (`quote:*`, or D4).
- **Nested ids** are looked up with their whole path, `(company_id, request_id, quote_id, file_id)` and `(company_id, task_id, id)`; a mismatch is 404. Before D4, whoever read one quote could read them all; now the right covers one task. Tests: a file, quote, step or comment of another task of the same company, and of another company.
- **Audit:** `tasks.task_file.*`, `tasks.task_step.*`, `tasks.task_comment.*`, `tasks.task.seen`, `procurement.quote_file.*`, `procurement.purchase_request.mark` and `.unmark`. Personal fields: comment and step texts, model, link, notes, the mark's reason, file names.
- **Export:** `tarefas/` gains `comentarios.csv`, `passos.csv`, `mudancas_de_situacao.csv`, `arquivos.csv` and the files; `compras_internas/` gains the quote's columns, the mark, the task's id, `arquivos.csv` and the files. `tasks` pages the observations' photos and the tasks' files as one list ordered by path, and has more pages when either exists: today they exist only when there is a photo. `procurement`, which answers only one page today, gains `export_company_page`, with the tables on the first page and the files after. Tests: a company with only task files, and one with more than 100 files.
- **Purge:** each module deletes its folder first, then its rows. `tasks`: `task_files`, `task_steps`, `task_comments` and `task_events` before `tasks`. `procurement`: `quote_files` and `request_marks` before `quotes`. The counts in the audit gain the new tables.
- **Assistant:** new operations for marks, steps, comments and the notice, classed as their neighbours and with the `tasks_` prefix the employee filter covers; the file routes are `closed`. The employee privacy rule of ADR 0021 applies to the timeline's names and to steps.
- **Migrations:** all additive, except the dropped `NOT NULL` of D7, which widens. Each starts with the 5 s lock timeout, and the migration gate runs for each slice. Production only rolls forward, in every slice: once a slice's migration ran, the previous binary should refuse to start, because sqlx finds an applied migration it does not know (to confirm once, starting the previous binary on a migrated copy). S1 (D2) and S4 (D7) also forbid the previous version running beside the new one: stop it before the new one takes requests. Going back means restoring the dump of that Deploy, which loses what was written after it.
- **Shared changes:** S1, `Actor::scope_allows` (kernel, `app`, `mcp`), the MCP catalog's reading of permissions, and `TaskDirectory`'s wiring; S2, the media types with every exhaustive match on them, the ZIP check, the limit per purpose and the migration of `upload`.

**Docs that change with the code**

| Slice | Doc | What |
|---|---|---|
| S1 | `procurement/CLAUDE.md`, `docs/requests-and-quotes.md`, `docs/choosing-and-buying.md` | the total, the routes, the mark, prices per request, a note longer than 200 characters |
| S1 | [purchase-requests-and-quotes](../product/features/purchase-requests-and-quotes.md) AC-17 | the exception of D4 |
| S1 | `procurement/docs/integration.md` | `TaskDirectory`, the audit, the export; D10's port |
| S1 | `shared_kernel/docs/caller-and-actor.md` | `scope_allows` |
| S1 | `finance/docs/purchase-request-expenses.md` | the description with the model (AC-11) |
| S1 | `procurement/docs/choosing-and-buying.md`, `finance/docs/integration.md`, #40's spec (AC-20, AC-21a, AC-22, AC-22a), and the screens `procurement/purchase-request.md`, `purchase-requests.md` and `expense-from-request.md` | the state in place of "Pago"; the list's column named "Pago" becomes "Despesa" |
| S2 | `procurement/docs/integration.md`, `tasks/docs/integration.md` | files, export, purge |
| S2 | `shared_kernel/docs/file-storage.md` | the media types; a file's name in the audit |
| S3, S4 | `tasks/CLAUDE.md` (the only right from being someone; Pending 2), `docs/tasks.md`, `docs/integration.md`, `docs/observations.md` | the requester's right, the notice, area and responsibles no longer required; the new tables; the action on a task without area |

**S1 is larger than its backend.** "Lançar despesa" from a bought request, with the form filled, is specified in #40 (its slice 2) and the API has it, but no screen has it yet: `purchase_request_id` is only in the frontend's generated `schema.ts`. S1 builds it once, for the task and for Pedidos de compra. The amount that fills the form is the quote's total, with the freight.

## D10. The state of the expense (approved by the user 2026-12-24)

The rule written today (`choosing-and-buying.md`, The expense) says "Pago R$ …" as soon as the expense is recorded, even with the account open; no screen shows it yet. Proposed by the Maestro and approved, for the task and for Pedidos de compra:

| The account | Text |
|---|---|
| nothing paid | "Despesa lançada: {valor}" |
| paid in part | "Pago em parte" |
| settled in full | "Pago: {valor}" |

- `expense` gains `payment: open | partial | paid`, read from `finance` on each answer and never stored in the request. `procurement` gets a port, `ExpensePaymentDirectory`, that `app` implements with a new public query of `finance` over a list of expenses: one statement, filtered by `company_id`, `kind = 'payable'` and `deleted_at IS NULL`, the titles by id `UNION ALL` the titles by `origin = 'input_purchase'` and `origin_id`, with the settlements aggregated per title. One call per answer, and none when the caller does not see prices. An input purchase answers for its payable.
- `payment` comes from the title's `settled_amount`, which is everything settled (money, between companies, troca) without what was "Não cobrado" or "Perdoado pelo credor": zero is `open`, equal to the title's amount is `paid`, anything between is `partial`. It is never the title's `status`, which is settled also when part was not charged. So R$ 900,00 paid and R$ 100,00 not charged is "Pago em parte", an account only forgiven is "Despesa lançada", and the link shows the rest.
- With `recorded: false`, `payment` is `null` and the text stays "Despesa desfeita". With `recorded: true` and no live account found, which lasts until the event arrives, `payment` is `null` and the text is "Despesa lançada". `{valor}` is `expense.amount`, as today.
- It is seen by who sees the request's `expense`: `quote:read`, or the right of D4, without `title:read`. It is the only thing from `finance` they gain: one of three words, never what was paid, when, or the account itself; the link still needs `title:read`. The user is told so with the screen.
- Tests: troca, part forgiven, wholly forgiven, a reverted purchase, a removed title, another company.
- The title's `settled_amount` here is the one the API answers: `installments.settled` less the live settlements of what was not charged or forgiven, subtracted once. A discount counts as settled, so an account closed with a discount is `paid`; interest does not count.
- No migration for `payment`.

## Routes

| Route | Slice |
|---|---|
| `POST /purchase-requests` with `task_id` and `quote`; `GET /purchase-requests?task_id=`; the quote's new fields in `POST` and `PATCH` | S1 |
| `POST /purchase-requests/{id}/mark`, `/unmark` | S1 |
| `expense.payment` in the request's answers (D10) | S1 |
| `GET /tasks/{id}/files` (the task's files; a logged-in person only, as the steps), `POST /tasks/{id}/files` and `POST /purchase-requests/{id}/quotes/{quote_id}/files` (with `upload_id`), and `GET`, `GET .../preview`, `DELETE` on each file | S2 |
| `POST /tasks/{id}/comments`, `PATCH /tasks/{id}/comments/{comment_id}` | S3 |
| `POST /tasks/{id}/steps`, `PATCH` and `DELETE /tasks/{id}/steps/{step_id}` | S3 |
| `GET /tasks/{id}/timeline` | S3 |
| `GET /tasks/mine/notice`, `POST /tasks/{id}/seen`, `GET /tasks?without_area=true` | S4 |

S1's contract is in [the fragment](0054-tasks-linked-to-purchase-requests.openapi.yaml), with the codes `task_request_limit` and `request_quote_limit` for D4's limits; each later slice writes its own before its code.

## Consequences

- One path for every purchase: approvals, notices, "Falta lançar" and the expense work for a task's quotes. `finance`'s backend changes only for D10.
- `procurement` gains a dependency on a port of `tasks`, and a few reads per call on a linked request, never one per row.
- Quoting in a task spends a purchase request number, even if nothing is bought. The request can be canceled, as today.
- Who opens Pedidos de compra sees the requests born in tasks too.

## Reviews

Two rounds on 2026-12-24, on revisions 1 (40be5555) and 2 (7fe9b4ce), by Code Review, QA [Security] and the Database Architect, none of whom wrote it. Each round, each reviewer: **approved with changes**. The second found round 1 resolved and asked only for text; its changes are in this revision: the MCP catalog's reading of permissions, the limits counted under the lock, `fiscal`'s own ZIP limits, a person with two rows (D8), the event of a task opened by a finding (D6), D10's exact rule and who sees it, and the docs table. Two reviewers said no third round is needed; the Maestro checks this difference.

Round 1:

| Reviewer | Changes taken |
|---|---|
| Code Review | the list by task with quotes (D1); `scope_allows` (D4); office files at the first part (D5); permissions and life of the mark (D3); prices per request and the order of checks (D4); the null area's contract (D7); the creation's author (D6); the docs table (D9) |
| QA [Security] | the account link as a way to the right, scope, limits, audit (D4); nested ids (D9); the whole ZIP check (D5); former responsibles, `no-store`, removal after approval (D5); links (D2); step permissions (D6); the version on linked purchases (D3) |
| Database Architect | rows of responsibles kept on every write (D8); every reader of the area, and the reach of the forward-fix rule (D7, D9); keys of the mark (D3); files of a removed quote and limits under lock (D5); the timeline's query and indexes (D6); purge and export (D9) |

Where they differed:

- **Editing the marked quote:** Code Review kept the mark; Security removed it when the value changes. Taken: it falls when the store or the total changes.
- **Files of a removed quote:** Code Review proposed a cascade; the Database Architect refused it. Taken: no cascade.
- **A composite foreign key** for nested ids (Security) needs a unique index over existing rows, which needs the user's approval. Taken: the aggregate and the lookup by the whole path, with tests.
- **An idempotency key** on `register` (Code Review, optional): not taken; D1 says what happens instead.
