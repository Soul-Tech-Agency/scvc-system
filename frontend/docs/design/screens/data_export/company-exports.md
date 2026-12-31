# Dados exportados

**Route:** `/companhias/exportacoes` · **Layout:** Bare (always, see `design-system.md` 3.7) · **Users:** the owner who asked for a company to be erased: the only person who can list and download its export · **Permission to open:** any logged-in person (the list is the user's own exports; there is no company and no permission) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/data_export/docs/building.md` (How an export works, CompanyExport), `backend/crates/data_export/docs/contents-and-format.md` (Contents, Format), `backend/crates/data_export/docs/downloads.md` (Usecases: list and download, Errors). Contract: `src/infra/http/company_export.rs` (`data_export_company_export_list`, `data_export_company_export_download`). `backend/crates/notification/CLAUDE.md` (Templates `CompanyExportReady`). Feature: `docs/product/features/company-data-export.md` (AC-10, AC-12 to AC-14, AC-16). Patterns: `design-system.md` 3.7, 6.1, 6.6, 6.9 (purge and export), 6.13, 6.18, 7.4, 7.11, 9.

## Purpose

The platform does not keep a purged company's data: the owner who asked gets a .zip with all of it, here, for **30 days**. This page lists the exports of the user and downloads them. It is the only place where the file can be taken; the e-mail and the WhatsApp message only say it is ready.

One job: **download the file.** While it is being built, the row says so and updates by itself; when it is ready, it has the button; when the 30 days pass, the file is gone and the row says so.

The page also repeats what the law asks: the XML of every note must be kept for 5 years, and that is now the company's own duty.

## Layout

```
+------------------------------------------------------------------------------+
| [S] SCVC Sistemas                                           (LT) Lauro v     |
+------------------------------------------------------------------------------+
| Companhias / Dados exportados                                                |
| Dados exportados                                                             |
| Depois que uma companhia é apagada, o SCVC Sistemas não guarda mais os dados |
| dela. O arquivo .zip é a sua cópia: baixe e guarde.                          |
|                                                                              |
| (i) Guarde os XMLs das notas fiscais por 5 anos. É uma obrigação legal da    |
|     empresa.                                                                 |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Companhia              Situação        Tamanho   Pronto em        Até     | |
| |--------------------------------------------------------------------------| |
| | Cerealista Antiga      [Pronto]        48,3 MB   15/10/2026 15:02 14/11/2026 | |
| |                                        [ Baixar .zip ]                    | |
| | Fazenda Santa Luzia    [Preparando]    —         —                —       | |
| |   Montando o arquivo. Isso pode levar alguns minutos.                     | |
| | Fazenda Velha          [Expirado]      —         10/08/2026       09/09/2026 | |
| |   O arquivo foi apagado em 09/09/2026.                                    | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Bare header with the link "Voltar para {nome da companhia}" when there is an active company (3.7). The breadcrumb "Companhias / Dados exportados" goes back to `/companhias`. `max-w-4xl`.

Phone (360 px): list rows, no table:

```
+--------------------------------+
| Cerealista Antiga              |
| [Pronto] · 48,3 MB             |
| Pronto em 15/10/2026 15:02     |
| Disponível até 14/11/2026      |
| [ Baixar .zip ]                |
+--------------------------------+
```

## Components

`PageHeader` with `Breadcrumb`, `Alert` (info), `DataTable` with `mobileRow`, `Badge` (6.9, export), `FileSize` and `DateTime` (7.10, 7.11), a link styled as `Button` (`Download`), `Empty`, `Skeleton`, `Button`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Companhia | the name the company had; below it, for `Building`, "Montando o arquivo. Isso pode levar alguns minutos."; for `Expired`, "O arquivo foi apagado em {data}."; with a `refusal`, that text as it comes, in place of the others | left | `company_name`, `refusal` |
| Situação | the badge: Preparando (`info`, `Hourglass`), Pronto (`success`, `CheckCircle2`), Expirado (`secondary`, `FileX`), and Não montado (`destructive`, `CircleAlert`) for a row with `refusal` | left | `status`, `refusal` |
| Tamanho | `FileSize` ("48,3 MB"); "—" when there is no file | right, `tabular-nums` | `size_bytes` |
| Pronto em | `dd/MM/yyyy HH:mm`; "—" while building | right, `tabular-nums` | `ready_at` |
| Disponível até | `dd/MM/yyyy`; for an expired row, the date it expired | right, `tabular-nums` | `expires_at` |
| (Download) | the button "Baixar .zip" for a `Ready` row. The column header is the hidden text "Ações" | right | — |

The order is the API's: newest first (the exports the user asked for). The list is small: `per_page=100`, with the pager only past 100 (`page` and `per_page` are its only parameters). The API never returns the storage key nor the file name. An `expired` row stays in the list without its file: `size_bytes` is `null`, `ready_at` and `expires_at` are kept. A row `building` has `size_bytes`, `ready_at`, and `expires_at` all `null`.

## Downloading (6.18)

"Baixar .zip" is a **plain link** to the API (`GET /company-exports/{id}/download`, `NEXT_PUBLIC_API_URL`), styled as a `Button` with `Download`, accessible name "Baixar .zip de {companhia}, 48,3 MB" (it starts with the visible words "Baixar .zip", WCAG 2.5.3; the earlier "Baixar o arquivo de {companhia}, 48,3 MB" did not). The file is large, so it is not read into the page's memory; the browser downloads it with the session cookie, and the API answers `200` with `Content-Type: application/zip`, `Content-Disposition: attachment; filename="<name>.zip"` (the file name is built by the API: `<nome da companhia>-<documento>-<aaaa-mm-dd>.zip`, with accents removed and every run of other characters turned into one hyphen, the date being the day the file was ready, in Brasília time; the screen does not build it and the list does not carry it), `Content-Length` when the storage gives it, and `Cache-Control: no-store`, so the page does not navigate away and no cache keeps the file. Only the user who asked for the purge can download: for anyone else, an export that is not ready, one past its 30 days, one whose requester was removed, or one whose file is gone, the answer is 404 `not_found`; a storage failure is 502 `gateway_error`. This route needs no `X-Company-Id` (the company no longer exists), only a logged-in user (an integration key gets 403), which is why a plain link works here and not for a note's XML.

- The button is drawn only for a `Ready` row whose `expires_at` has not passed on the page's clock; the list is refreshed when the window regains focus, so a stale button disappears soon.
- If the link answers 404 or 502 (the 30 days passed between the list and the click, someone else's export, or the storage failed), the browser shows the API's error; the screen cannot catch it. The case is rare, and the row says "Expirado" after the next refresh (Q60).
- A click does not make a toast. The browser shows the download.
- Downloading can be repeated while the file exists; the page does not claim otherwise.

## Waiting for the file (6.13)

A job builds the file every minute, and a large company can take longer. While any row is `Building` without a `refusal` the page asks for the list every 15 seconds, up to 10 minutes (paused while the tab is hidden). When a row becomes `Ready` a polite status says "O arquivo de {companhia} está pronto." (no toast: the person is looking at the page). After 10 minutes the rows stay as they are and the page shows the `outline` `sm` button "Atualizar" with the line "Ainda estamos montando o arquivo. Avisamos por e-mail e WhatsApp quando estiver pronto." The page does not claim that anything was or will be delivered; "avisamos" is the module's promise of a message, and the screen says it only after the 10 minutes.

If the build fails, the module retries on the next run and the row stays `Building`; the page cannot tell it apart from a slow build (Q57). When the module is not going to try again, the row has a `refusal`: it says why, that nothing was deleted, and to talk to the support, and the page stops asking for it.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | lists the user's exports | `GET /company-exports?page=1&per_page=100` (`data_export_company_export_list`; in `openapi.json`) |
| Baixar .zip | the browser downloads the file | `GET /company-exports/{id}/download` (`data_export_company_export_download`) |
| Atualizar | asks the list again | `GET /company-exports` |

## What the response must carry

As built: `id`, `company_name`, `status` (`building`, `ready`, `expired`), `size_bytes`, `ready_at`, `expires_at` (the last three `null` while building; `size_bytes` also `null` once expired), and `refusal` (`null` unless the file is not going to be built). Nothing else is needed, and nothing else is sent: not the storage key, not the file name, not `attempts` (Q57 stays open).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real title; 3 skeleton rows (3 list items on a phone) |
| Loaded | as in the layout |
| Empty | `Empty` with icon `Archive`, title "Nenhum arquivo de dados", text "Quando uma companhia sua for apagada, o arquivo com os dados dela aparece aqui.", and the button "Voltar às companhias" (`/companhias`) |
| Waiting | the rows `Building` and the refresh above |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| 401 | the global handling (section 9) |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo."; the rows stay |

No permission does not apply: the API lists only the user's own exports and answers 404 for anyone else's.

## Responsive

360 px as above; "Baixar .zip" is full width at 44 px inside the item. The line under the company name wraps.

## Accessibility

- `h1` "Dados exportados" (`<title>` "Dados exportados · {APP_NAME}"); the table has a hidden `caption` "Arquivos de dados das companhias apagadas"; the situation is a word with an icon.
- The download link is a real link with a clear name, size included ("Baixar .zip de Cerealista Antiga, 48,3 MB"); it is not a `button` that opens a link. Its focus ring is the standard one. The actions column has the hidden header "Ações".
- A change from Preparando to Pronto is announced politely.

## Acceptance criteria covered

From `docs/product/features/company-data-export.md`:

| AC | Where |
|---|---|
| AC-10 (when the .zip is saved, the owner who asked is told it is ready) | the page is where it is taken; the message is the system's |
| AC-12 to AC-14 (the .zip's folders, formats, and the members' contacts) | the .zip itself; the page links to it and shows its size; `company-purge.md` lists what goes in it before the request |
| AC-16 (only the owner who asked lists and downloads, logged in; after 30 days the download is 404 and the file is gone) | the list is the user's own; "Disponível até" and the Expirado row |

## Open points

- A plain link cannot show the API's message on a 404 (Q60).
- The page cannot say that a build failed and will be tried again (Q57).
- The code of this page belongs in a folder for the backend module `data_export` (`features/data_export`), which `frontend/CLAUDE.md` does not list among the module folders yet.
- How the person reaches the page: the e-mail and the WhatsApp message say "baixar no {app_name}" without a link, so the shell offers "Dados exportados" in the user menu and a link on the company picker while the user has an export being built or ready (3.7, Q56).
