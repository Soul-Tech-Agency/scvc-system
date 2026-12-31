# Chunked and resumable upload (envio de arquivos em partes)

**Status:** S1 ready (Q-1 to Q-4 decided 2026-11-18 ~16:50; session expiry and the per-person limit decided 2026-11-19 ~00:57; the rebuild's R-1 to R-3 decided 2026-11-26; R-4, the service contract's signed copies in S1, decided 2026-11-26 afternoon; that route waits for ADR 0034 S1-F, AC-1b) · S2's server built (2026-12-31), its screens next · S3 ready after S1 · S4 ready (after S1 to S3) · **Backlog:** #81 · **Modules:** `app` (the upload sessions, their routes, limits and cleanup), `shared_kernel` (file storage: the parts and the assembled file), every module with an upload route (`finance`, `payroll`, `tasks`, `fiscal`), frontend (`src/lib/` upload helper, `FileInput`), `party` (the `MemberRemoved` event of ADR 0030, for AC-19) · **Company kinds:** those of the module that keeps the file · **Architecture:** ADR 0029 (rebuilt, proposed 2026-11-26; this spec aligned with its "Alignment with the spec")

Rebuilt on 2026-11-26 from the user's decisions in [decisions.md](../../delivery/decisions.md) (2026-11-18 ~14:00, ~16:50; 2026-11-19 ~00:57; 2026-11-26 "pode colocar na fila"): the first version (Bússola, `build/po-chunked-upload` @ 3c391470) was never pushed and is lost. Rules reused, not repeated: [file-storage](file-storage.md) and [kernel, File storage](../../../backend/crates/shared_kernel/docs/file-storage.md) (types by the bytes, limits, SHA-256, original name, nothing half stored, viewing, export, purge), [app, Middleware](../../../backend/app/docs/middleware.md#layers) (time limits, uploads at once), [finance, Signed contract attached](../../../backend/crates/finance/docs/contract-attachments.md), [finance, Documents](../../../backend/crates/finance/docs/documents.md), [document-attachments](document-attachments.md), [assistant-document-upload](assistant-document-upload.md) (the attach page, ADR 0023), [invoice-import](invoice-import.md).

## Problem

