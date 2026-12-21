# Imprimir contrato (the button on the contract's page, and "Qual modelo?")

**Where:** the header of `contract.md` (`/comercial/contratos/{id}`), for a purchase contract and a sale contract · **Users:** the office clerk who prints the contract for the signature, the owner · **Permission to see the button:** `contract:read` **and** `printable_form:issue` (owner has both) · **Company kinds:** a purchase contract only on a grain merchant (`contract.md`, "On a farm"); a sale contract on both · **Phone:** yes (360 px) · **Slice 1** of the printable documents (#87 v6; it delivers #67)

Rules: `docs/product/features/printable-forms.md` v6: AC-65, AC-59, AC-67, M-9, M-13, M-14. The screens that follow are `../printable_forms/document-issue.md` and `../printable_forms/issued-document.md`. Patterns: `design-system.md` 3.5, 6.4, 6.7, 8, 10.

## Purpose

Print the contract the clerk is looking at, in one tap: the document template written by the company, filled with this contract's data. The contract's page does not build the document and does not choose its text (that is the template's); it only starts the issue with this contract already chosen.

## The button

| Part | Rule |
|---|---|
| Label | **"Imprimir contrato"** (`outline`, icon `Printer`) |
| Place | in the header's button row, **after "Editar" and before "Mais ações"** (desktop). It is never the primary button: the contract's work (register a fixation or a purchase, link) stays first. On a phone the row under the primary button reads "Editar", "Imprimir contrato" and the menu button side by side (the label does not shorten); on a **closed** contract, where "Editar" and the primary button are gone, the row is "Imprimir contrato" and the menu |
| Shown when | the member has `contract:read` **and** `printable_form:issue`, **and** the company has at least one **published, not archived document template whose data source is this contract's kind** ("Contrato de compra" for a purchase contract, "Contrato de venda" for a sale contract) (AC-65). Without any such template the button **is not drawn** (no disabled button, no explanation: the contract's page is not where a company learns about templates) |
| Contract states | **open and closed** contracts can be printed (M-13); a removed contract is not on this page. There is **no "Encerrado" or "CANCELADO" mark** on the paper (M-13) |
| What it knows | the page asks for the templates after the contract has loaded: `GET /printable-forms/templates?kind=document&data_source={purchase_contract\|sale_contract}&usable=true` (ADR 0035 A2.14: the list answers a member with `printable_form:issue` or `read`, and with `usable=true` only published, not archived templates), which answers the id, name and published version number of each. While it loads, a `Skeleton` (a button's size) holds the button's place for a member who has both permissions, so the row does not jump; if the call fails or answers none, the slot disappears with no message and no toast (a missing optional button must not alarm anyone). The result is cached for the page's life |
| Click, one template | goes to `/formularios/modelos/{template_id}/emitir?contrato={contract_id}` (`document-issue.md`), contract chosen, focus on the first free field |
| Click, several templates | opens "Qual modelo?" (below) |
| Tooltip / description | none needed; the button's accessible name is "Imprimir contrato" and, when the contract has a number, `aria-describedby` points at the title |

## "Qual modelo?" (`Dialog`)

Opens only when there is more than one template. One short task (6.4).

```
+------------------------------------------------+
| Qual modelo?                               [x] |
| Escolha o documento para o contrato            |
| 004/2026 · João da Silva.                      |
|                                                |
| +--------------------------------------------+ |
| | Contrato de compra de grãos        Versão 2 | |
| +--------------------------------------------+ |
| | Contrato de compra com corretor    Versão 1 | |
| +--------------------------------------------+ |
|                                                |
|                                     [Cancelar] |
+------------------------------------------------+
```

| Part | Content |
|---|---|
| Title | "Qual modelo?" |
| Description | "Escolha o documento para o contrato {número · parceiro}." (the short form of `contract.md`, "How a contract is named": "004/2026 · João da Silva", or the partner's name alone when there is no number) |
| List | a `ul` of links (`<a>` rows, 48 px high), **by name, A to Z ignoring case and accents** (the API's order), each row: the template's name and, at the right in `text-muted-foreground`, "Versão {n}". The whole row is the target. Up to 8 rows without scrolling; beyond that the list scrolls inside the dialog (and a `SearchInput` "Buscar modelo" appears above it from 9 templates) |
| Choosing | a row **navigates** to `/formularios/modelos/{template_id}/emitir?contrato={contract_id}`; there is no "Continuar" button (one tap, as the screen's purpose is a choice, not a form) and nothing is saved |
| Footer | "Cancelar" (`outline`); Esc and the close button also close it and return focus to "Imprimir contrato" |
| Phone | the `Dialog` renders bottom-aligned, full width; rows 56 px; the footer's "Cancelar" is full width |

The dialog never opens another dialog. It remembers nothing (the last template used is not preselected: a spec didn't ask, and two contract templates are usually two different papers).

## States and texts

| State | What the user sees |
|---|---|
| Loading the templates | the `Skeleton` in the button's place |
| One or more templates | the button |
| None, or the call failed, or no permission | nothing in the button's place |
| The dialog's list empty (the last template was archived while the page was open) | `Empty` inside the dialog, text "Nenhum modelo disponível para este contrato." and "Fechar"; the button disappears after the next load |
| A template that needs `partner:read` and the member lacks it (M-25) | **the button is not hidden** and the template is listed in "Qual modelo?" like any other (the contract page cannot know which variables a template uses). Choosing it opens the issue screen, which shows "Você não tem permissão para ver parceiros." with the text "Este documento usa dados do parceiro do contrato. Para emitir, é preciso poder ver parceiros. Peça a um dono da companhia." (`../printable_forms/document-issue.md`); the member comes back with "Voltar para Modelos" or the browser's Back to the contract. With one template the click goes straight to that state |
| The issue screen's own states (the record no longer available, no permission, archived) | `../printable_forms/document-issue.md` |

## Accessibility

- The button is a native `button` with the visible words "Imprimir contrato" (the accessible name equals the visible label); the icon is decorative.
- "Qual modelo?" is a `Dialog` with `aria-labelledby` the title and `aria-describedby` the description; focus starts on the first row; Tab goes through the rows then "Cancelar"; arrow keys move between rows (a `role="list"` of links, not a menu). The rows are links named by "{nome}, versão {n}".
- After navigating, the issue page's focus rule applies. After "Cancelar", focus returns to the button.
- Touch targets: 44 px on phones, 36 px on desktop. The skeleton is `aria-hidden`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | as `contract.md`, plus the usable templates when the member has both permissions | `GET /printable-forms/templates?...` (above) |
| Imprimir contrato | one template: navigates; several: opens "Qual modelo?" | none |
| Choose a model | navigates to the issue | none (the issue page reads the contract) |

## Acceptance criteria covered

AC-65 (the button's conditions, one template opens the issue with the contract chosen, several ask "Qual modelo?", none shows nothing), AC-67 (`contract:read` and `printable_form:issue`), M-13 (open and closed), M-14, and #67's "print a contract" story through `../printable_forms/document-issue.md`.
