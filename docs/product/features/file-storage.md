# File storage for photos and videos (armazenamento de fotos e vídeos)

**Status:** built, with its first consumer (the observations' photos and videos, on screen too) · **Backlog:** #33 · **Modules:** `shared_kernel` (the `FileStorage` gateway, moved from `data_export`, the common rules, and the export's stored entries); `app` (one storage for every module, the S3 and development implementations, the upload's limits); `data_export` (uses the kernel's gateway and streams stored files into the .zip); the first consumer `tasks` ([tasks-and-routines](tasks-and-routines.md), #35 slice 3); later #30 (the laudo's PDF) and #36 (the punch's photo) · **Company kinds:** those of the module that keeps the file

Rules: [kernel, File storage](../../../backend/crates/shared_kernel/docs/file-storage.md), [kernel, Data export (stored entries)](../../../backend/crates/shared_kernel/docs/data-export.md), [tasks, Photos and videos](../../../backend/crates/tasks/docs/attachments.md), [data_export, File storage](../../../backend/crates/data_export/docs/file-storage.md), [data_export, Writing the .zip](../../../backend/crates/data_export/docs/building.md#how-an-export-works), [app, Middleware](../../../backend/app/docs/middleware.md#layers), [app, Environment variables](../../../backend/app/CLAUDE.md#environment-variables), [app, Startup](../../../backend/app/docs/startup.md#startup).

## Problem

- #35's observations need photos and videos as evidence: the inspection sheet links a photo folder by day > group > sector > point, and an "OK" observation is recorded with a photo. Later, #30 keeps each load's laudo (PDF) and #36 a photo at each punch.
- Before this, `fiscal` kept notes' XML and PDF in Postgres (up to 7 MB per upload, held in memory), and only `data_export` reached the private bucket, through a gateway of its own that no other module may use (a module never depends on another). Phone photos (3 to 8 MB) and videos (about 2 MB per second of 1080p) are too many and too large for the database.

## Goals

- Any module keeps a company's files in the private bucket, under the same rules for types, sizes, access, removal, export, and purge.
- An employee sends photos and short videos from the phone over a weak 4G without losing what he typed.
- No file is ever public: only who can read the record a file belongs to sees the file.
- The company takes its files when it leaves (the export), and the platform keeps none after the purge.

## Decisions

| # | Topic | Decision | Where |
|---|---|---|---|
| 1 | Limits | a photo up to 10 MB, a video up to 60 MB (about 30 s of 1080p); 10 photos and 3 videos per observation | [Types and limits](../../../backend/crates/shared_kernel/docs/file-storage.md#types-and-limits), [tasks, Attachment](../../../backend/crates/tasks/docs/attachments.md#attachment) |
| 2 | Photos on the device | reduced to at most 2,048 px, JPEG, before sending | [On the device](../../../backend/crates/shared_kernel/docs/file-storage.md#on-the-device) |
| 3 | Retention | as long as the record | [Removal, retention, and quotas](../../../backend/crates/shared_kernel/docs/file-storage.md#removal-retention-and-quotas) |
| 4 | Quota | none; the operator watches usage per company | same |
| 5 | Who removes a file | whoever sent it, the owner, or `observation:update`; deleted at once, no trash | [tasks, Removal](../../../backend/crates/tasks/docs/attachments.md#removal) |
| 6 | Files in the export | all of them, by day > area > sector > point | [tasks, Public queries](../../../backend/crates/tasks/docs/integration.md#public-queries) |
| 7 | Metadata | a photo goes without the GPS position and the phone's data; the screens send a video without the place where it was filmed, with its sound | [On the device](../../../backend/crates/shared_kernel/docs/file-storage.md#on-the-device) |
| 8 | iPhone videos | kept as sent; played when the browser can, otherwise downloaded | [Viewing](../../../backend/crates/shared_kernel/docs/file-storage.md#viewing) |

Technical choices written with the docs: the gateway moves to the kernel behind the feature `storage`, with a new `delete_prefix` for the company purge and an in-memory fake; `S3FileStorage` and the development folder move to `app/src/gateways/`; each module keeps its own files' records (`tasks.attachments`), not a `files` module; keys are `<module>/<company_id>/<file_id>`; uploads stream through the API (no pre-signed links, as the bucket's rule already said); an export entry may be a stored file's key, which `data_export` streams into the .zip.

## Slices

| Slice | Delivers |
|---|---|
| 1 | the shared changes below, then #35's slice 3 (photos and videos on observations): alone they give the user nothing |
| 2 | each later consumer adds its types and its folder (#30's PDF, #36's photo) |

## User stories

- As an employee, I want to take a photo or a short video on the phone and attach it to what I recorded, so that my observation has evidence.
- As an employee with weak signal, I want each file to go on its own and be sent again when it fails, so that I never type the observation twice.
- As a manager, I want the photos in the day's report under each sector and point, so that I don't match names in a folder.
- As an owner, I want the photos and videos in the company's export, organized by day and sector, so that I keep them if I leave the platform.
- As an owner, I want a photo sent by mistake to be removable for good, so that the company keeps only what it should.
- As the platform's operator, I want limits on sizes, so that storage and uploads stay affordable.

## Acceptance criteria

Tested through the first consumer, #35's observations.

- **AC-1** Given a 12 MP photo (4,000 × 3,000, 5 MB) taken on the phone, when Ana attaches it to an observation, then the device sends a JPEG of 2,048 × 1,536 without its GPS position, the API stores it under `tasks/<company_id>/<attachment_id>` with a 320 px preview, and nothing keeps its original name ([On the device](../../../backend/crates/shared_kernel/docs/file-storage.md#on-the-device), [tasks, Attachment](../../../backend/crates/tasks/docs/attachments.md#attachment)).
- **AC-2** Given a file that isn't a photo or a video by its bytes (a PDF named `foto.jpg`), then 422 `invalid` on `file` ("Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."), and nothing is stored ([Types and limits](../../../backend/crates/shared_kernel/docs/file-storage.md#types-and-limits)).
- **AC-3** Given a 75 MB video, then the device refuses it before sending ("O vídeo passa de 60 MB. Grave um vídeo mais curto."); sent anyway, the API refuses it with the same message without reading past 60 MB, and nothing is stored; a photo above 10 MB, "A foto passa de 10 MB." ([Types and limits](../../../backend/crates/shared_kernel/docs/file-storage.md#types-and-limits), [Sending](../../../backend/crates/shared_kernel/docs/file-storage.md#sending)).
- **AC-4** Given the connection drops in the middle of a video, or a deploy cuts it, then nothing of it is stored, the observation and the photos already sent stay, and "Tentar de novo" sends it again ([tasks, Sending](../../../backend/crates/tasks/docs/attachments.md#sending)).
- **AC-5** Given a member who can't read the observation, then the file and its preview answer 403; a member of another company gets 404; without a session, 401; no URL opens a file without the session ([Viewing](../../../backend/crates/shared_kernel/docs/file-storage.md#viewing)).
- **AC-6** Given Ana removes a photo, then its object and preview are gone from the bucket, the observation shows "Foto removida por Ana em 17/10/2026.", and the change record holds the kind, type, size, SHA-256, and who removed it, never the photo or its key ([tasks, Removal](../../../backend/crates/tasks/docs/attachments.md#removal), [tasks, Audit](../../../backend/crates/tasks/docs/integration.md#audit)).
- **AC-7** Given the company's export, then every photo and video not removed is in `tarefas/fotos-e-videos/` as specified, streamed from the bucket, so the build's memory stays bounded however many gigabytes of videos the company has; an object missing from the bucket fails the build as `source:tarefas/missing_file` ([data_export, Writing the .zip](../../../backend/crates/data_export/docs/building.md#how-an-export-works)).
- **AC-8** Given `CompanyPurged`, then no object remains under `tasks/<company_id>/`; a failed delete is retried; a prefix shorter than a company's folder is refused ([Gateway](../../../backend/crates/shared_kernel/docs/file-storage.md#gateway)).
- **AC-9** Given a report with 30 photos, then the page loads only their previews, kept by the browser for a day, and a whole photo only when opened ([Viewing](../../../backend/crates/shared_kernel/docs/file-storage.md#viewing)).
- **AC-10** Given a video the browser can't play (an iPhone's HEVC on a computer), then the page offers "Baixar vídeo".
- **AC-11** Given more than 2 photo or video uploads at once from one user, 6 from one company, or 16 across the server, then 503 `busy` ("Muitos arquivos sendo enviados agora. Tente novamente em instantes.") without reading the body; an upload may take up to 10 minutes ([app, Middleware](../../../backend/app/docs/middleware.md#layers)).
- **AC-12** After the gateway moves, `data_export`'s exports build and download as before; in development without `S3_*`, files go to `backend/.local-storage/` ([Implementations](../../../backend/crates/shared_kernel/docs/file-storage.md#implementations)).

## Shared changes

In this order, each in one integration task, before #35's slice 3:

1. `shared_kernel`: the feature `storage` (`FileStorage` with `delete_prefix`, `MediaType::sniff`, `InMemoryFileStorage`); in the feature `export`, `ExportEntry::stored` and `ExportContent`.
2. `app`: `S3FileStorage` (with `delete_prefix`) and the development folder in `app/src/gateways/`, one storage handed to `data_export` and `tasks`; the timeout (10 minutes), the body limit (61 MB), and the uploads at once (16 / 2 per caller / 6 per company) of `POST /observations/{id}/attachments`; `TimeoutOrBusy` on that route.
3. `data_export` (its owner): uses the kernel's gateway and drops its own; streams stored entries into the .zip, with `missing_file`.
4. The frontend: `FileInput` (design system 6.17) gains, on phones, opening the camera through the file picker (no in-page camera, so `Permissions-Policy: camera=()` stays) and a several-files variant with progress per file; the photo's reduction in `src/lib/`; the CSP lets videos play from `blob:` (`media-src blob:`). The design system's 6.17 says "no camera is requested" on phones: the designer changes it.

## Out of scope

- Moving `fiscal`'s notes' files from the database to the bucket.
- Public or pre-signed links.
- Converting, cutting, or editing videos.
- Sending while offline.
- Face recognition (#36: biometric data).
- Quotas and billing per company.
- PDFs and other documents (#30 adds them).

## Notes for the team

- Images and videos come from routes that need the session and `X-Company-Id`, which `<img>` and `<video>` can't send: the frontend fetches them as blobs, so a whole video downloads before it plays.
- The frontend's step-form drafts never hold files; a file not sent yet lives only in the open page.
- Additive only: no table changes outside the consuming modules; the bucket keeps today's objects and keys.
