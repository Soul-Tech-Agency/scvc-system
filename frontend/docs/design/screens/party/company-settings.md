# Dados da companhia

**Route:** `/companhia` · **Layout:** App · **Users:** every member to see; the owner or `company:update` to rename; the owner to remove · **Permission to open:** any member of the company

Rules: `backend/crates/party/docs/companies-and-members.md` (Company: get, update, remove; Member: remove), `backend/crates/party/docs/integration.md` (Concurrency). Patterns: `design-system.md` 3.5 (Settings), 6.3, 6.5, 8, 9.

## Purpose

Show the company's identity, let whoever may change its name do it, let any member leave it, and let an owner remove it. Three separate jobs on one settings page, each in its own section with its own button. A fourth section, "Assistente de IA" (owner turns the AI assistant on or off), sits between "Sua participação" and the removal: `screens/party/company-assistant.md`. Another, "Fazendas vinculadas" on a cerealista or "Cerealistas vinculadas" on a farm (links between companies), sits between "Dados" and "Sua participação": `screens/party/company-links.md`. **"Logotipo da companhia"** (#87, the owner or `company:update` sends, changes, and removes the logo; every member sees it) sits right after "Dados" and before the links: `screens/party/company-logo.md`; `company:update` now covers the name **and the logo**, and the read-only `Alert` of "Dados" ("Você pode ver estes dados, mas não pode alterá-los.") is shared by both sections. The page's `h2`s therefore start Dados, Logotipo da companhia, the links, Sua participação.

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
|   integração dela deixam de funcionar. Os dados continuam        |
|   guardados.                                                     |
|                                    [ Remover companhia ]         |
| ---------------------------------------------------------------- |
| Apagar a companhia                        (only for owners)      |
|   Os dados são reunidos num arquivo .zip para você e saem do     |
|   sistema. Você tem 24 horas para desistir.                      |
|                                    [ Apagar a companhia ]        |
+------------------------------------------------------------------+
```

`max-w-2xl`. Sections are separated by `Separator`, with an `h2` each. The two danger sections ("Remover a companhia" and "Apagar a companhia") each have a `border-destructive/40` outline around their content (a bordered block, not a card) and a destructive button. "Remover" takes the company out of use and keeps its data; "Apagar" is the permanent end, with the export (`company-purge.md`). The second section is drawn only for an owner.

While a purge is scheduled, the section "Apagar a companhia" keeps its title and its bordered block, and the block says so in two lines (the second only when `purge.requested_by_name` is not `null`): "A companhia será apagada em 15/10/2026 às 14:30." and "Pedido por Luan Dias." It has the `outline` button "Cancelar o pedido" (`purge-banner.md`, which also shows the banner to every member).

## Components

`PageHeader`, `FieldGroup`, `Field`, `Input`, `LabeledValue`, `Badge`, `Button` (`default` for Save; `outline` for "Deixar a companhia"; `destructive` for "Remover companhia"), `ConfirmDialog` (`simple` and `strong`), `Alert`, `Skeleton`, `Spinner`, `RequirePermission`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome da companhia | text, `autocomplete="organization"` | none | yes | the current name | "Informe o nome da companhia." | `name` (`PATCH /company`, only when changed) |
| CPF / CNPJ | read-only `LabeledValue`; the label is "CPF" or "CNPJ" by the document's length | masked display | — | — | — | `document` |
| Tipo | read-only `Badge` ("Fazenda" or "Cerealista") | — | — | — | — | `kind` |
| Seu perfil | read-only `Badge` ("Dono" or "Restringido") | — | — | — | — | `membership.role` of `GET /company` |

Without `company:update` (and not an owner), the name is also a `LabeledValue`, the "Salvar" button is absent, and an `Alert` info says "Você pode ver estes dados, mas não pode alterá-los."

## Actions

| Action | What it does | Call |
|---|---|---|
| Logotipo da companhia (the three calls) | see `company-logo.md` | `GET /company/logo`, `PUT /company/logo`, `DELETE /company/logo`; `GET /company` carries `logo` (or `null`) |
| Open the page | loads the company | `GET /company` (`party_company_get`): `id`, `name`, `document`, `kind`, `created_at`, `deleted_at`, `membership` (`null` for an integration key). The company also carries `purge: { status, purge_at, requested_by, requested_by_name }` (`null` when none is scheduled); it is the API's as built and is in `openapi.json` (Q55 answered) |
| Salvar | renames; toast "Alterações salvas."; the company switcher in the header updates | `PATCH /company` `{ name }` (`party_company_update`; `UpdateCompanyBody` has only `name`; the document and the kind never change, and any other field is a 400 `bad_request`) → 200 with the company |
| Deixar a companhia | opens a `simple` `ConfirmDialog`: title "Deixar a companhia {nome}?", text "Você perde o acesso a ela. Para voltar, um dono precisa adicionar você de novo.", buttons "Cancelar" and "Deixar a companhia". On success: toast "Você deixou {nome}.", clears the active company and the cache, goes to `/companhias`. If the person is the last owner, the API refuses with 422 `last_owner`; its message, "A companhia precisa ter pelo menos um dono.", shows in an `Alert` inside the dialog, which stays open with "Fechar" as its only button and the line "Torne outra pessoa dona antes, ou apague a companhia." | `DELETE /members/{id}` with the person's own member id, `membership.member_id` of `GET /company` (`party_member_remove`) → 200 with the member; any member may remove their own membership, and a 422 `last_owner` refuses the last owner |
| Remover companhia (owner only) | opens a `strong` `ConfirmDialog`: title "Remover a companhia {nome}?"; text "A companhia some da lista de todos os membros, ninguém mais consegue abri-la e as chaves de integração dela deixam de funcionar. Os dados continuam guardados: para apagá-los de vez, peça em Companhias removidas."; field "Para confirmar, digite o nome da companhia"; buttons "Cancelar" and "Remover companhia" (destructive, disabled until the text matches). On success: toast "Companhia removida.", clears the active company and the cache, goes to `/companhias` | `DELETE /company` (`party_company_remove`) → 200 with the company, removed; owner only (403 otherwise), 409 `conflict` if it was changed at the same time (a toast, the dialog stays open) |
| Apagar a companhia (owner only) | goes to `/companhia/apagar`, the page that explains what happens and asks for the code (`company-purge.md`). It opens no dialog: the code is the confirmation | none |
| Cancelar o pedido (owner only; only while a purge is scheduled) | opens the `simple` `ConfirmDialog` of `purge-banner.md` | `POST /company/purge/cancel` (`party_company_cancel_purge`; in `openapi.json`; Q55 answered) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | skeleton of the three sections under the real title |
| Loaded | as in the layout |
| Error loading | `ErrorState`-style `Alert` with "Tentar de novo" |
| Saving | "Salvando…" on the button, the name field disabled |
| 422 `invalid` | the API's message under the name |
| 409 `conflict` | `Alert` destructive: the API's message ("Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.") with a "Atualizar" button that reloads the data |
| 422 `last_owner` (leaving) | the `Alert` inside the dialog described in "Actions" |
| 403 | toast with the API's message; the page reloads the member's permissions |
| Leaving or removing | the dialog shows the pending label ("Saindo…", "Removendo…"); on error the dialog stays open: `last_owner` (leaving) is the `Alert` above, and any other error is a toast with the API's message (section 9) |
| Success | the toasts above |

## Responsive

360 px: single column; each section's button is full width (`h-11`); the danger section keeps its outline. The two read-only rows (documento, tipo) stack their label above the value.

## Accessibility

- `h1` "Dados da companhia"; each section is an `h2`; the buttons' names state the object ("Remover companhia", not "Remover").
- The strong dialog's confirmation input is labelled and its disabled-button state is explained by the text above it: "O botão é liberado quando o nome estiver igual."
- Destructive buttons are not the first focusable element in the dialog (focus starts on "Cancelar").

## Acceptance criteria covered

None (no feature spec). Derived: only the name and the logo change (`company:update` covers both, #87 D-27); the document and kind are immutable; removing the company is owner only and publishes `CompanyRemoved` (the integration keys are revoked); any member can leave unless they are the last owner.

## Open points

- Q1 is answered by the API: the member's own role and member id come as `membership { member_id, role, permissions }` on `GET /company` and on each item of `GET /companies`.
- The purge (#14) and the list of removed companies (#22) now have screens: `company-purge.md`, `removed-companies.md`, and `screens/data_export/company-exports.md`. The texts of this page may now say "apagar", which Q11 had kept out until the purge existed.
- Having both "Remover a companhia" and "Apagar a companhia" on one page can confuse; the texts of each say what the other does not (Q58).
- The scheduled-purge banner is in the shell's banner slot (`purge-banner.md`), not on this page; this page only shows the block that replaces "Apagar a companhia" while a purge is scheduled.
