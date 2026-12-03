# data_export: listing and downloading exports, and the requester's purge

> **To change (user, 2026-11-27, not built, backlog #102):** the .zip is downloadable by every owner of the company at the moment the purge was requested (the event's `owner_ids`), not only by the owner who asked, for the same 30 days. `list` and `download` then answer to any of those owners. The other owners' notice changes too (`CompanyPurgedNotice` in `crates/notification/CLAUDE.md` says the file stayed with who asked). Decided by the user 2026-11-27 (Phase 0 review, N-102, the PO's proposals as written): when one of those owners is purged, only his access ends and the file stays for the others (today the file is deleted); the other owners' notice reads "A companhia {company_name} foi apagada do {app_name} a pedido de {requester_name}. O arquivo com os dados dela fica disponível para você baixar por 30 dias, até {expires_on}." Until built, the table below stays.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| list | the user themselves | `GET /company-exports`, with `&Caller`: the exports the user asked for, newest first: company name, status, size, `ready_at`, `expires_at`; never the storage key; a `Ready` export from its `expires_at` on is answered `expired`, without size, even before the daily job runs |
| download | the user themselves | `GET /company-exports/{id}/download`, with `&Caller`: streams the .zip from storage, with `Content-Disposition: attachment` and its name; only the user who asked, only while `Ready`, before `expires_at`, and while the requester isn't purged; anything else is `NotFound` |
| purge_user | `System` only | `PurgeUserExportsUseCase`, called by the `UserPurged` subscriber: the user's `Ready` exports are expired at once (file deleted); one still `Building` is built anyway, so the company's purge goes on, and is expired at once when it is ready |

- These routes have no active company, because the company no longer exists; `app` mounts them like the user's own profile. Both need a logged-in user (`&Caller`, `require_user`): anonymous is 401, an integration key 403.
- `list` answers `id`, `company_name`, `status`, `size_bytes`, `ready_at`, and `expires_at`; never the storage key nor the file name.
- `download` answers `Content-Type: application/zip`, `Content-Disposition: attachment; filename="<name>"`, `Content-Length` when the storage gives it, and `Cache-Control: no-store`. A file missing from the storage is `NotFound`; a storage failure is 502.
- `purge_user` deletes the files of the user's `Ready` exports first; if the storage fails, it changes nothing and the event is delivered again. Then, in one transaction with its inbox entry and one action, it sets those exports `Expired` and sets `requester_purged_at` on the user's exports not `Expired`, so one that becomes `Ready` meanwhile is expired by `build` right after it is ready (after saving it `Ready`, `build` reads `requester_purged_at` again and, when set, deletes the file and expires it at once), or, if that fails, by the daily job. Its download is `NotFound` from the moment `requester_purged_at` is set.

## Errors

| Code | HTTP | Message | When |
|---|---|---|---|
| `not_found` | 404 | Registro não encontrado. | `download` of an export that isn't the user's, isn't `Ready`, has passed `expires_at`, whose requester was purged, or whose file is missing |
