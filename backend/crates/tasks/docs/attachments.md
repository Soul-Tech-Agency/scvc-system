# tasks: photos and videos

The photos and videos of an observation: the evidence the inspection sheet kept in a folder per day > group > sector > point. The rules every module follows for its users' files (types, limits, the device's reduction, sending, viewing, removal, export, purge, personal data) are in `crates/shared_kernel/docs/file-storage.md`; this file is how `tasks` applies them.

## Entities

### Attachment

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new`; also names its object |
| company_id | `Uuid` | |
| observation_id | `Uuid` | the observation it belongs to |
| kind | `AttachmentKind` | from the file's bytes |
| content_type | `String` | from the file's bytes (`image/jpeg`, `image/png`, `image/webp`, `video/mp4`, `video/quicktime`, `video/webm`) |
| size_bytes | `i64` | of what was stored |
| sha256 | `String` | 64 lowercase hex digits, computed while storing |
| uploaded_by | `Uuid` | the user who sent it |
| uploaded_at | `DateTime<Utc>` | |
| removal | `Option<Removal>` | `removed_by` and `removed_at`, set together when removed |

- **Limits per observation:** 10 photos and 3 videos not removed (`attachment_limit`). The size limits are the kernel's: 10 MB per photo, 60 MB per video.
- **Keys:** `tasks/<company_id>/<attachment_id>`, and for a photo its preview at `tasks/<company_id>/<attachment_id>.preview` (320 px on the long side, JPEG, made when the photo is stored). A video has no preview: the screens show a play icon.
- The original file name is never kept.

### Value objects

- `AttachmentKind`: `Photo` or `Video`. Stored as `photo` / `video`.

## Sending

`POST /observations/{id}/attachments` (`multipart/form-data`, one part `file`; 201 with the attachment), one file per request:

1. Before reading the body: the caller is the observation's author, the owner, or a member with `observation:update` (otherwise 403); the observation exists in the company (otherwise 404); it hasn't reached the limits for both kinds.
2. The kind and type come from the first bytes; the size is counted while the body streams to the bucket, and reading stops at the kind's limit. A photo is read whole to make its preview; a video is never held in memory. A photo waits its turn to be decoded, in the one queue of the process, and one above the kernel's limits is refused before it is decoded (see Sending in `crates/shared_kernel/docs/file-storage.md`).
3. The object (and the preview) is stored, then the attachment is saved, checking the limit again with the observation locked. If the save fails or the limit was reached meanwhile, the stored objects are deleted (a failure there is logged at `warn` with the attachment's id; the company purge clears what is left). A request dropped midway (the client gone, the route's time limit) does the same: the storage aborts the open upload (S3 `AbortMultipartUpload`, the local folder's `.partial` file), and objects stored but not yet saved are deleted in the background, only after the repository answers that the attachment was not saved (`is_saved` waits on the observation's lock, so an insert still in flight settles first; when it can't answer, the objects are kept and logged at `warn`). A save that answered an error is confirmed the same way before anything is deleted. Neither a drop nor such an error can ever delete the objects of a saved attachment.

An upload cut midway stores nothing; the device sends it again.

A body that arrives slower than its kind's floor, measured over windows of 30 s, is stopped like a cut upload and answers 503 `timeout` ("A requisição demorou demais. Tente novamente em instantes."), so a slow client can't hold an upload slot. The floor is 18 KB/s for a photo (10 MB in at most about 9.5 min) and 128 KB/s for a video (61 MB in at most about 8 min), both before the route's 10-minute time limit cuts it. The kind is known after the sniff (the first 64 bytes); until then the photo's lower floor applies (decided by the user 2026-11-27, Phase 0 review, P-107). Waiting for the next part of the form is limited to 30 s, with the same 503. The route takes a body of up to 61 MB (`DefaultBodyLimit`), a video's 60 MB plus the multipart's own bytes. A body past that limit answers 422 `invalid` on `file` with the video's size message ("O vídeo passa de 60 MB. Grave um vídeo mais curto."): a photo stops at its 10 MB long before, so only a video, or a body whose first bytes never arrived, reaches it (night-mode decision of 2026-10-25, row P-106; confirmed by the user 2026-12-03: only HEIC changes, the 61 MB limit stands; HEIC is backlog #119). When both kinds are full, the check before reading answers the photos' message.

### In parts

A file sent in parts (`crates/shared_kernel/docs/file-storage.md`, Files sent in parts), with the purpose `tasks_observation_attachment` and the target `{ observation_id }`, comes as the text parts `upload_id` and `file_name` in place of `file`. The name is never kept. The steps above hold, and besides them:

- Opening the upload checks who may send, the declared size and the limits, with the same codes and texts. A file of up to 10 MB needs room in one of the kinds; a larger one can only be a video, so it needs room among the videos.
- The bytes the observation already has, in an attachment not removed, whoever sent it, are answered with 200 and that attachment, and nothing new is stored: a request repeated after a lost answer attaches the file once. The save checks it again with the observation locked. The single request still makes an attachment each time.
- With both kinds full the answer is `attachment_limit` before anything else, for a repeated request too.
- From the claim on, the work doesn't depend on the request: one dropped midway still ends with the file saved and its upload settled, or with nothing stored and its upload given back, ready to be attached again.

## Viewing

`GET /observations/{id}/attachments/{attachment_id}` (the file) and `GET /observations/{id}/attachments/{attachment_id}/preview` (a photo's preview; 404 for a video), for whoever can get the observation (see `docs/observations.md`). A removed attachment, or one of another observation or company, answers 404. The file goes with its stored `Content-Type`, `Content-Disposition: inline; filename="<date>-<n>.<ext>"` (the observation's date and the file's order in it), and `Cache-Control: private, max-age=86400`, since a stored file never changes.

The observation's response lists its attachments, removed ones included: `{ id, kind, content_type, size_bytes, uploaded_by: { user_id, name, member }, uploaded_at, removed_by: { user_id, name, member } | null, removed_at }`, in the order they were sent, so the screen shows "Foto removida por {nome} em {dd/mm/aaaa}." (or "Vídeo removido...").

## Removal

`DELETE /observations/{id}/attachments/{attachment_id}`, by whoever sent it, the owner, or a member with `observation:update`: the attachment is marked removed, then its object and preview are deleted from the bucket (a missing object is fine). A failure to delete is logged at `warn` with the attachment's id and the removal still succeeds; the company purge clears what is left. Marking first keeps the export, which lists only attachments not removed, from asking for a file already deleted. There is no trash and no way back. A removed attachment answers 404 to another removal.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `attachment_limit` | 422 | Esta observação já tem 10 fotos. · Esta observação já tem 3 vídeos. | a photo or video beyond the limits per observation |

The file's own errors are `invalid` on `file`, with the kernel's messages (see `crates/shared_kernel/docs/file-storage.md`). Both `file` and `upload_id`, or neither, answer 422 `invalid` on `file` ("Envie exatamente um arquivo."). An unknown part, before or after `file`, `file_name` together with `file`, an `upload_id` that isn't an id, a repeated text part or one above 16 KiB, or a body that isn't multipart, answers 400 `bad_request`. Nothing is stored in either case. An upload's own refusals (404, 409, 410 and 422) are the kernel's.

## Tables

| Table | Description |
|---|---|
| `tasks.attachments` | attachments; index on `observation_id`; `removed_by` and `removed_at` its only nullable columns, set together (`CHECK`); `CHECK` on `kind` and `content_type` |
