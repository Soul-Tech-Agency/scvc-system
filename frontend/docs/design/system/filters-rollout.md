# Filters: inventory and rollout (applies 6.26)

Temporary working file: it holds the audit of 2026-10-30 and the migration plan. When every batch is done, keep only the table "Visible and in Mais filtros" as the reference of each screen and delete the rest. The pattern is `patterns-filters.md` (6.26). Source: reading the code of `frontend/src` on 2026-10-30 (static: the app was not run, so the "stretched" findings come from the classes, not from screenshots; `frontend-qa` confirms them with a screenshot at 1280 and 768 px before and after).

Terms: **today** = controls rendered in the bar now (desktop). **Main** = visible in the bar. **Mais** = inside "Mais filtros". **Phone inline** = stays inline on a phone (the rest goes to the sheet). Names in the filter columns are the labels the user reads. Presentation only: every filter, URL parameter, API parameter, default, and permission stays as built.

## What the audit found

1. **Too many at once.** `contracts` shows 8 controls (9 with "Via assinada"), `tickets` 8 to 10, `movements`, `stock-balances`, `applications` and the audit `requests` list 6, and `purchases`, `sales`, `withdrawals`, `titles` (payable and receivable), `invoices`, and the audit `changes` list 5 or more. Only `tasks` already has a "Mais filtros" (a local `Collapsible`, with 5 visible and 4 hidden).
2. **One filter as wide as the screen.** Cause: `AsyncCombobox` is `w-full`; the filter comboboxes that do not pass `md:w-56` fill a whole row of the wrapping bar. Affected today: `contracts` (Produto, Parceiro, Corretor), `commercial-filters` (Produtor/Comprador, Produto: purchases, sales, withdrawals), `commissions` (Corretor), `titles` (Parceiro), `applications` (Talhão, Produto), `withholdings` (Produtor), `movements` and `balances` already set the width (`FILTER_WIDTH`), `harvest-select` is `md:w-auto` but its trigger is `w-full`. `PeriodFilter`/`MonthRangeFilter` carry `max-md:w-full` on the standalone pages (`cost`, `category-report`, `employee-payments-summary`), and `FilterSelect` is `w-full` below 768 px, so a single filter on a phone is a full-width bar: correct for touch, but the desktop rule is "natural width".
3. **Inconsistent placement.** The period sits in the `search` slot in `tickets`, `shifts`, `observations` and as a normal filter elsewhere; the phone sheet starts at 3 filters regardless of which matter.
4. **Contracts** now also carry the "Via assinada" select (`contract-signed-copies.md`, "The filter 'Via assinada'"): see its row.

## Inventory (39 screens: 38 lists with filters, 1 with only a date)

The drying module is being removed (ADR 0007, `build/remove-drying-fe`): its screens (shifts, dryers, silos, cost) are out of the inventory and of the batches. Row numbers keep the original numbering, so 29-32 are intentionally absent.

`Today` counts the filter controls (the search not counted). "Visible → Mais" is the target.

### Comercial and financeiro (module `finance`: 17 screens)

