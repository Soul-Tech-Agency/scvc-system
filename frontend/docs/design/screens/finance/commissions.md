# Comissões

**Route:** `/financeiro/comissoes` · **Layout:** App · **Users:** the financial clerk (what each broker is owed, what is paid, what waits for a date), the owner or manager · **Permission to open:** owner or `commission:read`; the links need `contract:read`, `purchase:read`, `sale:read`, `title:read`; "Definir a data de pagamento" needs `contract:update` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/brokerage.md` (Brokerage, Commission, Commissions, The payable, Changing a brokerage, Usecases: commission get and list, Routes), `docs/product/features/contract-broker.md` (AC-2, AC-4, AC-7, AC-9, AC-14, AC-15). Patterns: `design-system.md` 6.1, 6.2, 6.9, 7.1, 7.3, 8, 9. The routes are the module's own, as documented; they are not in `openapi.json` yet, so the operation names (`finance_commission_list`) follow the module's pattern and are confirmed when the backend is built.

## Purpose

For each broker, show the commissions his contracts earned, by contract and period, with what is still to pay and what was paid, so the financial clerk settles with him. A commission is **never typed**: it follows the deliveries (a purchase or a sale allocated to a contract that has a broker), or, for a fixed amount, the contract itself. So this list only reads. The way to change one is the contract (`contract-form.md`), and the way to pay it is the baixa on the **conta a pagar of the brokerage**, which is a single conta per contract and broker that grows with each commission (`title.md`).

Three things the page makes clear, because they are where the questions come from:

- **"A pagar, sem data":** a broker who waits for the end of the harvest has commissions earned and no conta yet. Each row says so, and the row's menu sets the date (`broker-due-date-dialog.md`), which creates the conta.
- **Aguardando preço:** a commission by percentage waits for the delivery's price (a sale under a contract a fixar is priced by its fixations), so it has no value yet.
- **Estornada:** its sale was undone. It keeps its value, outside every total, and what was not paid yet leaves the broker's conta.
- **Revertida:** the purchase was undone after the commission was paid; the value stays in the broker's conta for the clerk to settle by hand (AC-7).

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Comissões                                                                                            |
| 7 comissões                                                                                          |
| O que os corretores ganham nas entregas dos contratos. Cada contrato com corretor tem uma conta a    |
| pagar, que cresce com as comissões.                                                                  |
|                                                                                                      |
| [ Período: Todo o período v ] [ Corretor: Todos v ] [ Situação: Todas v ]         Limpar filtros     |
|                                                                                                      |
| Ganho              A pagar, sem data     Em aberto          Pago                                    |
| R$ 95,75           R$ 0,00               R$ 95,75           R$ 0,00                                 |
|                                                                                                      |
| +--------------------------------------------------------------------------------------------------+ |
| | Corretor · Contrato          Entrega              Comissão      Valor     Situação / pagamento [..]  | |
| |--------------------------------------------------------------------------------------------------| |
| | Valdemar                     Venda                R$ 0,10 / sc  R$ 50,00  [Ganha]              [..]  | |
| | [Venda] 004/2026 · Empresa B · Soja 2025/26  12/03/2026                   A pagar em 30/06/2026    | |
| | Valdemar                     Venda                R$ 0,10 / sc  R$ 45,75  [Ganha]              [..]  | |
| | [Venda] 004/2026 · Empresa B · Soja 2025/26  14/03/2026                   A pagar em 30/06/2026    | |
| | Marcos                       Venda                0,50%         —         [Aguardando preço]   [..]  | |
| | [Venda] Empresa C · Milho 2025 (sem número)  20/03/2026                   A pagar, sem data        | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–3 de 3                                                                                             |
+------------------------------------------------------------------------------------------------------+
```

The first column has two lines: the broker's name as a link to the partner and, below, the contract (the kind badge, the contract's number and its buyer or producer, "004/2026 · Empresa B", and "{produto} · {safra}"; a contract without a number shows the partner's name alone and "sem número", `contract.md`, "How a contract is named") as a link to the contract. "Entrega" is the word of the delivery (**Compra**, **Venda**, or **Valor fixo do contrato**) as a link to its page, with `earned_on` below. "Comissão" is the rate the commission was valued with (7.3, 7.1). "Situação / pagamento" is the badge of the commission and, under it, one line about its payment: "A pagar em 30/06/2026", "A pagar, sem data", "Parcial" or "Paga" with the conta's situation.

With `title:read`, once the company has a broker's return, the header has the `outline` button "Devoluções", and a notice (`info`) stands above the filters while one waits for a decision ("2 devoluções de corretor para decidir. Ver") or has to be checked ("1 devolução de corretor a conferir. Ver"). They open `broker-debits.md`. All of it stays out while there is no return (also while the server has them off) or when that reading fails.

The four figures above the table are the totals of the filtered list (`meta.totals`), a `dl` in one row (no cards): **Ganho**, **A pagar, sem data**, **Em aberto**, **Pago**. Each has a `title` that says what it counts (below).

