# Choose and create a company (escolher e cadastrar empresa)

## Purpose, users, route

- **Purpose:** after login, pick which company the user works in (every request carries it in `X-Company-Id`), and register a new company, choosing whether it is a **Fazenda** or a **Cerealista**.
- **Users:** every logged-in user. An owner creating a first company is the common case; a clerk or a scale operator who works in several companies uses the switcher.
- **Surfaces:**
  1. **Blocking dialog "Escolha a empresa"**: over the app shell, no route. Opens when there is no stored `active_company_id`, the stored one is not in `GET /companies`, or any request answers 400 `company_required`.
  2. **Company switcher** in the header (design-system 3.3). Its menu is specified there; this spec adds its states.
  3. **Page `/empresas/nova`**: create a company (account layout, no sidebar). It is also where a user with no company lands.
- **API:** `GET /companies` (`page`, `per_page`; items `id`, `name`, `document`, `kind`, `owner`, `created_at`), `POST /companies` (`name`, `document`, `kind`; 201 with `CompanyData`).

## Flow

```mermaid
flowchart TD
  L[After login / company_required] --> Q{GET /companies}
  Q -->|0| N[/empresas/nova: Cadastre sua primeira empresa/]
  Q -->|1| S[Store id, go on]
  Q -->|2 or more| D[Dialog: Escolha a empresa]
  D -->|choose| S
  D -->|Cadastrar empresa| N
  N -->|POST /companies 201| S2[Store the new id, go to /]
  N -->|422 document_in_use / invalid| N
  S --> H[/ with the shell, menu filtered by kind/]
  S2 --> H
```

The design-system says a user with no company sees a page "Você ainda não tem uma empresa" with an action. This spec goes straight to the form (one step less): the page opens with the title "Cadastre sua primeira empresa" and the form. Design-system 3.3 is updated by reference. The text "Você ainda não tem uma empresa" stays as the form's subtitle.

## Layout

Dialog "Escolha a empresa" (desktop `Dialog` 28rem; on `base`, a full-height `Drawer` that cannot be dismissed):

```
+----------------------------------------------+
|  Escolha a empresa                           |
|  Você participa de mais de uma empresa.      |
|  ( ) Fazenda Boa Vista        [Fazenda]      |
|      12.345.678/0001-90 · Dono               |
|  ( ) Cerealista Boa Safra     [Cerealista]   |
|      98.765.432/0001-10                      |
|  [Buscar empresa...]   (only above 7 items)  |
|  ------------------------------------------ |
|  + Cadastrar empresa                         |
|                                 [ Entrar ]   |
+----------------------------------------------+
```

Page `/empresas/nova`:

```
+----------------------------------------------------------+
| [logo]                                  [JS v]           |
+----------------------------------------------------------+
|  Cadastre sua primeira empresa                           |
|  Você ainda não tem uma empresa. Cadastre uma para usar. |
|                                                          |
|  Tipo de empresa                                         |
|  +--------------------------+ +-------------------------+|
|  | (o) Fazenda              | | ( ) Cerealista          ||
|  | Estoque, financeiro e    | | Tudo da fazenda, mais a ||
|  | parceiros.               | | balança: tickets e      ||
|  |                          | | códigos da balança.     ||
|  +--------------------------+ +-------------------------+|
|  Não pode ser alterado depois.                           |
|                                                          |
|  Nome da empresa            [                         ]  |
|  CPF ou CNPJ                [                         ]  |
|                                                          |
|                     [Cancelar]   [ Cadastrar empresa ]   |
+----------------------------------------------------------+
```

The title is "Cadastrar empresa" when the user already has companies (opened from the switcher), with a "Cancelar" that returns to the previous page. A user without a company has no Cancelar (nothing to return to), only "Sair" in the user menu.

## Components

Dialog: `Dialog`/`Drawer` (`ResponsiveDialog`, not closable: no `X`, Escape disabled, `onInteractOutside` prevented), `RadioGroup` of option rows, `Badge` for kind, `Command` when above 7 companies, `Button`. Page: `Card`, `RadioGroup` with two option cards, `Field`/`Input`, `DocumentInput`, `Button`, `Alert`.

