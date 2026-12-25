# Escolher a companhia

**Route:** `/companhias` (page) and `CompanyPickerDialog` (the same list in a dialog) · **Layout:** Bare · **Users:** every logged-in person · **Permission:** none (any authenticated user)

Rules: `backend/crates/party/docs/companies-and-members.md` (Company, list), `backend/docs/authorization.md` (Company kinds), `frontend/CLAUDE.md` (Active company). Patterns: `design-system.md` 3, 3.3, 6.6, 9.

## Purpose

Pick which of their companies the person works in now. It is the step after login when there is no obvious choice, the place to start when the person has no company, and the dialog that opens when the API says `400 company_required`.

One job: choose a company. The secondary action is "Criar companhia".

## When it appears

```mermaid
flowchart TD
    A["login ok"] --> B{"GET /companies"}
    B -->|"guardada ainda existe, ou só 1"| C["companhia ativa; vai para / ou retorno"]
    B -->|"mais de 1, sem guardada"| D["/companhias"]
    B -->|"nenhuma"| E["/companhias (vazio)"]
    F["qualquer chamada: 400 company_required"] --> G["CompanyPickerDialog"]
    G -->|"escolhe"| H["define a ativa, limpa o cache, repete as chamadas"]
    I["Trocar de companhia (cabeçalho)"] --> J["CompanySwitcher (popover), mesma lista"]
    D -->|"escolhe"| K["define a ativa; vai para retorno ou /"]
```

The stored `active_company_id` that is no longer in `GET /companies` (the person left it, or it was removed) is discarded and the picker opens.

## Layout (page)

```
+------------------------------------------------------------------+
| [S] SCVC Sistemas                                    (LD) Luan v |  Bare header
+------------------------------------------------------------------+
|                                                                  |
|   Escolha a companhia                                            |
|   Você pode trocar de companhia a qualquer momento, pelo menu    |
|   no topo.                                                       |
|                                                                  |
|   +------------------------------------------------------------+ |
|   | Cerealista Boa Safra                          [Cerealista] | |
|   | CNPJ 12.345.678/0001-95            Dono                    | |
|   +------------------------------------------------------------+ |
|   | Fazenda Santa Luzia                              [Fazenda] | |
|   | CPF 123.456.789-09                 Restringido             | |
|   +------------------------------------------------------------+ |
|                                                                  |
|   [ + Criar outra companhia ]                                    |
+------------------------------------------------------------------+
```

Empty (no company):

```
|   +------------------------------------------------------------+ |
|   |               (icon Building2)                             | |
|   |   Sua conta está pronta                                    | |
|   |   Se você vai bater o ponto, avise seu gestor que já se    | |
|   |   cadastrou. Quando ele liberar, a companhia abre aqui     | |
|   |   sozinha. Se a companhia é sua, crie agora.               | |
|   |                     [ Criar companhia ]                    | |
|   +------------------------------------------------------------+ |
```

While the page is empty and visible it reads the companies again every 15 seconds and on focus; when the first one arrives, it opens by itself (time-clock-invite AC-4).

The dialog version has the same rows inside a `Dialog` titled "Escolha a companhia" with the description "Selecione a companhia para continuar.", and no "Criar" button; with no company it says "Você ainda não tem uma companhia" and "Crie a sua ou peça a um dono para adicionar o seu e-mail ou celular a uma que já existe." (the person is in the middle of a task; the switcher and the picker page offer it).

## Components

`PageHeader`, a `RadioGroup`-like list of large rows (each row is a `button` with `role="option"` inside a `listbox`, or simply buttons in a `ul`; the choice acts at once, so plain buttons are used), `Badge` (kind), `Skeleton`, `Empty` (`EmptyMedia`, `EmptyTitle`, `EmptyDescription`, `EmptyContent`), `Alert`, `Button`, `Dialog` (the dialog version).

Each row shows: the name (`font-medium`), the kind `Badge` ("Fazenda" or "Cerealista"), the document with its type ("CNPJ 12.345.678/0001-95"), and the role `Badge` ("Dono" or "Restringido") when the API gives it. The row is 64 px high, `border`, `rounded-lg`, hover `bg-accent`, with a `ChevronRight` at the end.

## Fields

None. Each row is a choice.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the person's companies | `GET /companies?per_page=100` (`party_company_list`): the active companies the user is a member of, newest first, each with `id`, `name`, `document`, `kind`, `created_at`, `deleted_at`, and `membership { member_id, role, permissions }`. It takes only `page` and `per_page` |
| Choose a row | makes it the company of this tab and the one a new tab opens (`frontend/CLAUDE.md`, "Active company"), clears the query cache, goes to `retorno` (if present and relative) or `/`; in the dialog, closes it and runs the failed requests again | none (the list is already loaded) |
| Criar companhia / Criar outra companhia | goes to `/companhias/nova`, keeping `retorno` | none |
| Sair (user menu in the Bare header) | ends the session | `DELETE /auth/sessions/current` |

## States and texts

| State | What the user sees |
|---|---|
| Loading | 3 skeleton rows of 64 px under the real title |
| Loaded | the rows |
| Empty | the `Empty` above |
| Error | `Alert` destructive "Não foi possível carregar suas companhias." with the API's message when there is one, and "Tentar de novo" |
| One company, no stored choice | never shown: the app goes straight in |
| No permission | not applicable (any user lists their own companies) |

## Responsive

360 px: rows full width, name and badges wrap onto two lines, the role under the document. The "Criar outra companhia" button is full width at the end of the list.

## Accessibility

- `h1` "Escolha a companhia". The list is a `ul` of buttons; each button's name is "Abrir {nome}, {tipo}, {perfil}".
- On load, focus goes to the first row (page version) so a keyboard user chooses with Enter; in the dialog, Radix puts it on the first row.
- The kind and the role are words in badges, not colors.

## Acceptance criteria covered

None (no feature spec). Derived: `GET /companies` lists only the companies the user is a member of, and removed ones are not listed (the removed companies the user owns have their own page, `removed-companies.md`, #22).

## Open points

- Q1 is answered by the API and confirmed in `openapi.json`: each `GET /companies` item carries `membership { member_id, role, permissions }`, so the row shows the role badge. The list is paginated (at most 100 per call); a person with more than 100 companies is not expected, and the page reads only the first call.
- Under the list (and in the empty state) the page offers two links for what happens to a company after it is gone: "Companhias removidas" (`/companhias/removidas`, `removed-companies.md`), shown when the user owns a removed company, and "Dados exportados" (`/companhias/exportacoes`, `screens/data_export/company-exports.md`), shown when the user has an export being built or ready. Both use the reads of the shell (3.7). The `removed=true` read is the API's as built (`GET /companies?removed=true`, newest removal first, owners only) and is in `openapi.json` (Q55); the link stays hidden on any error (3.7).
