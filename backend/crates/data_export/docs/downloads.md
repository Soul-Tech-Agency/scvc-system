# data_export: listing and downloading exports, and an owner's purge

Who can download (user, 2026-11-27, B20 and N-102; ADR 0059): every owner the company had when the purge was requested (the event's `owner_ids`), for the same 30 days, not only the one who asked. One removed or demoted in the 24 hours before the start keeps it; one who became an owner after the request never gets it. An owner whose account is purged loses only his own access; the file stays for the others and is deleted when nobody on the list is left. A deleted .zip still exists, encrypted, in the backup of the files for up to 30 days (`BACKUP_FILES_KEEP_DAYS`, [docs/deploy/easypanel.md](../../../../docs/deploy/easypanel.md), "Backups"). An export registered before this rule (its `other_downloader_ids` is empty) stays with the owner who asked.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| list | the user themselves | `GET /company-exports`, with `&Caller`: the exports the user asked for or is in the `other_downloader_ids` of, newest first: company name, status, size, `ready_at`, `expires_at`, `refusal`; never the storage key; a `Ready` export from its `expires_at` on is answered `expired`, without size, even before the daily job runs |
| download | the user themselves | `GET /company-exports/{id}/download`, with `&Caller`: streams the .zip from storage, with `Content-Disposition: attachment` and its name; checks on every request that the user is on the export's list (`is_downloadable_by`): the one who asked, while not purged, or one in `other_downloader_ids`; only while `Ready` and before `expires_at`; anything else is `NotFound`, without touching the storage |
| purge_user | `System` only | `PurgeUserExportsUseCase`, called by the `UserPurged` subscriber: ends the user's access to every export not `Expired`. A `Ready` one nobody else can download is expired at once (file deleted); one still `Building` is built anyway, so the company's purge goes on, and is expired at once when it is ready if nobody can download it |

- These routes have no active company, because the company no longer exists; `app` mounts them like the user's own profile. Both need a logged-in user (`&Caller`, `require_user`): anonymous is 401, an integration key 403.
- `list` answers `id`, `company_name`, `status`, `size_bytes`, `ready_at`, `expires_at`, and `refusal`; never the storage key nor the file name.
- `refusal` is the text of a refused export (see Refusals in `docs/building.md`), whose `status` stays `building`; `null` on the others, a failed one included. It says what happened, that nothing was deleted, and what to do: "Esta companhia tem dados demais para um arquivo só, por isso ele não foi montado. Nada foi apagado. Fale com o suporte." or "Tentamos montar o arquivo várias vezes e não conseguimos. Nada foi apagado. Fale com o suporte."
- `download` answers `Content-Type: application/zip`, `Content-Disposition: attachment; filename="<name>"`, `Content-Length` when the storage gives it, and `Cache-Control: no-store`. A file missing from the storage is `NotFound`; a storage failure is 502.
- `purge_user` first deletes the files of the `Ready` exports the user was the last one able to download; if the storage fails, it changes nothing and the event is delivered again. Then, in one transaction with its inbox entry and one action, it sets `requester_purged_at` on the exports he asked for, takes him out of `other_downloader_ids` on the others, and sets `Expired` those exports, only where nobody is left. One that becomes `Ready` meanwhile is expired by `build` right after it is ready (after saving it `Ready`, `build` reads the export again and, when nobody can download it, deletes the file and expires it at once), or, if that fails, by the daily job, which also covers two owners purged at the same moment. The user's download is `NotFound` from that transaction on.

## Errors

| Code | HTTP | Message | When |
|---|---|---|---|
| `not_found` | 404 | Registro não encontrado. | `download` of an export the user isn't on the list of (never an owner in `owner_ids`, or purged), that isn't `Ready`, has passed `expires_at`, or whose file is missing |
