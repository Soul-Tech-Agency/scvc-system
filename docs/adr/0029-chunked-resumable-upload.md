# ADR 0029: Chunked and resumable upload

**Status:** proposed (2026-11-26). **Rebuilt.** The first ADR 0029 (Prancheta, 2026-11-18/19, accepted at 5cd2cea3 with its DBA and security deltas) was never pushed and is lost. This text rebuilds it from `docs/delivery/decisions.md` (2026-11-18 ~14:00, ~16:50; 2026-11-19 ~00:57), the board rows of 2026-11-18 16:10 to 2026-11-19 01:30, and the code on `port/cameras-service-contracts` @ c418fad7. Where the board names a finding of the lost reviews (Ferrolho N-1, N-2, I-6..I-8; Alicerce N1..N6), the decision that answers it is marked. Everything else is decided again here and needs a new review round (Code Review, QA [Security], Database Architect).
**Spec:** `docs/product/features/chunked-upload.md` (backlog #81), rebuilt in parallel by the Product Owner (`agent/w198`). Aligned with `origin/agent/w198` @ 155916ac (#81 unchanged since fb75036a) and the user's answers of 2026-11-26: see "Alignment with the spec".
**Contract fragment:** [0029-chunked-resumable-upload.openapi.yaml](0029-chunked-resumable-upload.openapi.yaml).
**Base:** `port/cameras-service-contracts` (production lineage `build/first-round`). **Related:** ADR 0016 (finance documents), ADR 0019 (partner contracts, attachments), ADR 0023 (the `/anexar` page), ADR 0034 (service contract attachments), `crates/shared_kernel/docs/file-storage.md`, `app/docs/middleware.md` items 6 and 11.

## Context

- **The incident (2026-11-18).** A 7 MB contract PDF failed to upload in production. The most likely cause is the reverse proxy (Traefik) `readTimeout` of 60 s: a slow connection does not finish the request body in time and the proxy cuts it. The API's own upload timeouts (5 and 10 minutes, `app/src/middleware/timeout.rs`) never get the chance to apply.
- **User decision (2026-11-18 ~14:00, "sim!"):** uploads move to chunked, resumable sending. Rejected: a presigned direct upload to the storage (the storage is behind the same proxy). Kept as part of the work: a clear message on the screen when an upload fails. Interim: the user raised the Traefik timeout with that night's deploy.
- **User decisions (2026-11-18 ~16:50, "Concordo com tudo"):** Q-1 an interrupted upload can be resumed for **24 h**; Q-2 the **size limits stay as they are**; Q-3 the **fiscal files go in parts in a third stage**; Q-4 resuming is done by **selecting the same file again**.
- **User decisions (2026-11-19 ~00:57, "faça o que foi recomendado por você"):** a session that received **no part expires in 1 h**; at most **100 MB in flight per person** (to be reviewed at S2, the videos); the oversize body on `POST /documents` answers **422 "O arquivo passa de 20 MB."** instead of 400 (F-4).
- **User answers (2026-11-26, relayed by the Maestro; spec Q-1 to Q-3):** the 24 h count **from the opening and are shown on the screen**; the **A1 certificate and payroll's spreadsheet import stay out**; the **single-request upload is removed after 30 days without use**. Later the same day: **service contract attachments are in S1** once ADR 0034 S1-F is integrated (purpose `finance_service_contract_attachment`, D3).

Facts on the code (c418fad7):
- `shared_kernel::storage::FileStorage` has `put` (a `ByteStream`), `get`, `delete` and `delete_prefix` (only a whole company folder of one module, `check_company_folder`). Keys are `module/company_id/file_id`; `check_key` allows letters, digits, `-`, `_` and `.` in a segment. `app` builds one storage for every module (S3, or local in development).
- `shared_kernel::storage::media`: `MediaType` is read from the bytes; limits photo 10 MB, video 60 MB, document (PDF) 20 MB, XML 1 MB, archive 50 MB; the over-limit texts "A foto passa de {n} MB.", "O vídeo passa de {n} MB. Grave um vídeo mais curto.", "O arquivo passa de {n} MB.".
- The streamed uploads (`app/docs/middleware.md` item 11) are `POST /documents`, `POST /documents/{id}/replace`, `POST /documents/xml-preview`, `POST /contracts/{id}/attachments`, `POST /partner-contracts/{id}/attachments`, `POST /observations/{id}/attachments`, `POST /invoice-imports/{id}/files` (and, by ADR 0034, `POST /service-contracts/{id}/attachments`). They share the media limiter (16 server, 2 per caller, 6 per company) and the 10-minute timeout. The held uploads are `POST /invoices`, `POST /fiscal-profile/certificate`, `POST /payroll/imports` and `POST /payroll/runs/{id}/documents` (5 minutes).
- Every streamed upload is multipart with the `file` part last; the module streams it to its own key while counting size and SHA-256, and deletes what it stored when the request is not saved (`Unsaved` guard in `finance`).
- **F-4 is built:** `finance`'s `POST /documents` and `POST /contracts/{id}/attachments` answer 422 "O arquivo passa de 20 MB." on an oversize body (`crates/finance/src/infra/http/document.rs` `too_large`, `contract_attachment.rs` `too_large` with its test). This ADR only records it (D11).
- The frontend sends every file with `uploadWithProgress` (`frontend/src/lib/api/upload.ts`, field `file`, explicit `companyId`).
- There is no metrics stack: counters are periodic log lines.

## D1. The shape: stage the file in parts, then hand it to the existing route

The browser sends the file in parts of **1 MiB**, each one a short request, to a staging area. When every part is in, it calls the **existing upload route** of the target (for example `POST /documents`) with an `upload_id` field in place of the `file` part. The target's module reads the staged file as one stream, exactly as it reads the request body today, and runs all of its own checks, storage and audit unchanged.

Why this shape:
- No request body is ever larger than 1 MiB, so the proxy's 60 s holds down to about 20 KB/s. The interim Traefik change is no longer needed for uploads.
- The business rules of each upload stay in one place (the module's usecase). The staging area knows nothing about documents, contracts or videos.
- Resuming is natural: the parts already received stay.

Rejected:
- **Presigned upload straight to the storage**: rejected by the user (the storage is behind the same proxy).
- **S3 multipart upload through `FileStorage`**: S3 needs parts of at least 5 MiB (too slow for 60 s at low rates), and the local storage has no equivalent; the gateway would grow an S3-only API.
- **One chunked route per module**: seven copies of the same protocol, budgets and cleanup.
- **tus or another resumable protocol library**: a new dependency and protocol surface for what is four small routes; nothing in the frontend needs its extensions.

## D2. Where it lives: a kernel gateway implemented in `app`

The staging area is file transport, like the bucket itself: it holds bytes in flight and no business data. So it follows `FileStorage`:
- **`shared_kernel::storage::StagedUploads`** (new trait, feature `storage`), the gateway the modules call;
- **`app`** implements it (`app/src/gateways/staged_uploads.rs`) over its own schema **`upload`** (migrated by `app`, as the outbox is), mounts the four routes (`app/src/router/uploads.rs`), and runs the sweep job (`app/src/jobs/upload_sessions.rs`).

This keeps the boundary rules: modules depend only on the kernel; no module reads `upload`'s tables. It is a gateway with writes (claim, settle, release), which "ports only read" does not cover, exactly as `FileStorage::put` is.

Rejected: a business module `upload` with read-only ports. The target would need to mark a staged file as used, which is a write; doing it through an event leaves a window where the same staged file is used twice, and adds an outbox round trip to every upload.

```rust
#[async_trait]
pub trait StagedUploads: Send + Sync {
    async fn claim(&self, actor: &Actor, id: Uuid, purpose: UploadPurpose, target: &UploadTargetKey) -> Result<StagedFile, UseCaseError>;
    async fn settle(&self, claim: &StagedClaim) -> Result<(), UseCaseError>;
    async fn release(&self, claim: &StagedClaim) -> Result<(), UseCaseError>;
}

pub struct StagedClaim { pub upload_id: Uuid, pub lease_id: Uuid }

pub struct StagedFile {
    pub claim: StagedClaim,
    pub size_bytes: u64,
    pub sha256: [u8; 32],
    pub media_type: MediaType,
    pub body: ByteStream,
}
```

The kernel also gets an `InMemoryStagedUploads` fake for the modules' tests, like `InMemoryFileStorage`.

**Checks before any part (spec AC-2).** Each module that serves a purpose implements a second kernel trait, **`UploadPrecheck`**, with a read-only usecase that runs the checks its route runs before the body today (the permission per target, the target found in the company, its state rules such as a reversed settlement or the limit of 10, and the declared size against the route's limit). It writes nothing. `app` holds one implementation per purpose and calls it when a session is opened (D4 step 3).

```rust
#[async_trait]
pub trait UploadPrecheck: Send + Sync {
    async fn check(&self, actor: &Actor, target: &serde_json::Value, size_bytes: u64) -> Result<UploadTargetKey, UseCaseError>;
}

pub struct UploadTargetKey(pub [u8; 32]);
```

`target` is the purpose's target object (D3). The module validates it and returns its **canonical key**: the SHA-256 of the target's canonical form (sorted ids, kinds, the document type). The session stores it, and `claim` compares it with the key of the route's own target (D5). A staged file is therefore bound to one record and route (spec AC-12).

## D3. Purposes: what a staged file may become

A session is opened for one **purpose** and one **target**. The purpose binds it to one kind of target route and sets the largest size and the media types. The target names the record, and the module's precheck checks it (D2).

| `purpose` | Target route | `target` object | Media (limit, unchanged, Q-2) | Precheck by | Slice |
|---|---|---|---|---|---|
| `finance_document` | `POST /documents` | `{ links: [{ target: title\|settlement, id }] (1–50), type }` | photo 10 MB, PDF 20 MB, NF-e XML 1 MB (the route's own types and limits) | `finance` (`checked_targets`) | S1 |
| `finance_document_replace` | `POST /documents/{id}/replace` | `{ document_id }` | as above (photo, PDF, XML) | `finance` | S1 |
| `finance_contract_attachment` | `POST /contracts/{id}/attachments` | `{ contract_id }` | photo 10 MB, PDF 20 MB | `finance` | S1 |
| `finance_partner_contract_attachment` | `POST /partner-contracts/{id}/attachments` | `{ partner_contract_id }` | as the route (ADR 0019) | `finance` | S1 |
| `finance_service_contract_attachment` | `POST /service-contracts/{id}/attachments` | `{ service_contract_id }` | as the route (ADR 0034 D4) | `finance` | S1 (decided 2026-11-26), added once ADR 0034 S1-F is integrated |
| `payroll_run_document` | `POST /payroll/runs/{id}/documents` | `{ run_id }` | the accountant's PDF, as the route (21 MB, ADR 0017 Amendment 12) | `payroll` | S1 (spec S1) |
| `tasks_observation_attachment` | `POST /observations/{id}/attachments` | `{ observation_id }` | photo 10 MB, video 60 MB, the counts per observation | `tasks` | S2 |
| `fiscal_invoice_import_file` | `POST /invoice-imports/{id}/files` | `{ import_id }` | as the route (archive 50 MB) | `fiscal` | S3 |
| `fiscal_invoice` | `POST /invoices` | `{}` (the company) | as the route (7 MB) | `fiscal` | S3 |

- **The NF-e XML is staged too** on `POST /documents` and `/replace` (one part, since it is at most 1 MB), so that S4 can remove the `file` part of these routes without leaving the XML without a path. Only `POST /documents/xml-preview` stays a single request (D8); it is not a target route and S4 never touches it.
- `UploadPurpose` is a kernel enum. Each value names its media types and largest size from `media.rs`, so the limits stay in one place. A purpose is added only with its slice.
- **Payroll's route holds its body in memory** today. On the staged path it collects `StagedFile.body` into memory up to its limit, as it does with the request body, and its precheck includes Folha.
- **Out, decided 2026-11-26** (spec Q-2 (a)): the A1 certificate (`POST /fiscal-profile/certificate`) and payroll's spreadsheet import (`POST /payroll/imports`) keep the single request.

## D4. The session and its parts

**Open: `POST /uploads`** (operationId `app_upload_open`), JSON `{ purpose, target, size_bytes, sha256 }`. `sha256` is the lowercase hex of the whole file, computed by the browser. Checks, in order:
1. A **user session** with a company (`Actor` from a login). An integration key or an assistant token gets 403 `forbidden` (spec AC-20). Integration keys have no file uploads, and the assistant has no file channel (ADR 0023).
2. 422 `invalid` on the shape: unknown `purpose`, `size_bytes` not 1..the purpose's largest limit, `sha256` not 64 hex. A size over the purpose's largest limit answers that limit's text ("O arquivo passa de 20 MB.", field `size_bytes`).
3. **The module's precheck** (D2, spec AC-2): 403, 404 or 422 with the route's own codes and texts (for example `attachment_limit`, `settlement_reversed`, "O arquivo passa de 20 MB."), before anything is stored. It returns the target's key.
4. **Resume (Q-4).** A live session (`open`, `complete` or `claimed`) of the same user, company, purpose, target key, `size_bytes` and `sha256` is returned as is, with **200** and the parts it already has. Selecting the same file again on the same record is the resume, and nothing is kept in the browser (spec AC-10, AC-11). Another file, or the same file on another record, opens a new session.
5. **Opens budget** (Ferrolho N-1): at most **60 new sessions per hour per user**, counted in `upload.sessions` (`sessions_opens_idx`). Over it: 429 `too_many_requests` ("Muitas tentativas. Tente novamente mais tarde."). A resume does not count.
6. **In flight per person** (decided 2026-11-19): the sum of `size_bytes` of the user's live sessions **in every company**, plus the new one, is at most **100 MB** (104 857 600 bytes). Over it: 429 `upload_budget` ("Você já tem 100 MB de arquivos sendo enviados. Termine ou cancele um envio e tente de novo.", spec AC-16, final wording by the Designer). To be reviewed with the user before S2 ships (spec AC-22).
7. **201** `{ id, purpose, size_bytes, part_size: 1048576, parts_total, received: [], state: "open", expires_at }`.

Steps 5 and 6 run in one transaction with the insert, under a per-user advisory lock (`pg_advisory_xact_lock` on the user id), so two tabs cannot both pass the budget.

**Send a part: `PUT /uploads/{id}/parts/{n}`** (`app_upload_part_put`), body `application/octet-stream`, header `Part-Sha256` (lowercase hex of the part). `n` is 1..`parts_total`; every part is exactly `part_size` bytes except the last.
- 404 `not_found` for an unknown session or one of another user or company (the same body: nothing is revealed).
- 410 `upload_expired` ("O envio expirou. Selecione o arquivo de novo.") for a session that is `expired`, `canceled`, `failed` or `settled`.
- 422 `invalid` (field `part`) on a wrong size, a wrong `n`, or a body whose SHA-256 differs from `Part-Sha256`; nothing is stored.
- **Part 1 first, and its media check before any other part is stored.** Part 1 checks the media type from its first bytes (the kernel's reader): a type the purpose does not take answers the kernel's refusal text, and a declared size over that type's limit answers its text ("A foto passa de 10 MB."); either one marks the session `failed`. The type is stored on the session when part 1 passes. Until then (`media_type` empty), **any part other than 1 answers 409 `part_order`** ("Envie a primeira parte antes das outras.") without reading its body, and nothing is stored. The browser sends part 1 alone, waits for its 200, and only then sends the others 2 at a time (D8). So no byte of a file of a refused type is ever stored beyond part 1.
- A part already received with the same digest: **200**, nothing written (a retry after a lost answer). With another digest: 409 `conflict` ("Esta parte já foi recebida com outro conteúdo. Selecione o arquivo de novo.").
- **A session that is `complete` or `claimed`** has every part, so a part sent to it is always a repeat: the same digest answers 200 with the session's state (`complete` or `claimed`) and writes nothing; another digest answers 409 `conflict`. A part never changes the state of a `claimed` session, nor its lease.
- The part is written to the storage at `upload/{company_id}/{session_id}.{n}` (one object per part, `check_key`-safe), then its row is inserted. The row is the truth: an object without a row is an orphan the sweep deletes (D7).
- The last missing part moves the session to `complete`.
- **200** `{ received: [n…], state, expires_at }`, `state` one of `open`, `complete`, `claimed`.

**Read: `GET /uploads/{id}`** (`app_upload_get`): the same body as the open's answer, for a page that kept the id (optional; the resume of Q-4 does not need it).

**Cancel: `DELETE /uploads/{id}`** (`app_upload_cancel`): `open` or `complete` → `canceled`, 204; `claimed` → 409 `upload_in_use`; already ended → 204. The sweep deletes the parts.

**Expiry** (Alicerce N1). Decided: 1 h with no part (2026-11-19), and **24 h from the opening, shown on the screen** (2026-11-26, spec Q-1 (a)).
- `expires_at` is `created_at + 1 h` at opening.
- The first part moves it to `created_at + 24 h`. It never moves again, so the screen can show the deadline ("continue até 27/11 às 14:30").
- A `claimed` session does not expire while its lease holds. A lease that runs out after `expires_at` ends the session at the next sweep.

## D5. Using a staged file: claim, then settle or release

The target route accepts a text field **`upload_id`** (UUID) **in place of** the `file` part, plus a text field **`file_name`** (the original name, the same `OriginalName` rules the file part's name has today). Exactly one of `file` and `upload_id`; both or neither: 422 `invalid`, field `file`. The handler:

1. runs its checks that come **before the body** today (permission, targets, limit of 10, reversal, its idempotency replay);
2. calls `StagedUploads::claim(actor, upload_id, purpose, target_key)`, with the key of its own target computed as its precheck computes it (D2);
3. passes `StagedFile.body` where it passes the request's file stream today, with `size_bytes` and `media_type` already known;
4. after its transaction **commits**, calls `settle(claim)`; on any failure before that, calls `release(claim)` (and its `Unsaved` guard deletes its own objects as today).

**`claim`** (Ferrolho I-6, Alicerce N4): one compare-and-set
`UPDATE upload.sessions SET state = 'claimed', lease_id = $new, leased_until = now() + interval '15 minutes' WHERE id = $1 AND company_id = $2 AND user_id = $3 AND purpose = $4 AND target_key = $5 AND (state = 'complete' OR (state = 'claimed' AND leased_until < now()))`. When no row changes, a read gives the answer:
- unknown, another user's or company's: 404 `not_found` (field `upload_id`, "Envio não encontrado. Selecione o arquivo de novo.");
- another purpose or another record: 422 `invalid` (field `upload_id`, "Este envio é de outro arquivo ou registro. Selecione o arquivo de novo.");
- `open`: 409 `upload_incomplete` ("O arquivo ainda não terminou de ser enviado.");
- `claimed` with a live lease: 409 `upload_in_use` ("Este arquivo já está sendo anexado. Aguarde um instante.");
- ended (`settled`, `expired`, `canceled`, `failed`): 410 `upload_expired`.

**The lease is 15 minutes**, longer than the target route's longest timeout (10 minutes, D5 Timeouts), so a lease never runs out while the route that holds it is still running: a second claim cannot win while the first copy is in progress.

**The stream** reads the parts in order from the storage and checks, while reading, that the total size and the SHA-256 match the session. A mismatch ends the stream with 422 `upload_corrupt` ("Não foi possível conferir o arquivo. Envie de novo.", spec AC-5) and marks the session `failed`; the module's guard deletes what it stored.

**`settle`**: `UPDATE … SET state = 'settled', settled_at = now(), ended_at = now(), lease_id = NULL WHERE id = $1 AND lease_id = $2`. **`release`**: back to `complete`, lease cleared, same `lease_id` condition. A settle that fails (database down after the module's commit) is logged and left: the lease runs out, the session goes back to `complete`, and it expires 24 h after its opening. A second use of it is harmless: `POST /documents` replays from its `Idempotency-Key`, and the contract attachments answer 200 with the existing attachment for the same bytes.

**Checks again at the claim** (spec AC-6). The route's own checks run again in step 1 and inside its transaction, as today: a permission lost, a record removed, or a limit reached by another member's upload after the opening answers the route's usual message, and `release` leaves the parts for the 24 h.

**Replay order.** A retry with the same `Idempotency-Key` after a settle is answered by the module's replay (step 1) without claiming, so it never meets the 410.

**Timeouts.** The target request with `upload_id` has a tiny body; the copy from the staged parts to the module's key happens inside the API, under the route's existing timeout (5 or 10 minutes). The proxy's read timeout does not apply to the response wait.

## D6. Concurrency and the part pool

- Each part is held in memory (at most 1 MiB) while its digest is checked and it is written. **Part pool** (Ferrolho N-2): at most **32 parts in flight across the server, 4 per user, 8 per company**; beyond any of them, 503 `busy` ("Muitos arquivos sendo enviados agora. Tente novamente em instantes.") without reading the body, before the rate limit, as item 11 of the middleware does. It is a third set of counts in `upload_limit.rs`, not the media slots.
- The browser sends **part 1 alone first** (D4), then **at most 2 parts at a time** per file and at most 2 files at a time (the page's existing rule for `POST /documents`).
- **Part timeout:** `PUT /uploads/{id}/parts/{n}` gets its own **50 s** (under the proxy's 60 s) in `timeout.rs`; the other three routes keep the default 30 s. The target route keeps its upload timeout.
- **Pool log line** (Ferrolho N-2, I-7): every 5 minutes, one `INFO` line "upload part pool" with the peak in flight, the number of `busy` answers, parts received, sessions opened, settled, expired and failed in the window. No path, id, name or digest. The pool sizes are re-rated at S4 from these lines. The same line counts the target routes called with a `file` part per route; it is the evidence for S4's 30 days without use. Because the current frontend sends every file of an enabled route in parts (D8), this count measures only old clients (a page loaded before the release, or a tool outside the frontend).

## D7. The sweep job and cleanup

`app/src/jobs/upload_sessions.rs`, every 5 minutes, under the jobs' advisory lock, in batches of 200:
1. **Leases run out:** `claimed` with `leased_until < now()` → `complete`.
2. **Expiry:** `open` or `complete` with `expires_at < now()` → `expired`, `ended_at = now()`.
3. **Cleanup** (Alicerce N3): for each ended session with `cleaned_at IS NULL`, delete its part objects (one `delete` per part row, then the `parts_total` keys once more for orphans written before their row), then set `cleaned_at`. A storage error leaves `cleaned_at` empty for the next run.
4. **Forget:** sessions with `cleaned_at` older than 7 days are deleted (their parts cascade). Nothing in a session is business data; 7 days keep the opens budget and the log windows honest.

## D8. The frontend

- **`frontend/src/lib/api/chunked-upload.ts`** (shared file, the integration task): `uploadInParts(file, purpose, { companyId, onProgress, signal })` hashes the file (`crypto.subtle.digest`), opens (or resumes) the session, sends the missing parts (2 at a time, each retried 3 times with 1 s, 3 s and 9 s waits on a network error, a 5xx or `busy`), and returns the `upload_id`. Progress counts the parts already received, so a resume starts where it stopped.
- **`uploadWithProgress`** gains the choice. Once a route's purpose is enabled, **every file of that route goes through `uploadInParts`**, whatever its size (a file of 1 MiB or less is one part, an NF-e XML included), then the target route with `upload_id` and `file_name`. There is no size threshold: the single request remains on the server only for old clients until S4, so S4's count of single-request use (D6) measures only them and can reach zero. The screens do not change their calls.
- `POST /documents/xml-preview` stays one request in every slice: it stores nothing, and an NF-e XML is at most 1 MB.
- **Progress, cancel, resume** (spec AC-8 to AC-13): the row shows percent and MB sent, and "Cancelar envio" calls `DELETE /uploads/{id}`. When the retries run out it shows the interrupted text with "Tentar de novo" and **the deadline from `expires_at`** (decided 2026-11-26: 24 h from the opening, shown on the screen). Selecting the same file on the same record resumes: the open answers 200, and the row says it continues from its percent. Leaving the page is fine, because the server remembers.
- **The precheck's refusals** (spec AC-2) are shown as the route's refusals are today, before any part is sent.
- **The message when an upload fails** (kept from the 14:00 decision, also for the single requests): a network failure or a proxy cut shows "O envio foi interrompido. Verifique a conexão e selecione o arquivo de novo para continuar de onde parou." (wording for the Designer).
- `/anexar` (ADR 0023) gets it with `finance_document` and `finance_contract_attachment` through the same helper.

## D9. Security and personal data

- **Isolation:** every session carries `company_id` and `user_id`; every route and `claim` filter by both, and a mismatch answers as unknown (404). Tests: another user's session in the same company, the same user's session from another company (`X-Company-Id` changed), a session of another purpose at claim.
- **No personal data in the session:** no file name, no content beyond the parts. The original name goes to the target route in `file_name`, as the file part's name does today.
- **Logs:** route template, status, sizes and durations; never the digest, the id in a path (the route template only), or any body.
- **Audit:** no `ActionPerformed` for opening, parts or cancel (file transport, like the bucket writes). The module's existing records (`finance.document.create`, `finance.contract_attachment.create`, …) cover the business action, unchanged. Each request is still recorded as `RequestHandled` by the audit layer.
- **Abuse bounds:** 60 opens per hour, 100 MB in flight per person, 1 h for a session with no part, 24 h from the opening, the part pool, and the module's precheck at opening.
- **A member removed from the company** (spec AC-19): the session can no longer be used, because every route and `claim` need that member's `Actor` in the company. **`app` subscribes to `MemberRemoved`** (`{ company_id, user_id, removed_at }`, created by ADR 0030 S1-K and published by `party` in ADR 0030 S1-P on **every** path that ends a membership: a manager's removal, leaving, staff termination through `EmployeeTerminated`, the user removing their own account, and the purges, ADR 0030 D8) and marks that member's live sessions in that company `canceled`, idempotently through its inbox; the sweep deletes the parts (D7). This step is **gated on ADR 0030's S1-K** (the event type) and needs S1-P to receive anything. **If 0029 S1 ships before 0030 S1-K/S1-P**, the interim gap is explicit: a removed member's live sessions are unusable at once (no `Actor`) but their parts stay in the storage until the session expires, **at most 24 h after its opening** (1 h with no part), and they count against nobody's budget but that member's. The subscriber is then added in the first change after 0030 S1-K is integrated (slice S1-M, D12).
- **Purge:** a company's purge deletes `upload/{company_id}/` with `delete_prefix` and its sessions; a user's purge marks that user's live sessions `canceled` (the sweep deletes the parts). Both are steps in `app`'s purge, before the module steps. The export does not include sessions.
- **Dependencies:** none new.

## D10. Migrations outline (for the Database Architect)

In `app`'s migrations (`backend/app/migrations/`), new schema only; nothing in production changes.

```sql
CREATE SCHEMA upload;

CREATE TABLE upload.sessions (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    user_id UUID NOT NULL,
    purpose TEXT NOT NULL CONSTRAINT sessions_purpose_known CHECK (purpose IN ('finance_document', 'finance_document_replace', 'finance_contract_attachment', 'finance_partner_contract_attachment', 'payroll_run_document')),
    target_key BYTEA NOT NULL CONSTRAINT sessions_target_key_length CHECK (octet_length(target_key) = 32),
    size_bytes BIGINT NOT NULL CONSTRAINT sessions_size_range CHECK (size_bytes BETWEEN 1 AND 62914560),
    sha256 BYTEA NOT NULL CONSTRAINT sessions_sha256_length CHECK (octet_length(sha256) = 32),
    part_size INTEGER NOT NULL CONSTRAINT sessions_part_size CHECK (part_size = 1048576),
    parts_total INTEGER NOT NULL CONSTRAINT sessions_parts_total CHECK (parts_total BETWEEN 1 AND 60),
    media_type TEXT NULL,
    state TEXT NOT NULL CONSTRAINT sessions_state_known CHECK (state IN ('open', 'complete', 'claimed', 'settled', 'expired', 'canceled', 'failed')),
    lease_id UUID NULL,
    leased_until TIMESTAMPTZ NULL,
    created_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    settled_at TIMESTAMPTZ NULL,
    ended_at TIMESTAMPTZ NULL,
    cleaned_at TIMESTAMPTZ NULL,
    CONSTRAINT sessions_lease_when_claimed CHECK ((state = 'claimed') = (lease_id IS NOT NULL AND leased_until IS NOT NULL)),
    CONSTRAINT sessions_ended_when_final CHECK ((state IN ('settled', 'expired', 'canceled', 'failed')) = (ended_at IS NOT NULL))
);

CREATE TABLE upload.parts (
    session_id UUID NOT NULL REFERENCES upload.sessions (id) ON DELETE CASCADE,
    number INTEGER NOT NULL CONSTRAINT parts_number_positive CHECK (number >= 1),
    size_bytes INTEGER NOT NULL CONSTRAINT parts_size_range CHECK (size_bytes BETWEEN 1 AND 1048576),
    sha256 BYTEA NOT NULL CONSTRAINT parts_sha256_length CHECK (octet_length(sha256) = 32),
    received_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (session_id, number)
);

CREATE INDEX sessions_opens_idx ON upload.sessions (user_id, created_at);
CREATE UNIQUE INDEX sessions_live_file_key ON upload.sessions (user_id, company_id, purpose, target_key, size_bytes, sha256)
    WHERE state IN ('open', 'complete', 'claimed');
CREATE INDEX sessions_in_flight_idx ON upload.sessions (user_id) INCLUDE (size_bytes)
    WHERE state IN ('open', 'complete', 'claimed');
CREATE INDEX sessions_due_idx ON upload.sessions (expires_at) WHERE state IN ('open', 'complete');
CREATE INDEX sessions_leases_idx ON upload.sessions (leased_until) WHERE state = 'claimed';
CREATE INDEX sessions_cleanup_idx ON upload.sessions (ended_at) WHERE ended_at IS NOT NULL AND cleaned_at IS NULL;
CREATE INDEX sessions_company_idx ON upload.sessions (company_id);
```

- `sessions_live_file_key` makes the resume race-free: a second open of the same file inserts nothing and reads the live row (`ON CONFLICT DO NOTHING`, then select).
- Each slice that adds a purpose widens `sessions_purpose_known` in its own migration (drop and add the named `CHECK`, wider only), and raises nothing else: 60 parts already cover the 60 MB video.
- Down migrations drop the schema (only before production has used it; after that, forward only, `backend/docs/production-data.md`).

## D11. F-4, recorded as built

`POST /documents` (and `POST /contracts/{id}/attachments`) answer an oversize body with **422 `invalid`, "O arquivo passa de 20 MB."**, not 400 (decided 2026-11-19 ~00:57; built in `finance`'s `too_large`). With D1 the oversize case on the staged path is caught earlier, at opening (D4 step 2) or at part 1 (the type's limit). S1's tests keep the 422 on the single-request path.

## D12. Slices and file ownership

One writer per file. `backend-qa` and Code Review on each backend merge; QA [Security] on the whole of each slice.

| Slice | Owner | Depends on | Files |
|---|---|---|---|
| S0 | product-owner | this ADR | the spec's notes in "Alignment with the spec". `crates/shared_kernel/docs/file-storage.md` and `app/docs/middleware.md` gain the rules when S1 is built, written by the dev agents in their slices |
| DBA | Database Architect | this ADR | review of D10 and the queries of D4, D5 and D7 |
| UX | ux-ui-designer | S0 | the texts of D4, D5 and D8; the dialog's resume row and the interrupted message |
| S1-K | backend-dev (Integration, kernel) | DBA | `backend/crates/shared_kernel/src/storage/**` (`StagedUploads`, `StagedFile`, `StagedClaim`, `UploadPrecheck`, `UploadTargetKey`, `UploadPurpose`, `InMemoryStagedUploads`), `crates/shared_kernel/docs/file-storage.md` |
| S1-A | backend-dev (Integration, app) | S1-K | `backend/app/**`: migrations (D10), `gateways/staged_uploads.rs`, `router/uploads.rs`, `jobs/upload_sessions.rs`, `upload_limit.rs` and `timeout.rs` with tests (D6), the purge steps (D9), `app/docs/middleware.md`, `app/docs/jobs.md`; `backend/openapi.json` |
| S1-F | backend-dev (`Owns: finance`) | S1-K (works against the fake); integrates with S1-A | `backend/crates/finance/**`: the `upload_id` + `file_name` fields on `POST /documents`, `POST /documents/{id}/replace`, `POST /contracts/{id}/attachments`, `POST /partner-contracts/{id}/attachments` (and the service contract route once ADR 0034 S1-F is integrated); the `UploadPrecheck` of each finance purpose (D2), and claim, settle and release (D5); tests for each route on the staged path, the precheck agreeing with the route's own checks, the replay order and the 422 of D11 |
| S1-P | backend-dev (`Owns: payroll`) | S1-K; integrates with S1-A | `backend/crates/payroll/**`: `payroll_run_document` (its precheck with Folha, the `upload_id` + `file_name` fields on `POST /payroll/runs/{id}/documents`, claim, settle and release, and the body collected up to its limit); tests as S1-F |
| S1-M | backend-dev (Integration, app) | S1-A, and ADR 0030 S1-K integrated (S1-P for real events) | `backend/app/**`: the `MemberRemoved` subscriber that cancels the member's live sessions in the company (D9), with its test (a replayed event changes nothing). Part of S1-A when ADR 0030 S1-K is already integrated |
| S1-FE | frontend-dev (Integration) | UX; MSW from the fragment at once; S1-A for the real API | `frontend/src/lib/api/chunked-upload.ts`, `frontend/src/lib/api/upload.ts`, the finance upload dialogs and `/anexar` (D8) |
| DevOps | DevOps | S1-A deployed | confirm the proxy's 60 s read timeout is back to normal for every route but the held uploads; report the pool log lines after a week |
| S2 | backend-dev (`Owns: tasks`) + frontend-dev | S1 released | `tasks_observation_attachment` (purpose, its `CHECK` migration in `app`, the route's fields); review of the 100 MB in flight with the videos |
| S3 | backend-dev (`Owns: fiscal`) + frontend-dev | S1 released | `fiscal_invoice_import_file`, `fiscal_invoice` (decided Q-3: the third stage) |
| S4 | backend-dev per module + frontend-dev | S1–S3 in production, and **30 days with no single-request use** of a route in the pool log lines (decided 2026-11-26; from S1 on the frontend sends every file of an enabled route in parts, D8, so the count is only old clients) | per route: remove the `file` part (only `upload_id` remains; the old shape answers 422), and the frontend's single-request branch for that route; `POST /documents/xml-preview` is not touched; re-rate the part pool and the opens budget from the log lines (D6) |

**S1-K first, then S1-A, S1-F and S1-P in parallel** (S1-F and S1-P against `InMemoryStagedUploads`), integrated as one merge, because `app`'s `openapi.json` snapshot and the router tests need both. S1-FE runs in parallel on MSW.

**Release:** the API with S1-A and S1-F first; the frontend after it (the frontend only uses the staged path when `POST /uploads` exists). From that release the frontend sends every file of an enabled route in parts; the server keeps the single-request path for old clients until S4 removes it, route by route.

## Validation expectations

- **shared_kernel:** the purpose table (types, limits), the fake's claim/settle/release rules.
- **app:** each check of D4 in order (403 for keys and assistant tokens, the module's precheck refusals passed through, resume returns 200 with the parts only for the same target, the expiry moving once at the first part, the opens budget, the in-flight budget across companies, the advisory lock with two concurrent opens); parts (wrong size, wrong digest, repeated part same and other digest, part 1 type and size, a part other than 1 before part 1 passed is 409 `part_order` with nothing stored, a part on a `complete` or `claimed` session, the last part completes); claim's CAS (two concurrent claims: one wins, the other 409; another target key is 422), the 15-minute lease, lease expiry, settle and release with a stale `lease_id` change nothing; the stream's size and digest check; the sweep's four steps and orphan objects; the pool's 503 before the body; the 50 s timeout; isolation (D9); the purge steps; the `MemberRemoved` subscriber (S1-M); a Postgres test for `sessions_live_file_key` under two concurrent opens.
- **finance:** each route with `upload_id` (created, an NF-e XML staged in one part on `POST /documents` and `/replace`, the replay with the same key after settle, both or neither of `file`/`upload_id`, 409/410 passed through, `upload_corrupt` leaves nothing stored), the release on a failed check after claim, the 422 of D11.
- **frontend:** the hash, part 1 sent alone before the others, the resume from the received parts, the retries and `busy`, every file of an enabled route in parts (a small file and an XML as one part; xml-preview stays one request), the explicit company header, the interrupted message.
- **E2E:** a 7 MB PDF on a contract with the network throttled so that one request would pass 60 s; an interrupted upload resumed by selecting the same file.

## Consequences

- No upload request body is larger than 1 MiB; the proxy's read timeout stops mattering for uploads.
- One protocol for every module, with the module's rules untouched.
- A staged file is written twice (the parts, then the module's key) and read once; the parts live at most 24 h after the last one, then are deleted.
- Four routes, one table pair, one job and one gateway more in `app`.

## Alignment with the spec

Aligned with the PO's rebuilt spec (`origin/agent/w198` @ 155916ac (#81 unchanged since fb75036a), `docs/product/features/chunked-upload.md`, with R-1 to R-3 of 2026-11-26 folded in):
- **S1 includes payroll's accountant PDF** (spec S1). It is purpose `payroll_run_document` with its own slice S1-P.
- **Checks before any part** (AC-2): the module's precheck, D2 and D4 step 3. **Again at completion** (AC-6): D5.
- **Same file means the same bytes on the same record** (AC-11, AC-12): the resume key, D4 step 4 and D10.
- **24 h from the opening, shown on screen** (spec Q-1 (a), decided 2026-11-26): D4 Expiry and D8.
- **The certificate and payroll's spreadsheet import stay out** (spec Q-2 (a), decided 2026-11-26): D3.
- **S4 retires the single request after 30 days without use** (spec Q-3 (a), decided 2026-11-26): D8 and D12.
- **Service contract attachments are in S1** (decided 2026-11-26), once ADR 0034 S1-F is integrated: D3 purpose `finance_service_contract_attachment`, slice S1-F.
- **The texts of AC-5 and AC-16** are used as written: D4 and D5.
- **A removed member's sessions** (AC-19): D9, through ADR 0030's `MemberRemoved` (S1-M), published on every membership end, staff termination and account removal included; until it ships, the 24 h expiry is the stated interim gap.
- **Defaults this ADR sets where the spec defers to the Architect:** parts of 1 MiB; 3 retries per part after 1 s, 3 s and 9 s; the part pool of 32/4/8; 60 opens per hour. The spec's AC-17 says the existing upload slots keep protecting the server. Parts count in a pool of their own (D6), and the target route with `upload_id` still takes its media slot.
- **For the PO, to add to the spec:** AC-5 says the file becomes the attachment "when its last part arrives". Here the browser makes **one more call after the last part**: the target route with `upload_id` and `file_name` (D1, D5). The member sees no difference, but the spec's notes (or AC-5) should name that extra call to the target route.
- **For the PO:** AC-18's mention of the bucket's lifecycle rule for incomplete S3 multipart uploads is **not relevant**: this ADR uses no S3 multipart upload (D1). The PO may drop it.
- **For the PO:** every file of an enabled route now goes in parts, small ones included (D8), and the NF-e XML on `POST /documents` is staged as one part (D3); only the XML preview stays one request.

## Questions for the user

None open. The 2026-11-26 answers closed the spec's Q-1 to Q-3, and this ADR's earlier questions (payroll, small files in one request) are settled by the spec's S1 and by S4.
