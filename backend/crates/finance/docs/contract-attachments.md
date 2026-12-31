# Signed contract attached (via assinada)

The signed copy of a purchase or sale contract: a scan (PDF) or photo of the paper copy, attached to the contract. Only an attachment: the system never checks a signature and claims no legal value; printing a contract never replaces or marks it. The rules every module follows for its users' files (types, limits, the device's reduction of photos, sending, viewing, removal, export, purge, personal data) are in `crates/shared_kernel/docs/file-storage.md`; this file is how `finance` applies them. `finance` uses the kernel's `FileStorage` (feature `storage`), the same `Arc<dyn FileStorage>` that `app` hands `tasks` and `data_export`. Spec: `docs/product/features/contract-and-partner-improvements.md`, slice 6 (at the repository root); user decisions of 2026-10-30 in `docs/delivery/decisions.md`.

## Entities

### ContractAttachment

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new`; also names its object |
| company_id | `Uuid` | |
| contract_id | `Uuid` | the contract it belongs to, purchase or sale |
| kind | `ContractAttachmentKind` | from the file's bytes |
| content_type | `String` | from the file's bytes: `application/pdf`, `image/jpeg`, `image/png`, or `image/webp` |
| size_bytes | `i64` | of what was stored |
| sha256 | `String` | 64 lowercase hex digits, computed while storing |
| uploaded_by | `Uuid` | the user who sent it |
| uploaded_at | `DateTime<Utc>` | |
| removal | `Option<Removal>` | `removed_by` and `removed_at`, set together when removed |
| original_name | `Option<OriginalName>` | the sent file's name (ADR 0016 D14); `None` for older uploads and once removed |

- **Types and limits:** a PDF (`Document`) up to 20 MB, a photo (JPEG, PNG, WebP) up to 10 MB, read from the bytes with the kernel's media policy for this module: kinds `Photo` and `Document`. Videos are refused.
- **Limit per contract:** 10 attachments not removed, of either kind (`attachment_limit`).
- **Keys:** `finance/<company_id>/<attachment_id>`, and for a photo its preview at `finance/<company_id>/<attachment_id>.preview` (320 px on the long side, JPEG). A PDF has no preview, and the server never opens, parses, or renders it.
- **The file's name** is the system's (`file_name` below). Since ADR 0016 Decision 14 (user decision "2b", superseding D-1 for new uploads) the name the user's file had is kept as `original_name`: cleaned by the kernel's `OriginalName` rule (last path segment, NFC, controls and bidi characters removed, 1–255 characters), shown in the answers, the export CSV and the audit (marked personal), set to `null` when the attachment is removed, and never used in a key, a path, a header, or a log. Older attachments keep `null`; nothing is backfilled.

### Value objects

- `ContractAttachmentKind`: `Photo` or `Document`. Stored as `photo` / `document`.

### The file's name

`file_name` is computed on every response, not stored, so it follows the contract's number when the number changes:

- `contrato-<número>-<n>.<ext>`.
- `<número>`: the contract's `number` with every character outside `[A-Za-z0-9]` replaced by `-`, repeated `-` collapsed, and `-` trimmed at both ends (`004/2026` → `004-2026`, `CT 7781/B` → `CT-7781-B`); a contract without a number, or one whose number leaves nothing, uses the first 8 characters of its id.
- `<n>`: the attachment's position among all of the contract's attachments, removed ones included, by `uploaded_at, id`, from 1, so a file keeps its name when another is removed.
- `<ext>`: `pdf`, `jpg`, `png`, or `webp`, from `content_type`.

## Sending

`POST /contracts/{id}/attachments` (`multipart/form-data`, one part `file`), one file per request:

1. Before reading the body: the caller is the owner or has `contract:update` (otherwise 403); the contract exists in the company and isn't removed (otherwise 404); it has fewer than 10 attachments not removed (otherwise `attachment_limit`). A closed contract takes attachments (the paper often arrives after the closing).
2. The kind and type come from the first bytes (about 64 buffered); the size is counted while the body streams to the bucket, and reading stops at the kind's limit. A photo is read whole to make its preview; a PDF is never held in memory.
3. The object (and the preview) is stored, then the attachment is saved, with the contract locked, checking the limit again. If the save fails or the limit was reached meanwhile, the stored objects are deleted, as in `tasks` (see Sending in `crates/tasks/docs/attachments.md`, including a request dropped midway: stored but unsaved objects are deleted only after the repository answers that the attachment was not saved). The repository answers under the contract's lock, so it waits for a commit in flight; a save that answered an error is confirmed the same way, and when it can't tell (a lock timeout, a failed read) the objects are kept and a warning is logged.
4. **The same bytes twice:** if an attachment not removed of the same contract already has the stored file's `sha256`, the new objects are deleted and the answer is **200** with that attachment, not a new one. This makes "Reenviar" after a lost answer safe. Nothing is audited for it.

An upload cut midway stores nothing; the screen offers "Reenviar". A file sent in parts arrives as the text parts `upload_id` and `file_name` in place of `file` (`docs/staged-uploads.md`).

The route's limits, in `app`: a time limit of 10 minutes; a body of up to 21 MB (`DefaultBodyLimit`: a PDF's 20 MB plus the multipart's own bytes); a body slower than **36 KB/s** over windows of 30 s (20 MB in at most about 9.5 min) stops like a cut upload with 503 `timeout`, and waiting for the next part of the form is limited to 30 s, with the same 503; the uploads at once share the streamed uploads' counts of the observations (16 across the server, 2 per caller, 6 per company), with 503 `busy`. A body past 21 MB answers 422 `invalid` on `file`, "O arquivo passa de 20 MB.". The reverse proxy sets a client body timeout and a minimum body rate on this route, as on the photo route.

## Viewing

- `GET /contracts/{id}/attachments/{attachment_id}`: the file, for the owner or `contract:read`, with its stored `Content-Type`, `Content-Disposition` **`attachment`** for a PDF and `inline` for a photo, each with `filename="<file_name>"`, `Cache-Control: private, no-cache`, and `ETag: "<sha256>"` (`"<sha256>-preview"` for the preview): a stored file never changes, so an `If-None-Match` holding its tag answers **304** without a body, and a browser revalidates every time instead of keeping a copy for a day. The frontend fetches it as a blob (the session and `X-Company-Id`), never through a public or pre-signed link.
- `GET /contracts/{id}/attachments/{attachment_id}/preview`: a photo's preview, same permission and cache; 404 for a PDF.
- A removed attachment, one of another contract, or of another company answers 404; without a session, 401; without permission, 403. A removed contract's copies are still opened by who has `contract:read`, and each can still be removed (Removal below); none is sent until the contract comes back.

## Removal

`DELETE /contracts/{id}/attachments/{attachment_id}` (204):

- **Open contract:** the owner or a member with `contract:update` (user decision Q-D: whoever may change the contract removes; whoever sent it without `contract:update` does not).
- **Closed contract:** only the owner, in person (user, 2026-11-27, P-114; #120). Anyone else with `contract:update`, and the assistant even when it is an owner's, gets 403 `forbidden` ("Este contrato está encerrado. Só o dono pode remover a via assinada, pela tela do contrato.") and the file stays. Reopened, it is an open contract again. `closed_at` is read with the contract's row locked, in the transaction that removes, so a contract closed at that very moment counts as closed.
- **Removed contract:** the rule it had when it was removed, open or closed, so a request to erase a person's data doesn't wait for the contract to come back.

The attachment is marked removed, then its object and preview are deleted from the bucket (a missing object is fine; a failure is logged at `warn` with the attachment's id, the removal still succeeds, and the company purge clears what is left). No trash and no way back. A removed attachment answers 404 to another removal.

**Removing the contract** (contract `remove`) keeps every attachment and its file (#162; user, 2026-12-29, CON-26): they are hidden with the contract and come back with it (`restore` in `docs/contracts.md`). Who wants a file gone removes the file, before or after. A contract removed before that rule had its files deleted.

## The signed mark

- A contract is `signed` when it has at least one attachment not removed. The screens show "Assinado" or "Sem via assinada".
- `GET /contracts` takes `signed=true|false`, combined with its other filters.
- **The home screen's count of contracts without a signed copy** is the same list: `GET /contracts?signed=false&per_page=1`, read from `meta.total`. No route of its own: the list already applies `contract:read` (a member without it gets 403, and the screen shows no count) and the active company, and counts only contracts not removed, open and closed. A count of the open ones only adds `status=open`.

## Routes

- `POST /contracts/{id}/attachments`: 201 with the attachment, or 200 with the existing one (the same bytes, see Sending).
- `GET /contracts/{id}/attachments/{attachment_id}` and `GET /contracts/{id}/attachments/{attachment_id}/preview`: the bytes (see Viewing).
- `DELETE /contracts/{id}/attachments/{attachment_id}`: 204.
- An attachment answers `{ id, kind, content_type, size_bytes, file_name, original_name, uploaded_by: { user_id, name }, uploaded_at, removed_by: { user_id, name } | null, removed_at }`; `kind` is `photo` or `document`; `name` comes from `MemberDirectory.names`, `null` for a user it no longer finds.
- A contract (get, and the answers of register, update, and close) carries `signed` and `attachments`: every attachment, removed ones included, in the order they were sent, so the screen shows "Via removida por {nome} em {dd/mm/aaaa}.". The list's items carry `signed` only.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `invalid` on `file` | 422 | Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP). | the bytes are neither a PDF nor a photo (a video included) |
| `invalid` on `file` | 422 | O arquivo passa de 20 MB. · A foto passa de 10 MB. · O arquivo está vazio. · Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP. | the kernel's size, empty, and decode checks |
| `attachment_limit` | 422 | Este contrato já tem 10 arquivos. Remova um antes de enviar outro. | sending to a contract with 10 attachments not removed |

An unknown part, before or after `file`, or a body that isn't multipart, answers 400 `bad_request`, and nothing is stored.

## Export and purge

- **Export:** `export_company` hands every attachment not removed, a removed contract's too, as a stored entry, from the same reading as the CSVs, so a removal during the build leaves no other file out, at `financeiro/contratos-assinados/compra/<file_name>` or `.../venda/<file_name>` (the contract's kind: purchase and sale numbers are separate books and may repeat; `-<the contract's full id>` is added to both if two contracts' names collide, case aside, as `CT/7` and `CT 7`), plus `financeiro/anexos_dos_contratos.csv`: attachment id, contract id, the contract's kind and number, the file's path in the .zip (empty for a removed one), kind, type, size, SHA-256, who sent it and when, who removed it and when, and the original name. An object missing from the bucket fails the build as `source:financeiro/missing_file`.
- **Purge:** see `CompanyPurged` in `docs/integration.md`: the folder `finance/<company_id>/` goes first, then the rows.

