# Meu perfil

**Route:** `/perfil` · **Layout:** App (or Bare when there is no active company) · **Users:** every logged-in person · **Permission:** none (actions on one's own user do not depend on company permissions)

Rules: `backend/crates/party/docs/users.md` (User entity, User usecases: get, update, remove, request_contact_change; Contact change; Routes), `docs/product/features/contact-change.md`. Patterns: `design-system.md` 3.5 (Settings), 6.3, 6.4, 6.5, 7.6, 7.7, 9.

## Purpose

Show the person's own data, let them change their name, their e-mail, and their celular, and let them remove their account. It is the first of two pages of the "Minha conta" area, the second being `sessions.md`; a `SectionNav` with "Perfil" and "Sessões" sits under the title.

The name changes here with a plain save. The e-mail and the celular change only with a code sent to the new contact, in the dialog of `contact-change.md`, opened by the "Alterar" button on each row. The document does not change.

## Layout

```
+------------------------------------------------------------------+
| Meu perfil                                                       |
| Perfil | Sessões                                  (SectionNav)    |
|                                                                  |
| Seus dados                                                       |
|   Nome                                                           |
|   [Luan Vinicius Dias______________________]                     |
|   E-mail          luan@fazenda.com.br          [ Alterar ]       |
|   Celular         (14) 99999-1111              [ Alterar ]       |
|   CPF             123.456.789-09                                 |
|   Ao trocar o e-mail ou o celular, enviamos um código para o     |
|   novo contato. Você sai dos outros aparelhos.                   |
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

While a contact change is being applied (see `contact-change.md`, "After the confirmation"), an `Alert` sits right under the row it concerns:

```
|   E-mail          luan@fazenda.com.br          [ Alterar ]       |
|   (spinner) Código confirmado. Estamos atualizando seu e-mail.   |
```

## Components

`PageHeader`, `SectionNav`, `FieldGroup`, `Field`, `Input`, `LabeledValue`, `Button`, `ContactChangeDialog` (`contact-change.md`), `ConfirmDialog` (`strong`), `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | text, `autocomplete="name"` | none | yes | the current name | "Informe seu nome." | `name` (`PATCH /me`) |
| E-mail | read-only `LabeledValue` with the button "Alterar" | — | — | — | — | `email` |
| Celular | read-only `Phone` display with the button "Alterar" | — | — | — | — | `phone` |
| CPF or CNPJ | read-only `Document` display; the label is "CPF" or "CNPJ" by its length | — | — | — | — | `document` |
| Confirmation text (inside the removal dialog) | text | none | yes | empty | the button stays disabled until it reads "REMOVER" (case-insensitive) | none (client only) |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the person | `GET /me` (`party_user_get`) → `{ data: { id, name, email, phone, document, confirmed_at, created_at, deleted_at } }`; `phone` comes as `+55…` and `document` without punctuation |
| Salvar | changes the name; toast "Alterações salvas."; the user menu updates | `PATCH /me` `{ name }` (`party_user_update`; `UpdateUserBody` has only `name`, any other field is a 400 `bad_request`; the e-mail and the phone change only through the contact change) |
| Alterar (e-mail row) | opens `ContactChangeDialog` for the e-mail. Its accessible name is "Alterar e-mail" | the calls of `contact-change.md` |
| Alterar (celular row) | opens `ContactChangeDialog` for the celular. Its accessible name is "Alterar celular" | the calls of `contact-change.md` |
| Atualizar (in the "ainda não mudou" warning) | asks the profile again | `GET /me` |
| Remover minha conta | opens a `strong` `ConfirmDialog`: title "Remover sua conta?"; text "Você perde o acesso a todas as companhias e não consegue mais entrar com este e-mail ou celular."; field "Para confirmar, digite REMOVER"; buttons "Cancelar" and "Remover minha conta" (destructive). On success, the session is already ended by the system: the app clears the cache and `active_company_id` and goes to `/entrar?motivo=conta-removida` | `DELETE /me` (`party_user_remove`) → 200 with the user, removed; the sessions end through an event a moment later, so the app does not wait for it: it clears its own state and goes to `/entrar` |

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
| Contact change being applied | `Alert` info with `Spinner` under the row: "Código confirmado. Estamos atualizando seu e-mail." (or "…seu celular."); the old value stays on the row; the "Alterar" button of that row is disabled meanwhile |
| Contact changed | the row shows the new value, the alert goes away, toast "E-mail alterado." or "Celular alterado." |
| Contact not changed after about 15 seconds | `Alert` warning with the title "Seu e-mail ainda não mudou" (or "Seu celular ainda não mudou"), the text and the buttons "Atualizar" and "Alterar e-mail" (or "Alterar celular") of `contact-change.md` |
| Removing | "Removendo…" on the dialog button |
| Removal refused: 422 `last_owner` | `Alert` destructive inside the dialog with the API's message; any other refusal is a toast (section 9) |
| Success | toast "Alterações salvas." (name) or the redirect with the notice on `/entrar` (removal) |
| Empty, no permission | not applicable |

## Responsive

360 px: single column; the `LabeledValue` rows stack (label, value, then the "Alterar" button as an `outline` button of `h-11` aligned to the start, not full width); the "Salvar" and "Remover minha conta" buttons are full width (`h-11`). The `SectionNav` scrolls horizontally if needed (it has only two links, so it does not).

## Accessibility

- `h1` "Meu perfil" (the `<title>` is "Meu perfil · {APP_NAME}"); `SectionNav` is a `nav` with `aria-label` "Minha conta" and the current link has `aria-current="page"`; the sections are `h2` ("Seus dados", "Remover minha conta").
- The read-only rows are `dl` pairs, so a screen reader reads "E-mail, luan@fazenda.com.br". The "Alterar" buttons show the word "Alterar" and carry `aria-label` "Alterar e-mail" and "Alterar celular" (the visible text is part of the name).
- The progress and warning alerts are polite statuses placed right after the row they concern, so they are read in context; when the new value arrives a hidden status says "E-mail atualizado para {novo e-mail}" or "Celular atualizado para {novo celular}" (the celular as the row shows it, "(14) 97777-6666").
- The strong dialog's disabled button has its reason in the text above the field.

## Acceptance criteria covered

The contact change (`docs/product/features/contact-change.md`, #2) is covered by `contact-change.md`. The profile itself has no feature spec; derived: only the name is edited here, the document never changes, and removing the account is blocked for the only owner of a company.

## Open points

- "Remover minha conta" calls the user's `remove` (the account is deactivated and its sessions end). The user's `purge` (`POST /me/purge`, `party_user_purge`, an irreversible erase with the same `last_owner` block) also exists in `openapi.json`; whether and where the screen offers it was decided in Q11 (`design-system.md`, 14.1): the foundation offers only "remover". The texts above do not promise that the data is erased.
- After a contact change the other sessions end; the sessions page then lists only this device (`sessions.md`).
