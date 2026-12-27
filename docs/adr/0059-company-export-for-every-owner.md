# ADR 0059: The company-deletion .zip for every owner

**Status:** proposed (2026-12-27). Written, not compiled or tested.
**Backlog:** #102. **Decided by the user (2026-11-27):** B20 and N-102. **Related:** [data_export, downloads](../../backend/crates/data_export/docs/downloads.md), [party, Purging a company](../../backend/crates/party/docs/company-purge.md), [company-data-export](../product/features/company-data-export.md), [production data](../../backend/docs/production-data.md).

## Context

Only the owner who asked for the purge could list and download the .zip, and purging his account deleted the file. The user opened it to every owner, for the same 30 days. The file holds a whole company's data, and the company and its members no longer exist when it is downloaded.

## D1. Who is an owner

The active owners at the moment of the purge request, as B20 says. `party` stores them in `company_purge_requests.owner_ids` when the request is made and sends that list in `CompanyExportRequested` when the purge starts, 24 hours after the confirmation. An owner removed or demoted in between keeps the file; one added or promoted in between gets neither the file nor the notice; one removed before the request gets nothing. The list never grows; a user whose account is purged leaves it.

A request made before this release has an empty list, and takes the owners of the start.

Rejected: reading the owners at the start. The user decided on the moment of the request.

## D2. The list lives in the export

`company_exports.other_downloader_ids` holds the owners other than the one who asked who can still download. `list` and `download` compare the logged-in user with it on every request, without the company, so an owner left with no company still gets in. A link alone opens nothing.

| Rejected | Why |
|---|---|
| a signed link in the notice | whoever holds the link gets the company's data |
| asking `party` who the owners are | the members are deleted with the company |
| reading `owner_ids` directly | it can't tell the exports registered before this rule, nor who was purged |
| a table of owners per export | an export with no rows would read as "nobody left", which deletes the file |

## D3. An owner without an account

A purged account has no way in: the user decided that only his access ends. The file is deleted when the last one on the list is purged. A new account of the same person has another id and gets nothing. An account only removed can't log in; it stays on the list, so it does not bring the deletion forward.

## D4. The 30 days, and where the file is removed

They count from `ready_at`, as before. The download refuses from `expires_at` on, by the clock and not by the job. The file is removed in three places: the daily job (past the 30 days, or nobody left), the purge of the last owner, and the end of a build when nobody is left. Two owners purged at the same moment are covered by the daily job.

## D5. Exports registered before this rule

The column starts empty, so they stay with the owner who asked: rules change forward. `CompanyExportReady` gains `owners_can_download`, `false` when missing, so the notice never offers an owner a file he can't download.

## Consequences

- The two migrations (`party`, `data_export`) only add a column with a default. No notification template is added, so its list of templates does not change.
- Each download is a `RequestHandled` with the user, the export's id and the time, written before the answer; with no company, as before.
- The purge screen now says "Todos os donos da companhia poderão baixar o arquivo por 30 dias.", in the same release.
- **The release is "só para a frente".** An `api` from before it does not start on a database with these migrations, and would lose the list of owners. The delivery log must say so; a problem is fixed with a new release, never by going back (`docs/deploy/easypanel.md`, "Voltar para uma versão anterior").
- A deleted .zip still lives, encrypted, in the backup of the files for up to 30 days.
- When the person who asked no longer exists, the other owners are told anyway, with "um usuário da empresa" in place of the name (as backlog #93 decided).
