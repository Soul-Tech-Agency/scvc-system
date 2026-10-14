# Meu perfil

**Route:** `/perfil` · **Layout:** App (or Bare when there is no active company) · **Users:** every logged-in person · **Permission:** none (actions on one's own user do not depend on company permissions)

Rules: `backend/crates/party/CLAUDE.md` (User entity, User usecases: get, update, remove; Routes). Patterns: `design-system.md` 3.5 (Settings), 6.3, 6.5, 7.6, 7.7, 9.

## Purpose

Show the person's own data, let them change their name, and let them remove their account. It is the first of two pages of the "Minha conta" area, the second being `sessions.md`; a `SectionNav` with "Perfil" and "Sessões" sits under the title.

The e-mail and the celular are shown but not editable here: they change only through the contact-change feature (#2), which is not designed yet. The layout keeps a place for it: each contact row can receive an "Alterar" action without moving anything else.

## Layout

```
+------------------------------------------------------------------+
| Meu perfil                                                       |
| Perfil | Sessões                                  (SectionNav)    |
|                                                                  |
| Seus dados                                                       |
|   Nome                                                           |
|   [Luan Vinicius Dias______________________]                     |
|   E-mail          luan@fazenda.com.br                            |
|   Celular         (14) 99999-1111                                |
|   CPF             123.456.789-09                                 |
|                                              [ Salvar ]          |
| ---------------------------------------------------------------- |
| Remover minha conta                                              |
|   Você perde o acesso a todas as companhias e não consegue mais  |
|   entrar. Se você é o único dono de uma companhia, passe a posse |
|   para outra pessoa ou remova a companhia antes.                 |
|                                    [ Remover minha conta ]       |
+------------------------------------------------------------------+
```

`max-w-2xl`. The e-mail, celular, and document are `LabeledValue` rows (label left, value right on desktop; stacked on a phone). The "Salvar" button is enabled only when the name changed.

## Components

`PageHeader`, `SectionNav`, `FieldGroup`, `Field`, `Input`, `LabeledValue`, `Button`, `ConfirmDialog` (`strong`), `Alert`, `Skeleton`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | text, `autocomplete="name"` | none | yes | the current name | "Informe seu nome." | `name` (`PATCH /me`) |
| E-mail | read-only `LabeledValue` | — | — | — | — | `email` |
| Celular | read-only `Phone` display | — | — | — | — | `phone` |
| CPF or CNPJ | read-only `Document` display; the label is "CPF" or "CNPJ" by its length | — | — | — | — | `document` |
| Confirmation text (inside the dialog) | text | none | yes | empty | the button stays disabled until it reads "REMOVER" (case-insensitive) | none (client only) |

## Actions

| Action | What it does | Call |
|---|---|---|
| Salvar | changes the name; toast "Alterações salvas."; the user menu updates | `PATCH /me` `{ name }` (party, user update) |
| Remover minha conta | opens a `strong` `ConfirmDialog`: title "Remover sua conta?"; text "Você perde o acesso a todas as companhias e não consegue mais entrar com este e-mail ou celular."; field "Para confirmar, digite REMOVER"; buttons "Cancelar" and "Remover minha conta" (destructive). On success, the session is already ended by the system: the app clears the cache and `active_company_id` and goes to `/entrar?motivo=conta-removida` | `DELETE /me` (party, user remove) |

If the person is the only owner of any company, the API refuses and its message shows in an `Alert` inside the dialog (the screen cannot know this beforehand). The dialog then stays open with only "Fechar" as an action, and the text under the message sends the person to fix it: "Passe a posse para outra pessoa em Membros, ou remova a companhia em Dados da companhia." (when the screen has an active company).

## States and texts

| State | What the user sees |
|---|---|
| Loading | skeleton of the form and the three rows, under the real title |
| Loaded | as in the layout |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Saving | "Salvando…" on the button; the name disabled |
| 422 `invalid` | the API's message under the name |
| Removing | "Removendo…" on the dialog button |
| Removal refused | `Alert` destructive inside the dialog with the API's message |
| Success | toast "Alterações salvas." (name) or the redirect with the notice on `/entrar` (removal) |
| Empty, no permission | not applicable |

## Responsive

360 px: single column; the `LabeledValue` rows stack; both buttons full width (`h-11`). The `SectionNav` scrolls horizontally if needed (it has only two links, so it does not).

## Accessibility

- `h1` "Meu perfil" (the `<title>` is "Meu perfil · {APP_NAME}"); `SectionNav` is a `nav` with `aria-label` "Minha conta" and the current link has `aria-current="page"`; the sections are `h2` ("Seus dados", "Remover minha conta").
- The read-only rows are `dl` pairs, so a screen reader reads "E-mail, luan@fazenda.com.br".
- The strong dialog's disabled button has its reason in the text above the field.

## Acceptance criteria covered

None for the screen itself; the contact change (`docs/product/features/contact-change.md`, #2) is not covered and will add "Alterar" actions to the rows.

## Open points

- "Remover minha conta" calls the user's `remove` (the account is deactivated and its sessions end). The user's `purge` (`POST /me/purge`, an irreversible erase) also exists; whether and where the screen offers it is Q11 in `design-system.md`, section 14. The texts above do not promise that the data is erased.
