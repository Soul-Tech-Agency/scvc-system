# Regras fiscais

**Route:** `/fiscal/regras` · **Layout:** App · **Users:** the owner (sets the rules up with the accountant and sees at once what is missing), the clerk who issues notes (reads); read-only for anyone with only `tax_rule:read` · **Permission to open:** owner or `tax_rule:read`; the actions need `tax_rule:create`, `tax_rule:update`, and `tax_rule:delete`; the rows of the grid need `tax_profile:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/fiscal/docs/tax-rules.md` (TaxRule, CustomerTaxProfile, Choosing a note's tax rule, Usecases: tax rule register / update / get / list / remove, Routes). Contract: `src/infra/http/tax_rule.rs` (`fiscal_tax_rule_*`). Feature: `docs/product/features/tax-rules.md` (#12). Patterns: `design-system.md` 6.1, 6.5, 6.6, 6.9 (fiscal), 8.

## Purpose

The same sale of corn has different taxes depending on who buys it and where. Each issued note uses **one rule**, chosen by the system from the operation, the buyer's customer profile, and whether the buyer is in or out of the issuer's state, and, when there is one, the product's NCM. The user never picks a rule on a note (`issue-invoice-dialog.md`).

So the page does one thing: **show, as a grid, which combinations have a rule and which do not**, and take the owner to fill the empty ones. Rows are the customer profiles, columns are "Dentro do estado" and "Fora do estado". An empty cell means: a sale to that kind of customer, there, cannot be invoiced (`tax_rule_missing`).

The values of a rule (CFOP, CST or CSOSN, rates) are the accountant's. The page does not suggest any and does not create any on the company's behalf.

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------+
| Regras fiscais                                                              [ + Nova regra ]   |
| 4 de 6 combinações têm regra                                                                   |
| Cada nota usa a regra do tipo de cliente e do destino da venda. Preencha com o seu contador:   |
| o sistema não sugere valores.                                                                  |
|                                                                                                |
| (!) Faltam regras para 2 combinações. Uma venda para elas não recebe nota fiscal.              |
|                                                                                                |
| [ Operação: Venda v ]            (shown only when the company has more than one)               |
|                                                                                                |
| Venda                                                                                          |
| +---------------------------+------------------------------+-------------------------------+  |
| | Tipo de cliente           | Dentro do estado             | Fora do estado                |  |
| |---------------------------+------------------------------+-------------------------------|  |
| | Produtor rural            | Venda a produtor rural       | (!) Sem regra                 |  |
| | [Do sistema]              |   dentro do estado           |     [ Cadastrar regra ]       |  |
| |                           | CFOP 5101                    |                               |  |
| |---------------------------+------------------------------+-------------------------------|  |
| | Empresa contribuinte      | Venda a empresa contribuinte | Venda a empresa contribuinte  |  |
| | do ICMS [Do sistema]      |   dentro do estado           |   fora do estado              |  |
| |                           | CFOP 5101                    | CFOP 6101                     |  |
| |---------------------------+------------------------------+-------------------------------|  |
| | Não contribuinte          | Venda a não contribuinte ... | (!) Sem regra                 |  |
| | [Do sistema]              | CFOP 5101  · 1 por NCM       |     [ Cadastrar regra ]       |  |
| +---------------------------+------------------------------+-------------------------------+  |
|                                                                                                |
| Regras por NCM                                                                                 |
| Valem só para o produto com aquele NCM, no lugar da regra geral da mesma combinação.          |
| +--------------------------------------------------------------------------------------------+ |
| | Nome                          Tipo de cliente   Destino            NCM         CFOP   [..] | |
| | Venda de milho a não contr... Não contribuinte  Dentro do estado   1005.90.10  5101   [..] | |
| +--------------------------------------------------------------------------------------------+ |
|                                                                                                |
| Perfis de cliente: gerenciar                                                                   |
+------------------------------------------------------------------------------------------------+
```

(The CFOP values are only a shape; the screen shows what the company registered.) The grid fills the width. Each cell is either a rule or the empty cell.

- **Cell with a rule:** the rule's name as a link to `/fiscal/regras/{id}` (`tax_rule:update`, else read-only), the CFOP in `text-muted-foreground` ("CFOP 5101"), and, when rules by NCM exist for the same combination, the link "{n} por NCM" (sets the NCM table's filters to that profile and destination, and moves focus to it).
- **Empty cell:** the icon `AlertCircle`, the words "Sem regra" in `text-warning`, and, with `tax_rule:create`, the button "Cadastrar regra" (`outline`, `sm`, named "Cadastrar regra para {perfil}, {destino}") that opens the form with the combination already filled (`/fiscal/regras/nova?operacao=sale&perfil={id}&destino=in_state`). Without the permission, only the words.
- **Row header:** the profile's name, with the badge "Do sistema" (6.9) for the three the system derives from a partner's data.

Phone (360 px): the grid becomes one block per profile, with the profile as a heading and two rows under it ("Dentro do estado", "Fora do estado"), each with the rule or the empty state and its button full width at 44 px. The NCM rules are list items.

**While Pending 1 is open (the shape of the taxes is not defined), no rule can be created.** The page keeps showing the grid and the rules that exist. "Nova regra" and the cell buttons "Cadastrar regra" still open the form, whose "Cadastrar regra" is disabled and carries the notice "Os campos dos tributos ainda estão sendo definidos com o contador. Até lá, não é possível cadastrar uma regra." (`tax-rule-form.md`). The list says nothing of it: the person learns it where they would act, in the form. Whether the list entries should also be disabled, or the notice shown on the list, is Q96.

## Components

`PageHeader` (primary action "Nova regra", owner or `tax_rule:create`), `Alert` (warning, the count of what is missing), `FilterBar` with a `Select` for the operation (hidden while there is only one), a table built with `Table` for the grid (a layout table with `th scope="row"` and `th scope="col"`, not `DataTable`), `DataTable` with `mobileRow` for the rules by NCM, `Badge`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Operação | "Operação: Venda" | the operations the module has (today only Venda, `sale`); hidden while there is one | `operacao` (the API's value) | `operation` |
| (chip) A combination of the grid | "Só: {perfil}, {destino}" with an `X`; set by the cell links "{n} por NCM" | none | `perfil` (the id), `destino` (`in_state`, `out_of_state`) | `profile_id`, `destination` |

The list of rules is small (a handful of profiles by two destinations by a few NCMs), so the screen requests `per_page=100` and shows the NCM table's pager only past 100.

## What counts as a cell

The grid is made on the screen from two reads: the company's profiles (`GET /tax-profiles`, ordered by name) and the rules of the operation (`GET /tax-rules?operation=sale`). A cell holds the rule with the same profile and destination and **no NCM** (the one used for every product). A rule with an NCM never fills a cell, so a combination that only has a rule by NCM still shows "Sem regra": the sale of any other product has none. The header count "4 de 6 combinações têm regra" counts those cells; it does not count the NCM rules.

Without `tax_profile:read` the rows cannot be drawn: the page lists the rules in the NCM table's format and shows the `Alert` (info) "Você não tem permissão para ver os perfis de cliente, então a grade não pode mostrar o que falta."

## Columns (rules by NCM)

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | the name as a link to `/fiscal/regras/{id}` | left | `name` |
| Tipo de cliente | the profile's name ("Perfil removido" when `profile_name` is `null`) | left | `profile_id`, `profile_name` |
| Destino | "Dentro do estado" or "Fora do estado" | left | `destination` |
| NCM | `Ncm` display (7.11), "1005.90.10" | left, `tabular-nums` | `ncm` |
| CFOP | the code | left, `tabular-nums` | `cfop` |
| (Ações) | `MoreHorizontal` menu | right | — |

The section is drawn only when there is at least one such rule, or the member may create one; otherwise it is absent. Empty with the permission: the text "Nenhuma regra por NCM. Use quando o seu contador disser que uma cultura tem tributação diferente." and the button "Nova regra" (the same as the header's).

## Row actions

A rule in a cell has the same menu on the cell's top right; the NCM table has it in its last column. The button is named "Ações da regra {nome}".

| Item | Visible when | What it does |
|---|---|---|
| Editar (or "Ver" without `tax_rule:update`) | always | goes to `/fiscal/regras/{id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=tax_rule&registro={id}` |
| Remover | owner or `tax_rule:delete`; after a `Separator`, `text-destructive` | the confirmation below |

**Remover confirmation (`simple`):** title "Remover a regra {nome}?"; text "As próximas notas não usam mais esta regra, e as vendas para este tipo de cliente ficam sem regra até você cadastrar outra. As notas já emitidas não mudam."; buttons "Cancelar" and "Remover". Pending "Removendo…". Success: toast "Regra removida." and the grid updates, showing the empty cell. Errors: the module names no code for the removal of a rule (it answers 404 `not_found` when someone removed it first, 409 `conflict` when it changed at the same time), so the API's message is a toast and the dialog stays open (section 9); after a 404 the grid is read again.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the profiles and the rules (newest first; the rule list takes `operation`, `profile_id`, `destination`, and `ncm`) | `GET /tax-profiles?per_page=100` (`fiscal_tax_profile_list`) and `GET /tax-rules?operation=sale&per_page=100` (`fiscal_tax_rule_list`) |
| Nova regra | goes to `/fiscal/regras/nova` | none |
| Cadastrar regra (a cell) | goes to `/fiscal/regras/nova` with the combination in the URL | none |
| Remover | the confirmation above | `DELETE /tax-rules/{id}` (`fiscal_tax_rule_remove`) |
| Gerenciar perfis de cliente | goes to `/fiscal/perfis` (with `tax_profile:read`) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; a skeleton of the grid (3 rows by 2 cells) and of the NCM table |
| Complete (every cell has a rule) | the description reads "Todas as combinações têm regra" and the `Alert` is not drawn |
| Some cells empty | the description "{n} de {total} combinações têm regra", the `Alert` (warning, `role="status"`) "Faltam regras para {k} combinações. Uma venda para elas não recebe nota fiscal." (singular: "Falta a regra para 1 combinação. Uma venda para ela não recebe nota fiscal.") |
| No rule at all | the grid with every cell empty; above it, `Empty`-style text: "Nenhuma regra fiscal ainda" · "Preencha as regras com o seu contador. Elas decidem o CFOP e os impostos de cada nota." and the button "Cadastrar regra" in the first cell |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Success | the toast of the removal |

## Responsive

360 px as above. The primary button goes under the title, full width. The grid's cell buttons are full width at 44 px.

## Accessibility

- The grid is a real `table`: a hidden `caption` "Regras fiscais da venda, por tipo de cliente e destino"; the profile is `th scope="row"`; the destinations are `th scope="col"`. An empty cell reads "Sem regra" and its button names the combination, so a screen reader hears the same as the eye sees.
- The empty cell is an icon and words, not color alone. The `Alert` is `role="status"`.
- Focus after a removal goes to the page heading. The link "{n} por NCM" moves focus to the NCM table's heading.

## Acceptance criteria covered

From `docs/product/features/tax-rules.md`:

| AC | Where |
|---|---|
| AC-5, AC-6 (the rule of the scope with the NCM beats the one for every product) | the grid holds the rule for every product; the NCM table holds the exceptions, and the description under its heading says they take the place of the general one |
| AC-7 (no rule for the scope: `tax_rule_missing`) | the empty cells say it before a sale is invoiced |
| AC-8 (a second rule for the same scope is a conflict) | `tax-rule-form.md` |
| User story "see at once what is missing" | the grid, its count, and the `Alert` |

## Open points

- The profile of each rule comes as `profile_id` and `profile_name` (Q49 answered).
- The exact values of a rule are the accountant's and are not on this page (Q51). Creation stays disabled in the form until Pending 1 is resolved (Q96 asks where the notice shows).
- The link at the bottom of the page reads "Perfis de cliente: gerenciar" (shown with `tax_profile:read`), and the `SectionNav` of the two profile pages is named "Perfis de cliente" (`tax-profiles.md`).
- The grid assumes the rows are the profiles not removed and the columns are the two destinations; a future operation reuses the same grid with its own `Select` option.
