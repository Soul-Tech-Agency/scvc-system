# ADR 0029: Chunked and resumable upload

**Status:** proposed (2026-11-26). **Rebuilt.** The first ADR 0029 (Prancheta, 2026-11-18/19, accepted at 5cd2cea3 with its DBA and security deltas) was never pushed and is lost. This text rebuilds it from `docs/delivery/decisions.md` (2026-11-18 ~14:00, ~16:50; 2026-11-19 ~00:57), the board rows of 2026-11-18 16:10 to 2026-11-19 01:30, and the code on `port/cameras-service-contracts` @ c418fad7. Where the board names a finding of the lost reviews (Ferrolho N-1, N-2, I-6..I-8; Alicerce N1..N6), the decision that answers it is marked. Everything else is decided again here and needs a new review round (Code Review, QA [Security], Database Architect).
**Spec:** `docs/product/features/chunked-upload.md` (backlog #81), rebuilt in parallel by the Product Owner (`agent/w198`). Aligned on: see "Alignment with the spec".
**Contract fragment:** [0029-chunked-resumable-upload.openapi.yaml](0029-chunked-resumable-upload.openapi.yaml).
**Base:** `port/cameras-service-contracts` (production lineage `build/first-round`). **Related:** ADR 0016 (finance documents), ADR 0019 (partner contracts, attachments), ADR 0023 (the `/anexar` page), ADR 0034 (service contract attachments), `crates/shared_kernel/docs/file-storage.md`, `app/docs/middleware.md` items 6 and 11.

## Context

- **The incident (2026-11-18).** A 7 MB contract PDF failed to upload in production. The most likely cause is the reverse proxy (Traefik) `readTimeout` of 60 s: a slow connection does not finish the request body in time and the proxy cuts it. The API's own upload timeouts (5 and 10 minutes, `app/src/middleware/timeout.rs`) never get the chance to apply.
- **User decision (2026-11-18 ~14:00, "sim!"):** uploads move to chunked, resumable sending. Rejected: a presigned direct upload to the storage (the storage is behind the same proxy). Kept as part of the work: a clear message on the screen when an upload fails. Interim: the user raised the Traefik timeout with that night's deploy.
- **User decisions (2026-11-18 ~16:50, "Concordo com tudo"):** Q-1 an interrupted upload can be resumed for **24 h**; Q-2 the **size limits stay as they are**; Q-3 the **fiscal files go in parts in a third stage**; Q-4 resuming is done by **selecting the same file again**.
- **User decisions (2026-11-19 ~00:57, "faça o que foi recomendado por você"):** a session that received **no part expires in 1 h**; at most **100 MB in flight per person** (to be reviewed at S2, the videos); the oversize body on `POST /documents` answers **422 "O arquivo passa de 20 MB."** instead of 400 (F-4).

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
    async fn claim(&self, actor: &Actor, id: Uuid, purpose: UploadPurpose) -> Result<StagedFile, UseCaseError>;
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

## D3. Purposes: what a staged file may become

A session is opened for one **purpose**, which binds it to one kind of target route. The purpose sets the largest size, the media types and a coarse permission check at opening (the target route still checks the real permission per target).

| `purpose` | Target routes | Media (limit, unchanged, Q-2) | Coarse check at opening (any of) | Slice |
|---|---|---|---|---|
| `finance_document` | `POST /documents`, `POST /documents/{id}/replace` | photo 10 MB, PDF 20 MB (XML is at most 1 MB: always one request, D8) | owner, `settlement:create`, `title:update` | S1 |
| `finance_contract_attachment` | `POST /contracts/{id}/attachments` | photo 10 MB, PDF 20 MB | owner, `contract:update` | S1 |
| `finance_partner_contract_attachment` | `POST /partner-contracts/{id}/attachments` | as the route (ADR 0019) | as the route's permission | S1 |
| `finance_service_contract_attachment` | `POST /service-contracts/{id}/attachments` | as the route (ADR 0034 D4) | as the route's permission (ADR 0034 D7) | S1, once ADR 0034 S1-F is integrated |
| `tasks_observation_attachment` | `POST /observations/{id}/attachments` | photo 10 MB, video 60 MB | as the route's permission | S2 |
| `fiscal_invoice_import_file` | `POST /invoice-imports/{id}/files` | as the route (archive 50 MB) | as the route's permission | S3 |
| `fiscal_invoice` | `POST /invoices` | as the route (7 MB) | as the route's permission | S3 |

- `UploadPurpose` is a kernel enum; each value names its media types and largest size from `media.rs`, so the limits stay in one place. A purpose is added only with its slice.
- "As the route's permission": the slice's backend-dev copies the permission the route checks today into the table, in this ADR, before the slice starts (the permission names are not restated here from memory).
- The certificate (`POST /fiscal-profile/certificate`) and payroll's uploads have no purpose: the certificate is small, and payroll is a question (Q-1).

## D4. The session and its parts

**Open: `POST /uploads`** (operationId `app_upload_open`), JSON `{ purpose, size_bytes, sha256 }` (`sha256` lowercase hex of the whole file, computed by the browser). Checks, in order:
1. A **user session** with a company (`Actor` from a login). An integration key or an assistant token: 403 `forbidden`. They keep the single-request routes; the assistant has no file channel (ADR 0023).
2. 422 `invalid` on the shape: unknown `purpose`, `size_bytes` not 1..purpose limit, `sha256` not 64 hex. A size over the purpose's largest limit answers that limit's text ("O arquivo passa de 20 MB.", field `size_bytes`).
3. 403 `forbidden` when the actor fails the purpose's coarse check (D3).
4. **Resume (Q-4).** A live session (`open`, `complete` or `claimed`) of the same user, company, purpose, `size_bytes` and `sha256` is returned as is, **200**, with the parts it already has. Selecting the same file again is the resume; nothing is kept in the browser.
5. **Opens budget** (Ferrolho N-1): at most **60 new sessions per hour per user**, counted in `upload.sessions` (`sessions_opens_idx`). Over it: 429 `too_many_requests` ("Muitas tentativas. Tente novamente mais tarde."). A resume does not count.
6. **In flight per person** (decided 2026-11-19): the sum of `size_bytes` of the user's live sessions, **in every company**, plus the new one, at most **100 MB** (104 857 600 bytes). Over it: 429 `upload_budget` ("Você já tem 100 MB em envio. Espere terminar ou cancele um envio."; wording for the Designer). To be reviewed at S2.
7. **201** `{ id, purpose, size_bytes, part_size: 1048576, parts_total, received: [], state: "open", expires_at }`.

Steps 5 and 6 run in one transaction with the insert, under a per-user advisory lock (`pg_advisory_xact_lock` on the user id), so two tabs cannot both pass the budget.

**Send a part: `PUT /uploads/{id}/parts/{n}`** (`app_upload_part_put`), body `application/octet-stream`, header `Part-Sha256` (lowercase hex of the part). `n` is 1..`parts_total`; every part is exactly `part_size` bytes except the last.
- 404 `not_found` for an unknown session or one of another user or company (the same body: nothing is revealed).
- 410 `upload_expired` ("O envio expirou. Selecione o arquivo de novo.") for a session that is `expired`, `canceled`, `failed` or `settled`.
- 422 `invalid` (field `part`) on a wrong size, a wrong `n`, or a body whose SHA-256 differs from `Part-Sha256`; nothing is stored.
- **Part 1 also checks the media type** from its first bytes (the kernel's reader): a type the purpose does not take answers the kernel's refusal text, and a declared size over that type's limit answers its text ("A foto passa de 10 MB."); either one marks the session `failed`. The type is stored on the session.
- A part already received with the same digest: **200**, nothing written (a retry after a lost answer). With another digest: 409 `conflict` ("Esta parte já foi recebida com outro conteúdo. Selecione o arquivo de novo.").
- The part is written to the storage at `upload/{company_id}/{session_id}.{n}` (one object per part, `check_key`-safe), then its row is inserted. The row is the truth: an object without a row is an orphan the sweep deletes (D7).
- The last missing part moves the session to `complete`.
- **200** `{ received: [n…], state, expires_at }`.

**Read: `GET /uploads/{id}`** (`app_upload_get`): the same body as the open's answer, for a page that kept the id (optional; the resume of Q-4 does not need it).

**Cancel: `DELETE /uploads/{id}`** (`app_upload_cancel`): `open` or `complete` → `canceled`, 204; `claimed` → 409 `upload_in_use`; already ended → 204. The sweep deletes the parts.

**Expiry** (decided: 1 h with no part, 24 h to resume; Alicerce N1): `expires_at` is `created_at + 1 h` at opening, and `received_at + 24 h` after each part. A `complete` session keeps the 24 h of its last part. A `claimed` session does not expire while its lease holds.

## D5. Using a staged file: claim, then settle or release

The target route accepts a text field **`upload_id`** (UUID) **in place of** the `file` part, plus a text field **`file_name`** (the original name, the same `OriginalName` rules the file part's name has today). Exactly one of `file` and `upload_id`; both or neither: 422 `invalid`, field `file`. The handler:

1. runs its checks that come **before the body** today (permission, targets, limit of 10, reversal, its idempotency replay);
2. calls `StagedUploads::claim(actor, upload_id, purpose)`;
3. passes `StagedFile.body` where it passes the request's file stream today, with `size_bytes` and `media_type` already known;
4. after its transaction **commits**, calls `settle(claim)`; on any failure before that, calls `release(claim)` (and its `Unsaved` guard deletes its own objects as today).

**`claim`** (Ferrolho I-6, Alicerce N4): one compare-and-set
`UPDATE upload.sessions SET state = 'claimed', lease_id = $new, leased_until = now() + interval '10 minutes' WHERE id = $1 AND company_id = $2 AND user_id = $3 AND purpose = $4 AND (state = 'complete' OR (state = 'claimed' AND leased_until < now()))`. When no row changes, a read gives the answer:
- unknown, another user's or company's: 404 `not_found` (field `upload_id`, "Envio não encontrado. Selecione o arquivo de novo.");
- another purpose: 422 `invalid` (field `upload_id`);
- `open`: 409 `upload_incomplete` ("O arquivo ainda não terminou de ser enviado.");
- `claimed` with a live lease: 409 `upload_in_use` ("Este arquivo já está sendo anexado. Aguarde um instante.");
- ended (`settled`, `expired`, `canceled`, `failed`): 410 `upload_expired`.

**The stream** reads the parts in order from the storage and checks, while reading, that the total size and the SHA-256 match the session. A mismatch ends the stream with 422 `upload_corrupt` ("O arquivo chegou incompleto. Selecione o arquivo de novo.") and marks the session `failed`; the module's guard deletes what it stored.

**`settle`**: `UPDATE … SET state = 'settled', settled_at = now(), ended_at = now(), lease_id = NULL WHERE id = $1 AND lease_id = $2`. **`release`**: back to `complete`, lease cleared, same `lease_id` condition. A settle that fails (database down after the module's commit) is logged and left: the lease runs out, the session goes back to `complete`, and it expires 24 h after its last part. A second use of it is harmless: `POST /documents` replays from its `Idempotency-Key`, and the contract attachments answer 200 with the existing attachment for the same bytes.

**Replay order.** A retry with the same `Idempotency-Key` after a settle is answered by the module's replay (step 1) without claiming, so it never meets the 410.

**Timeouts.** The target request with `upload_id` has a tiny body; the copy from the staged parts to the module's key happens inside the API, under the route's existing timeout (5 or 10 minutes). The proxy's read timeout does not apply to the response wait.

## D6. Concurrency and the part pool

- Each part is held in memory (at most 1 MiB) while its digest is checked and it is written. **Part pool** (Ferrolho N-2): at most **32 parts in flight across the server, 4 per user, 8 per company**; beyond any of them, 503 `busy` ("Muitos arquivos sendo enviados agora. Tente novamente em instantes.") without reading the body, before the rate limit, as item 11 of the middleware does. It is a third set of counts in `upload_limit.rs`, not the media slots.
- The browser sends **at most 2 parts at a time** per file and at most 2 files at a time (the page's existing rule for `POST /documents`).
- **Part timeout:** `PUT /uploads/{id}/parts/{n}` gets its own **50 s** (under the proxy's 60 s) in `timeout.rs`; the other three routes keep the default 30 s. The target route keeps its upload timeout.
- **Pool log line** (Ferrolho N-2, I-7): every 5 minutes, one `INFO` line "upload part pool" with the peak in flight, the number of `busy` answers, parts received, sessions opened, settled, expired and failed in the window. No path, id, name or digest. The pool sizes are re-rated at S4 from these lines.

## D7. The sweep job and cleanup

`app/src/jobs/upload_sessions.rs`, every 5 minutes, under the jobs' advisory lock, in batches of 200:
1. **Leases run out:** `claimed` with `leased_until < now()` → `complete`.
2. **Expiry:** `open` or `complete` with `expires_at < now()` → `expired`, `ended_at = now()`.
3. **Cleanup** (Alicerce N3): for each ended session with `cleaned_at IS NULL`, delete its part objects (one `delete` per part row, then the `parts_total` keys once more for orphans written before their row), then set `cleaned_at`. A storage error leaves `cleaned_at` empty for the next run.
4. **Forget:** sessions with `cleaned_at` older than 7 days are deleted (their parts cascade). Nothing in a session is business data; 7 days keep the opens budget and the log windows honest.

## D8. The frontend

- **`frontend/src/lib/api/chunked-upload.ts`** (shared file, the integration task): `uploadInParts(file, purpose, { companyId, onProgress, signal })` hashes the file (`crypto.subtle.digest`), opens (or resumes) the session, sends the missing parts (2 at a time, each retried 3 times with 1 s, 3 s and 9 s waits on a network error, a 5xx or `busy`), and returns the `upload_id`. Progress counts the parts already received, so a resume starts where it stopped.
- **`uploadWithProgress`** gains the choice: for a purpose that is enabled, a file larger than one part (1 MiB) goes through `uploadInParts` and then the target route with `upload_id` and `file_name`; a file of 1 MiB or less goes as one request, as today. The screens do not change their calls.
- **Resume (Q-4):** when an upload fails, the dialog keeps the row with the reason and "Selecionar o arquivo de novo" for 24 h of that page's life; selecting the same file resumes. Leaving the page is fine: the server remembers.
- **The message when an upload fails** (kept from the 14:00 decision, also for the single requests): a network failure or a proxy cut shows "O envio foi interrompido. Verifique a conexão e selecione o arquivo de novo para continuar de onde parou." (wording for the Designer).
- `/anexar` (ADR 0023) gets it with `finance_document` and `finance_contract_attachment` through the same helper.

## D9. Security and personal data

- **Isolation:** every session carries `company_id` and `user_id`; every route and `claim` filter by both, and a mismatch answers as unknown (404). Tests: another user's session in the same company, the same user's session from another company (`X-Company-Id` changed), a session of another purpose at claim.
- **No personal data in the session:** no file name, no content beyond the parts. The original name goes to the target route in `file_name`, as the file part's name does today.
- **Logs:** route template, status, sizes and durations; never the digest, the id in a path (the route template only), or any body.
- **Audit:** no `ActionPerformed` for opening, parts or cancel (file transport, like the bucket writes). The module's existing records (`finance.document.create`, `finance.contract_attachment.create`, …) cover the business action, unchanged. Each request is still recorded as `RequestHandled` by the audit layer.
- **Abuse bounds:** 60 opens per hour, 100 MB in flight per person, 1 h for a session with no part, 24 h after the last part, the part pool, and the coarse permission at opening.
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
    purpose TEXT NOT NULL CONSTRAINT sessions_purpose_known CHECK (purpose IN ('finance_document', 'finance_contract_attachment', 'finance_partner_contract_attachment')),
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
CREATE UNIQUE INDEX sessions_live_file_key ON upload.sessions (user_id, company_id, purpose, size_bytes, sha256)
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
| S0 | product-owner | this ADR | the spec's ACs aligned with D3–D8; `crates/shared_kernel/docs/file-storage.md` and `app/docs/middleware.md` gain the rules when S1 is built (by the dev agents, in their slice) |
| DBA | Database Architect | this ADR | review of D10 and the queries of D4, D5 and D7 |
| UX | ux-ui-designer | S0 | the texts of D4, D5 and D8; the dialog's resume row and the interrupted message |
| S1-K | backend-dev (Integration, kernel) | DBA | `backend/crates/shared_kernel/src/storage/**` (`StagedUploads`, `StagedFile`, `StagedClaim`, `UploadPurpose`, `InMemoryStagedUploads`), `crates/shared_kernel/docs/file-storage.md` |
| S1-A | backend-dev (Integration, app) | S1-K | `backend/app/**`: migrations (D10), `gateways/staged_uploads.rs`, `router/uploads.rs`, `jobs/upload_sessions.rs`, `upload_limit.rs` and `timeout.rs` with tests (D6), the purge steps (D9), `app/docs/middleware.md`, `app/docs/jobs.md`; `backend/openapi.json` |
| S1-F | backend-dev (`Owns: finance`) | S1-K (works against the fake); integrates with S1-A | `backend/crates/finance/**`: the `upload_id` + `file_name` fields on `POST /documents`, `POST /documents/{id}/replace`, `POST /contracts/{id}/attachments`, `POST /partner-contracts/{id}/attachments` (and the service contract route once ADR 0034 S1-F is integrated); claim, settle, release (D5); tests for each route on the staged path, the replay order and the 422 of D11 |
| S1-FE | frontend-dev (Integration) | UX; MSW from the fragment at once; S1-A for the real API | `frontend/src/lib/api/chunked-upload.ts`, `frontend/src/lib/api/upload.ts`, the finance upload dialogs and `/anexar` (D8) |
| DevOps | DevOps | S1-A deployed | confirm the proxy's 60 s read timeout is back to normal for every route but the held uploads; report the pool log lines after a week |
| S2 | backend-dev (`Owns: tasks`) + frontend-dev | S1 released | `tasks_observation_attachment` (purpose, its `CHECK` migration in `app`, the route's fields); review of the 100 MB in flight with the videos |
| S3 | backend-dev (`Owns: fiscal`) + frontend-dev | S1 released | `fiscal_invoice_import_file`, `fiscal_invoice` (decided Q-3: the third stage) |
| S4 | backend-dev (Integration) | S1–S3 in production a week | re-rate the part pool and the opens budget from the log lines (D6); payroll's uploads if Q-1 says so |

**S1-K first, then S1-A and S1-F in parallel** (S1-F against `InMemoryStagedUploads`), integrated as one merge, because `app`'s `openapi.json` snapshot and the router tests need both. S1-FE runs in parallel on MSW.

**Release:** the API with S1-A and S1-F first; the frontend after it (the frontend only uses the staged path when `POST /uploads` exists). The old single-request path stays for small files, integration keys and the assistant.

## Validation expectations

- **shared_kernel:** the purpose table (types, limits), the fake's claim/settle/release rules.
- **app:** each check of D4 in order (403 for keys and assistant tokens, the coarse check, resume returns 200 with the parts, the opens budget, the in-flight budget across companies, the advisory lock with two concurrent opens); parts (wrong size, wrong digest, repeated part same and other digest, part 1 type and size, the last part completes); claim's CAS (two concurrent claims: one wins, the other 409), lease expiry, settle and release with a stale `lease_id` change nothing; the stream's size and digest check; the sweep's four steps and orphan objects; the pool's 503 before the body; the 50 s timeout; isolation (D9); the purge steps; a Postgres test for `sessions_live_file_key` under two concurrent opens.
- **finance:** each route with `upload_id` (created, the replay with the same key after settle, both or neither of `file`/`upload_id`, 409/410 passed through, `upload_corrupt` leaves nothing stored), the release on a failed check after claim, the 422 of D11.
- **frontend:** the hash, the resume from the received parts, the retries and `busy`, the threshold of 1 MiB, the explicit company header, the interrupted message.
- **E2E:** a 7 MB PDF on a contract with the network throttled so that one request would pass 60 s; an interrupted upload resumed by selecting the same file.

## Consequences

- No upload request body is larger than 1 MiB; the proxy's read timeout stops mattering for uploads.
- One protocol for every module, with the module's rules untouched.
- A staged file is written twice (the parts, then the module's key) and read once; the parts live at most 24 h after the last one, then are deleted.
- Four routes, one table pair, one job and one gateway more in `app`.

## Alignment with the spec

The PO's rebuilt spec was not on `origin/agent/w198` when this ADR was written. Points the spec must carry, or tell me where it differs: the 1 MiB threshold (D8), 403 for integration keys and the assistant (D4), the purpose list per slice (D3), the texts of D4/D5/D8 as provisional, payroll outside S1–S3 (Q-1).

## Questions for the user

- **Q-1.** Payroll's uploads (the accountant's PDF up to 21 MB and the import file up to 6 MB) also failed on slow connections? Recommendation: include them in S4, after fiscal; until then they keep the single request with the 5-minute timeout.
- **Q-2.** Files of 1 MiB or less keep going in one request (one round trip fewer, and the XML of an NF-e is always under 1 MB). Recommendation: yes.