- In production, a 7 MB signed contract PDF failed to upload (2026-11-18): the request didn't reach the API's log and the browser showed a CORS error. Most likely cause: the proxy in front of the API (Traefik on EasyPanel) cuts a request whose body takes more than 60 s to arrive (`readTimeout`). On a farm's 4G, 7 MB at 1 Mbps takes about a minute; the contract's 20 MB limit takes three.
- Today every file goes in one request (`POST /contracts/{id}/attachments`, `POST /documents`, `POST /observations/{id}/attachments`...). The API waits up to 10 minutes, but any hop in between with a shorter limit (proxy, Cloudflare, a phone's network change) breaks it, and the member starts over from zero.
- Interim, outside this spec: the user raised Traefik's timeout with the deploy of 2026-11-18. That only moves the limit; a slow or unstable connection still loses the whole file.

Options shown to the user (2026-11-18 ~14:00): **sending in parts (chosen)**; a pre-signed direct upload to the storage (rejected: the storage is behind the same proxy, and the bucket's rule is no pre-signed links); a clearer message on the screen only (kept, as part of this work).

## Who

| Who | Needs |
|---|---|
| Office clerk, owner | attach a signed contract, an invoice, a receipt from the office's or the farm's slow connection, without it failing at the end |
| Employee in the field | send photos and videos of an observation over a weak 4G (S2) |
| Member using the assistant's attach page | the same, on the page the assistant's link opens (ADR 0023) |
| Platform operator | no request long enough to be cut by a proxy; incomplete files never kept |

## Decisions (user)

| # | Decision | When |
|---|---|---|
| — | Uploads go in parts, each part a short request, so no proxy timeout or slow connection breaks them | 2026-11-18 ~14:00 ("sim!") |
| Q-1 | An interrupted upload can be **resumed for 24 hours** | 2026-11-18 ~16:50 |
| Q-2 | **Limits unchanged**: each consumer's types, sizes and files per record stay as they are (PDF 20 MB, photo 10 MB, video 60 MB, NF-e XML 1 MB, archive 50 MB, 10 per contract, account or settlement, 10 photos and 3 videos per observation) | 2026-11-18 ~16:50 |
| Q-3 | The **fiscal files** (`POST /invoices`, the invoice import's files) move to parts **in a third stage** (S3) | 2026-11-18 ~16:50 |
| Q-4 | The member **resumes by selecting the same file again** (the browser can't reopen a file by itself after the page is closed) | 2026-11-18 ~16:50 |
| — | An upload **opened with no part received expires in 1 hour** | 2026-11-19 ~00:57 |
| — | At most **100 MB in flight per person** (the sizes of their unfinished uploads, across companies); **to be reviewed with S2 (videos)** | 2026-11-19 ~00:57 |
| R-1 | The 24 hours count **from the upload's opening**, and the screen shows the deadline ("continue até 27/11 às 14:30") | 2026-11-26 |
| R-2 | The A1 certificate and payroll's spreadsheet import **stay single requests** (small files, rare use) | 2026-11-26 |
| R-3 | A route's single-request upload is **removed after 30 days with no single-request use** (S4) | 2026-11-26 |
| R-4 | **A service contract's signed copies (`POST /service-contracts/{id}/attachments`, #84) go in parts in S1**, once ADR 0034's S1-F (the route and its table) is integrated; ADR 0029 D3 already lists the purpose. Rejected: leaving that route out of S1 (to a later slice), which would keep the third contract-attachment route as a single request beside the two others | 2026-11-26 afternoon |
| — | Related, not this spec: an oversize body on `POST /documents` answers 422 "O arquivo passa de 20 MB." instead of 400 (F-4), and the upload CORS proof go into the next production head | 2026-11-19 ~00:57 |

## Slices

| Slice | Delivers | Status |
|---|---|---|
| S1 | Documents in parts: a contract's signed copy (`POST /contracts/{id}/attachments`), a partner contract's notes (`POST /partner-contracts/{id}/attachments`), a service contract's signed copy (`POST /service-contracts/{id}/attachments`, R-4; once ADR 0034 S1-F is integrated, AC-1b), finance documents (`POST /documents`, `POST /documents/{id}/replace`), payroll's accountant PDF (`POST /payroll/runs/{id}/documents`), and the assistant's attach page, which uses the same screens' sending. AC-1 to AC-20 | ready |
| S2 | Photos and videos of an observation (`POST /observations/{id}/attachments`) in parts (AC-21, AC-22); the 100 MB per person is reviewed here | the server is built (2026-12-31), the screens are next; the 100 MB stay as they are until the user answers (AC-22) |
| S3 | Fiscal files in parts (Q-3): a received note's XML or PDF (`POST /invoices`) and the invoice import's files (`POST /invoice-imports/{id}/files`) (AC-23) | ready after S1 |
| S4 | The single-request sending of each route above is removed after 30 days with no single-request use on it (R-3, AC-24) | ready after S1 to S3 |

## User stories

- **US-1** As a clerk on a slow connection, I want a 20 MB contract PDF to arrive even if it takes several minutes, so that I don't depend on the proxy's limit.
- **US-2** As a clerk whose connection dropped in the middle, I want to choose the same file again and continue from where it stopped, so that I don't send it all over again.
- **US-3** As a member, I want to see how much of the file has gone and what to do when it stops, so that I know whether it was attached.
- **US-4** As the operator, I want unfinished uploads to be cleaned up by themselves, so that the storage keeps no half files.

## Acceptance criteria

Example: contract "Contrato de venda 004/2026 · Agro Comércio"; file `contrato-004-assinado.pdf`, 7 MB, on the clerk's notebook on a 1 Mbps connection.

### S1 — Sending in parts

- **AC-1** Given the example, when the clerk picks the file and taps "Enviar", then the file goes in parts, each in its own short request, and no request takes long enough to be cut by a proxy's 60 s limit on a 1 Mbps connection [parts of 1 MiB, ADR 0029 D1]; at the end the contract shows the signed copy exactly as a single-request upload would ([finance, Signed contract attached](../../../backend/crates/finance/docs/contract-attachments.md)).
- **AC-1a** Once a route's sending in parts is released, **every file sent to it from the screens goes in parts, whatever its size**: a file of 1 MiB or less is one part, and the NF-e XML of a finance document (`POST /documents`, `POST /documents/{id}/replace`) is one part too. There is no size below which a screen still sends a single request. The NF-e XML's preview (`POST /documents/xml-preview`, which stores nothing) stays a single request in every slice (ADR 0029 D3, D8).
- **AC-1b** (R-4) Given a `GrainMerchant` company and the service contract "Contrato de prestação de serviço 003/2026 · Prado Cereais", when the clerk with `service_contract:update` sends its signed copy (`POST /service-contracts/{id}/attachments`), then it goes in parts as AC-1 to AC-19, and everything after completion is the service contract's attach, unchanged ([finance, service contracts, Number and signed copy](../../../backend/crates/finance/docs/service-contracts.md#number-and-signed-copy): the types, sizes and 10 copies of contract attachments, `service_contract:update` to send, `GrainMerchant` only, so a farm gets 404 when opening the upload as on the route). **Dependency:** this route is released in parts only after ADR 0034's S1-F (the route and `finance.service_contract_attachments`) is integrated; the rest of S1 doesn't wait for it, and until then the route doesn't exist (ADR 0029 D3 already names the purpose).
- **AC-2** Before any part is sent, the API checks who may send (the route's permission, the record exists in the active company, its own state rules, e.g. a reversed settlement or the 10-file limit) and the declared size against the consumer's limit (Q-2): a file above it is refused at once with the consumer's message ("O arquivo passa de 20 MB."), and nothing is sent. The frontend checks the size before that, as today.
- **AC-3** The type is read from the file's first bytes, as today ([Types and limits](../../../backend/crates/shared_kernel/docs/file-storage.md#types-and-limits)): a file whose first part isn't an accepted type is refused with the consumer's message ("Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP).") and nothing more is accepted for it. **Part 1 is sent alone first**: the screen waits for its answer before sending any other part, and the API refuses (and stores nothing of) any other part until part 1 has passed this check, so no byte of a refused file is stored beyond part 1 (ADR 0029 D4).
- **AC-4** The parts received can never add up to more than the declared size, nor the declared size exceed the limit; a part beyond it is refused and nothing of it is stored (ADR 0029 D4: the upload stays as it was and can go on with the right parts).
- **AC-5** The file becomes the record's attachment **only after its last part has arrived, when the screen makes one more call: the record's usual upload route (e.g. `POST /contracts/{id}/attachments`) naming the finished upload and the original file name instead of carrying the file** (ADR 0029 D1, D5), and the whole file checks. The member sees no extra step. The check: the stored file is byte-identical to the one chosen (SHA-256 of the whole file, computed as today), its size is the declared one; otherwise nothing is attached, the parts are discarded, and the screen says "Não foi possível conferir o arquivo. Envie de novo.". Until then nothing of it is visible in the record, its counts ("Assinado", "Sem comprovante") or the export.
- **AC-6** At completion the API checks the permission and the record's state again: if the member lost the permission, the record was removed, or the limit was reached meanwhile (another member's upload), nothing is attached and the screen shows the route's usual message.
- **AC-7** Everything after completion is the consumer's attach, unchanged: the duplicate warning and its choices, "Divergência de valor", the standardized name with the original name kept (ADR 0016 Decision 14), the audit record (who, when, type, size, SHA-256; never the content), retention, export, purge.

### Progress, interruption and resume

- **AC-8** While sending, the screen shows the file's progress (percent and "3,5 de 7,0 MB") and lets the member cancel ("Cancelar envio"); canceling discards what was sent and attaches nothing [wording: proposal; final by the designer].
- **AC-9** Given the connection drops at 60 %, then the screen retries the failed part by itself [3 times, after 1 s, 3 s and 9 s: ADR 0029 D8]; if it still fails, it shows "Envio interrompido em 60 %. Tente de novo ou, se fechar a página, escolha o mesmo arquivo em até 24 horas para continuar de onde parou." with "Tentar de novo", and keeps the parts already received. While an upload is unfinished, the screen shows until when it can be resumed: "Você pode continuar este envio até 27/11 às 14:30." (R-1) [wording: proposal].
- **AC-10** Given the clerk closes the page (or the computer restarts) at 60 %, when within 24 hours they open the same contract and choose the same file again (Q-4), then the screen recognizes it as the same file, says "Continuando o envio de contrato-004-assinado.pdf de onde parou (60 %).", and sends only the parts that are missing.
- **AC-11** "The same file" means the same bytes: same size and same content [how it is recognized without sending it again: the Architect's]. A file with the same name but other content, or another file, starts a new upload from zero; the old unfinished one is discarded at its expiry and never mixed with the new one.
- **AC-12** Resuming is only for the same member, in the same company, on the same record and route; nobody else can see, continue or complete it.
- **AC-13** Given the resume window has passed, then choosing the same file starts from zero, with no error.

### Expiry and limits

- **AC-14** An unfinished upload can be resumed for **24 hours** (Q-1), **counted from its opening** (R-1); after that its parts are deleted from the storage and it can't be completed.
- **AC-15** An upload opened that received **no part in 1 hour** expires and is cleaned up the same way.
- **AC-16** Given a person whose unfinished uploads already add up to **100 MB** (declared sizes, in every company they belong to), when they try to open another that passes 100 MB, then it is refused before any part with "Você já tem 100 MB de arquivos sendo enviados. Termine ou cancele um envio e tente de novo." [wording: proposal]; completing or canceling frees the room at once (canceling since 2026-12-31, ADR 0029 Delta 3); the expiry frees it within a few minutes, when the parts are deleted (at most ~7 min, ADR 0029 Delta 2). Reviewed with S2 (videos).
- **AC-16a** (2026-12-31) Given a person refused by AC-16 because of uploads left behind (the phone closed, no signal), then the screen can list that person's own unfinished uploads in this company (`GET /uploads`: type, size, what arrived, when the last part arrived) and cancel them; when some of the 100 MB is in another company of theirs, the answer says so without naming it. Nobody sees another person's uploads.
- **AC-17** The existing limits on uploads at once (per person, per company, and per server, 503 `busy`) keep protecting the server; a part refused as busy is retried by the screen and doesn't lose the upload [parts count in a pool of their own, and the final call to the record's route still takes its upload slot: ADR 0029 D6].
- **AC-18** Cleanup removes every expired or canceled upload's parts from the storage; no part stays in the bucket beyond the expiry plus the cleanup's interval.

### Company and person lifecycle

- **AC-19** An unfinished upload is never in the company's export; on `CompanyPurged` the company's unfinished uploads and their parts are deleted with its files; when a member is removed from the company, their unfinished uploads in it can no longer be used at once and are canceled when `app` receives `MemberRemoved` (ADR 0030 D8, ADR 0029 D9); their parts are then deleted by the cleanup. **Interim:** if this S1 ships before ADR 0030's `MemberRemoved` (its S1-K and S1-P), a removed member's unfinished uploads are unusable at once but their parts stay in the storage until the upload expires (at most 24 hours from its opening, 1 hour with no part), counting only against that member's 100 MB; the cancel on `MemberRemoved` is added in the first change after that event exists (ADR 0029 S1-M).
- **AC-20** The assistant (MCP) can't open, send parts to, or complete an upload: files never pass through the chat (assistant-document-upload Q-1); the attach page a link opens is a screen behind the member's login and uses AC-1 to AC-18 as any screen.

### S2 — Photos and videos

- **AC-21** Given an employee on a weak 4G attaching a 45 MB video and 3 photos to an observation, then each file goes in parts as AC-1 to AC-19, each file on its own (one failed file doesn't stop the others, as today), photos still reduced on the device before sending ([On the device](../../../backend/crates/shared_kernel/docs/file-storage.md#on-the-device)).
- **AC-22** The 100 MB in flight per person is reviewed with the user before S2 ships (3 videos of 60 MB are 180 MB).

### S3 — Fiscal files

- **AC-23** Given a received note's XML or PDF, or an invoice import batch's file (an XML, a PDF or a .zip up to 50 MB), then it goes in parts as AC-1 to AC-19, and everything after completion is the fiscal route's processing, unchanged (parser, checks, duplicates, messages).

### S4 — Retiring the single request

- **AC-24** Once every screen of a route sends in parts and the logs show **no single-request upload on it for 30 days** (R-3), that route's single-request sending is removed; until then both work. Since the screens send every file of a released route in parts (AC-1a), that count measures only old clients (a page loaded before the release, or a tool outside the frontend). The NF-e XML's preview is not touched.

## Out of scope

- Raising any limit (Q-2): sizes, types, files per record.
- Pre-signed links or sending straight to the storage.
- Sending while offline, or resuming without choosing the file again (Q-4).
- The A1 certificate (`POST /fiscal-profile/certificate`, a few KB) and payroll's spreadsheet import (`POST /payroll/imports`, up to 6 MB): not in a slice; they stay single requests (R-2).
- Integration keys and the scale app: their uploads are not files (`POST /tickets` is JSON).
- Moving `fiscal`'s files from the database to the bucket.
- The NF-e XML's preview (`POST /documents/xml-preview`): a single request in every slice (AC-1a).
- S3 multipart uploads: the parts are ordinary objects of the bucket (ADR 0029 D1).

## Open questions

None. The rebuild's three questions were answered on 2026-11-26 as recommended (R-1 to R-3 in Decisions); the service contract's signed copies were placed in S1 on 2026-11-26 afternoon (R-4).

## Notes for the team

- Additive: no table of a module changes; the upload sessions are new, in `app`'s schema `upload` (ADR 0029 D2, D10). The bucket keeps today's objects and keys.
- The flow, for the designer and the devs: open the upload (the route's checks of AC-2), send part 1 alone, send the other parts, then one call to the record's usual route with the finished upload (AC-5). ADR 0029 also defines limits the spec left to it: 200 uploads opened per hour per person (60 until 2026-12-31), and a pool of parts in flight (D4, D6).
- The parts live in the private bucket under a prefix of their own per company, never public, and follow the kernel's key rules (nothing a user typed in a key).
- The original file name is kept only as today (ADR 0016 Decision 14), through `OriginalName`, never in a part's key or a log.
- Next owners: Software Architect (ADR 0029: the session, part size, how the same file is recognized, the expiry and cleanup, how parts count in the uploads at once, the routes and the OpenAPI), Product Designer (progress, cancel, interrupted, resume, the 100 MB message), `backend-dev`/`backend-qa`, `frontend-dev`/`frontend-qa`, `security-qa` (isolation of sessions per member and company, the size checks, cleanup).
