# File storage (feature `storage`)

The platform's private S3-compatible bucket, shared by every module that keeps files: `data_export`'s .zip and `tasks`' photos and videos (later `finance`'s signed contracts (#68), #30's laudos, and #36's photos). The gateway lives here; `app` builds one implementation and hands the same `Arc<dyn FileStorage>` to each module that needs it. The rules below hold for every module's users' files; each module's docs say how it applies them (`crates/tasks/docs/attachments.md`). Spec: `docs/product/features/file-storage.md` (at the repository root).

## Gateway

```rust
pub type ByteStream = BoxStream<'static, Result<Bytes, UseCaseError>>;

pub struct StoredFile {
    pub size_bytes: Option<u64>,
    pub body: ByteStream,
}

#[async_trait]
pub trait FileStorage: Send + Sync {
    async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError>;
    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError>;
    async fn delete(&self, key: &str) -> Result<(), UseCaseError>;
    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError>;
}
```

- `put` stores the object only when the body ends cleanly; an error item in the body aborts the upload and is returned. `get` answers `None` for a missing object. `delete` of a missing object succeeds.
- Every adapter calls `check_key(key)` before touching the storage (S3 before signing): a key is `/`-separated segments of `[A-Za-z0-9._-]`, never empty, `.` or `..`; anything else is refused with no request. `delete_prefix` on S3 stops with a gateway error when a round lists the same first object as the previous one (the provider is not deleting).
- `delete_prefix` deletes every object whose key starts with `prefix` and answers how many; none is fine. The prefix is always a company's whole folder of one module (`tasks/<company_id>/`); anything else is refused with `RepositoryError::Unexpected` before any request (`check_company_folder`, which every implementation calls), so no call can empty the bucket. `S3FileStorage` lists the first 1,000 keys again after each batch it deletes, until none is left.
- A failure is `UseCaseError::Gateway` with service `file_storage`.
- The feature also has `InMemoryFileStorage`, a fake for the modules' tests, which keeps the objects and the calls.

## Files sent in parts (ADR 0029)

The browser sends a file in parts of 1 MiB to a staging area, then calls the record's usual upload route with `upload_id` and `file_name` in place of the `file` part. The kernel holds the gateway; `app` implements it over its schema `upload` (slice S1-A) with the four `/uploads` routes, and each module that serves a purpose implements the checks and the claim.

```rust
#[async_trait]
pub trait StagedUploads: Send + Sync {
    async fn claim(&self, actor: &Actor, id: Uuid, purpose: UploadPurpose, target: &UploadTargetKey) -> Result<StagedFile, UseCaseError>;
    async fn settle(&self, claim: &StagedClaim) -> Result<(), UseCaseError>;
    async fn release(&self, claim: &StagedClaim) -> Result<(), UseCaseError>;
}

#[async_trait]
pub trait UploadPrecheck: Send + Sync {
    async fn check(&self, actor: &Actor, target: &serde_json::Value, size_bytes: u64) -> Result<UploadTargetKey, UseCaseError>;
}
```

- `UploadPurpose` names one target route each, with the types it takes (`media_types()`), its largest size (`max_bytes()`), and its text for another type (`refused_message()`), all from `media.rs`. `check_declared_size(size)` answers on `size_bytes` before the type is known; `check_first_bytes(bytes, size)` reads the type from the first part and holds the declared size to that type's limit, on `file`. A purpose is added only with its slice (S3: `fiscal`), and `app` widens `sessions_purpose_known` with it.

| Purpose | Route | Types (limit) |
|---|---|---|
| `finance_document` | `POST /documents` | JPEG, PNG (10 MB), PDF (20 MB), XML (1 MB) |
| `finance_document_replace` | `POST /documents/{id}/replace` | as above |
| `finance_contract_attachment` | `POST /contracts/{id}/attachments` | JPEG, PNG, WebP (10 MB), PDF (20 MB) |
| `finance_partner_contract_attachment` | `POST /partner-contracts/{id}/attachments` | as the contract's |
| `finance_service_contract_attachment` | `POST /service-contracts/{id}/attachments` | as the contract's |
| `payroll_run_document` | `POST /payroll/runs/{id}/documents` | PDF (20 MB) |
| `tasks_task_file` | `POST /tasks/{id}/files` | JPEG, PNG, WebP (10 MB), PDF (20 MB), ZIP (20 MB): only a DOCX or an XLSX, told when it is attached |

- `UploadPrecheck` is read-only and answers the codes and texts of the route's own checks before the body. It returns the `UploadTargetKey`: the SHA-256 of the target's canonical form, which the route computes the same way, so a staged file is bound to one record.
- The route claims after its own checks before the body, reads `StagedFile.body` as it reads the request's file, calls `settle` after its commit, and `release` when nothing was saved. `settle` and `release` with a lease no longer held change nothing.
- `claim` refuses, with `StagedRefusal`'s texts in every implementation: 404 `not_found` on `upload_id` (unknown, another member's or another company's), 422 `invalid` on `upload_id` (another purpose or record), 409 `upload_incomplete`, 409 `upload_in_use` (a live lease, 15 minutes), 410 `upload_expired` (settled, expired, canceled or failed). The body ends with 422 `upload_corrupt` when its size or SHA-256 isn't the declared one, and the upload is failed.
- Only a user session owns an upload: `upload_member(actor)` answers its user and refuses an integration key, `System` and the assistant with 403 (`claim` uses it too).
- The digest, the target's key and the upload's id never go to a log: the `Debug` of `StagedFile` and `UploadTargetKey` hides them.
- `InMemoryStagedUploads` is the fake for the modules' tests: `stage(actor, StagedContent)` puts a complete file, `set_state`, `run_out_lease`, `corrupt`, `fail_settles` and `fail_releases` set the cases up, and `state(id)` reads the result.

## Word and Excel

`office_turn()` waits for one of the 2 checks the process runs at once: take it before reading the file. `office_type(&turn, bytes)` (feature `office`) then answers `Docx`, `Xlsx`, or `None` for anything else, a file with macros included. It reads the archive's directory and `[Content_Types].xml` only (ADR 0054 D5): at most 2,000 entries, a 1 MB directory and 1 MB of that part once open; no ZIP64, no encryption, no repeated name, no data around the archive. It proves the type, not that the file is harmless, so these files are only downloaded.

## Keys

- A company's file: `<module>/<company_id>/<file_id>`, and a file made from it (a photo's preview) the same key with a suffix (`.preview`). Ids are lowercase hyphenated UUIDs. Nothing a user typed, no name, and no date goes in a key.
- `data_export`'s files keep their keys, `company-exports/<export_id>.zip`.
- A `put` dropped midway (its request cut by the client or a time limit) aborts its upload in the background: `S3FileStorage` sends `AbortMultipartUpload`, the folder storage removes its `.partial` file.
- The bucket must have a lifecycle rule that aborts incomplete multipart uploads after 1 day (AWS S3: `AbortIncompleteMultipartUpload` with `DaysAfterInitiation: 1`; R2 and B2 have the same rule in their bucket settings): an upload cut by a crash or a restart, or whose abort failed, leaves its parts in the bucket (billed, invisible as an object) until the rule removes them.