## Fields (`/empresas/nova`)

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Tipo de empresa | `RadioGroup` of two cards: "Fazenda", "Cerealista" | none | yes | none selected, so the user decides (a wrong kind can't be undone) | "Escolha o tipo da empresa." | `kind` (`farm`, `grain_merchant`) |
| Nome da empresa | `Input` | none; trimmed; no line breaks | yes | empty | "Informe o nome da empresa." | `name` |
| CPF ou CNPJ | `DocumentInput` | as design-system 5.2 | yes | empty | "Informe um CPF ou CNPJ válido." | `document` |

Help under the kind: "Não pode ser alterado depois." with the lock icon. Under the document: "Não pode ser alterado depois." (both are immutable per the party doc). The card descriptions are derived from the module table (the scale exists only for Cerealista): "Fazenda: estoque, financeiro e parceiros." / "Cerealista: tudo da fazenda, mais a balança (tickets e códigos da balança)." Marked as proposed copy for the product owner to confirm.

Dialog has no fields; the selection is a single `RadioGroup` with the label "Empresa" (visually hidden, the title names it).

## Actions

| Action | What it does |
|---|---|
| Choose a company (dialog) | Single click selects and confirms with "Entrar" (Enter works on the focused option). Saves `active_company_id` in `localStorage`, clears the query cache, navigates to `/` (or to `voltar` after login). Dialog closes. |
| Cadastrar empresa (dialog item) | navigates to `/empresas/nova`; the dialog closes and the page has "Cancelar" back to the dialog's origin. |
| Cadastrar empresa (page, primary) | `POST /companies`. 201: stores the new `id` as active, clears the cache, toast "Empresa cadastrada.", navigates to `/`. The creator is the owner. |
| Search in the dialog | filters the loaded list on the client (at most 100 companies are loaded). |
| Switcher (header) | as design-system 3.3: switching clears the cache and goes to `/`. |

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid`, `field` `name` / `document` / `kind` | under the field |
| 422 `document_in_use` | under CPF ou CNPJ: "Já existe uma empresa com este CPF ou CNPJ." |
| 409 `conflict` | `Alert` at the top: API message, with "Tentar de novo" |
| 401 | `/entrar?voltar=...` |
| `GET /companies` fails | in the dialog: `ErrorState` with "Tentar de novo"; the dialog stays |

## States

| State | What the user sees |
|---|---|
| Loading list | 3 `Skeleton` option rows in the dialog |
| One company | no dialog; selected silently |
| None | the create page |
| Create submitting | button "Cadastrando...", form disabled |
| Stored company vanished (removed or user removed from it) | dialog opens with the others; if none left, the create page |
| No permission | n/a: any logged-in user can create a company |

## Responsive and accessibility

- 360 px: the dialog is a full-height `Drawer`; each option row is at least 56 px with the name, the kind badge, and the masked document; the kind cards stack in one column.
- The blocking dialog traps focus, has `role="dialog"` and `aria-modal`, focus on the first option, and `aria-describedby` for the sentence "Você participa de mais de uma empresa. Escolha onde quer trabalhar." Because it cannot be closed, "Sair" is offered as a `ghost` button at the bottom.
- The kind badge always has text ("Fazenda", "Cerealista"), not an icon alone. Current company: check icon and `aria-current="true"`.
- The kind cards are radio inputs with visible labels; the card selection uses border and a check icon, not color alone.
- Document shown masked everywhere; never in the URL.

## Acceptance criteria covered

No feature spec. Follows `crates/party/CLAUDE.md` (Company register, list), `backend/CLAUDE.md` (Company kinds), and design-system 3.2 and 3.3.

## Notes and questions

- Q11: no spec yet for the company's own settings (rename, remove, purge of the active company). The scheduled-purge banner (3.3) needs `GET /company` to return the purge request, which is not in the OpenAPI yet (slice #14/#22), so the banner is not part of this spec's build.
- `GET /companies` does not take filters and returns only active companies; removed ones are in `party/removed-companies.md`.
