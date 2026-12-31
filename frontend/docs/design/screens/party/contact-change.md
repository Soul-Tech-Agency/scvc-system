# Alterar e-mail ou celular

**Route:** none of its own: a `Dialog` opened from `/perfil` (see `profile.md`) · **Layout:** App (or Bare) · **Users:** every logged-in person · **Permission:** none (actions on one's own user do not depend on company permissions)

Rules: `docs/product/features/contact-change.md` (#2), `backend/crates/party/docs/users.md` (Contact change), `backend/crates/auth/docs/confirmations.md` (Contact change), `backend/crates/auth/docs/codes-and-security.md` (Security rules), `backend/crates/notification/CLAUDE.md` (Templates `ContactChangeCode`). Patterns: `design-system.md` 6.4 (two steps in one dialog), 6.11 (`CodeConfirmation`), 7.7, 7.8, 9.

## Purpose

Change the e-mail or the celular. There is no password: the contact is the way into the account, so a new one takes effect only after the person types a code sent to it. Until then the profile keeps showing the old contact.

One job, two short steps, in a dialog: type the new contact, then type the code that arrived. The primary action of each step is named for what it does: "Receber código", then "Confirmar e-mail" (or "Confirmar celular").

**Adding an e-mail.** An account without e-mail (`accounts-without-email.md`) uses the same dialog, opened by "Adicionar e-mail" on the profile, to **add** one: there is no current e-mail, so the dialog has nothing to show or compare, and the contact is set once the code is confirmed, exactly as a change is. The e-mail can only be added or changed, never removed. The "add" mode is the e-mail version with these differences (everything not listed is the same):

| Part | Add mode (no current e-mail) |
|---|---|
| Step 1 title and description | "Adicionar e-mail" · "Enviaremos um código de 6 dígitos para o e-mail. Ele só vale depois que você digitar o código." |
| Current contact row | not drawn |
| Field | "E-mail" (label), helper "O código será enviado por e-mail." |
| `contact_unchanged` | cannot happen: no comparison with a current e-mail |
| Step 2 title | "Confirme o e-mail" (description as in the change, with the typed address); the link is "Corrigir o e-mail" |
| Step 2 button | "Confirmar e-mail" |
| The note about other devices | the same: "Ao confirmar, você sai dos outros aparelhos em que está conectado. Neste você continua." |
| After the confirmation (profile) | "Código confirmado. Estamos adicionando seu e-mail."; toast "E-mail adicionado."; the hidden status "E-mail adicionado: {e-mail}" |
| Not applied after 15 seconds | the title "Seu e-mail ainda não foi adicionado"; the text "Confirmamos o código, mas a conta continua sem e-mail. Pode ser só uma demora. Se não mudar, outra conta pode ter ficado com o e-mail no meio do caminho, ou você pediu outra troca depois desta: peça de novo."; buttons "Atualizar" and "Adicionar e-mail" |
| Calls | `POST /me/contact-changes` `{ email }` → 202 and `POST /auth/contact-changes` `{ email, code }` → 200, unchanged |

The dialog's prop `current` is `null` in this mode (the profile passes the e-mail it read, `null` here).

**Confirming the current e-mail.** An e-mail that was never proven (`email_proven: false` in `GET /me`; a WhatsApp sign-up's e-mail, `accounts-without-email.md` slice 3) does not log in. The profile's "Confirmar e-mail" opens this dialog in its "confirm" mode: the code goes to the current e-mail, and once it is typed the e-mail is proven and logs in from then on (AC-14). There is nothing to type in step 1, because the e-mail is the one the account has; to use another one, the person closes the dialog and uses "Alterar e-mail". The "confirm" mode is the e-mail version with these differences (everything not listed is the same):

| Part | Confirm mode (current e-mail, not proven) |
|---|---|
| Step 1 title and description | "Confirmar e-mail" · "Enviaremos um código de 6 dígitos para {e-mail}. Até você confirmar, entre pelo WhatsApp." ({e-mail} is the current one, as the profile shows it) |
| Current contact row | not drawn (the description names the e-mail) |
| Field | none: step 1 is the description, the note about other devices, the link "Já tenho um código", and the buttons "Cancelar" and "Receber código"; focus goes to "Receber código" when the dialog opens. The code is never asked just by opening the dialog |
| `contact_unchanged` | cannot happen: the API never answers it for the current unproven e-mail |
| `contact_in_use` | cannot happen in practice (an e-mail stays unique among users); if it comes, the `Alert` destructive in the step with the API's message |
| Step 2 title and description | "Confirme o e-mail" · "Enviamos um código de 6 dígitos para {e-mail}. O código vale por 10 minutos." |
| Step 2 links | "Pedir novo código" only; no "Corrigir o e-mail" (there is nothing to correct) |
| "Já tenho um código" | goes to step 2 with the same title and description, and **no contact field**: the e-mail is known. Focus on the code's first slot |
| Step 2 button | "Confirmar e-mail" |
| The note about other devices | the same: "Ao confirmar, você sai dos outros aparelhos em que está conectado. Neste você continua." |
| After the confirmation (profile) | the profile polls `GET /me` until `email_proven` is `true` (the e-mail does not change); the alert "Código confirmado. Estamos confirmando seu e-mail."; then the badge and the helper go away, the toast "E-mail confirmado. Agora você também pode entrar com ele.", and the hidden status says the same |
| Not applied after 15 seconds | the title "Seu e-mail ainda não foi confirmado"; the text "Confirmamos o código, mas o e-mail continua sem confirmação. Pode ser só uma demora. Se não mudar, você pode ter pedido outra troca de e-mail depois desta: peça a confirmação de novo."; buttons "Atualizar" and "Confirmar e-mail" |
| Wrong, expired, or replaced code | `invalid_code` as in 6.11; the e-mail stays unproven |
| Calls | `POST /me/contact-changes` `{ email: <current> }` → 202 and `POST /auth/contact-changes` `{ email: <current>, code }` → 200, the same calls as a change (the route proposed in `backend/crates/party/docs/users.md`, Contact change; if `backend-dev` chooses another, only the calls change) |

**Confirming the current celular.** A celular that was never proven (`phone_proven: false`; an e-mail sign-up's celular, `accounts-without-email.md` slice 4) does not log in. The profile's "Confirmar celular" opens this dialog in its "confirm" mode for the celular: the code goes by WhatsApp to the current celular, and once it is typed the celular is proven and logs in from then on (AC-21). It is the e-mail confirm mode above with the celular in place of the e-mail, and these texts:

| Part | Confirm mode (current celular, not proven) |
|---|---|
| Step 1 title and description | "Confirmar celular" · "Enviaremos um código de 6 dígitos pelo WhatsApp para {celular}. Até você confirmar, entre pelo e-mail." ({celular} as the profile shows it, "(14) 98888-7777") |
| `contact_unchanged` | cannot happen: the API never answers it for the current unproven celular (AC-21) |
| `contact_in_use` | cannot happen in practice (the celular stays unique among users); if it comes, the `Alert` destructive with the API's message |
| Step 2 title and description | "Confirme o celular" · "Enviamos um código de 6 dígitos pelo WhatsApp para {celular}. O código vale por 10 minutos." |
| Step 2 links | "Pedir novo código" only; no "Corrigir o celular" |
| Step 2 button | "Confirmar celular" |
| After the confirmation (profile) | polls `GET /me` until `phone_proven` is `true`; the alert "Código confirmado. Estamos confirmando seu celular."; then the toast "Celular confirmado. Agora você também pode entrar com ele." |
| Not applied after 15 seconds | the title "Seu celular ainda não foi confirmado"; the text "Confirmamos o código, mas o celular continua sem confirmação. Pode ser só uma demora. Se não mudar, você pode ter pedido outra troca de celular depois desta: peça a confirmação de novo."; buttons "Atualizar" and "Confirmar celular" |
| Wrong, expired, or replaced code | `invalid_code` as in 6.11; the celular stays unproven |
| Calls | `POST /me/contact-changes` `{ phone: <current> }` → 202 and `POST /auth/contact-changes` `{ phone: <current>, code }` → 200 |

The dialog's prop `mode` is `change`, `add`, or `confirm`; the profile picks it from `email` and `email_proven` for the e-mail, and from `phone_proven` for the celular (`confirm` when it is `false`, `change` otherwise).

Why a dialog and not a page: it is one short task with one field per step (6.4: at most 4 fields), and it belongs to the profile it changes. Closing it loses nothing that cannot be typed again (see "Closing and coming back").

## Flow

```mermaid
flowchart TD
    A["/perfil: Alterar (e-mail ou celular)"] --> B["Passo 1: novo contato"]
    B -->|"Receber código"| C["POST /me/contact-changes (202)"]
    C -->|"422 contact_unchanged, contact_in_use, invalid"| B
    C -->|"429 ou rede"| B
    C -->|"202"| D["Passo 2: código"]
    B -->|"Já tenho um código"| D2["Passo 2: contato e código"]
    D -->|"Corrigir o e-mail"| B
    D -->|"Pedir novo código"| C
    D --> E["POST /auth/contact-changes"]
    D2 --> E
    E -->|"422 invalid_code"| D
    E -->|"200: outros aparelhos saem"| F["fecha o diálogo; o perfil mostra Atualizando"]
    F --> G{"GET /me traz o contato novo? (até 15 s)"}
    G -->|"sim"| H["perfil com o contato novo; toast"]
    G -->|"não"| I["aviso: a troca ainda não apareceu"]
```

## Layout

Step 1, e-mail (desktop; the celular is the same with its own texts):

```
+--------------------------------------------------+
| Alterar e-mail                              [x]  |
| Enviaremos um código de 6 dígitos para o novo    |
| e-mail. O e-mail só muda depois que você digitar |
| o código.                                        |
|                                                  |
| E-mail atual    lauro@fazenda.com.br             |
|                                                  |
| Novo e-mail                                      |
| [____________________________________]           |
| O código será enviado por e-mail.                |
|                                                  |
| (i) Ao confirmar, você sai dos outros aparelhos  |
|     em que está conectado. Neste você continua.  |
|                                                  |
| Já tenho um código                               |
|                [ Cancelar ] [ Receber código ]   |
+--------------------------------------------------+
```

Step 2, after the code was asked:

```
+--------------------------------------------------+
| Confirme o novo e-mail                      [x]  |
| Enviamos um código de 6 dígitos para             |
| novo@fazenda.com.br. O código vale por 10        |
| minutos.                                         |
|                                                  |
| Código de 6 dígitos                              |
| [ ][ ][ ][ ][ ][ ]                               |
| Ao digitar o último número, confirmamos sozinhos.|
|                                                  |
| Pedir novo código em 0:45                        |
| Corrigir o e-mail                                |
|              [ Cancelar ] [ Confirmar e-mail ]   |
+--------------------------------------------------+
```

Step 2 reached by "Já tenho um código" has the same layout with one more field above the code, "Novo e-mail" (or "Novo celular"), and no "Corrigir o e-mail" link. It has the same title as the other path, but its description cannot name the contact, because the person has not typed it yet (the texts are in the table below). Focus goes to that field, not to the first slot of the code: the contact comes first, and the person goes on to the code with Tab or a tap.

The celular version of step 1 has the title "Alterar celular", the description "Enviaremos um código de 6 dígitos por WhatsApp para o novo celular. O celular só muda depois que você digitar o código.", the current value "Celular atual (14) 99999-1111", the field "Novo celular", and the helper "O código será enviado por WhatsApp."

In step 2 of the celular, the description is "Enviamos um código de 6 dígitos por WhatsApp para (14) 97777-6666. O código vale por 10 minutos.", the title "Confirme o novo celular", the link "Corrigir o celular", and the button "Confirmar celular".

**The description of step 2, by path** (the verbs are the same as in 6.11: it says what the request did, never that the code arrived):

| Path | E-mail | Celular |
|---|---|---|
| Code asked in this dialog (the contact is known, shown in its masked form for the celular) | "Enviamos um código de 6 dígitos para novo@fazenda.com.br. O código vale por 10 minutos." | "Enviamos um código de 6 dígitos por WhatsApp para (14) 97777-6666. O código vale por 10 minutos." |
| "Já tenho um código" (the contact is typed in the step) | "Enviamos um código de 6 dígitos para o novo e-mail. O código vale por 10 minutos." | "Enviamos um código de 6 dígitos por WhatsApp para o novo celular. O código vale por 10 minutos." |

In the second path the field keeps the helper "Digite o mesmo e-mail para o qual pedimos o código." (celular: "Digite o mesmo celular para o qual pedimos o código."), as in "Fields".

`sm:max-w-lg` (a dialog with a form, 2.3). The result of success is not a step of the dialog: it closes and the profile shows it.

## Components

`Dialog` (`ContactChangeDialog`, in `features/party/components`), `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Input` (e-mail), `PhoneInput`, `CodeConfirmation` (6.11, which holds `CodeInput`), `LabeledValue` (current contact), `Alert`, `Button`, `Spinner`.

The dialog takes one prop, the channel (`email` or `phone`), and the person's current contact to compare and show.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Novo e-mail | `type="email"`, `inputMode="email"`, `autocomplete="off"` (the browser would offer the current one), trimmed | none | yes | empty; autofocus | "Informe o novo e-mail." · "Confira o e-mail. Exemplo: nome@empresa.com.br." · same as the current: "Este já é o seu contato atual." | `email` of `POST /me/contact-changes` (lowercase) |
| Novo celular | `PhoneInput` (7.7), `autocomplete="off"` | `(00) 00000-0000` or `(00) 0000-0000` | yes | empty; autofocus | "Informe o celular com DDD." · "Confira o telefone. Exemplo: (14) 99999-9999." · same as the current: "Este já é o seu contato atual." | `phone` of `POST /me/contact-changes` (`+55…`) |
| Código de 6 dígitos | `CodeInput` (joined slots, 7.9) inside `CodeConfirmation` | 6 digits | yes | empty; focus when the step opens, except after "Já tenho um código", where the contact field above it is the first control and takes the focus | as in 6.11 | `code` of `POST /auth/contact-changes` |

A request carries exactly one of `email` or `phone`, the one of the dialog's channel (neither, both, or any other field is a 400 `bad_request`). The confirmation carries the same one, `email` or `phone`, with the new contact, plus `code` (`ConfirmEmailBody`, `ConfirmPhoneBody`; also exactly one of the two). The API accepts the phone masked or as `+55…`. In the "Já tenho um código" variant the contact must be the one the newest code went to: a different one gets `invalid_code` without counting an attempt, so that field has the helper "Digite o mesmo {e-mail / celular} para o qual pedimos o código."

Comparing with the current contact before sending (same normalization as the API) saves a request and shows the same text the API would: "Este já é o seu contato atual." The API stays the authority.

## Actions

| Action | What it does | Call |
|---|---|---|
| Receber código (step 1 submit; Enter) | validates, asks the code. On 202 goes to step 2 with the `destination` the response returned (normalized), and starts the 60-second wait before the code can be asked again | `POST /me/contact-changes` `{ email }` or `{ phone }` (`party_user_request_contact_change`) → 202 `{ data: { id, channel, destination, created_at } }`, `channel` being `email` or `whatsapp`. A new request replaces the pending one of the same channel. Above 1 code per minute or 5 per hour for the same contact the answer is the same and nothing is sent |
| Já tenho um código (link, step 1) | goes to step 2 asking also for the new contact; for someone who left the page, lost the tab, or closed the dialog after the code was asked | none |
| Confirmar e-mail / Confirmar celular (step 2 submit; also automatic on the 6th digit) | sends the new contact and the code. On 200: the dialog closes, the profile starts the refresh described in "After the confirmation" | `POST /auth/contact-changes` `{ email, code }` or `{ phone, code }` (`auth_login_code_confirm_contact_change`) → 200 `{ data: { channel, destination } }`; needs the session cookie, whose session is the one that stays |
| Pedir novo código | asks for the same change again (the new request replaces the pending one and its code), restarts the 60-second wait; toast and helper as in 6.11 | `POST /me/contact-changes`, same body → 202 |
| Corrigir o e-mail / Corrigir o celular (step 2, link) | back to step 1 with the typed value; a new request replaces the earlier one, and a line under the field says "O código enviado antes deixa de valer." | none |
| Cancelar, `X`, Esc | closes the dialog, with no question. While a code is asked ("Pedindo código…", or "Pedir novo código") or checked ("Confirmando…"), "Cancelar" is off and `X` and Esc do nothing: the code would still go out, or the contact still change, for a person who thinks they gave up | none |

### After the confirmation

The API answers 200 as soon as the code matches; the contact itself changes a moment later, when `party` handles the event (feature, AC-5: "the profile shows the new contact shortly after"). Every other session of the person ends at that point; the current one stays.

1. The dialog closes. In the profile, the contact's row shows an `Alert` (`info`, `role="status"`, with `Spinner`): "Código confirmado. Estamos atualizando seu e-mail." The old value stays on the row.
2. The profile asks `GET /me` again every 1.5 seconds, up to 10 times (about 15 seconds).
3. When `GET /me` returns the new contact: the alert goes away, the row shows the new contact, the user menu updates, and a toast says "E-mail alterado." (or "Celular alterado."). The toast fires when the profile really shows the new value, never before. A visually hidden polite status says it too, with the new value as the profile shows it: "E-mail atualizado para nova@fazenda.com.br" or "Celular atualizado para (14) 97777-6666".
4. If it does not change after the 10 tries, the alert becomes `warning`, with the same two buttons and the same causes for both contacts; only the nouns change:

| | E-mail | Celular |
|---|---|---|
| Title | "Seu e-mail ainda não mudou" | "Seu celular ainda não mudou" |
| Text | "Confirmamos o código, mas o e-mail continua {e-mail atual}. Pode ser só uma demora. Se não mudar, outra conta pode ter ficado com o novo e-mail no meio do caminho, ou você pediu outra troca depois desta: peça a troca de novo." | "Confirmamos o código, mas o celular continua {celular atual}. Pode ser só uma demora. Se não mudar, outra conta pode ter ficado com o novo celular no meio do caminho, ou você pediu outra troca depois desta: peça a troca de novo." |
| Buttons | "Atualizar" (asks `GET /me` once more) and "Alterar e-mail" (reopens step 1) | "Atualizar" and "Alterar celular" (reopens step 1) |

{celular atual} is written as the profile shows it, "(14) 99999-1111". The two causes are the ones `openapi.json` gives for a 200 that changes nothing: the contact was taken by another account meanwhile (AC-9), or a newer request replaced this one. In both the API drops the change and the person keeps the old contact.

The other devices find out on their next request (a 401, which sends them to `/entrar?motivo=sessao`). `sessions.md` needs no change: the list will simply show one session.

### Closing and coming back

Nothing about the pending change is kept by the screen, and the API has no route to read it. The code stays valid for 10 minutes after it was sent, so a person who closed the dialog, reloaded, or came back from reading the WhatsApp message uses "Já tenho um código": new contact plus code, as in step 2. A person who asks the change again before that gets a new code, and the earlier one stops working (AC-8: only the last request's code works).

## States and texts

| State | What the user sees |
|---|---|
| Step 1, ready | as in the layout |
| Asking the code | the button "Pedindo código…" with `Spinner`; the field disabled |
| 422 `contact_unchanged` | `FieldError` under the field: the API's message "Este já é o seu contato atual."; focus on the field |
| 422 `contact_in_use` | `FieldError` under the field: the API's message "Este e-mail ou telefone já está em uso por outra conta."; focus on the field. Nothing was sent |
| 422 `invalid` (`field` is `email` or `phone`) | `FieldError` with the API's message under the field |
| Step 2, waiting for the code | as in the layout; the countdown "Pedir novo código em 0:45" |
| Verifying | the slots disabled, the button "Confirmando…" with `Spinner`; after 3 seconds, the text of 6.11 |
| Wrong, expired, or used code (`invalid_code`) | as in 6.11: the slots clear, focus to the first slot, the message with its fallback, after the third wrong attempt the line about the five errors, and after a slow refusal the reason of the wait |
| 429 `too_many_requests` (both `POST /me/contact-changes` and `POST /auth/contact-changes` share the budget of `/auth/*` and `POST /users`, 20 per minute per IP) | `Alert` destructive in the step: "Muitas tentativas. Aguarde um minuto." |
| 404 `not_found` (the user no longer exists) or 403 `forbidden` | the global handling (section 9) |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| 401 | the session ended while the dialog was open: the global handling of section 9 |
| Applying the change | the profile alert described above |
| Change not applied | the profile warning described above |
| Success | the toast "E-mail alterado." or "Celular alterado." |
| Loading, empty, no permission | not applicable |

The screen never says the code was "enviado" as a fact. A code can be missing without any error (the API answers 202 and sends nothing above 1 per minute or 5 per hour for the same destination, AC-12), so the description says "Enviamos um código…" as the request's purpose and the helper under the code field explains the sending limits after the first resend (6.11).

## Responsive

360 px: the dialog is full width at the bottom, with rounded top corners, fields `h-11`, the six joined slots 44 px each (264 px in all, no gaps, as in `confirm.md`); the footer stacks with the confirm button on top and "Cancelar" under it (6.4). The "Já tenho um código" and "Corrigir…" links are 44 px high. With the on-screen keyboard open the dialog scrolls inside itself; the focused field is never hidden.

## Accessibility

- `role="dialog"` with the step's title as its name and the description as its description; the title changes with the step, and a visually hidden polite status announces "Passo 2 de 2" and, for a first request, "Código pedido para {novo contato}".
- Focus: the first field when the dialog opens; when step 2 opens, the first control of the step, which is the code's first slot after a request made here and the contact field ("Novo e-mail" or "Novo celular") after "Já tenho um código"; back to the field on "Corrigir"; to the "Alterar e-mail" button of the profile when the dialog closes.
- The code field is labelled "Código de 6 dígitos", `autocomplete="one-time-code"`, paste and the phone's suggestion work. The automatic submit is announced by its helper before it happens.
- The error is tied to the field with `aria-describedby`, shown with an icon and text. The countdown is `aria-hidden` and re-announced every 10 seconds (6.11).
- The progress alert in the profile is a polite status; the warning is `role="status"` too (it is not an error of an action just taken) and carries a title and two real buttons.

## Acceptance criteria covered

From `docs/product/features/contact-change.md`:

| AC | Where |
|---|---|
| AC-1 (202, the profile still shows the old e-mail, the code goes to the new address) | Receber código → step 2; the profile row keeps the old value until `GET /me` changes |
| AC-2 (the code goes by WhatsApp to a new phone) | the celular version: helper "O código será enviado por WhatsApp." |
| AC-3 (`contact_in_use`) | the state table; the message under the field, nothing sent |
| AC-4 (`contact_unchanged`) | client comparison and the API's message |
| AC-5 (200, other sessions end, the current stays, the profile changes shortly after) | the info in step 1, "After the confirmation" |
| AC-6 (wrong or expired code, 5 attempts) | 6.11 and the state table |
| AC-8 (two requests, only the last code works) | "Corrigir…" and "Pedir novo código" replace the pending change; the line "O código enviado antes deixa de valer." |
| AC-9 (the contact was taken meanwhile; the user keeps the old one) | the profile warning after the 15 seconds |
| AC-12 (1 per minute, 5 per hour) | the 60-second wait and the hourly helper; the screen never claims delivery |
| accounts-without-email AC-14 ("Confirmar e-mail" sends the code to the current e-mail; once typed, the e-mail is proven, the other sessions end, and the profile reads "E-mail confirmado. Agora você também pode entrar com ele."; a wrong, expired, or replaced code keeps it unproven) | "Confirming the current e-mail" above |
| accounts-without-email AC-15 (a contact change to an e-mail proves the new one) | no change to the dialog: after a change or an add, `GET /me` answers `email_proven: true` and the profile shows no badge |
| accounts-without-email AC-21 ("Confirmar celular" sends a WhatsApp code to the current celular; once typed, the celular is proven, the other sessions end, and the profile reads "Celular confirmado. Agora você também pode entrar com ele."; never `contact_unchanged`) | "Confirming the current celular" above |
| accounts-without-email AC-22 (a contact change to a celular proves the new one) | no change to the dialog: after a change, `GET /me` answers `phone_proven: true` and the profile shows no badge |
| accounts-without-email AC-5 (the profile of an account without e-mail shows "Sem e-mail" with "Adicionar e-mail"; adding one sends the code to it and, once confirmed, sets it, as a contact change does) | "Adding an e-mail" above, and `profile.md` |
| AC-7, AC-10, AC-11 | no interface: the code cannot open a session, a login code reaches the new contact afterwards, and the audit of the contact change has no company, so no audit screen shows it (see `screens/audit/change-records.md`) |

## Open points

- The two bodies and the two responses are confirmed in `openapi.json`: `{ email }` or `{ phone }` and `{ id, channel, destination, created_at }` for the request; `{ email, code }` or `{ phone, code }` and `{ channel, destination }` for the confirmation. This dialog uses a field per channel (`type="email"` or `PhoneInput`), chosen by the button that opened it, so it does not use `ContactInput` and the "@" rule (Q62) does not apply here.
- `contact_in_use` tells a logged-in person that an e-mail or number has an account. The feature asks for it (AC-3), and the public screens never do. It may be worth a look from `security-qa`: the limits of AC-12 cap the codes, not the number of questions a session can ask.
- A person who lost the old contact can use this dialog as long as they are still logged in and own the new contact. A person who lost both and is logged out has no way back until the platform admin exists (#23); the screens show no support contact (Q12).
- The 15-second wait is a guess about how fast the event reaches `party`; the outbox dispatcher wakes at once and polls every 5 seconds, so the common case is under 2 seconds.
