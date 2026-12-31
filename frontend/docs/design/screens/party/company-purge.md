# Apagar a companhia

**Route:** `/companhia/apagar` (the active company) and `/companhias/removidas/{id}/apagar` (a removed company the user owns) · **Layout:** App for the first, Bare for the second · **Users:** the owners of the company; nobody else · **Permission to open:** owner only (the module makes the purge request and its cancel owner only, and the section on `/companhia` is hidden from everyone else; a direct link shows `ForbiddenState`) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/party/docs/company-purge.md` (CompanyPurgeRequest, Purging a company, Routes, Errors), `backend/crates/auth/docs/confirmations.md` (Company purge confirmation, Routes), `backend/crates/auth/docs/codes-and-security.md` (Errors), `backend/crates/data_export/docs/contents-and-format.md` (Contents), `backend/crates/notification/CLAUDE.md` (Templates `CompanyPurgeCode`, `CompanyPurgeScheduled`). Contract: `party/src/infra/http/company.rs` (`party_company_request_purge`, `party_company_cancel_purge`, `party_company_request_purge_removed`, `party_company_cancel_purge_removed`, `party_company_get`, `party_company_list`) and `auth/src/infra/http/login_code.rs` (`auth_login_code_confirm_company_purge`). Feature: `docs/product/features/company-data-export.md` (#14, #22). Patterns: `design-system.md` 3.4 (banner slot), 6.3, 6.5, 6.11 (`CodeConfirmation`), 6.19, 8, 9.

## Purpose

An owner who wants the company gone asks here, and the system makes the end safe: the owner gets **all the company's data in a .zip** before anything is deleted, and has **24 hours to desist**. Nothing is deleted when the owner asks.

One job: *ask to erase this company, and confirm it with a code.* The page explains in plain words what will happen, takes the owner's choice of where the code goes, and takes the code. Then it shows the request as scheduled, where any owner can cancel it.

```mermaid
stateDiagram-v2
    [*] --> Explicando : abre a página
    Explicando --> Aguardando_codigo : Receber código (POST purge, 202)
    Aguardando_codigo --> Aguardando_codigo : Pedir novo código (POST purge de novo)
    Aguardando_codigo --> Explicando : Mudar onde receber o código
    Aguardando_codigo --> Registrando : código certo (POST /auth/company-purge-confirmations, 200)
    Registrando --> Agendado : o app lê purge_at
    Registrando --> Nao_registrado : 15 s sem purge_at
    Nao_registrado --> Explicando : Pedir de novo
    Agendado --> Explicando : Cancelar o pedido (qualquer dono)
    Agendado --> Em_exportacao : passaram as 24 horas
    Em_exportacao --> [*] : a companhia sai do ar; o arquivo é montado
