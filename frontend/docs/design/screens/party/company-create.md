# Criar companhia

**Route:** `/companhias/nova` · **Layout:** Bare (no active company) or App (when creating another one) · **Users:** every confirmed, logged-in person · **Permission:** none

Rules: `backend/crates/party/docs/companies-and-members.md` (Company, register), `backend/docs/authorization.md` (Company kinds). Patterns: `design-system.md` 6.3, 7.6, 9.

## Purpose

Register a company. The person who creates it becomes its first `Owner`. The document and the kind are fixed for life, so the screen says so before the person commits.

One primary action: "Criar companhia".

## Layout

```
+------------------------------------------------------------------+
|  < Escolher companhia                    (only if the user has some)
|                                                                  |
|  Criar companhia                                                 |
|                                                                  |
|  Nome da companhia                                               |
|  [__________________________________________]                    |
|                                                                  |
|  CPF ou CNPJ                                                     |
|  [__________________________________________]                    |
|  Não pode ser alterado depois.                                   |
|                                                                  |
|  Tipo de companhia                                               |
|  +-------------------------+  +-------------------------+        |
|  | (o) Fazenda             |  | ( ) Cerealista          |        |
|  | Estoque, financeiro e   |  | Tudo da fazenda, mais a |        |
|  | notas fiscais.          |  | balança e os tickets.   |        |
|  +-------------------------+  +-------------------------+        |
|  Não pode ser alterado depois.                                   |
|                                                                  |
|                          [ Cancelar ] [ Criar companhia ]        |
+------------------------------------------------------------------+
```

`max-w-2xl`. The kind cards are two columns from 640 px and stacked below.

## Components

`PageHeader` (with the back link), `FieldGroup`, `Field`, `Input`, `DocumentInput`, `FieldSet` with `RadioGroup` (each item a bordered label, `rounded-lg`, `border-input`, `has-[:checked]:border-primary has-[:checked]:bg-accent`; the check shows with a `Check` icon too), `FormActions`, `Alert`, `Spinner`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome da companhia | text, `autocomplete="organization"` | none | yes | empty; autofocus | "Informe o nome da companhia." | `name` |
| CPF ou CNPJ | `DocumentInput` | CPF or CNPJ (7.6) | yes | empty | as in sign-up (7.6) | `document` |
| Tipo de companhia | `RadioGroup`: "Fazenda" (`farm`), "Cerealista" (`grain_merchant`) | none | yes | none selected | "Escolha o tipo de companhia." | `kind` (`farm` or `grain_merchant`) |

- Helper under the document: "Não pode ser alterado depois." Helper under the kind: the same sentence. The card descriptions are short and say what the kind brings (the balança exists only for grain merchants).
- A company can be a CPF (a farm of a producer) or a CNPJ.

## Actions

| Action | What it does | Call |
|---|---|---|
| Criar companhia (submit) | on 201: stores the new company as the active one, clears the cache, shows the toast "Companhia criada.", goes to `/` | `POST /companies` `{ name, document, kind }` (`party_company_register`; `RegisterCompanyBody`) → 201 with the company, the creator as its owner. The route needs a session but no `X-Company-Id` |
| Cancelar / "Escolher companhia" link | goes back to `/companhias` (or to the previous page when creating from the switcher) | none |

## States and texts

| State | What the user sees |
|---|---|
| Default | as in the layout |
| Submitting | "Criando companhia…" with `Spinner`; the form disabled |
| 422 `invalid` | the API's message under the field |
| 409 `company_document_in_use` (the 409 has no `field`) | under "CPF ou CNPJ", with the focus on it: the API's message, "Já existe uma companhia com este CPF ou CNPJ." |
| 403 `forbidden` (the caller is not a confirmed user), 404 `not_found` (the user no longer exists), 401 | the standard handling (`design-system.md` section 9); a person with an unconfirmed account cannot reach this screen |
| 429 `company_day_limit` (5 created in 24 hours, the removed ones included), 422 `company_limit` (30 created and not removed) | `Alert` destructive at the top, with the focus on it: the API's message, "Cada pessoa cria no máximo 5 companhias em 24 horas. Tente de novo mais tarde." or "Cada pessoa cria no máximo 30 companhias, sem contar as removidas. Remova uma que não usa mais para criar outra." No button of its own; what was typed stays |
| Network failure | `Alert` destructive: "Sem conexão com o servidor. Confira a internet e tente de novo." |
| Success | toast "Companhia criada." and the app opens on the new company |
| Loading, empty | not applicable |

## Responsive

360 px: single column, `FormActions` sticky at the bottom with "Cancelar" and "Criar companhia" side by side. The kind cards are stacked, 72 px high each.

## Accessibility

- The kind is a `fieldset` with a legend "Tipo de companhia"; each option is a labelled radio, with the description tied by `aria-describedby`.
- Selected state: border, background, and a check icon, not color alone.
- Focus goes to the name field on load; after a failed submit, to the first invalid field.

## Acceptance criteria covered

None (no feature spec). Derived: the document is unique in the whole system; the kind and the document cannot be changed after creation; the creator is the first owner.

## Open points

- The descriptions of the two kinds are the designer's wording from the module table in `backend/docs/authorization.md`; the product owner can adjust them.
- A 409 on the document is an exact duplicate in the whole system. How a person who finds their own CNPJ already registered gets it back is "Document dispute" (Pending in `party/CLAUDE.md`): the screen offers no path for it. See Q12 in `design-system.md`, section 14, about the support contact.