## Audit

`finance.contract_attachment.create` and `finance.contract_attachment.remove`; a contract's removal writes none of them (before #162 it added one `.remove` per attachment). Each holds the attachment's `id`, `contract_id`, its system name `file_name` (`contrato-<número>-<n>.<ext>`, AC-41; the `<n>` is the one at the time of sending, worked out before the insert, so two sends to the same contract at the same moment may record an `<n>` that differs from the name served afterwards; the name in the answers and the `GET` is always worked out again from the stored order and is stable), `kind`, `content_type`, `size_bytes`, `sha256`, `original_name` (marked personal), and who: never the content or the key; the subject is the contract's counterparty, as in the contract's own records.

## Personal data

A signed contract carries names, CPF or CNPJ, addresses, and signatures. It can't be anonymized: its own removal and the company purge are how it leaves. The copy of a removed contract leaves the same way, without bringing it back. The kernel's rules apply (see Personal data in `crates/shared_kernel/docs/file-storage.md`).

## Tables

| Table | Description |
|---|---|
| `finance.contract_attachments` | attachments; foreign key `contract_id` → `finance.contracts`; index on `contract_id`; a unique index on `(contract_id, sha256)` where `removed_at IS NULL`; `removed_by` and `removed_at` set together (`CHECK`); `original_name` nullable, 1–255 characters, `NULL` once removed (`CHECK`, migration `20261105130000_add_documents`); `CHECK` on `kind` and `content_type` (`photo` with the three image types, `document` with `application/pdf`); `CHECK` on `sha256` (64 lowercase hex digits) and `size_bytes > 0`. Additive migration |