| # | Screen / route / component | Today | Target visible (main) | Mais filtros | Phone inline |
|---|---|---|---|---|---|
| 1 | Contratos (**migrate after #68**) `/comercial/contratos` · `contracts-page.tsx` | search (número) + 8: Situação, Tipo¹, Via assinada, Safra, Produto, Parceiro, Corretor, Pagamento | **Situação, Via assinada, Safra** | Tipo¹, Produto, Parceiro, Corretor, Pagamento (4 on a farm) | Situação, Via assinada |
| 2 | Compras `/comercial/compras` · `commercial-filters.tsx` | 5: Período, Produtor, Situação, Produto, Safra (+ chip Contrato) | **Período, Produtor, Situação** | Produto, Safra | none |
| 3 | Vendas `/comercial/vendas` · same | 6: Período, Comprador, Situação, Produto, Safra, Com saldo não alocado (#121) (+ chips Contrato, Ticket, Movimento) | **Período, Comprador, Situação** | Produto, Safra, Com saldo não alocado | none |
| 4 | Retiradas `/comercial/retiradas` · same | 5: Período, Produtor, Situação, Produto, Safra (+ chips Ticket, Movimento) | **Período, Produtor, Situação** | Produto, Safra | none |
| 5 | Comissões `/financeiro/comissoes` · `commissions-page.tsx` | 3: Período, Situação, Corretor | all 3 | none | none |
| 6 | Fretes `/financeiro/fretes` · `freights-page.tsx` | 3: Período, Transportadora, Quem paga | all 3 | none | none |
| 7 | Compras de insumos `/financeiro/compras-de-insumos` · `input-purchases-page.tsx` | 4: Período, Fornecedor, Produto, Situação | all 4 | none | none |
| 8 | Lousa `/comercial/lousa` · `board-prices-page.tsx` | 2: Produto, Período | both | none | none |
| 9 | Posição da safra `/comercial/posicao-da-safra` · `harvest-position-page.tsx` | 1: Safra (required) | it (natural width) | none | it |
| 10 | Contas a pagar `/financeiro/contas-a-pagar` · `titles-page.tsx` | 5, 7 on a farm: Vencimento, Situação, Parceiro, Categoria, Origem, (Safra, Plantio) (+ chip Origem) | **Vencimento, Situação, Parceiro** | Categoria, Origem, (Safra, Plantio) | none |
| 11 | Contas a receber `/financeiro/contas-a-receber` · same | same as 10 | same as 10 | same | none |
| 12 | Lançamentos `/financeiro/lancamentos` · `transactions-page.tsx` | 4, 6 on a farm: Período, Sentido, Conta, Categoria, (Safra, Plantio) | **Período, Sentido, Conta, Categoria** (4) | (Safra, Plantio) on a farm only | none |
| 13 | Categorias `/financeiro/categorias` · `categories-page.tsx` | 1: Tipo | it | none | it |
| 14 | Impostos retidos `/financeiro/impostos-retidos` · `withholdings-page.tsx` | 4: Período, Situação, Imposto², Produtor | all (3 without `tax:read`) | none | none |
| 15 | Impostos (cadastro) `/financeiro/impostos-retidos/impostos` · `withholding-taxes-page.tsx` | 1: Situação | it | none | it |
| 16 | Pagamentos a funcionários `/financeiro/pagamentos-a-funcionarios` · `employee-payments-page.tsx` | 4: Meses, Funcionário, Tipo, Situação | all 4 | none | none |
| 17 | Resumos: `…/pagamentos-a-funcionarios/resumo` (Meses) and `/financeiro/resumo-por-categoria` (Período) · standalone controls | 1 each | it (natural width, no `w-full` from 768 px) | none | it |

¹ only on a grain merchant. ² only with the permission to read taxes.

### Balança (module `weighing`: 4)

| # | Screen / route / component | Today | Target visible | Mais filtros | Phone inline |
|---|---|---|---|---|---|
| 18 | Tickets `/balanca/tickets` · `tickets-page.tsx` | search + 9: Período, Situação, Sentido, Balança³, Produto, Parceiro (+ Papel when a partner is chosen), Pesagem avulsa, Correção (+ chips) | **Período, Situação, Sentido** | Balança³, Produto, Parceiro (+ Papel next to it), Pesagem avulsa, Correção | none |
| 19 | Códigos de participantes `/balanca/codigos/participantes` · `participant-aliases-page.tsx` | search + 3: Papel, Parceiro, Balança³ | all | none | none |
| 20 | Códigos de produtos `/balanca/codigos/produtos` · `product-aliases-page.tsx` | search + 2: Produto, Balança³ | all | none | none |
| 21 | Códigos de descontos `/balanca/codigos/descontos` · `discount-aliases-page.tsx` | search + 2: Umidade (switch/select), Balança³ | all | none | none |

³ only with more than one scale.

### Estoque (module `inventory`: 4)

| # | Screen / route / component | Today | Target visible | Mais filtros | Phone inline |
|---|---|---|---|---|---|
| 22 | Movimentos `/estoque/movimentos` · `movements-page.tsx` | 6: Período, Tipo, Produto, Dono, Safra, Usado na safra | **Período, Tipo, Produto** | Dono, Safra, Usado na safra | none |
| 23 | Saldos `/estoque/saldos` · `stock-balances-page.tsx` | 6: Produto, Dono, Safra, Categoria, Subtipo, Mostrar zerados | **Produto, Safra, Categoria** | Dono, Subtipo, Mostrar zerados | none |
| 24 | Produtos `/estoque/produtos` · `products-page.tsx` | search + 2: Categoria, Subtipo | all | none | none |
| 25 | Safras `/estoque/safras` · `harvests-page.tsx` | 2: Cultura, Vigente em | both | none | none |

### Lavoura (module `farming`: 3)

| # | Screen / route / component | Today | Target visible | Mais filtros | Phone inline |
|---|---|---|---|---|---|
| 26 | Aplicações `/lavoura/aplicacoes` · `applications-page.tsx` | 6: Período, Safra, Talhão, Propriedade, Produto, Situação | **Período, Safra, Situação** | Talhão, Propriedade, Produto | none |
| 27 | Talhões `/lavoura/talhoes` · `fields-page.tsx` | search + Propriedade⁴ | both | none | none |
| 28 | Propriedades `/lavoura/propriedades` · `properties-page.tsx` | search only | it (search at `w-72`) | none | it |

⁴ only when there is a property.

### Tarefas, Compras (pedidos), Fiscal, Pessoas, Auditoria

| # | Screen / route / component | Today | Target visible | Mais filtros | Phone inline |
|---|---|---|---|---|---|
| 33 | Tarefas `/tarefas` · `tasks-filters.tsx` | search + 9: Status, Situação, Área, Responsável, Prioridade visible; Setor, Quem pediu, Criada em, "Ex-responsável" in a `Collapsible` | **Status, Situação, Responsável** | Área, Setor, Prioridade, Quem pediu, Criada em, Ex-responsável | none |
| 34 | Observações `/tarefas/observacoes` · `observations-page.tsx` | 5-6: Registrada em, Área, Setor, Situação, Quem registrou | **Situação, Registrada em, Quem registrou** | Área, Setor | none |
| 35 | Pedidos de compra `/comercial/compras/pedidos` · `purchase-requests-page.tsx` | search + 4: Situação, Período, Solicitado por, Produto | all 4 | none | none |
| 36 | Notas fiscais `/fiscal/notas` · `invoices-page.tsx` | 5: Período, Documento, Sentido, Espécie, Situação | **Período, Situação, Sentido** | Espécie, Documento | none |
| 37 | Perfis por parceiro `/fiscal/perfis/parceiros` · `partner-tax-profiles-page.tsx` | 2: Parceiro, Perfil | both | none | none |
| 38 | Impostos por produto `/fiscal/produtos` · `product-taxes-page.tsx` | search + 1 | both | none | none |
| 39 | Funcionários `/funcionarios` · `employees-page.tsx` | 2: Situação, Tipo | both | none | none |
| 40 | Parceiros `/parceiros` · `partners-page.tsx` | search + Tipo | both | none | none |
| 41 | Alterações `/auditoria/alteracoes` · `change-records-page.tsx` | 5: Período, Quem, Assistente, Registro, Ação | **Período, Registro, Ação** | Quem, Assistente | none |
| 42 | Requisições `/auditoria/requisicoes` · `request-records-page.tsx` | 6: Período, Quem, Assistente, Tipo, Resultado, Rota | **Período, Tipo, Resultado** | Quem, Assistente, Rota | none |
| 43 | Ponto do dia `/ponto` · `time-clock-day-page.tsx` | 1 date input | unchanged (a date picker at natural width; not a list filter) | none | it |

Not in the inventory because the code has no filter: members, integration keys, sessions, companies, accounts, scales, classification standards, tax rules. Mine: tasks "Minhas tarefas", month summary (links only).

Of the 39, **16 change what is visible** (1-4, 10-12, 18, 22, 23, 26, 33, 34, 36, 41, 42; 12 only on a farm) and every other keeps its controls but takes the shared widths and placement (row 33 also loses its local `Collapsible`).

## Contracts and "Via assinada"

`screens/finance/contract-signed-copies.md` places the new `Select` "Via assinada: Todos" after "Situação" and keeps it inline beside it on phones because the home counter lands there. This plan agrees and promotes it: **Situação and Via assinada are two of the three main filters** and the only two phone-inline ones, so the counter's destination (`?assinado=nao`) is visible on every width and needs no chip. The other six contract filters leave the bar. For the other designer: cite 6.26 in that spec ("a main filter of the bar, phone inline") and keep the empty-state text as written; no other change.

## Migration plan (batches for parallel devs)

One owner per module (CLAUDE.md of the repository), at most 3 `frontend-dev` at once, shared files by one integration task.

| Batch | Owner and scope | Screens | Depends on |
|---|---|---|---|
| **0 Integration** | `frontend-dev` Integration: `components/shared/filter-bar.tsx`, `filter-field.tsx`, `filter-chips.tsx`, `filter-select.tsx`, `period-filter.tsx`, `month-range-filter.tsx`, `async-combobox.tsx`/`option-combobox.tsx` widths, `harvest-select.tsx`, and their tests (`filter-bar.test.tsx`, `accessible-names.test.tsx`). Backwards compatible: nothing else changes in this batch. | none | none, first |
| **1 Finance** | `frontend-dev` `Owns: finance` (the largest, alone): `commercial-filters.tsx`, `list-parts.tsx`, then pages in this order: purchases/sales/withdrawals (one change; the pilot and the reference for the others), contracts **after #68** (the contracts list is being changed now by the "Via assinada" work; migrate it when that lands), titles (payable + receivable), transactions, withholdings, commissions, freights, input purchases, board prices, employee payments, categories, withholding taxes, summaries, harvest position. Two sub-deliveries: 1a (2-4, then 5-17), 1b (1, contracts, after #68). | 17 | batch 0 |
| **2 Weighing + Estoque + Compras** | `frontend-dev` `Owns: weighing`, then `Owns: inventory`, then `Owns: procurement`: tickets first; the three aliases; movements, balances, products, harvests; purchase requests | 4 + 4 + 1 | batch 0 |
| **3 Tarefas + Lavoura** | `frontend-dev` `Owns: tasks`, then `farming`: tasks (removes the local `MoreFilters`), observations; applications, fields, properties | 2 + 3 | batch 0 |
| **4 Fiscal + Pessoas + Auditoria** | `frontend-dev` per module `fiscal`, `staff`, `party`, `audit`, when a developer of 1-3 is free (limit of 3) | 3 + 2 + 1 + 2 | batch 0 |

Batches 1, 2, 3 (tasks, farming) run in parallel after batch 0; batch 4 takes the first free slot. Each module is committed when its QA approves (repository rule). Each screen is a small change to the screen's page and the spec table row above: `renderFilters` gets the main controls, `renderMore` the rest, `chips` the labels; the URL names and the API calls are not touched.

`frontend-qa` per batch checks the "Tests for the migration" list of 6.26; the final run (full validation, `pnpm e2e`) is the integration QA's, once.

## Specs to update after the batches

The screen specs that describe a bar (`screens/*/<list>.md`) carry the old wireframe. The designer updates each wireframe and the "Filters" paragraph of a screen when its batch is approved, so the specs follow the code. `patterns-lists.md` 6.2 points to this file for the bar and the phone rule meanwhile.

## 6.26a density: per-screen notes (2026-11-04)

Measured on `build/first-round` with mocks (report `inbox/reports/design-filters-layout.md`). The shared fixes of 6.26a (widths, two lines, one trigger look, phone rows) are done once in `components/shared/`; these are the screen-specific points.

| Screen | Seen | To do |
|---|---|---|
| Contratos | 1280 px: "Mais filtros" alone on line 2 (bar 88 px); filtered: "Limpar filtros" alone on a line, chips on a 3rd (128 px); phone filtered: 372 px of 800 | shared fixes only; the "Totais dos contratos" block is **collapsed to one 44 px line with "Ver totais"** (user decision 2026-11-05, Q2 c; `contracts-totals.md` "Collapsed by default"); the table starts right under the bar and chips |
| Tarefas | 1280 px: "Mais filtros" alone on line 2; "Responsável" combobox 224 px with a different trigger look | shared fixes only |
| Tickets | desktop fine (1 line); the "Tickets que precisam de você" alert is above the bar, correct | shared fixes only |
| Compras / Vendas / Retiradas | 1 line at every desktop width; period trigger bold, comboboxes another look | shared fixes only |
| Auditoria (alterações) | 768 px: wraps to 2 lines | shared fixes only |
| Movimentos, Lançamentos, Parceiros | 1 line from 768 px | shared fixes only |
| Turnos (`shifts-page.tsx:308`) | the period is still passed in `search` (6.26 moved it to a main filter) | pass it in `renderFilters` inside `FilterField kind="period"` |
| Custo da secagem (`cost-page.tsx:505`) | `PeriodFilter` still has `className="max-md:w-full"` (6.26 dropped it from pages) | remove it; the component is `w-full` below 768 px by itself |

### 6.26a frontend handoff: contracts totals line (2026-11-05)

Part of the same 6.26a delivery, `frontend-dev` `Owns: finance`, reviewed by `frontend-qa`:

1. `ContractsTotalsPanel` renders the closed row first (44 px, heading + summary + "Ver totais"), the content inside a `Collapsible` (`hidden` when closed), local open state kept while the page is open, default closed, not reset by filters. Spec: `screens/finance/contracts-totals.md` "Collapsed by default".
2. Summary: one product, its line; several, "{n} produtos em {m} safras"; never sums two products.
3. Error, loading, empty stay on the 44 px line (phone: the two lines of the closed row, at most 88 px); "Tentar de novo" replaces "Ver totais" on error.
4. QA: axe closed and open, keyboard (one tab stop, focus stays), 360 px (max 88 px), dark, first row of the table y at 1440 × 900 (about 60 px higher than with the block).

## Open points

1. The 4-visible exception (a list with 4 filters shows all) and the "never one filter inside Mais" rule are the designer's choice; the user may prefer a hard "3 and the rest in Mais".
2. Desktop panel applies at once; the phone sheet keeps "Aplicar" (the draft of today). If the user wants one behavior, the sheet is the one to change.
3. The choice of main filters per screen above is the designer's reading of what is most used; no usage data exists. The product owner or the user can swap any in a line of this table.
4. No user validation was done: this is an audit of the code and a spec, not tested with users.

## Check in the browser at each batch

`AsyncCombobox`/`OptionCombobox`/`MemberCombobox` with `variant="filter"` now size to their content from 768 px (`fit`) instead of filling the row. Outside a `FilterField`, the filters of `assistant`/`actor-filter`, freights, harvest, area and sector pages change width: confirm each with a screenshot at 1280 and 768 px when its screen is migrated, and wrap it in `FilterField`.