Phone (360 px): the period and the situation inline; "Corretor" in the "Filtros" sheet; the four totals are a 2×2 grid of pairs; each commission is a list item:

```
+--------------------------------+
| Valdemar                     [..]|
| [Venda] 004/2026 · Empresa B    |
| Soja 2025/26                    |
| Venda de 12/03/2026             |
| R$ 0,10 / sc · R$ 50,00         |
| [Ganha]                         |
| A pagar em 30/06/2026           |
+--------------------------------+
```

## Components

`PageHeader`, `FilterBar` (`PeriodFilter` with "Todo o período", `PartnerCombobox`, `Select`, "Limpar filtros", chips, and the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Money`, `DateTime`, `DropdownMenu`, `Dialog` (`broker-due-date-dialog.md`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is **every period**, ordered by `earned_on`, newest first, 20 per page. A broker is paid once for a contract, often at the end of the harvest, so the clerk who settles with him needs everything the contract earned, not the last 30 days.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Todo o período" | the presets of 6.2 plus "Todo o período" (default); on `earned_on` | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included), not times |
| Corretor | "Corretor: Todos" | `PartnerCombobox` with the brokers first (6.12), first option "Todos os corretores" | `corretor` (the id) | `broker_id` |
| Situação | "Situação: Todas" | Todas; Aguardando preço (`pending`); Ganhas (`earned`); Canceladas (`canceled`); Revertidas (`reverted`); Estornadas (`reversed`: taken back by a reversal, outside every total and without a payment line) | `situacao` | `status` |
| (chip) Um contrato | "Só deste contrato: {número}" ("{parceiro}" when it has no number: the short form of `contract.md`, "How a contract is named") with an `X`, when opened from a contract | none | `contrato` (the id) | `contract_id` |
| (chip) Uma corretagem | "Só desta corretagem" with an `X`, when opened from the broker's conta a pagar | none | `corretagem` (the id) | `brokerage_id` |

A change in any filter goes back to page 1. "Limpar filtros" clears them and the chips and puts the period back to Todo o período. A page opened with `contrato` or `corretagem` has no period. A chip is one button named "Só deste contrato: {número} (remover filtro)" (6.2). An unknown `corretor` follows the finance rule: the control reads "Corretor: Parceiro não encontrado" and "Limpar filtros" removes it.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Corretor · Contrato | the broker's name as a link to `/parceiros/{broker_id}` (with `partner:read`; "Parceiro removido" when `broker_name` is `null`); below it the kind badge, the contract's partner, and "{produto} · {safra}", as a link to `/comercial/contratos/{contract_id}` (with `contract:read`) | left | `broker_id`, `broker_name`, `contract_id`, `contract_number`, `contract_kind`, `contract_partner_name`, `product_name`, `harvest_name` |
| Entrega | "Compra" (a link to `/comercial/compras/{origin_id}`), "Venda" (`/comercial/vendas/{origin_id}`), "Venda" for `sale_allocation` too (#121: the commission of one contract's part of a ticket; link `/comercial/vendas/{origin_sale_id}`, requested from the API, plain text until it exists; below the word, the allocation's quantity "954,67 sc deste contrato" when the ticket is split), or "Valor fixo do contrato" (plain text); below it `earned_on` | left | `origin`, `origin_id`, `earned_on` |
| Comissão | the rate it was valued with: "R$ 0,10 / sc" (`per_sack`), "0,50%" (`percentage`), or "Valor fixo" | right, `tabular-nums` | `rate` (`kind`, `value`) |
| Valor | `Money`; "—" while the commission waits for the price | right, `tabular-nums` | `value` |
| Situação / pagamento | the badge of 6.9 and, under it, the payment line | left | `status`, `due_on`, `title_status` |
| (Ações) | `MoreHorizontal` menu | right | — |

The payment line by case, read from the commission's brokerage: `due_on` set and the conta not settled, "A pagar em {data}" (with the mark Vencida when it is before today and the conta is open); `due_on` empty, "A pagar, sem data" (`warning`, `CalendarX2`); the conta settled, "Paga". It is empty for a canceled commission.

The totals' `title`s: **Ganho** "A soma das comissões ganhas nas entregas."; **A pagar, sem data** "A parte que é de corretagens que ainda não têm data de pagamento."; **Em aberto** "O que falta pagar nas contas a pagar dos corretores."; **Pago** "O que já foi pago nessas contas." (the module's own words are those of its `totals`).

## Row actions

The menu button is named "Ações da comissão de {corretor} em {data}".

| Item | Visible when | What it does |
|---|---|---|
| Ver o contrato | owner or `contract:read` | goes to `/comercial/contratos/{contract_id}` |
| Ver a entrega | the commission came from a purchase or a sale, and the member may read it | goes to the purchase or the sale |
| Ver a conta a pagar | owner or `title:read`, and the brokerage has a conta (`title_id` is not `null`) | goes to `/financeiro/contas-a-pagar/{title_id}` |
| Definir a data de pagamento | owner or `contract:update`, and the brokerage has no date | opens the dialog of `broker-due-date-dialog.md`, on this contract |

There is no edit and no remove: a commission follows its delivery (AC-15).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; filter; page | changes the URL, then the query | `GET /commissions?page=&per_page=&broker_id=&contract_id=&brokerage_id=&status=&from=&to=` (`finance_commission_list`); `meta` carries `page`, `per_page`, `total`, and `totals`: `earned`, `without_due_date`, `open`, `settled` |
| Definir a data de pagamento | the dialog | `PATCH /contracts/{id}` (see the dialog) |
| Limpar filtros | as above | same list call |

After the dialog the list and the totals are fetched again.

## What the response carries

As the module documents it (`brokerage.md`, Routes; Q118, answered by the docs): `id`, `brokerage_id`, `contract_id`, `contract_number` (`null` for a contract without one), `contract_kind`, `contract_partner_name` (the contract's producer or buyer), `product_name` and `harvest_name` (the contract's), `broker_id`, `broker_name`, `origin` (`purchase`, `sale`, `sale_allocation` (#121, ADR 0037 D8), or `fixed`) and `origin_id` (`null` for `fixed`), `earned_on`, `rate` (`{ kind, value }`), `value`, `status`, and, from its brokerage, `due_on`, `title_id`, and `title_status` (all three `null` while the brokerage has no date, which is "a pagar, sem data"). `meta.totals` has `earned`, `without_due_date`, `open`, and `settled`. The payment line, "Ver a conta a pagar", and "Definir a data de pagamento" read `due_on`, `title_id`, and `title_status`.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and filter bar; a skeleton for the four totals and 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no commission at all | `Empty` with icon `BadgePercent`, title "Nenhuma comissão", text "As comissões aparecem quando uma compra ou uma venda de um contrato com corretor é registrada. Para ter uma, escolha o corretor no contrato.", button "Ver contratos" (only with `contract:read`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma comissão corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Line under the table, when a Revertida exists | "Revertida: a entrega foi desfeita depois de a comissão ser paga. O valor continua na conta do corretor, para você acertar à mão." |
| Line under the table, always | "Comissões de compras desfeitas antes do pagamento são canceladas e saem da conta do corretor. As de vendas canceladas ficam como Estornadas, e o que ainda não foi pago sai da conta." |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open | plain text instead of the link |
| Success of the dialog | its toast and the refreshed list |

## Responsive

360 px as above; the primary actions are in each item's menu (44 px items). From 768 px the table shows its columns; between 768 and 1023 px "Comissão" and "Valor" share one cell.

## Accessibility

- Table `caption` "Lista de comissões dos corretores"; the first column is the link; the situation and the marks are words in badges with icons (**Aguardando preço** `Clock`, **Ganha** `CheckCircle2`, **Cancelada** `Ban`, **Revertida** `Undo2`); "A pagar, sem data" is a word with the `CalendarX2` icon.
- The totals are a `dl` read in order; the period button is "Período: Todo o período" (hidden prefix, 6.2). The result count is announced politely after a filter changes.
- Focus after the dialog goes to the page heading.

## Acceptance criteria covered

From `docs/product/features/contract-broker.md`:

| AC | Where |
|---|---|
| AC-2 (a commission of R$ 50,00 and one of R$ 45,75 raise the payable to R$ 95,75) | the rows and the totals "Ganho" and "Em aberto" |
| AC-4 (a broker with no date: commissions earned with no payable, "a pagar, sem data"; when the date is set, one payable of their total) | the payment line and "Definir a data de pagamento" |
| AC-7 (a delivery undone: a purchase's commission is canceled and leaves the payable, or stays Revertida when the payable would fall below what was paid; a sale's becomes Estornada) | the badges Cancelada, Revertida and Estornada and the lines under the table |
| AC-9 (after a payment, a change starts a new brokerage for the deliveries from then on) | each commission keeps the rate and the date of its own brokerage; the older ones stay in the list |
| AC-14 (by broker, contract, and period: contract, delivery, date, rate, value, status, with the totals earned, without a date, open, and paid) | the whole page |
| AC-15 (listing commissions needs `commission:read`; never created, changed, or removed through the API) | the page's permission; the menu has no edit or remove |

AC-1, AC-3, AC-5, AC-6, AC-8, AC-10, AC-11, and AC-13 are in `contract-form.md` and `contract.md`; AC-12 is the margin in `contract.md`; AC-16 and AC-17 are the audit, the export, and the partner type.

## Open points

- The words of the four totals are the module's `totals` (`earned`, `without_due_date`, `open`, `settled`), and their `title`s here are the screen's reading of them; the product owner confirms the wording of what each one counts.
- A broker's statement to send him is out of scope (the feature); a CSV of this list is later and in the backlog (Q117, decided).
