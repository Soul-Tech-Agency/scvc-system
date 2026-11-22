# Own account purge (apagar minha conta)

## Purpose, users, route

- **Purpose:** a user asks to delete their own account for good. A code sent to their own e-mail or WhatsApp confirms the request; the account is then deleted 24 hours later, and until then the user can cancel it.
- **Users:** every logged-in user, desktop or phone.
- **Where:** the card "Excluir conta" of `/conta` (`party/my-account.md`, which now points here), a persistent banner in both layouts (app and account) while the purge is scheduled, and the code message (e-mail and WhatsApp).
- **Rules:** `backend/crates/party/CLAUDE.md` (Purging one's own account, user usecases), `backend/crates/auth/CLAUDE.md` (User purge confirmation), `backend/crates/notification/CLAUDE.md` (Templates, `UserPurgeCode`). Decided 2026-11-22 (board question 7 and its follow-up): code, then 24 hours, cancelable, like the company purge. Settles Q8 for the screen: the card offers the purge; `DELETE /me` is not offered (Q52).
- **API** (rows marked **no** are gaps, Q53):

| Use | Call | In `openapi.json`? |
|---|---|---|
| Read the user and their scheduled purge | `GET /me`, with `purge_request` `{ id, status: "scheduled", purge_at }` or `null` | `GET /me` yes; `purge_request` **no** |
| Ask for the purge | `POST /me/purge { channel: "email" \| "whatsapp" }`, 202 with the request `{ id, status: "awaiting_code", channel }` | path yes, but today it answers 200 and deletes at once, with no body: **no** |
| Confirm with the code | `POST /auth/user-purge-confirmations { purge_request_id, code }` | **no** |
| Cancel | `POST /me/purge/cancel` | **no** |

The purge request id from the 202 lives in memory only (13.3), like the contact and channel of other code steps. A reload during the code step returns to the card; asking again replaces the request awaiting a code, so nothing is lost.

## Flow

```mermaid
flowchart TD
  A[Card Excluir conta] -->|Apagar minha conta| B[Step 1: what happens, where to get the code]
  B -->|Enviar código: POST /me/purge 202| C[Step 2: CodeStep]
  B -->|422 sole_owner| B
  B -->|422 purge_already_scheduled| S
  C -->|POST /auth/user-purge-confirmations ok| S[Scheduled: banner and card with date and time]
  C -->|422 invalid_code| C
  C -->|Reenviar: POST /me/purge again, new request id| C
  C -->|Voltar| B
  C -->|Fechar the dialog| X[Request stays awaiting a code; harmless]
  S -->|Cancelar exclusão: POST /me/purge/cancel| A
  S -->|24 h pass| P[Account deleted: next request is 401, login page]
  S -->|at 24 h the user is the only owner of a company| A2[Request canceled by the system; banner disappears]
```

## Card "Excluir conta" on `/conta`

Replaces the "Delete account" section of `my-account.md`. The card keeps its place (last, `border-destructive`, icon `AlertTriangle` + title).

**No request:**

```
| (!) Excluir conta                                                   |
| Seus dados pessoais são apagados e você perde o acesso a todas as   |
| empresas. Você tem 24 horas para desistir.                          |
|                                             [Apagar minha conta]    |
```

**Scheduled** (`GET /me` returns `purge_request`):

```
| (!) Excluir conta                                    [Exclusão agendada] |
| Sua conta será apagada em 23/11/2026 às 14:30.                      |
| Até lá, você pode usar o sistema normalmente e cancelar o pedido.    |
|                                             [Cancelar exclusão]     |
```

| Element | Text (provisional) | Notes |
|---|---|---|
| Title | Excluir conta | `h2` |
| Text, no request | Seus dados pessoais são apagados e você perde o acesso a todas as empresas. Você tem 24 horas para desistir. | |
| Button, no request | Apagar minha conta | `destructive outline`; opens the dialog |
| Badge, scheduled | Exclusão agendada | `info`, icon `Clock` |
| Text, scheduled | Sua conta será apagada em {dd/MM/yyyy} às {HH:mm}. | Brasília time, from `purge_at` |
| Help, scheduled | Até lá, você pode usar o sistema normalmente e cancelar o pedido. | muted |
| Button, scheduled | Cancelar exclusão | `outline` (not destructive: it is the safe action) |

## Dialog: ask for the purge (`ResponsiveDialog`, two steps)

### Step 1, "Apagar sua conta?"

```
Apagar sua conta?
+-- (!) ------------------------------------------------------------+
| Seus dados pessoais são apagados e você perde o acesso a todas as  |
| empresas. Depois disso, não dá para voltar.                        |
+--------------------------------------------------------------------+
Depois de confirmar com o código, você ainda tem 24 horas para
cancelar. Se até lá você for o único dono de alguma empresa, o pedido
é cancelado.
O que você registrou nas empresas continua com elas, sem o seu nome.

Onde você quer receber o código?
(o) E-mail     a•••@gmail.com
( ) WhatsApp   (14) •••••-9999

                               [Cancelar]  [Enviar código]
```

| Element | Text (provisional) |
|---|---|
| Title | Apagar sua conta? |
| Warning `Alert` (destructive, `AlertTriangle`) | Seus dados pessoais são apagados e você perde o acesso a todas as empresas. Depois disso, não dá para voltar. |
| Text | Depois de confirmar com o código, você ainda tem 24 horas para cancelar. Se até lá você for o único dono de alguma empresa, o pedido é cancelado. |
| Text | O que você registrou nas empresas continua com elas, sem o seu nome. |
| Field | Onde você quer receber o código? (`RadioGroup`: "E-mail" with the masked e-mail, "WhatsApp" with the masked phone; default E-mail) |
| Validation | Escolha onde receber o código. |
| Buttons | Cancelar (default focus) · Enviar código (`destructive`) |

The sentence "O que você registrou nas empresas continua com elas, sem o seu nome." states the anonymization of the user's records in the companies (party and audit docs: records stay, the person is anonymized). If the user prefers not to mention it, drop the line (approval list, item U-6).

The destination is always the user's own contact (the API decides); the screen only shows it masked (`maskContact`, 13.2). The call: `POST /me/purge { channel }`. The `sole_owner` check runs here, so the user learns it before any code is sent.

### Step 2, "Confirme com o código"

The shared `CodeStep` (13.2): "Enviamos um código para {destino mascarado}. Vale por 10 minutos." On the 6th digit: `POST /auth/user-purge-confirmations { purge_request_id, code }` (200 `{ data: { purge_request_id, confirmed_at } }` or 422 `invalid_code`).

- "Reenviar código" runs `POST /me/purge { channel }` again (answers 202 with the request awaiting the code): the API replaces the request awaiting a code, and the new request's id replaces the one in memory (only the newest code works). Past the send limit (5 per hour per destination) a resend may send nothing and the old code stops working; the screen shows the hint "Se o código não chegar, aguarde alguns minutos antes de pedir outro." under "Reenviar código" (provisional, U-8).
- "Voltar" returns to step 1 (to choose the other channel).
- Closing the dialog leaves the request awaiting a code. Nothing happens to the account; the card shows its "no request" state (the API returns only a scheduled request) and asking again replaces it.
- Success: the dialog closes, toast "Pedido confirmado. Sua conta será apagada em 24 horas." Scheduling follows an event, so `GET /me` is refetched every 2 s, up to 10 s, until `purge_request` appears; meanwhile the card shows "Agendando a exclusão..." (`aria-live="polite"`). If it doesn't appear in 10 s: warning `Alert` in the card "Não foi possível confirmar o agendamento agora. Atualize a página em instantes." (the confirmation was accepted; the event may be late). Focus goes to "Cancelar exclusão" once it appears.

## Cancel (`ConfirmDialog`, level 1)

| Element | Text (provisional) |
|---|---|
| Title | Cancelar a exclusão da sua conta? |
| Description | Sua conta continua ativa e nada é apagado. |
| Buttons | Voltar (default focus) · Cancelar exclusão |
| Toast on success | Exclusão cancelada. Sua conta continua ativa. |

`POST /me/purge/cancel` (200 with the canceled request; 404 `not_found` when there is nothing to cancel); then `GET /me` and the banner refetch. Reached from the card and from the banner.

## Banner while scheduled

`GET /me` carries `purge_request` (Q53), so both layouts (the app with sidebar and the account layout of `/conta`, `/empresas/nova`) show a persistent `Alert` (destructive, icon `Clock`) under the header, above the company purge banner of 3.3 when both exist:

```
(clock) Sua conta será apagada em 23/11/2026 às 14:30.        [Cancelar exclusão]
```

| Element | Text (provisional) |
|---|---|
| Banner | Sua conta será apagada em {dd/MM/yyyy} às {HH:mm}. |
| Button | Cancelar exclusão (opens the cancel `ConfirmDialog`) |

- Not dismissible: it shows on every page until the purge or the cancel.
- `role="status"` on first render only (not re-announced on navigation).
- The banner reads the same `GET /me` query the user menu uses (`staleTime` 30 s), so no extra call.
- When the system cancels the request at the end (the user became the only owner of a company), the next `GET /me` has no `purge_request` and the banner disappears. Telling the user why is Pending 2 of party (no notice is sent until decided).

## After the purge

The session ends with the account: the next request gets 401 and the user goes to `/entrar` (7.2) with no toast (nothing in memory survives). A login attempt with that e-mail or phone gets the usual 202 and no code (the API never says whether a contact exists), and the contact is free for a new sign-up. Nothing to design beyond that.

## Code message (template `UserPurgeCode`)

Same shape as `CompanyPurgeCode`. Plain UTF-8 text; `{code}` and `{app_name}` as in the other templates. **Approved by the user on 2026-11-22** (U-1, U-2); the canonical texts are in Templates in `backend/crates/notification/CLAUDE.md`.

| Channel | Text |
|---|---|
| `Email` | Subject: `Código para apagar sua conta: {code}`. Body: `Use o código {code} para confirmar o pedido para apagar sua conta no {app_name}. Ele vale por 10 minutos. Depois de confirmado, sua conta será apagada em 24 horas, e até lá você pode cancelar o pedido no {app_name}. Se você não fez esse pedido, ignore esta mensagem: sua conta continua como está.` |
| `WhatsApp` | `{code} é o seu código para confirmar o pedido para apagar sua conta no {app_name}. Vale por 10 minutos. Não compartilhe este código.` |

## Notices (templates `UserPurgeScheduled`, `UserPurgeCanceled`)

Decided by the user on 2026-11-22: when the purge is scheduled, a notice goes to every contact on file (e-mail and WhatsApp), including the previous contact when it changed recently; the cancel notice goes to the same contacts. Same shape as `CompanyPurgeScheduled` and `CompanyPurgeCanceled`: one text for both channels, plain UTF-8; `{purge_on}` and `{purge_time}` are the date (`dd/MM/yyyy`) and time (`HH:mm`, Brasília) of `purge_at`. **All texts below are provisional, for user approval (U-9 to U-11).**

**U-9, purge scheduled** (`Email` and `WhatsApp`):

- Subject: `Sua conta será apagada em {purge_on}`
- Body: `Foi pedido para apagar sua conta no {app_name}. Ela será apagada em {purge_on} às {purge_time}. Para cancelar, entre no {app_name} até lá, abra Minha conta e toque em Cancelar exclusão. Depois disso, não será possível recuperar a conta.`

**U-10, purge canceled** (`Email` and `WhatsApp`):

- Subject: `Pedido para apagar sua conta cancelado`
- Body: `O pedido para apagar sua conta no {app_name} foi cancelado. Sua conta continua ativa e nada foi apagado.`
- Without a user action (the system canceled because the user became the only owner of a company): `O pedido para apagar sua conta no {app_name} foi cancelado, porque você passou a ser o único dono de uma empresa. Sua conta continua ativa e nada foi apagado.`

**U-11, final text of `purge_already_scheduled`** (replaces "Sua conta já está marcada para ser apagada."; shown in the toast of the error mapping): `Sua conta já será apagada em {purge_on}. Para manter a conta, cancele a exclusão em Minha conta.` The API's text has no placeholders today; if it can't carry the date, the short form is `Sua conta já está marcada para ser apagada. Para mantê-la, cancele a exclusão em Minha conta.`

Note for the user: a previous contact receives the same text but may have no way to log in to cancel; see question below.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Onde você quer receber o código? | `RadioGroup` E-mail / WhatsApp | none | yes | E-mail | "Escolha onde receber o código." | `channel` (`email`, `whatsapp`) |
| Código de 6 dígitos | `InputOTP` (`CodeStep`) | 6 digits | yes | empty | "Digite os 6 números do código." | `code` |

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `sole_owner` | `Alert` destructive in step 1, the API's text ("Você é o único dono da empresa {nome}. Defina outro dono antes de excluir sua conta.", every name when several); the dialog stays on step 1 and "Enviar código" stays enabled. A link "Ver membros da empresa" only when the active company is the one named (as in `my-account.md`) |
| 422 `purge_already_scheduled` | the dialog closes, toast with the API's text ("Sua conta já está marcada para ser apagada.", provisional in party Pending 2), and `GET /me` refetches so the card and banner show the date |
| 422 `invalid_code` | under the slots (API text, Q17); cleared and refocused |
| 400 `bad_request` (unknown `channel`) | generic error toast with the API's message; unreachable in practice because the radio group only sends `email` or `whatsapp` |
| 429 | `Alert` in the dialog: "Muitas tentativas. Aguarde um minuto." |
| 502 `gateway_error` (code not sent) | toast with the API's message and "Tentar de novo" (resends step 1) |
| 404 `not_found` on cancel (nothing to cancel: already canceled or already purged) | toast with the API's message; `GET /me` refetches and the card and banner show the real status |
| Confirm answers 200 but the request was canceled or replaced meanwhile | Confirm never answers 404. The 200 is not proof of scheduling, so after it the screen re-reads `GET /me` (the polling of "Step 2") and shows the real status; if `purge_request` never appears, the warning "Não foi possível confirmar o agendamento agora..." covers it |
| 409 `conflict` | `Alert` with "Recarregar" |

## States

| State | Text |
|---|---|
| Loading | the card's `Skeleton` (from the page) |
| Sending the code | "Enviar código" shows a spinner and "Enviando..." |
| Confirming | `CodeStep`'s "Confirmando..." |
| Scheduling (after the code) | "Agendando a exclusão..." in the card |
| Canceling | "Cancelar exclusão" shows a spinner and "Cancelando..." |
| Not available yet (endpoints missing, Q53) | the card keeps today's text and the button is hidden; "Apagar minha conta" ships with the endpoints |

## Responsive and accessibility

- 360 px: the dialog is a bottom drawer; the radio options are full-width cards of 44 px; the banner wraps the text and puts "Cancelar exclusão" under it, full width.
- The destructive button is never the default focus; after the code, focus moves to "Cancelar exclusão" in the card.
- The date and time are written as text (no relative "em 23 horas"), so a screen reader reads them as shown; the badge has icon + text.
- Paste allowed in the code slots (3.3.8); "Reenviar código" in the same place as on every code screen (3.2.6).

## Texts to approve (U-1 to U-7)

U-1 the e-mail (subject and body) and U-2 the WhatsApp message: approved on 2026-11-22. Still to approve: U-3 the card texts, U-4 the dialog texts (step 1, success toast, scheduling warning), U-5 the cancel dialog and its toast, U-6 the line about records staying in the companies "sem o seu nome", U-7 the banner. `purge_already_scheduled` stays as party Pending 2 has it. New: U-8, the resend hint in step 2 (provisional); U-9 to U-11, the scheduled and canceled notices and the final `purge_already_scheduled` text (provisional).

## Questions

Q52 (offer `DELETE /me` too?), Q53 (endpoints and `purge_request` in `GET /me`), Q17 (`invalid_code` text).
