# Padrões de classificação

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/comercial/contratos`. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/comercial/padroes-de-classificacao` · **Layout:** App · **Users:** the owner and the member the owner trusts with it (sets the standard once per grain), the grain trader (reads it); read-only for anyone with only `quality_standard:read` · **Permission to open:** owner or `quality_standard:read`; the actions need `quality_standard:update` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/quality-standards.md` (QualityStandard, QualityItem, On a sale contract, Usecases, Routes), `docs/product/features/sale-contract-quality-standard.md` (AC-1, AC-4, AC-5, AC-10). Patterns: `design-system.md` 6.1, 6.5, 6.21 (`QualityItemsField`), 7.3, 8, 9. The operation names (`finance_quality_standard_*`) follow the module's pattern and are confirmed when the backend is built.

## Purpose

Keep, for each grain, the company's **classification standard**: the limits the grain delivered under a sale contract must respect ("umidade até 14%, sem impurezas, ardidos e avariados até 8% no total"). It is set once per product. Every new **sale** contract of that product starts with a copy of it, which the trader can change on that contract (`contract-form.md`); changing the standard later never touches contracts that already exist (AC-4).

It is the standard of the **contract**, not of a load. Each load's laudo, issued by the classifier, and the comparison with these limits are a later feature (backlog #30), and so is printing the contract.

Because the standard is the company's terms for every buyer, changing it needs its own permission, which the owner grants (`quality_standard:update`).

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------+
| Padrões de classificação                                              [ + Novo padrão ]        |
| 2 padrões                                                                                      |
| Os limites de qualidade que o grão de um contrato de venda deve respeitar. Cada contrato de    |
| venda novo começa com uma cópia do padrão do produto.                                          |
|                                                                                                |
| +--------------------------------------------------------------------------------------------+ |
| | Produto     Itens     Resumo                                                           [..]  | |
| |--------------------------------------------------------------------------------------------| |
| | Soja        5 itens   Umidade até 14,00 %; Matérias estranhas e impurezas até 0,00 %;      [..] | |
| |                       Ardidos e avariados (total) até 8,00 %; +2                           | |
| | Milho       3 itens   Umidade até 14,50 %; Impurezas até 1,00 %; Ardidos até 6,00 %       [..] | |
| +--------------------------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------------------------+
```

"Resumo" shows the first three items in the form the screens use for a limit (6.21) and "+{n}" for the rest, truncated to two lines, with the whole list in the `title`. A small list: no search, no filter, no pager.

Phone (360 px): each product is a list item: the name as a link, "5 itens" and the first two items below in `text-muted-foreground`, the menu button at the top right.

## Components

`PageHeader`, `DataTable` with `mobileRow` (no pager: `per_page=100`), `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | the product's name as a link to `/comercial/padroes-de-classificacao/{product_id}` ("Produto removido" when `product_name` is `null`) | left | `product_id`, `product_name` |
| Itens | "{n} itens" ("1 item") | right, `tabular-nums` | `items` (its length) |
| Resumo | the first three items as 6.21 writes a limit, then "+{n}" | left | `items[]` |
| (Ações) | `MoreHorizontal` menu | right | — |

The order is the API's: the product's name.

## Row actions

The menu button is named "Ações do padrão de {produto}".

| Item | Visible when | What it does |
|---|---|---|
| Editar (or "Ver" without `quality_standard:update`) | always | goes to `/comercial/padroes-de-classificacao/{product_id}` |
| Remover o padrão | owner or `quality_standard:update`; after a `Separator`, `text-destructive` | the confirmation below |

**Remover o padrão (`simple`):** title "Remover o padrão de classificação de {produto}?"; text "Os contratos de venda novos de {produto} passam a começar sem padrão. Os contratos que já existem mantêm os itens deles. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover padrão" (pending "Removendo…"). Success: toast "Padrão removido." and the list reloads. There is no `DELETE`: an empty list of items removes the standard.

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo padrão (`quality_standard:update`) | goes to `/comercial/padroes-de-classificacao/novo` | none |
| Open the list | loads the standards | `GET /quality-standards?per_page=100` (`finance_quality_standard_list`) → `{ data: [{ product_id, product_name, items }] }` ordered by the product's name |
| Remover o padrão | the confirmation | `PATCH /quality-standards/{product_id}` `{ items: [] }` (`finance_quality_standard_update`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real header; 3 skeleton rows (3 list items on a phone) |
| Empty | `Empty` with icon `ClipboardCheck`, title "Nenhum padrão de classificação", text "Defina o padrão de cada grão, por exemplo umidade até 14%. Todo contrato de venda novo começa com uma cópia dele, e você pode ajustar em cada contrato.", button "Definir padrão" (only with `quality_standard:update`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Success | the toast above |

## Responsive

360 px as above; the primary button "Novo padrão" goes under the title, full width.

## Accessibility

- Table `caption` "Lista de padrões de classificação"; the first column is the link; the summary is plain text. The count is announced politely.
- Focus after a removal goes to the page heading.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (a member with `quality_standard:update` sets the soybean standard, which keeps its items in that order) | the list and `quality-standard-form.md` |
| AC-4 (a contract registered before a change keeps its items; only later ones take the new) | the sentence in the form of the standard; the list never promises anything about contracts that exist |
| AC-5 (a product without a standard: its new sale contracts start without one) | the empty state and the removal's sentence |
| AC-10 (a member without `quality_standard:read` or `:update` cannot read or change the standards) | `ForbiddenState`; the actions are absent without `:update` |

## Open points

- The module does not say whether the list is paginated; with a handful of grains it asks for `per_page=100` and shows no pager.
