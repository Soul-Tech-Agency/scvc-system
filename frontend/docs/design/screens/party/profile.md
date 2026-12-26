# Meu perfil

**Route:** `/perfil` · **Layout:** App (or Bare when there is no active company) · **Users:** every logged-in person · **Permission:** none (actions on one's own user do not depend on company permissions)

Rules: `backend/crates/party/docs/users.md` (User entity, User usecases: get, update, remove, request_contact_change; Contact change; Routes), `docs/product/features/contact-change.md`. Patterns: `design-system.md` 3.5 (Settings), 6.3, 6.4, 6.5, 7.6, 7.7, 9.

## Purpose

Show the person's own data, let them change their name, their e-mail, and their celular, and let them remove their account. It is the first of two pages of the "Minha conta" area, the second being `sessions.md`; a `SectionNav` with "Perfil" and "Sessões" sits under the title.

The name changes here with a plain save. The e-mail and the celular change only with a code sent to the new contact, in the dialog of `contact-change.md`, opened by the "Alterar" button on each row. The document does not change.

**An account without e-mail** (many employees have only WhatsApp) shows "Sem e-mail" on the e-mail row, with the button "Adicionar e-mail" instead of "Alterar". Adding one is the same contact change: the code goes to the new e-mail, and once it is confirmed the e-mail is set (`accounts-without-email.md`, AC-5). There is no way to remove an e-mail again (out of scope), so a row with an e-mail only offers "Alterar".

**An e-mail not confirmed** (`email_proven: false`; a WhatsApp sign-up's e-mail, `accounts-without-email.md` slice 3) is shown, but it does not log in until a code sent to it is typed. The row adds the badge "Não confirmado", the helper "Confirme o e-mail para também poder entrar com ele. Não é seu? Use \"Alterar e-mail\".", and two buttons: "Confirmar e-mail" (opens `ContactChangeDialog` in its "confirm" mode, `contact-change.md`) and "Alterar e-mail" (the usual change; the visible text says "e-mail" here so the helper names a button the person sees). A confirmed e-mail shows no badge: there is no "Confirmado" mark, the normal state needs none.

## Layout

```
+------------------------------------------------------------------+
| Meu perfil                                                       |
| Perfil | Sessões                                  (SectionNav)    |
|                                                                  |
| Seus dados                                                       |
|   Nome                                                           |
|   [Lauro Nunes Tavares_____________________]                     |
|   E-mail          lauro@fazenda.com.br         [ Alterar ]       |
|   Celular         (14) 99999-1111              [ Alterar ]       |
|   CPF             123.456.789-09                                 |
|   Ao adicionar ou trocar o e-mail, ou ao trocar o celular,       |
|   enviamos um código para o novo contato. Você sai dos outros    |
|   aparelhos.                                                     |
|                                              [ Salvar ]          |
| ---------------------------------------------------------------- |
| Remover minha conta                                              |
|   Você perde o acesso a todas as companhias e não consegue mais  |
|   entrar. Se você é o único dono de uma companhia, passe a posse |
|   para outra pessoa ou remova a companhia antes.                 |
|                                    [ Remover minha conta ]       |
+------------------------------------------------------------------+
```

`max-w-2xl`. The e-mail, celular, and document are `LabeledValue` rows (label left, value in the middle, the "Alterar" button at the end on desktop; stacked on a phone). "Salvar" belongs to the name only and is enabled only when the name changed; the "Alterar" buttons are independent of it and of the form's dirty state.

The same page for an account without e-mail:

```
|   E-mail          Sem e-mail                   [ Adicionar e-mail ]  |
|                   Com um e-mail você também recebe códigos e avisos  |
|                   por ele.                                           |
|   Celular         (14) 99999-1111              [ Alterar ]           |
```

The same row with an e-mail not confirmed:

```
|   E-mail          jose@exemplo.com  [Não confirmado]                       |
|                   Confirme o e-mail para também poder entrar com ele.      |
|                   Não é seu? Use "Alterar e-mail".                         |
|                   [ Confirmar e-mail ]  [ Alterar e-mail ]                 |
```

"Não confirmado" is a `Badge` `warning` with the icon `Clock` (`system/patterns-badges.md`: pending, needs attention), beside the value; the text, not the color, carries the meaning. "Confirmar e-mail" is the row's primary action (`Button` `default`, `sm`), "Alterar e-mail" is `outline`; on desktop both sit under the helper, aligned with the value, because two buttons at the end of the row would crowd it.

"Sem e-mail" is plain text in `text-muted-foreground` (not "—": the absence is the information), with the helper line under it. The celular is always there: it is required and cannot be removed.

**A celular not confirmed** (`phone_proven: false`; an e-mail sign-up's celular, `accounts-without-email.md` slice 4) mirrors the e-mail not confirmed: it is shown, but it does not log in until a WhatsApp code sent to it is typed. The row adds the badge "Não confirmado", the helper "Confirme o celular para também poder entrar com ele. Não é seu? Use \"Alterar celular\".", and the buttons "Confirmar celular" (opens `ContactChangeDialog` in its "confirm" mode for the celular, `contact-change.md`) and "Alterar celular" (the usual change). The badge, the buttons' variants, and their placement are the same as the e-mail's. Both rows can never be unconfirmed at once: every account has at least one confirmed contact (AC-22).

```
|   Celular         (14) 98888-7777  [Não confirmado]                        |
|                   Confirme o celular para também poder entrar com ele.     |
|                   Não é seu? Use "Alterar celular".                        |
|                   [ Confirmar celular ]  [ Alterar celular ]               |
```

While a contact change is being applied (see `contact-change.md`, "After the confirmation"), an `Alert` sits right under the row it concerns:

```
|   E-mail          lauro@fazenda.com.br         [ Alterar ]       |
|   (spinner) Código confirmado. Estamos atualizando seu e-mail.   |
```

## Components

`PageHeader`, `SectionNav`, `FieldGroup`, `Field`, `Input`, `LabeledValue`, `Button`, `ContactChangeDialog` (`contact-change.md`), `ConfirmDialog` (`strong`), `Badge`, `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | text, `autocomplete="name"` | none | yes | the current name | "Informe seu nome." | `name` (`PATCH /me`) |
| E-mail | read-only `LabeledValue` with the button "Alterar"; with `email: null`, the text "Sem e-mail" (`text-muted-foreground`), the helper "Com um e-mail você também recebe códigos e avisos por ele.", and the button "Adicionar e-mail"; with `email_proven: false`, the badge "Não confirmado", its helper, and the buttons "Confirmar e-mail" and "Alterar e-mail" | — | — | — | — | `email` (`null` for an account without one), `email_proven` |
| Celular | read-only `Phone` display with the button "Alterar"; with `phone_proven: false`, the badge "Não confirmado", its helper, and the buttons "Confirmar celular" and "Alterar celular" | — | — | — | — | `phone`, `phone_proven` |
| CPF or CNPJ | read-only `Document` display; the label is "CPF" or "CNPJ" by its length | — | — | — | — | `document` |
| Confirmation text (inside the removal dialog) | text | none | yes | empty | the button stays disabled until it reads "REMOVER" (case-insensitive) | none (client only) |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the person | `GET /me` (`party_user_get`) → `{ data: { id, name, email, email_proven, phone, phone_proven, document, confirmed_at, created_at, deleted_at } }`; `phone` comes as `+55…` and `document` without punctuation |
| Salvar | changes the name; toast "Alterações salvas."; the user menu updates | `PATCH /me` `{ name }` (`party_user_update`; `UpdateUserBody` has only `name`, any other field is a 400 `bad_request`; the e-mail and the phone change only through the contact change) |
| Alterar (e-mail row) | opens `ContactChangeDialog` for the e-mail. Its accessible name is "Alterar e-mail" | the calls of `contact-change.md` |
| Confirmar e-mail (e-mail row, only when `email_proven` is `false`) | opens `ContactChangeDialog` for the e-mail in its "confirm" mode (the code goes to the current e-mail). Its accessible name is "Confirmar e-mail" | the calls of `contact-change.md`, "Confirming the current e-mail" (`POST /me/contact-changes` `{ email: <current> }`, then `POST /auth/contact-changes` `{ email, code }`) |
| Adicionar e-mail (e-mail row, only when there is none) | opens `ContactChangeDialog` for the e-mail in its "add" mode (no current e-mail to show or compare). Its accessible name is "Adicionar e-mail" | the calls of `contact-change.md` (`POST /me/contact-changes` `{ email }`, then `POST /auth/contact-changes` `{ email, code }`) |
| Alterar (celular row) | opens `ContactChangeDialog` for the celular. Its accessible name is "Alterar celular" | the calls of `contact-change.md` |
| Confirmar celular (celular row, only when `phone_proven` is `false`) | opens `ContactChangeDialog` for the celular in its "confirm" mode (the code goes by WhatsApp to the current celular). Its accessible name is "Confirmar celular" | the calls of `contact-change.md`, "Confirming the current celular" (`POST /me/contact-changes` `{ phone: <current> }`, then `POST /auth/contact-changes` `{ phone, code }`) |
| Atualizar (in the "ainda não mudou" warning) | asks the profile again | `GET /me` |
| Remover minha conta | opens a `strong` `ConfirmDialog`: title "Remover sua conta?"; text "Você perde o acesso a todas as companhias e não consegue mais entrar com este e-mail ou celular." (for an account without e-mail or with an e-mail not confirmed, which does not log in, "…com este celular."; for a celular not confirmed, "…com este e-mail."); field "Para confirmar, digite REMOVER"; buttons "Cancelar" and "Remover minha conta" (destructive). On success, the session is already ended by the system: the app clears the cache and `active_company_id` and goes to `/entrar?motivo=conta-removida` | `DELETE /me` (`party_user_remove`) → 200 with the user, removed; the sessions end through an event a moment later, so the app does not wait for it: it clears its own state and goes to `/entrar` |

If the person is the only owner of any company, the API refuses with 422 `last_owner` and its message ("A companhia precisa ter pelo menos um dono.") shows in an `Alert` inside the dialog (the screen cannot know this beforehand; the response does not name the company). The dialog then stays open with only "Fechar" as an action, and the text under the message sends the person to fix it: "Passe a posse para outra pessoa em Membros, ou remova a companhia em Dados da companhia." (when the screen has an active company).

## States and texts

| State | What the user sees |
|---|---|
| Loading | skeleton of the form and the three rows, under the real title |
| Loaded | as in the layout |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Saving | "Salvando…" on the button; the name disabled |
| 422 `invalid` | the API's message under the name |
| 409 `conflict` (the person was changed at the same time) | `Alert` destructive with the API's message and the button "Atualizar", which reads `GET /me` again |
| Contact change in progress | the dialog (`contact-change.md`); the profile behind it does not change |
| Contact change being applied | `Alert` info with `Spinner` under the row: "Código confirmado. Estamos atualizando seu e-mail." (or "…seu celular."; for an e-mail being added, "Código confirmado. Estamos adicionando seu e-mail."; for an e-mail being confirmed, "Código confirmado. Estamos confirmando seu e-mail."; for a celular, "…confirmando seu celular."); the old value stays on the row ("Sem e-mail" when adding); the button of that row is disabled meanwhile |
| Contact changed | the row shows the new value, the alert goes away, toast "E-mail alterado." or "Celular alterado." (an e-mail added: "E-mail adicionado."); the helper "Sem e-mail" and the button "Adicionar e-mail" give way to the e-mail and "Alterar" |
| E-mail confirmed | the badge "Não confirmado", its helper, and "Confirmar e-mail" go away and the row is the usual one with "Alterar"; toast "E-mail confirmado. Agora você também pode entrar com ele." The e-mail itself does not change |
| Celular confirmed | the same for the celular row; toast "Celular confirmado. Agora você também pode entrar com ele." |
| Contact not changed after about 15 seconds | `Alert` warning with the title "Seu e-mail ainda não mudou" (or "Seu celular ainda não mudou"; adding: "Seu e-mail ainda não foi adicionado"; confirming: "Seu e-mail ainda não foi confirmado" or "Seu celular ainda não foi confirmado"), the text and the buttons "Atualizar" and "Alterar e-mail" (or "Alterar celular"; adding: "Adicionar e-mail"; confirming: "Confirmar e-mail" or "Confirmar celular") of `contact-change.md` |
| Removing | "Removendo…" on the dialog button |
| Removal refused: 422 `last_owner` | `Alert` destructive inside the dialog with the API's message; any other refusal is a toast (section 9) |
| Success | toast "Alterações salvas." (name) or the redirect with the notice on `/entrar` (removal) |
| Empty, no permission | not applicable |

## Responsive

360 px: single column; the `LabeledValue` rows stack (label, value with its badge, the helper, then the "Alterar" button, or "Confirmar e-mail" and "Alterar e-mail" (or the celular's pair) side by side, wrapping one under the other when they do not fit, as an `outline` button of `h-11` aligned to the start, not full width); the "Salvar" and "Remover minha conta" buttons are full width (`h-11`). The `SectionNav` scrolls horizontally if needed (it has only two links, so it does not).

## Accessibility

- `h1` "Meu perfil" (the `<title>` is "Meu perfil · {APP_NAME}"); `SectionNav` is a `nav` with `aria-label` "Minha conta" and the current link has `aria-current="page"`; the sections are `h2` ("Seus dados", "Remover minha conta").
- The read-only rows are `dl` pairs, so a screen reader reads "E-mail, lauro@fazenda.com.br". The "Alterar" buttons show the word "Alterar" and carry `aria-label` "Alterar e-mail" and "Alterar celular" (the visible text is part of the name).
- The progress and warning alerts are polite statuses placed right after the row they concern, so they are read in context; when the new value arrives a hidden status says "E-mail atualizado para {novo e-mail}" ("E-mail adicionado: {e-mail}" when there was none) or "Celular atualizado para {novo celular}" (the celular as the row shows it, "(14) 97777-6666").
- With an e-mail not confirmed the `dd` holds the e-mail and the badge, so it reads "E-mail, jose@exemplo.com, Não confirmado"; the helper is tied to both buttons with `aria-describedby`. When it is confirmed, the hidden status says "E-mail confirmado. Agora você também pode entrar com ele." and focus goes back to "Alterar", the button that takes the place of "Confirmar e-mail". The celular not confirmed is the same ("Celular, (14) 98888-7777, Não confirmado"; "Celular confirmado. Agora você também pode entrar com ele.").
- The strong dialog's disabled button has its reason in the text above the field.

## Acceptance criteria covered

From `docs/product/features/accounts-without-email.md`: **AC-5** (`GET /me` answers `email: null`, the profile shows "Sem e-mail" with "Adicionar e-mail"; adding one sends the code to it and, once confirmed, sets it, as a contact change does) is the "Sem e-mail" row, the button, and the add mode of `contact-change.md`. **AC-11** and **AC-13** (`GET /me` answers `email_proven: false`; the profile shows the e-mail as "Não confirmado", with "Confirmar e-mail" and "Alterar e-mail") are the row with an e-mail not confirmed. **AC-14** (confirming it) is the button and the confirm mode of `contact-change.md`. **AC-17** (existing WhatsApp sign-ups' e-mails are unproven) needs nothing more: those accounts see the same row. **AC-18**, **AC-20**, and **AC-24** (`phone_proven: false`; the profile shows the celular as "Não confirmado", with "Confirmar celular" and "Alterar celular") are the row with a celular not confirmed. **AC-21** (confirming it) is the button and the celular confirm mode of `contact-change.md`. AC-19 and AC-23 have no screen here: the login answers stay uniform.

The contact change (`docs/product/features/contact-change.md`, #2) is covered by `contact-change.md`. The profile itself has no feature spec; derived: only the name is edited here, the document never changes, and removing the account is blocked for the only owner of a company.

## Open points

- "Remover minha conta" calls the user's `remove` (the account is deactivated and its sessions end). The user's `purge` (`POST /me/purge`, `party_user_purge`, an irreversible erase with the same `last_owner` block) also exists in `openapi.json`; whether and where the screen offers it was decided in Q11 (`design-system.md`, 14.1): the foundation offers only "remover". The texts above do not promise that the data is erased.
- After a contact change the other sessions end; the sessions page then lists only this device (`sessions.md`).