```

What the system does after the code (not screens, but the page says it): the request is `Scheduled` for 24 hours later and every owner is told by e-mail and WhatsApp; for 24 hours the company works as usual and every member sees a banner (`purge-banner.md`); after 24 hours nobody opens the company and its integration keys stop working, `data_export` builds the .zip, and only when it is saved is every module's data deleted; the owner who asked is told when the file is ready, and downloads it in the app for 30 days (`screens/data_export/company-exports.md`).

## Layout

### Step 1, explaining and choosing (the active company, desktop)

```
+------------------------------------------------------------------+
| Dados da companhia / Apagar a companhia                          |
| Apagar a companhia                                               |
| Cerealista Boa Safra · CNPJ 12.345.678/0001-95                   |
|                                                                  |
| (!) Apagar é definitivo.                                         |
|     Depois do prazo, os dados saem do SCVC Sistemas. A única     |
|     cópia fica no arquivo .zip que você vai baixar.              |
|                                                                  |
| Como funciona                                                    |
|  1. Você confirma o pedido com um código que enviamos para você. |
|  2. Por 24 horas a companhia funciona como sempre. Todos os      |
|     membros veem um aviso, e qualquer dono pode cancelar.        |
|  3. Passadas as 24 horas, ninguém mais abre a companhia e as     |
|     chaves de integração deixam de funcionar.                    |
|  4. Reunimos os dados num arquivo .zip e só então apagamos tudo. |
|  5. Você baixa o arquivo aqui, com a sua conta, por 30 dias.     |
|     Depois ele é apagado.                                        |
|                                                                  |
| O que vai no arquivo                                             |
|  Planilhas (CSV) da companhia, do estoque, da balança, do        |
|  financeiro, do fiscal e da auditoria, e o XML e o PDF de cada   |
|  nota fiscal. Vão também o e-mail e o celular dos membros.       |
|  Não vão: o certificado digital, as chaves de integração, as     |
|  sessões e os códigos.                                           |
|  Guarde os XMLs das notas por 5 anos: é uma obrigação legal da   |
|  empresa.                                                        |
|  Todos os donos da companhia poderão baixar o arquivo por 30     |
|  dias.                                                           |
|                                                                  |
| Onde você quer receber o código?                                 |
| (•) WhatsApp   (14) •••••-1111                                   |
| ( ) E-mail     l•••@fazenda.com.br                               |
|                                                                  |
|                        [ Cancelar ] [ Receber código ]           |
+------------------------------------------------------------------+
```

**For a farm** the first sentence of "O que vai no arquivo" leaves out the scale: "Planilhas (CSV) da companhia, do estoque, do financeiro, do fiscal e da auditoria, e o XML e o PDF de cada nota fiscal. Vão também o e-mail e o celular dos membros." A farm has no scale, and its .zip has no `balanca/` folder (`data_export` Contents), so the page must not promise one. The kind comes from the company the page already reads (`kind`); the wireframe above is the grain merchant's text. (The code as built says "da balança" for both kinds: see the code gaps.)

`max-w-2xl`, the Form template with a breadcrumb ("Dados da companhia / Apagar a companhia"; below 640 px a single link "Dados da companhia"). The warning at the top is an `Alert` (`warning`) with the sentence "Apagar é definitivo." as its title. "Como funciona" is an ordered list (`ol`). The sections "Como funciona" and "O que vai no arquivo" are `h2`s.

### Step 2, the code

```
+------------------------------------------------------------------+
| Apagar a companhia                                               |
| Confirme o pedido                                                |
| Enviamos um código de 6 dígitos por WhatsApp para                |
| (14) •••••-1111. O código vale por 10 minutos. Depois de         |
| confirmado, você e os outros donos têm 24 horas para cancelar.   |
|                                                                  |
| Código de 6 dígitos                                              |
| [ ][ ][ ][ ][ ][ ]                                               |
| Ao digitar o último número, confirmamos sozinhos.                |
|                                                                  |
| Pedir novo código em 0:45                                        |
| Receber em outro lugar                                           |
|                                                                  |
|                        [ Voltar ] [ Confirmar pedido ]           |
+------------------------------------------------------------------+
```

With the e-mail chosen the sentence reads "Enviamos um código de 6 dígitos para l•••@fazenda.com.br. O código vale por 10 minutos. Depois de confirmado, você e os outros donos têm 24 horas para cancelar." (no channel word, because the address says it). The explanation is replaced by the code step (the host owns the title, the description, and the buttons; `CodeConfirmation` owns the field, the countdown, and the errors, 6.11). "Receber em outro lugar" is the optional back link of 6.11: it goes to step 1 with the choice kept. The primary button is `destructive` (it schedules the end of the company), named "Confirmar pedido". The request's id is kept in the URL as `pedido` (`/companhia/apagar?pedido={id}`) so a reload stays on step 2; the id is not a secret, and it works only for the owner that asked.

### Registering, then scheduled

After the code is accepted the page shows an `Alert` (`info`, `role="status"`, with `Spinner`): "Código confirmado. Estamos registrando o pedido." (6.19). When the company answers with the date, the page shows:

```
+------------------------------------------------------------------+
| Apagar a companhia                                               |
| +--------------------------------------------------------------+ |
| | (!) Pedido registrado                                        | |
| |     A companhia será apagada em 15/10/2026 às 14:30.         | |
| |     Pedido por Lauro Tavares.                                | |
| +--------------------------------------------------------------+ |
|                                                                  |
| Até lá, a companhia funciona como sempre, e o que for registrado |
| também vai no arquivo. Qualquer dono pode cancelar o pedido.     |
| Depois do prazo, o pedido não pode mais ser cancelado.           |
|                                                                  |
|                                    [ Cancelar o pedido ]         |
+------------------------------------------------------------------+
```

The paragraph above is for an **active** company. For a **removed** one it reads "Até lá, nada muda: a companhia continua removida, com os dados guardados. Qualquer dono pode cancelar o pedido. Depois do prazo, o pedido não pode mais ser cancelado." (the first version said that the company works as usual and that what is registered goes into the file, which is untrue for a company nobody opens, Q91). This is also what any owner sees when opening `/companhia/apagar` while a purge is scheduled, even if they did not ask. "Pedido por {nome}" is `purge.requested_by_name` of the company; the API sends `null` when that user was removed, and then the sentence is left out (the line reads only "A companhia será apagada em …"). The date and time are `purge.purge_at`, in Brasília time. "Cancelar o pedido" (`outline`) opens the confirmation of `purge-banner.md`.

### A removed company (`/companhias/removidas/{id}/apagar`)

Bare layout, the title "Apagar os dados de {nome}", the description "{nome} · CNPJ 12.345.678/0001-95" (the same line as the active page, with "CPF" for a person; it repeats the name so the line stands alone when the title is cut on a phone), the breadcrumb "Companhias removidas / Apagar os dados" (3.5: the parent path of a page about a company that is gone; below 640 px a single link "Companhias removidas"). Same steps, with these differences:

- The warning reads (with no title) "Esta companhia já foi removida e ninguém a abre mais. Apagar os dados é definitivo: a única cópia fica no arquivo .zip que você vai baixar."
- Step 2 of "Como funciona" reads "Passadas as 24 horas, reunimos os dados. Como a companhia já está fora de uso, não há aviso para os membros; qualquer dono pode cancelar em Companhias removidas." and the list has no sentence about the integration keys (they were revoked when it was removed).
- The scheduled view lists "Preparando o arquivo" after the date, once the 24 hours are over, with the link "Dados exportados" (`/companhias/exportacoes`).
- Reads and cancel use the routes of the removed company (below). The page is found from `removed-companies.md`.

Phone (360 px): one column, the buttons stacked and full width at 44 px (the primary on top); the radio options are 44 px rows; the six code slots are joined, 44 px each (264 px in all, no gaps, as in `confirm.md`). The ordered list is `text-base`.

## Components

`PageHeader` with `Breadcrumb`, `Alert`, `Separator`, an ordered list, `FieldSet` with `RadioGroup`, `CodeConfirmation` (6.11, which holds `CodeInput`), `ConfirmDialog` (`simple`, to cancel), `Button`, `Spinner`, `Skeleton`, `RequirePermission` (owner).

## Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Onde você quer receber o código? | `RadioGroup` with two options: "WhatsApp" with the owner's celular masked, and "E-mail" with the owner's e-mail masked (from `GET /me`). **Drawn only when both contacts are confirmed** (`email_proven` and `phone_proven` both `true`); otherwise a line says where the code goes (below) | yes | "WhatsApp" (as in the sign-up, Q13; the person changes it in one tap) | none (one is always selected) | `channel` (`whatsapp` or `email`; always `whatsapp` for an owner without e-mail or with an e-mail not confirmed, always `email` for an owner with a celular not confirmed) |
| Código de 6 dígitos | `CodeInput` (joined slots, 7.9) inside `CodeConfirmation` | yes | empty; focus when step 2 opens | as in 6.11 | `code` (a string of 6 digits, leading zeros kept), sent with `purge_request_id` |

Masking: the e-mail keeps its first letter and the domain ("l•••@fazenda.com.br"); the celular keeps the area code and the last four digits ("(14) •••••-1111"). The code goes only to the owner's own contact; the screen never offers another destination.

**An owner without e-mail** (`GET /me` answers `email: null`, `accounts-without-email.md`, AC-7) has one place to receive the code, the WhatsApp of his celular, which every account has. There is nothing to choose, so the radio group is not drawn: step 1 shows a line instead, "O código vai por WhatsApp para (14) •••••-1111. Você não tem e-mail cadastrado." and the button sends `channel: "whatsapp"`. In step 2 the link "Receber em outro lugar" is not drawn (there is no other place), and the description reads as the WhatsApp one. If the request is made anyway with the channel `email`, the API answers 422 `invalid` on `channel` with "Você não tem e-mail cadastrado. Receba o código pelo WhatsApp." (see the states table).

**An owner with one contact not confirmed** (`accounts-without-email.md` slices 5 and 6) is handled the same way: a contact not confirmed counts as none for the code, so there is again nothing to choose and the radio group is not drawn. Step 1's line and the channel sent:

| `GET /me` | Line in step 1 | `channel` |
|---|---|---|
| `email: null` | "O código vai por WhatsApp para (14) •••••-1111. Você não tem e-mail cadastrado." | `whatsapp` |
| `email_proven: false` | "O código vai por WhatsApp para (14) •••••-1111. Seu e-mail ainda não foi confirmado." | `whatsapp` |
| `phone_proven: false` | "O código vai por e-mail para l•••@fazenda.com.br. Seu celular ainda não foi confirmado." | `email` |

The line names no button to confirm the contact: confirming it is a profile task, and once it is confirmed the choice comes back with nothing else to do (AC-28, AC-35). In step 2 "Receber em outro lugar" is not drawn, and the description is the one of the channel sent. Both contacts are never unconfirmed at once (every account keeps one confirmed contact).

## Actions

The routes and shapes below are the API as built, and they are in `backend/openapi.json` (`/company/purge`, `/company/purge/cancel`, `/companies/{id}/purge`, `/companies/{id}/purge/cancel`, `/auth/company-purge-confirmations`, and `removed` on `GET /companies`).

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the company: if a purge is scheduled, the scheduled view shows; otherwise step 1 (or step 2 when `pedido` is in the URL). The company carries `purge: { status, purge_at, requested_by, requested_by_name }` while the request is `scheduled` (an active company never shows `exporting`: once the purge starts, the company is removed) and `purge: null` when there is none, or it is `awaiting_code` or `canceled`. For a removed company the page reads its item in `GET /companies?removed=true&per_page=100` and finds it by id (there is no route for one removed company), where `purge` can be `scheduled` or `exporting` | `GET /company` (`party_company_get`); `GET /companies?removed=true` (`party_company_list`) |
| Receber código (step 1 submit; Enter) | asks the purge with the chosen channel. On 202 the answer is the request, `{ data: { id, company_id, requested_by, channel, status: "awaiting_code", purge_at: null, canceled_by: null, created_at } }`: its `id` goes to the URL as `pedido` and step 2 opens, with the 60-second wait before another code can be asked. A new request replaces the one still awaiting its code | `POST /company/purge` `{ channel }` (`party_company_request_purge`; owner only), or `POST /companies/{id}/purge` `{ channel }` for a removed company (`party_company_request_purge_removed`); `channel` is `email` or `whatsapp` and an unknown field is a 400 |
| Confirmar pedido (step 2 submit; also automatic on the 6th digit) | sends the request's id and the code. On 200 (`{ data: { purge_request_id } }`) the page goes to "Registrando" | `POST /auth/company-purge-confirmations` `{ purge_request_id, code }` (`auth_login_code_confirm_company_purge`; needs a logged-in user, no company header; an unknown field is a 400) |
| Pedir novo código | asks the purge again with the same channel (the new request replaces the one awaiting its code, and its code); the URL takes the new id; toast and helper as in 6.11 | `POST /company/purge` (or the removed company's) → 202 |
| Receber em outro lugar (step 2 link) | back to step 1 with the choice kept | none |
| Cancelar (step 1) | goes back to `/companhia` (or to `/companhias/removidas`) | none |
| Cancelar o pedido (scheduled view) | the confirmation of `purge-banner.md`; the answer is the request, `canceled` and with `canceled_by` | `POST /company/purge/cancel` (`party_company_cancel_purge`; any owner), or `POST /companies/{id}/purge/cancel` for a removed company (`party_company_cancel_purge_removed`) |
| Atualizar (after the wait) | asks the company again | `GET /company` |

### After the code (6.19)

The code is accepted at once (200), but the request is scheduled a moment later, when `party` handles the event. The page shows "Registrando", then asks the company again every 1.5 seconds, up to 10 times (about 15 seconds). When `purge_at` arrives, the scheduled view appears and a toast says "Pedido registrado. A companhia será apagada em {dd/mm/aaaa} às {HH:mm}." If it does not arrive, the `Alert` becomes `warning`: title "O pedido ainda não apareceu", text "Confirmamos o código, mas a companhia ainda não mostra a data. Pode ser só uma demora. Se não aparecer, peça de novo.", buttons "Atualizar" and "Pedir de novo" (back to step 1). It is the same wait as the contact change (`contact-change.md`).

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real title; the skeleton of the warning, the list, and the radio group |
| Step 1 | as in the layout |
| Asking the code | "Pedindo código…" with `Spinner` on the button; the radio group disabled |
| Step 2, waiting | as in the layout; the countdown "Pedir novo código em 0:45" |
| Verifying | the slots disabled; "Confirmando…" with `Spinner`; after 3 seconds, the text of 6.11 |
| Wrong, expired, or used code (`invalid_code`) | as in 6.11: the slots clear, focus to the first slot, the API's message with the fallback "Código incorreto ou vencido. Confira os números ou peça um novo código.", and after a slow refusal the reason of the wait |
| 422 `purge_already_scheduled` | the API's message, "Já existe um pedido para apagar esta companhia.", in an `Alert` (info); the page reads the company again and shows the scheduled view (for a request already `exporting` of an active company the read answers 403 or 404, since the company is removed: the dialog "A companhia saiu do ar" of `purge-banner.md`; for a removed company the list shows "Preparando o arquivo") |
| Registering | the `Alert` info above |
| Not registered | the `Alert` warning above |
| Scheduled | the view above |
| Canceled | after "Cancelar o pedido": toast "Pedido cancelado."; the page returns to step 1 with the company's data read again |
| 404 `not_found` on the cancel (someone canceled first, or the request is gone) | info toast "Esse pedido já tinha sido cancelado." (the same kind as "Essa sessão já tinha terminado.", 6.8); the company is read again |
| 422 `purge_not_cancelable` on the cancel of a removed company ("A exportação da companhia já começou e o pedido não pode mais ser cancelado.") | `Alert` destructive inside the dialog with the API's message; the page reads the list again and the row says "Preparando o arquivo" |
| 403 | `ForbiddenState` for a page; for an action, a toast with the API's message (the API also answers 403 for an `Origin` it does not allow) |
| 404 `not_found` (the removed company is gone, or the request) | `Not found` state (6.7): "Voltar para companhias removidas" (or "Voltar para a companhia") |
| 422 `invalid` on `channel` (the request asked for a channel the owner has no confirmed contact for; the screen does not offer it, so it covers an out-of-date profile) | `Alert` destructive in step 1 with the API's message: "Você não tem e-mail cadastrado. Receba o código pelo WhatsApp.", "Seu e-mail ainda não foi confirmado. Receba o código pelo WhatsApp.", or "Seu celular ainda não foi confirmado. Receba o código por e-mail."; the page reads `GET /me` again and shows the matching line |
| 429 `too_many_requests` | `Alert` destructive: "Muitas tentativas. Aguarde um minuto." |
| 429 `company_purge_day_limit` (the person's fourth request in 24 hours, all companies added up) | `Alert` destructive in step 1 with the API's message: "Cada pessoa pede para apagar companhias no máximo 3 vezes em 24 horas. Tente de novo amanhã." |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo."; the typed code stays |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |

The page never says the code was "enviado" as a fact: the API answers 202 even when it sent nothing because a limit was reached (6.11).

## Responsive

360 px as above. The warning is the first and largest block; "Como funciona" is `text-base`. With the on-screen keyboard open the code step scrolls and the focused slot is not hidden.

## Accessibility

- `h1` "Apagar a companhia" (`<title>` "Apagar a companhia · {APP_NAME}"); the step's title is an `h2`; the steps are announced politely ("Passo 2 de 2: confirme o pedido").
- Focus: the first radio on step 1; the first code slot when step 2 opens; the scheduled view's heading when it appears; the button that opened a dialog after it closes.
- The warning is a visible `Alert`, not only a color; "Apagar é definitivo" is its title in text. The destructive button has the verb "Confirmar pedido", not only a color.
- The countdown is `aria-hidden` and re-announced every 10 seconds (6.11).
- The date and time of the scheduled view are text; they are repeated in the banner.

## Acceptance criteria covered

From `docs/product/features/company-data-export.md`:

| AC | Where |
|---|---|
| AC-1 (asking returns 202, nothing changes in the company, and a code goes to the owner's e-mail or WhatsApp) | step 1 → step 2; "Receber código" |
| AC-2 (a `Restricted` member cannot ask: 403) | the section on `/companhia` and this page are owner only; `ForbiddenState` |
| AC-3 (with the right code the request is scheduled for 24 hours later and every owner is told) | "Registrando" → the scheduled view with the date and time; the owners are told by the system |
| AC-4 (a wrong or expired code is `invalid_code`, nothing is scheduled) | the state `invalid_code` |
| AC-5 (a scheduled purge shows `purge_at`; everyone keeps working) | the scheduled view and `purge-banner.md` |
| AC-6 (any owner cancels within 24 hours) | "Cancelar o pedido" |
| AC-7 (another owner asking again: `purge_already_scheduled`) | the state `purge_already_scheduled`; the section on `/companhia` shows the scheduled block instead of the button |
| AC-9 (after 24 hours nobody opens the company, and it cannot be canceled anymore) | the sentence under the scheduled view; the dialog of `purge-banner.md` |
| #22 (a removed company is purged by its owners, from their list of removed companies) | the route `/companhias/removidas/{id}/apagar` |
| AC-8, AC-10, AC-11, AC-12 to AC-16 | the system and `screens/data_export/company-exports.md` |

From `docs/product/features/accounts-without-email.md`: **AC-7** (an owner without e-mail who asks for the code by e-mail gets 422 `invalid` on `channel`, "Você não tem e-mail cadastrado. Receba o código pelo WhatsApp."; by WhatsApp it works): step 1 offers only WhatsApp to such an owner, and the API's message is handled in the states table. **AC-8** (the notices to the owners go by WhatsApp only to an owner without e-mail) is the system's, not a screen's. **AC-25** (an unproven e-mail: by e-mail is 422 "Seu e-mail ainda não foi confirmado. Receba o código pelo WhatsApp."; the dialog offers only WhatsApp) and **AC-31** (an unproven celular: by WhatsApp is 422 "Seu celular ainda não foi confirmado. Receba o código por e-mail."; the dialog offers only e-mail) are the table "An owner with one contact not confirmed" and the states table. **AC-28** and **AC-35** (once proven, the choice is back) need nothing more: the page reads `GET /me`. AC-26, AC-29, AC-30, AC-32, and AC-33 are the system's.

## Open points

- The shape of the purge request in the company's responses and the body of the confirmation are the API's as built (Q55 answered: `purge` is flat, with `requested_by` the user's id and `requested_by_name` the name, `null` if the user was removed).
- A request awaiting its code is not returned by the company, so after the 10 minutes of the code (or a reload without `pedido`) the owner asks again. A request that was replaced by a newer one is not told apart from a wrong code: its confirmation either answers `invalid_code` or answers 200 and never schedules anything, which the "ainda não apareceu" state of "After the code" covers.
- The default channel is WhatsApp, as at sign-up (Q59).
- Keeping both "Remover a companhia" and "Apagar a companhia" (Q58).
- If whoever asked is no longer an owner when the 24 hours end, the request is canceled by the system and the owners are told (AC-8): the page shows nothing for it; the banner disappears (`purge-banner.md`).