## Implementations

Built by `app` (`app/src/gateways/`) from the `S3_*` variables (see Environment variables in `app/CLAUDE.md`):

| Implementation | Where | What it does |
|---|---|---|
| `S3FileStorage` | production, and development with every `S3_*` set | `rusty-s3` with path-style URLs (`<endpoint>/<bucket>/<key>`) signed for one hour, over `reqwest` without redirects. `put` is a multipart upload in 8 MiB parts (up to 10,000 parts, 80 GB), completed only after the whole body arrives and aborted on any failure; a completion answered with an `<Error>` body is a failure. `delete_prefix` lists the prefix (`ListObjectsV2`) and deletes in batches of up to 1,000 (`DeleteObjects`). Timeouts: 10 s to connect, 60 s between reads, 30 s per control request, 5 min per part; a download has no total limit |
| the folder storage | development with no `S3_*` set | the gitignored folder `backend/.local-storage/`; a warning is logged |

- Server-side encryption: with `S3_SERVER_SIDE_ENCRYPTION` on, the upload asks for `x-amz-server-side-encryption: AES256` (signed). It is off by default, because not every S3-compatible provider takes the header (some, like R2, encrypt every object at rest on their own). Turn it on only for a provider whose documentation says it supports SSE-S3 (`AES256`).
- Plain AWS S3 answers 403, not 404, for a missing key when the access key lacks `s3:ListBucket` on the bucket. Grant it (with `s3:GetObject`, `s3:PutObject`, `s3:DeleteObject`, and `s3:AbortMultipartUpload`); `delete_prefix` needs it anyway. R2 and B2 answer 404 either way.
- A signed URL is never logged nor kept in an error (`reqwest::Error::without_url()`); failures are logged at `warn` with the operation and the status only. The settings' `Debug` hides the access key and the secret.

