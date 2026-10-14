# Dados da companhia

**Route:** `/companhia` · **Layout:** App · **Users:** every member to see; the owner or `company:update` to rename; the owner to remove · **Permission to open:** any member of the company

Rules: `backend/crates/party/CLAUDE.md` (Company: get, update, remove; Member: remove; Concurrency). Patterns: `design-system.md` 3.5 (Settings), 6.3, 6.5, 8, 9.

## Purpose

Show the company's identity, let whoever may change its name do it, let any member leave it, and let an owner remove it. Three separate jobs on one settings page, each in its own section with its own button.

## Layout

```
+------------------------------------------------------------------+
| Dados da companhia                                               |
| Cerealista Boa Safra                                             |
|                                                                  |
| Dados                                                            |
|   Nome da companhia                                              |
|   [Cerealista Boa Safra______________________]                   |
|   CNPJ            12.345.678/0001-95                             |
|   Tipo            [Cerealista]                                   |
|   O documento e o tipo não podem ser alterados.                  |
|                                              [ Salvar ]          |
| ---------------------------------------------------------------- |
| Sua participação                                                 |
|   Seu perfil      [Dono]                                         |
|   Se você deixar a companhia, perde o acesso a ela.              |
|                                    [ Deixar a companhia ]        |
| ---------------------------------------------------------------- |
| Remover a companhia                       (only for owners)      |
|   Ninguém mais consegue abrir a companhia e as chaves de         |
|   integração dela deixam de funcionar.                           |
|                                    [ Remover companhia ]         |
+------------------------------------------------------------------+
```

`max-w-2xl`. Sections are separated by `Separator`, with an `h2` each. The danger section has a `border-destructive/40` outline around its content (a bordered block, not a card) and the destructive button.

## Components

`PageHeader`, `FieldGroup`, `Field`, `Input`, `LabeledValue`, `Badge`, `Button` (`default` for Save; `outline` for "Deixar a companhia"; `destructive` for "Remover companhia"), `ConfirmDialog` (`simple` and `strong`), `Alert`, `Skeleton`, `Spinner`, `RequirePermission`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome da companhia | text, `autocomplete="organization"` | none | yes | the current name | "Informe o nome da companhia." | `name` (`PATCH /company`, only when changed) |
| CPF / CNPJ | read-only `LabeledValue`; the label is "CPF" or "CNPJ" by the document's length | masked display | — | — | — | `document` |
| Tipo | read-only `Badge` ("Fazenda" or "Cerealista") | — | — | — | — | `kind` |
| Seu perfil | read-only `Badge` ("Dono" or "Restringido") | — | — | — | — | the member's role (see open points) |

Without `company:update` (and not an owner), the name is also a `LabeledValue`, the "Salvar" button is absent, and an `Alert` info says "Você pode ver estes dados, mas não pode alterá-los."

## Actions

| Action | What it does | Call |
|---|---|---|
| Salvar | renames; toast "Alterações salvas."; the company switcher in the header updates | `PATCH /company` `{ name }` (party, company update) |
| Deixar a companhia | opens a `simple` `ConfirmDialog`: title "Deixar a companhia {nome}?", text "Você perde o acesso a ela. Para voltar, um dono precisa adicionar você de novo.", buttons "Cancelar" and "Deixar a companhia". On success: toast "Você deixou {nome}.", clears the active company and the cache, goes to `/companhias`. If the person is the last owner, the API refuses; its message shows in an `Alert` inside the dialog | `DELETE /members/{id}` with the person's own member id (party, member remove) |
| Remover companhia (owner only) | opens a `strong` `ConfirmDialog`: title "Remover a companhia {nome}?"; text "A companhia some da lista de todos os membros, ninguém mais consegue abri-la e as chaves de integração dela deixam de funcionar."; field "Para confirmar, digite o nome da companhia"; buttons "Cancelar" and "Remover companhia" (destructive, disabled until the text matches). On success: toast "Companhia removida.", clears the active company and the cache, goes to `/companhias` | `DELETE /company` (party, company remove) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | skeleton of the three sections under the real title |
| Loaded | as in the layout |
| Error loading | `ErrorState`-style `Alert` with "Tentar de novo" |
| Saving | "Salvando…" on the button, the name field disabled |
| 422 `invalid` | the API's message under the name |
| 409 `conflict` | `Alert` destructive: the API's message ("Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.") with a "Atualizar" button that reloads the data |
| 403 | toast with the API's message; the page reloads the member's permissions |
| Leaving or removing | the dialog shows the pending label ("Saindo…", "Removendo…"); on error the dialog stays open with the API's message |
| Success | the toasts above |

## Responsive

360 px: single column; each section's button is full width (`h-11`); the danger section keeps its outline. The two read-only rows (documento, tipo) stack their label above the value.

## Accessibility

- `h1` "Dados da companhia"; each section is an `h2`; the buttons' names state the object ("Remover companhia", not "Remover").
- The strong dialog's confirmation input is labelled and its disabled-button state is explained by the text above it: "O botão é liberado quando o nome estiver igual."
- Destructive buttons are not the first focusable element in the dialog (focus starts on "Cancelar").

## Acceptance criteria covered

None (no feature spec). Derived: only the name changes; the document and kind are immutable; removing the company is owner only and publishes `CompanyRemoved` (the integration keys are revoked); any member can leave unless they are the last owner.

## Open points

- The member's own role and member id (needed for the "Seu perfil" row and for "Deixar a companhia") must come with `GET /company` (and `GET /companies`). See Q1 in `design-system.md`, section 14.
- What happens to the removed company's data, and how the owners later ask for it to be purged or exported, belongs to #14 and #22 and is not promised in the texts (Q11).
- The scheduled-purge banner (#14) goes to the shell's banner slot, not to this page.