## Users' files

### Types and limits

| Kind | Accepted, by the file's first bytes | Limit |
|---|---|---|
| Photo | JPEG (`image/jpeg`), PNG (`image/png`), WebP (`image/webp`) | 10 MB |
| Video | MP4 (`video/mp4`), MOV (`video/quicktime`), WebM (`video/webm`) | 60 MB, about 30 seconds of 1080p from a phone |
| Document | PDF (`application/pdf`) | 20 MB (`DOCUMENT_LIMIT`) |
| Document | XML (`application/xml`): an optional UTF-8 BOM and whitespace, then `<?xml`, `<nfeProc` or `<NFe` followed by a space, `>` or `/` | 1 MB (`XML_LIMIT`, equal to `nfe::MAX_XML_BYTES`) |
| Archive | ZIP (`application/zip`, `PK\x03\x04` at offset 0) | 50 MB (`ARCHIVE_LIMIT`) |

- The type is read from the bytes (`MediaType::sniff(first_bytes)`; the consumer buffers about 64 leading bytes of the body before calling it, since the `ftyp` and EBML headers can be longer than the first chunk, in this feature, with `mime()`, `kind()` (`MediaKind::Photo`, `Video`, `Document`, or `Archive`), `limit_bytes()`, and `check_size(size_bytes)`); the file's name and the browser's type are ignored. MP4 is accepted only with a video brand in its `ftyp` box (`isom`, `iso2`-`iso6`, `mp41`, `mp42`, `avc1`, `M4V `, `MSNV`, `dash`, `mmp4`), so a HEIC or AVIF photo (`ftyp heic`, `mif1`, `avif`) is refused; WebM is an EBML file whose header names `webm` (Matroska is refused). A PDF is a file starting with `%PDF-` at offset 0; the PDF spec's leniency (the marker anywhere in the first 1,024 bytes) is not taken, so a file with anything before it (a BOM, whitespace, an HTML page) is refused. The limits are binary: 10 MB is 10 × 1,024 × 1,024 bytes, 60 MB is 60 × 1,024 × 1,024, 20 MB is 20 × 1,024 × 1,024; each is one constant in `media.rs` (`DOCUMENT_LIMIT` is exported for the routes' body limits), never an environment variable, so the frontend's pre-check, the route's body limit, and the message can't drift. Each module sets how many files a record takes (`tasks`: 10 photos and 3 videos per observation).
- Each consumer says which kinds it takes. `MediaType::sniff` takes photos and videos (what `tasks` takes; it refuses a PDF with its usual message). Any other consumer declares a module constant `MediaPolicy { kinds, refused_message, max_bytes }` and calls `MediaType::sniff_for(first_bytes, &POLICY)`, which refuses a type of another kind with the policy's `refused_message`, and checks sizes with `POLICY.limit_bytes(media)` and `POLICY.check_size(media, size_bytes)`. `max_bytes: Some(n)` lowers the kind's limit for that consumer (the message names the lower number, "O arquivo passa de 5,5 MB."); a value above the kind's limit is ignored, so a consumer can never raise it. The lower limit holds only through the policy's `limit_bytes` and `check_size`: `MediaType::limit_bytes` and `MediaType::check_size` know only the kind's limit, so a consumer with `max_bytes` checks every size (while streaming and when storing) through its policy. `sniff`'s message is the exported `PHOTO_OR_VIDEO_REFUSED`, for a consumer that refuses a kind after sniffing (`tasks`' `AttachmentKind`). Example, `finance`'s signed contracts: `kinds: &[MediaKind::Photo, MediaKind::Document]`, `refused_message: "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP)."`, `max_bytes: None`.
- The server never parses, renders, previews, counts the pages of, or checks the signature of a PDF: it reads only the first bytes to know the type, and keeps the file as sent (an encrypted or broken PDF included). A PDF has no preview.
- Errors, all `DomainError::Invalid` on `file`: another type, "Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."; a photo above its limit, "A foto passa de 10 MB."; a video above its limit, "O vídeo passa de 60 MB. Grave um vídeo mais curto."; a document above its limit, "O arquivo passa de 20 MB."; an empty file, "O arquivo está vazio."; a photo that can't be decoded or is above the limits of `photo` (see Sending), "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP.".
- **HEIC photos are accepted (user, 2026-11-27, Phase 0 review, row P-106 answered NO; scope confirmed 2026-12-03; not built, backlog #119):** a HEIC photo (an iPhone's) is accepted and converted to JPEG, never refused, including one the browser can't read. Only HEIC changes: AVIF and M4A stay refused, the limits stay binary megabytes as above, and the 61 MB body limit stays on the tasks route (user, 2026-12-03, P-106). The rejected provisional rule (night mode, 2026-10-25: HEIC refused by the server, and a HEIC the browser can't read refused on the device) no longer stands for HEIC; until built, the rules above and below stay. The conversion is on the device, keeping the capture date and dropping the location (ADR 0016 Decision 5, user D-5); the refusal's text for a HEIC that still can't be decoded (a damaged file) is for the spec to follow.

### On the device

The frontend reduces every photo before sending it: at most 2,048 px on the long side, as JPEG. The re-encoding also drops the photo's metadata (the GPS position, the phone's model), which is never kept. A HEIC photo the browser can read becomes JPEG; one it can't read is refused. A video goes as recorded, and the frontend refuses one above 60 MB before sending it.

### Sending

- The record is saved first; each file then goes in its own request, so a failed file is sent again without losing the record or the other files.
- Who may send is checked before reading the body.
- The body streams to the bucket, and reading stops at the limit; nothing half sent is stored (the upload is aborted). A photo (at most 10 MB) may be read whole to make its preview (320 px on the long side, JPEG); a video is never held in memory.
- Every photo is decoded through `photo` (feature `photo`), never with the `image` crate directly. It refuses a photo wider or taller than 6000 px, above 24 million pixels, or whose final image needs more than 96 MiB, from the file's header and before decoding anything, and nothing is stored. A WEBP, animated or not, is refused when a frame's size isn't the one its canvas or animation frame states; a `VP8L` frame isn't checked in `open`, because the decoder compares it by itself before allocating. An animated one is previewed from its first frame. A photo of 6000 × 4000 px passes. `preview` makes the preview. One photo is decoded at a time in the process, whatever the module; the others wait their turn. The 96 MiB are the final image, not the decoder's memory: a photo of 24 million pixels takes up to about 330 MB while it decodes (an animated WEBP with transparency).
- The screens and the export name files by the system, and the original file name is never used in a key, a path, a header or a log. A module keeps it only where its ADR says so (ADR 0016 Decision 14: finance documents and contract attachments), and only through `storage::OriginalName`:
  - `OriginalName::new(raw)` keeps the last path segment (after `/` or `\`), NFC-normalizes it, removes control characters and every character of the general categories `Cf` (format: bidi controls, zero-width characters, U+FEFF, the soft hyphen, tag characters), `Zl` and `Zp` (U+2028, U+2029), trims it and cuts it to 255 characters (`ORIGINAL_NAME_MAX_CHARS`); an empty result is `None`;
  - `OriginalName::from_content_disposition(header)` reads a multipart part's `filename*` (RFC 5987, UTF-8 only) or, failing that, its `filename`;
  - its `Debug` prints `OriginalName(..)`, so it never lands in a log;
  - `search_text()` turns `.`, `_` and `-` into spaces and applies `text::normalize_for_search`, for a search column computed by the app.
- The SHA-256 and the size are computed while storing.
- The upload routes' time limit, body limit, and uploads at once are `app`'s (see `app/docs/middleware.md`).

### Images to print

An image or a logo printed in a document goes through `print_image(file, purpose)` (feature `photo`, ADR 0035 A3.5), which decodes it and writes it again. It answers a `PrintImage`, which nothing else can make: the original is never kept.

- **In:** PNG or JPEG, told by its first bytes, each opened by its own decoder; at most 5 MB (1 MB for `ImagePurpose::Logo`) and 4096 × 4096 px, read from the header before decoding.
- **Out:** a print file, at most 1,600 px on the long side (600 px for a logo) and 1 MB, and a preview, at most 400 px and 200 KB, both of the same type: PNG when some pixel is transparent, else JPEG; 8 bits, gray, RGB or RGBA. Each is reduced to 3/4 up to 4 times to fit, then refused. The orientation is applied. Everything else is dropped: EXIF, XMP, IPTC, comments, text blocks, the color profile, and bytes after the image's end.
- **Gate:** one at a time in the process, apart from the photos', held until the work really ends. After 10 s, the wait included, the answer is 503 `busy`.
- **Memory:** under 250 MB for the largest images, held by a test that runs each one in a process of its own.
- **Read back:** `StoredImage::print` (type, size, pixels and the recorded hash) or `::preview` (the same without a hash), the only images the document engine takes (`docs/typeset.md`).
- **`image` is pinned exactly** in the workspace, and `Cargo.lock` holds its decoders (`zune-jpeg`, `png`): it writes the files that documents print, and the engine uses it too. A new version runs the check of `crates/printable_forms/docs/check.md`.

### Viewing

Only through the API, behind the session, for whoever can read the record the file belongs to: never public, never a pre-signed link. Another company's file answers 404. A stored file never changes, so it goes with `Cache-Control: private, max-age=86400`. A PDF goes with `Content-Type: application/pdf` and `Content-Disposition: attachment` (photos and videos stay `inline`), so the browser never renders it inside the API's origin; `X-Content-Type-Options: nosniff` is already global. Videos are kept as sent: one the browser can't play (an iPhone's HEVC on a computer) is offered for download.

### Removal, retention, and quotas

- A file is removed for good: its record is marked removed first, with who and when, then its objects are deleted (a missing one is fine); the screens say who removed it. No trash. Marking first means the export never lists a file already deleted; an object whose delete failed is logged and left for the company purge.
- A file is kept as long as its record. There is no quota per company; the operator watches each company's usage by its prefixes.

### Export and purge

- Each module hands its files to `data_export` in its own folder, as stored entries (see `docs/data-export.md`), in bounded pages; `data_export` streams each one from the bucket into the .zip.
- On `CompanyPurged` (which comes only after the .zip is ready), each module deletes its company's folder (`delete_prefix`) and then its rows; a failure is retried until nothing is left. Files go before rows on purpose: a purge that stops between them leaves rows pointing at deleted files, which only the retry reads, and the retry deletes the rest (`delete_prefix` of an empty folder is fine) and then the rows.

### Personal data

A photo or video can show people (employees at work), plates, and voices: personal data under the LGPD. The company is the controller, and telling its employees that photos and videos are recorded at work is its duty. The content can't be anonymized, so removal and the company purge are how it leaves. An audit record of a file holds only its metadata (kind, type, size, SHA-256, who sent or removed it), never the content, the key, or a name.

## Changes

| Version | Date | Change |
|---|---|---|
| 4 | 2026-12-24 | ADR 0029 S1-K: `StagedUploads`, `UploadPrecheck`, `UploadPurpose`, `UploadTargetKey`, `StagedRefusal`, `upload_member` and the `InMemoryStagedUploads` fake; `DetailedStatus` gains `NotFound` (404) and `Gone` (410). |
| 3 | 2026-11-05 | ADR 0016/0018 (S0a): `MediaType::Xml` (`MediaKind::Document`, 1 MB) and `MediaType::Zip` with `MediaKind::Archive` (50 MB); `OriginalName`. A policy that takes `Document` now also sniffs an XML: finance's contract attachments refuse it in `ContractFileType::try_from`, and a `match` on `MediaKind` has an `Archive` arm (`tasks` refuses it). |
| 2 | 2026-10-30 | PDF (#68, reused by #30): `MediaType::Pdf` (`application/pdf`, `%PDF-` at offset 0), `MediaKind::Document` with `DOCUMENT_LIMIT` (20 MB), per-consumer `MediaPolicy` with `MediaType::sniff_for`, `MediaKind::limit_bytes()`, `PHOTO_OR_VIDEO_REFUSED`; PDFs served as `attachment` and never processed. `sniff` and its message unchanged, so `tasks` still refuses PDFs. A `match` on `MediaKind` in a consumer now has a `Document` arm (`tasks` refuses it in `AttachmentUpload::new`). |
| 1 | | Photos and videos (`tasks`). |
