# Capacidade de recebimento

> **Removed** (user, 2026-12-24, improvement round item 2): this screen no longer exists and its address redirects to `/painel`. The data, the API reads, the exports and the assistants' operations stay. Kept as history.

**Route:** `/comercial/capacidade-de-recebimento` · **Layout:** App · **Users:** the person at the scale (phone, outdoors: "can I take this truck?"), the owner or manager (desktop: how much grain can I still take in, and why), the financial clerk; read-only for everyone · **Permission to open:** owner or `receiving_capacity:read` (so the person at the scale sees it without the rest of finance); the links inside show only to those who may read their targets · **Company kind:** **grain merchant only** (the API answers both kinds, so the page itself shows `NotAvailableState` on a farm, without calling the API)

Rules: `backend/crates/finance/docs/receiving-capacity.md` (The capacity, Terms, Routes), `backend/crates/finance/docs/board-price-and-settings.md` (Settings: the sócios and the two terms), `backend/crates/weighing/docs/stock.md` (Stock: the weight a ticket posts), `docs/product/features/receiving-capacity-panel.md` (#31, slices 1 and 2) and `docs/product/features/receiving-capacity-panel.md` (AC-17, the third-party sacas at the final weight). Contract: `GET /finance/reports/receiving-capacity` only (the operation id follows the module's pattern, `finance_receiving_capacity_get`, and is confirmed when the backend is built); the response carries the sócios (`shareholders`), so the page makes no second call. Patterns: `design-system.md` 3.5, 6.6, 6.7, 6.8, 7.1, 7.2, 7.4, 8, 9; the alarm and the risk blocks (below).

## Purpose

A cerealista that receives producers' grain owes that grain: any producer may sell his sacas at today's lousa and the company must pay him. It should only take in more while the money it has, plus what buyers owe it, covers what it owes and would owe the producers. The owners did this in a spreadsheet and the team found the previous tool confusing, so this page does two things in this order:

1. **Answer, at a glance, in one place:** how much can I still receive, in R$, in sacas, and in kg, and a loud **SEM CAIXA — NÃO RECEBA** when the answer is below zero.
2. **Show how the number is made,** line by line, in the order of the spreadsheet (caixa, a receber, a pagar a produtores, grão de terceiros), so the owner trusts it and matches it with his sheet.

It is one job: **read the capacity.** Nothing is typed here; nothing is blocked at the scale (the panel warns, the person decides). The terms and the sócios are set in the finance settings (`settings.md`), and the page says where.

The user expects more figures on this panel later ("a lot of information will need to be shown"), so the page is **a stack of blocks** (below): new figures are new blocks, added without touching the others.

## Layout

Desktop, the feature's example (Soja, no alarm, terms set, the buyer pays after the company pays the producer):

```
+------------------------------------------------------------------------------+
| Capacidade de recebimento                                                    |
| Quantas sacas você ainda pode receber de terceiros com o dinheiro que tem    |
| e vai receber.                                                               |
|                                              Atualizado às 14:32 [Atualizar] |
|                                                                              |
| Você ainda pode receber                                                      |
| R$ 562.000,00                                                                |
| Em sacas, pela lousa de Soja:                                                |
|   Soja     4.683,33 sc  ·  281.000 kg                lousa R$ 120,00 / sc    |
|                                                                              |
| A conta                                       Prazos de pagamento            |
| +------------------------------------------+  O comprador paga em           |
| | + Caixa                 R$ 500.000,00    |  20/10/2026 (2 dias úteis)     |
| |     Banco do Brasil     R$ 350.000,00    |  Você paga o produtor em       |
| |     Sicredi             R$ 150.000,00    |  21/10/2026 (3 dias úteis)     |
| | + A receber             R$ 302.000,00    |  Folga: 1 dia útil             |
| |     Vendas a receber     R$ 60.000,00    |                                |
| |     Contratos de venda a entregar        |  Quem é da casa                |
| |                         R$ 242.000,00    |  Sócios: Marco Antonio Martins |
| | − A pagar a produtores         R$ 0,00   |  Ramos, Carlos Ribeiro da      |
| |     Contas a pagar de compras  R$ 0,00   |  Silva Neto. O grão deles e o  |
| |     Compras sem preço          R$ 0,00   |  da companhia não contam como  |
| | − Grão de terceiros     R$ 240.000,00    |  de terceiros.                 |
| |     Soja 2.000,00 sc × R$ 120,00 / sc    |  Mudar os sócios               |
| |                         R$ 240.000,00    |                                |
| |------------------------------------------|                                |
| | = Você ainda pode receber R$ 562.000,00  |                                |
| +------------------------------------------+                                |
|                                                                              |
| O que esta conta não considera  (v)                                          |
+------------------------------------------------------------------------------+
```

Desktop, the risk (AC-11: the buyer pays in 3 business days, the company pays the producer in 2): the `Alert` sits right under the header, above the figure, and the terms block shows the negative folga.

```
| (!) RISCO — você paga antes de receber                                       |
|     Pelos prazos que você informou, a companhia paga o produtor antes de o   |
|     comprador pagar a ela. Folga: −1 dia útil.                               |
|                                                                              |
| Você ainda pode receber                                                      |
| R$ 562.000,00                                                                |
| ...                                                                          |
|                                               Prazos de pagamento            |
|                                               O comprador paga em            |
|                                               21/10/2026 (3 dias úteis)      |
|                                               Você paga o produtor em        |
|                                               20/10/2026 (2 dias úteis)      |
|                                               Folga: −1 dia útil             |
```

Desktop, the alarm (AC-5: caixa R$ 100.000,00, nothing to receive or pay, third parties' 2.000 sc of Soja at R$ 120,00):

```
+------------------------------------------------------------------------------+
| Capacidade de recebimento                                                    |
| ...                                          Atualizado às 14:32 [Atualizar] |
|                                                                              |
| ############################################################################ |
| # (X)  SEM CAIXA — NÃO RECEBA                                              # |
| #      O dinheiro que a companhia tem e vai receber não cobre o grão de    # |
| #      terceiros. Faltam R$ 140.000,00.                                    # |
| ############################################################################ |
|                                                                              |
| Você ainda pode receber                                                      |
| −R$ 140.000,00                                                               |
| Em sacas, pela lousa de Soja:                                                |
|   Soja     −1.166,67 sc  ·  −70.000 kg               lousa R$ 120,00 / sc    |
| ...                                                                          |
```

The `#` frame is a solid `bg-destructive` block with `text-destructive-foreground`; there is no red box in the real UI beyond that fill.

Two grains (AC-7: caixa R$ 500.000,00, R$ 40.000,00 a receber, third parties' 2.000 sc of Soja at R$ 120,00 and 3.000 sc of Milho at R$ 60,00):

```
| Você ainda pode receber                                                      |
| R$ 120.000,00                                                                |
| Em sacas, pela lousa de cada grão (não some as linhas):                      |
|   Soja     1.000,00 sc  ·  60.000 kg                 lousa R$ 120,00 / sc    |
|   Milho    2.000,00 sc  ·  120.000 kg                lousa R$ 60,00 / sc     |
```

A grain without a lousa (AC-8): the figure stops and says why.

```
| Você ainda pode receber                                                      |
| Não calculado                                                                |
| (!) Não há lousa de Milho em vigor. Cadastre a lousa para calcular.          |
|     [ Lançar lousa ]                                                         |
```

Phone (360 px), the alarm: everything above the first scroll is what the person at the scale needs.

```
+--------------------------------+
| Capacidade de recebimento      |
| Atualizado às 14:32 [Atualizar]|
|                                |
| ############################## |
| # (X) SEM CAIXA —            # |
| #     NÃO RECEBA             # |
| # Faltam R$ 140.000,00.      # |
| ############################## |
|                                |
| Você ainda pode receber        |
| −R$ 140.000,00                 |
| −1.166,67 sc · −70.000 kg      |
|   de Soja, lousa R$ 120,00     |
|                                |
| A conta                        |
| (+) Caixa       R$ 100.000,00  |
|     Banco do Brasil  R$ 100.000,00 |
| (+) A receber            R$ 0,00 |
| (−) A pagar a produtores R$ 0,00 |
| (−) Grão de terceiros R$ 240.000,00 |
|     Soja 2.000,00 sc           |
|     × R$ 120,00 / sc           |
| ...                            |
+--------------------------------+
```

The description under the title is hidden on phones (the page opens on the number). The order of the blocks on a phone is the order of the stack below.

## The blocks

The page is a vertical stack of independent blocks, each a `section` with its own `h2`, drawn from one response. A block is added by adding a row to this table and a component; the others do not change. The first two rows are always first; new figures go between "Quem é da casa" and "O que esta conta não considera".

| # | Block (`h2`) | Content | Response fields | Shows when |
|---|---|---|---|---|
| 1 | Alarm and risk (no heading; they are alerts) | the solid alarm and the risk `Alert` | `no_cash`, `terms.risk`, `capacity` | the alarm when `no_cash`; the risk when `terms.risk` |
| 2 | Você ainda pode receber | the figure in R$, then the sacas and kg per grain | `capacity`, `per_product` | always |
| 3 | A conta | the table of the calculation, with its parts | `accounts`, `cash`, `receivable_titles`, `contracts_to_deliver`, `receivable`, `producer_payables`, `third_party`, `capacity` | always |
| 4 | Prazos de pagamento | the dates and the folga (slice 2) | `terms` | always (the text of "not set" when `terms` is `null`) |
| 5 | Quem é da casa | the sócios, whose grain is not third parties' | `shareholders` | always |
| 5a | Grão de clientes de serviço (não conta) | the service clients' grain left out of the third-party figure, per product and client | `service_clients` | when `service_clients` is not empty |
| (later) | new blocks | e.g. the freights and supplies still to pay, the taxes withheld, the silos' free space; each with its own heading and its own source | | |
| last | O que esta conta não considera | a `Collapsible`, closed | none (static text) | always |

Rules of a block: it has an `h2`, a one-line description when its words need explaining, its own empty and error text (a figure that comes `null` shows its cause, never a blank), and no dependence on its neighbors' state. On desktop from 1024 px the blocks 3 and, in a second column, 4 and 5 sit side by side (`grid lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]`); a later block goes into the right column while the left stays the calculation. Below 1024 px they stack in the order of the table.

## 1. The alarm and the risk (pattern 6.25, the stop sign and the risk)

Two blocks that must not be missed, both with an icon and words:

| Block | Component | When | Look | Text |
|---|---|---|---|---|
| **Sem caixa** | `Alert` with `bg-destructive text-destructive-foreground border-destructive` (a solid fill: the strong color as a fill with its foreground, 2.1), icon `OctagonX` 24 px, `role="alert"` | `no_cash` is true (the capacity is below 0; at exactly R$ 0,00 it is false and nothing shows, AC-5) | the title is an `h2`, `text-2xl` and 700 (`text-xl` below 640 px); the sentence is `text-base` | title "SEM CAIXA — NÃO RECEBA"; sentence "O dinheiro que a companhia tem e vai receber não cobre o grão de terceiros. Faltam {R$ 140.000,00}." where the amount is the capacity without its sign |
| **Risco** | `Alert` `warning`, icon `TriangleAlert`, `role="status"` | `terms.risk` is true (the folga is below 0) | the title is an `h2`, `text-lg` and 600 | title "RISCO — você paga antes de receber"; sentence "Pelos prazos que você informou, a companhia paga o produtor antes de o comprador pagar a ela. Folga: {−1 dia útil}." |

- **Both titles are written in capitals, as the owners asked** ("SEM CAIXA — NÃO RECEBA", "RISCO — você paga antes de receber"): this is the one place the system shouts, so the exception to "sentence case everywhere" is named in the design system (2.2 and voice and tone, Q149). The text is typed in the source as shown, not made capital by CSS, and it is the exact string of the feature (AC-5, AC-11).
- **The two are different on purpose:** a stop sign (solid red, `OctagonX`) for "do not receive", a caution (soft amber, `TriangleAlert`) for the terms. They do not compete when both show: the alarm first, the risk under it.
- **Contrast:** `destructive-foreground` on `destructive` is about 6:1 in the light theme and about 7:1 in the dark one (2.1); the warning pair is the usual `Alert` one.
- **They are page content, not toasts:** nothing about them is dismissible, and they go away only when the cause does (the next refresh).
- **When the state changes between two refreshes** (the page stays open at the scale) a visually hidden polite status says it: "Atenção: agora a capacidade está abaixo de zero. SEM CAIXA — NÃO RECEBA." and "A capacidade voltou a ser positiva." When the risk ends (`terms.risk` goes from true to false, the folga back to 0 or more) the same status says "O risco de prazo acabou: a companhia já não paga o produtor antes de receber." (polite, not an `alert`; the risk `Alert` simply disappears). When both changes arrive in the same refresh the two sentences go in one status, the capacity one first ("A capacidade voltou a ser positiva. O risco de prazo acabou: …"), so the second is not lost. The alarm itself has `role="alert"`, which also announces when it appears after a refresh.

## 2. Você ainda pode receber

```
Você ainda pode receber
R$ 562.000,00
Em sacas, pela lousa de Soja:
  Soja     4.683,33 sc  ·  281.000 kg        lousa R$ 120,00 / sc
```

With two or more grains the line reads "Em sacas, pela lousa de cada grão (não some as linhas):" (see the wireframe above).

- **The figure** (`h2` "Você ainda pode receber", then the number): `capacity` in `Money`, `text-3xl` 600 `tabular-nums` (the display figure of 2.2); negative with the minus sign and `text-destructive` (7.1). When the capacity is `null` the figure reads "Não calculado" in `text-muted-foreground` with the icon `CircleHelp`, and the missing-lousa messages (below) sit under it.
- **The sacas** (`per_product`, one row per grain with a lousa in effect, the API's order): the product's name, `Quantity` "{x} sc" and the kilos "{y} kg" whole, separated by " · "; at the right, in `text-muted-foreground`, "lousa R$ 120,00 / sc" (`price_per_sack` with `per="sc"`). Negative rows use "−" (AC-5: "−1.166,67 sc · −70.000 kg").
- **The line "(não some as linhas)" is the answer to the most likely mistake:** with several grains it is **one** capacity in R$, and each row is that same money converted at one lousa ("if you take only Soja: 1.000 sc; if only Milho: 2.000 sc"), so the rows are alternatives, never parts. The line is shown whenever there are two or more rows; with one row it is "Em sacas, pela lousa de {produto}:".
- **No lousa at all** (`per_product` empty and no missing list): the line "Nenhum grão tem lousa em vigor. Lance a lousa de um grão para ver as sacas." with the link "Lançar lousa" (owner or `board_price:create`, to `/comercial/lousa`).
- **A missing lousa** (AC-8, `missing_board_prices`): the figure reads "Não calculado" and, for each product, an `Alert` `warning` with the API's sentence "Não há lousa de {produto} em vigor. Cadastre a lousa para calcular." and the `outline` button "Lançar lousa" (owner or `board_price:create`; goes to `/comercial/lousa`, where the dialog opens from "Lançar lousa"; without the permission the sentence stays and the button is absent). The alarm is not shown (the API sends `no_cash` as `null`). A reader who sees "Não calculado" is told the cause in the next line: nothing is ever left as a blank.
- **Updated at:** "Atualizado às 14:32" (time of the last successful read, Brasília time, `HH:mm`) and the `outline` `sm` button "Atualizar" at the right of the header; below 640 px they sit under the title, on one line.

## 3. A conta

A `Table` with the hidden caption "Cálculo da capacidade de recebimento", two columns (the label, the value, right-aligned, `tabular-nums`), with indented detail rows in `text-muted-foreground`. The sign of each main line is written in a narrow first cell as "+" or "−" (U+2212) in `text-muted-foreground`, with the hidden words "Soma:" and "Subtrai:" at the start of the label, so the table reads as an account and not as four loose numbers.

| Row | Label | Detail rows | Response field |
|---|---|---|---|
| + | Caixa | one per account: the account's name and its balance (bank, cash, and card alike; a card's open fatura is a negative line) | `cash`; `accounts[].account_name`, `balance` |
| + | A receber | "Vendas a receber" (the open amount of the sales' and fixations' receivables, overdue ones included) and "Contratos de venda a entregar" (what the open sale contracts still have to deliver, at their prices) | `receivable`; `receivable_titles`, `contracts_to_deliver` |
| − | A pagar a produtores | two: "Contas a pagar de compras" (the open amount of the payables of grain purchases, the producer's net value) and "Compras sem preço" (the sacas of each purchase still without a price, valued at today's lousa) | `producer_payables`; `producer_payable_titles`, `pending_purchases_value` |
| − | Grão de terceiros | one per grain: "{produto}", "{x} sc × R$ {lousa} / sc", and the value at the right | `third_party`; `product_name`, `quantity`, `price_per_sack`, `value` |
| = | Você ainda pode receber (bold, the `tfoot`) | none | `capacity` |

- **One line of help under each main label** (`text-sm text-muted-foreground`, plain text, not a tooltip): Caixa "O saldo de todas as contas bancárias, de caixa e de cartão." (cards count, user decision U-2 of #78: an open fatura lowers Caixa); A receber "O que os compradores devem e o que os contratos de venda ainda vão render."; A pagar a produtores "O que a companhia deve aos produtores pelas compras; compra sem preço entra pela lousa de hoje."; Grão de terceiros "O grão que os produtores guardam aqui, valorizado pela lousa de hoje, como se todos vendessem agora." On phones the helps are shown, in `text-sm`, under the label.
- **"A pagar a produtores" shows its two parts** (the module answers both), so a purchase without a price, which counts at today's lousa, is seen as such and not mistaken for a conta already registered. Both parts are always written, "R$ 0,00" included.
- **Money appears once** (the module's rule, shown to the person in one sentence under the table): "Cada real aparece uma vez: no contrato de venda até a entrega, na conta a receber até o pagamento, depois no caixa. O grão de um produtor é dele até a compra; depois, conta a pagar; depois, sai do caixa."
- **The grain of third parties counts every harvest and also grain without a harvest**, at the one lousa of the product (AC-9); the label under the third-party rows says "De todas as safras e sem safra." Deliveries posted since "Stock by the final weight" count at their final weight, as in the sheet; those posted before count at their net weight until reverted and reposted (AC-17): the line "As entregas lançadas antes da regra do peso final contam pelo peso líquido até serem desfeitas e lançadas de novo." appears in the collapsible "O que esta conta não considera", not here, because it is a difference of origin and not a figure.
- **Grain of service clients is left out** (#84 Q-3 and Q-3.1, AC-6a of `service-contracts.md`, AC-18 of `receiving-capacity-panel.md`): the balance of a client who has an open service contract of that product is not in "Grão de terceiros", because it is service grain and not grain the company can buy. It is listed in its own block (5a, below), not by a note. Closing or removing the contract counts the grain again; reopening leaves it out again, with no stored value.
- **A product whose lousa is missing** (AC-8; the module's answer: its `third_party` entry keeps the `quantity` and has `board_price_id`, `price_per_sack`, and `value` `null`, and it has no `per_product` entry): the row shows the quantity and "sem lousa" in place of the price and the value; the total of "Grão de terceiros" reads "—" with the hidden text "não calculado". `capacity`, `per_product`, and `no_cash` are `null`, and so are `pending_purchases_value` and `producer_payables` when that product has a purchase without a price: those two read "—" the same way, and "Contas a pagar de compras" is still written. What the module always answers stays on the page: the caixa and each account, "A receber" and its two parts, "Contas a pagar de compras", the sócios, the other products' rows, and the terms (so the risk `Alert` can show even when the capacity cannot be computed).
- **Links** (only to those who may read the target; the person at the scale usually has none): "Caixa" and each account to `/financeiro/contas` (`account:read`); "Vendas a receber" to `/financeiro/contas-a-receber` (`title:read`); "Contratos de venda a entregar" to `/comercial/contratos?tipo=sale&situacao=open` (`contract:read`); "A pagar a produtores" to `/financeiro/contas-a-pagar` (`title:read`); each third-party row to `/estoque/saldos?produto={product_id}` (`stock_balance:read`); the lousa to `/comercial/lousa` (`board_price:read`).

## 4. Prazos de pagamento (slice 2)

```
Prazos de pagamento
O comprador paga em 20/10/2026 (2 dias úteis)
Você paga o produtor em 21/10/2026 (3 dias úteis)
Folga: 1 dia útil
Contando a partir de amanhã, de segunda a sexta, sem os feriados nacionais.
```

- Three lines of `text-base`, the dates in `tabular-nums` (`buyer_pays_on`, `producer_paid_on` are calendar dates, parsed without a time zone shift, 7.4), the counts from `buyer_days` and `producer_days`.
- **Folga** is `slack_days`: "Folga: 1 dia útil", "Folga: 0 dia útil" (no warning), "Folga: −1 dia útil". The singular is for 0 and 1 and the minus values by magnitude 1 (`Intl.PluralRules('pt-BR')` puts 0 and 1 in the same form: "0 dia útil", "1 dia útil", "2 dias úteis", "−1 dia útil"). With the folga below 0 the line is `text-destructive` with the sign, and the risk `Alert` shows at the top of the page.
- **Not set** (`terms` is `null`, AC-12): the block shows "Informe os prazos de pagamento nas configurações do financeiro." and, for an owner, the `outline` button "Informar os prazos" (`/financeiro/configuracoes#prazos`); for a member who is not an owner the sentence alone. Nothing else in the page depends on it.
- The terms only feed this block: the last line of the block, `text-sm text-muted-foreground`, says "Os prazos só servem para esta folga. Eles não mudam o vencimento das contas."

## 5. Quem é da casa

```
Quem é da casa
Sócios: Marco Antonio Martins Ramos, Carlos Ribeiro da Silva Neto.
O grão deles e o da companhia não contam como de terceiros.   Mudar os sócios
```

- The names come with the capacity itself (`shareholders`, each with `partner_id` and `partner_name`, ordered by name), so the person at the scale sees them and the page makes no second call. "Mudar os sócios" (a `link`, owner only) goes to `/financeiro/configuracoes#socios`.
- **No sócio** (`shareholders` is empty, which is every company's state until the owner fills it): an `Alert` `info`, `role="status"`: title "Nenhum sócio informado", text "Todo o grão guardado para outras pessoas conta como de terceiros. Se há sócios que guardam grão aqui, informe quem são para o grão deles não entrar na conta como dívida.", and the owner's button "Informar os sócios". This is the first thing a company sees after the release, and it explains an alarm that comes only from sócios counted as third parties (AC-2).
- A sócio whose partner no longer exists (`partner_name` is `null`) reads "Parceiro removido" in `text-muted-foreground`. (Opening this page needs `receiving_capacity:read`, which always lets the API fill the names, so a `null` here always means a removed partner.)

## 5a. Grão de clientes de serviço (não conta)

```
Grão de clientes de serviço (não conta)
Grão de clientes com contrato de serviço aberto. Não entra em "Grão de terceiros".
  Soja    Porto Cereais        1.200,00 sc
  Soja    Granosul               300,00 sc
  Milho   Porto Cereais          800,00 sc
```

- Provisional label (needs the user's approval): h2 "Grão de clientes de serviço (não conta)"; the one-line description above is provisional too.
- Source `service_clients` [{`partner_id`, `partner_name`, `product_id`, `product_name`, `quantity` (grams)}] (ADR 0034 Delta 8 D14). One row per client and product, **sorted by product, then client** (the API's order), like the sócios block. Columns: product, client (`partner_name`; `null` reads "Parceiro removido" in `text-muted-foreground`), `Quantity` in "sc" right-aligned `tabular-nums` (kilos in the `title`). A small `Table` with the hidden caption "Grão de clientes de serviço, que não entra na conta"; on phones each row is two lines (product and quantity; client under it).
- Client name links to `/parceiros/{partner_id}` with `partner:read`; the quantity to `/estoque/saldos?produto={product_id}` with `stock_balance:read`.
- **Empty** (`service_clients` is empty): the block is **not drawn**, since most companies have no service client; no placeholder. It never changes the figure or the alarm.
- Sits in the right column after "Quem é da casa" (below 1024 px, in the same order). It replaces the former note under the third-party rows.

## 6. O que esta conta não considera

A `Collapsible` (closed), trigger "O que esta conta não considera" (`ChevronDown`), with a short list:

- "O espaço livre nos silos e se o grão vendido está mesmo no silo."
- "Outras entradas e saídas de dinheiro: fretes, compras de insumos, impostos retidos (que a companhia deve ao governo), comissões, taxas de secagem e contas lançadas à mão."
- "Feriados estaduais e municipais: os prazos pulam só os feriados nacionais (inclusive Carnaval, Sexta-feira Santa e Corpus Christi)."
- "As entregas lançadas antes da regra do peso final contam pelo peso líquido até serem desfeitas e lançadas de novo."
- "O painel avisa, mas não impede nada: a balança continua recebendo."

The list is also the place where later blocks take an item out when they start to count it.

## Components

`PageHeader` (no primary button), `Alert` (the alarm, the risk, the missing lousa, the sócios, the stale notice), `Button`, `Table` (not `DataTable`), `Money`, `Quantity`, `DateTime` (the "Atualizado às" time), `Collapsible`, `Skeleton`, `Spinner`, `RequirePermission`, `NotAvailableState`, `ForbiddenState`. No `Badge`: the figures are words and signs.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | on a farm: `NotAvailableState`, no call. On a cerealista, reads the capacity | `GET /finance/reports/receiving-capacity` (`finance_receiving_capacity_get`): `accounts` (`account_id`, `account_name`, `balance`), `cash`, `receivable_titles`, `contracts_to_deliver`, `receivable`, `producer_payable_titles`, `pending_purchases_value`, `producer_payables`, `shareholders` (`partner_id`, `partner_name`), `service_clients` (`partner_id`, `partner_name`, `product_id`, `product_name`, `quantity` in grams), `third_party` (`product_id`, `product_name`, `quantity`, and `board_price_id`, `price_per_sack`, `value`, which are `null` without a lousa), `capacity`, `per_product` (`product_id`, `product_name`, `price_per_sack`, `quantity`), `no_cash`, `missing_board_prices` (`product_id`, `product_name`), `terms`; money in cents, quantities in grams; `capacity`, `per_product`, and `no_cash` are `null` while a lousa is missing; owner or `receiving_capacity:read` |
| Atualizar | reads the capacity again; the button shows `Spinner` and "Atualizando…" and the old figures stay at `opacity-60` | the same call |
| Refresh by itself | while the tab is visible the page reads the capacity again every 60 seconds and when the window regains focus; it stops while the tab is hidden. A figure that is a minute old is never presented as current without its time | the same call |
| Lançar lousa (missing lousa) | goes to the lousa page | none; navigates to `/comercial/lousa` |
| Informar os sócios, Mudar os sócios, Informar os prazos (owner) | go to the settings at the right section | none; navigate to `/financeiro/configuracoes#socios` and `#prazos` |
| The links of "A conta" | open the lists | none |

The panel writes nothing and blocks nothing.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; skeleton shaped like the page: a bar for the figure, three rows for the sacas, the table of 8 rows. No alarm or figure is shown before the answer, so a "calm" screen never appears while the number is still unknown |
| Loading, again (button, 60 s) | the old figures at `opacity-60`, `aria-busy="true"`; the time stays until the new answer |
| Loaded | as in the layout |
| Alarm | the solid alarm at the top of the page (block 1), the figure in `text-destructive` with the minus sign, the negative sacas |
| Risk | the risk `Alert` under the alarm (or alone) |
| Missing lousa | "Não calculado" and the `Alert` per product, as in block 2 |
| No lousa at all | the line and link of block 2 |
| Terms not set | the sentence of block 4 (and the button for the owner) |
| No sócio | the `Alert` of block 5 |
| The refresh failed (the page has data) | an `Alert` `warning`, `role="status"`, above the figure: title "Não foi possível atualizar", text "Os números abaixo são de {14:32}. Confira a internet e tente de novo.", button "Tentar de novo". The old figures stay, with their time, at full contrast: the person is told they are old, and not shown a half-hidden page. If the old data had the alarm, the alarm stays |
| Error loading, first | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission (403) | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` ("Esta área não existe para a sua companhia"), no call |
| Network failure on "Atualizar" | the refresh-failed `Alert` above; no toast |
| 429 or 500 | the API's message in the refresh-failed `Alert` (or `ErrorState` on the first load) |
| Success | none: the page reads |

## Responsive

360 px as above. The figure and the alarm are `text-3xl` and `text-xl`; the table of "A conta" becomes a list of rows, each main line with the label left and the value right, the details indented under it, the helps under the label; no horizontal scroll at 320 px (the longest value, "−R$ 1.842.120,00", is under 18 characters at `text-3xl`). "Atualizar" and the links are at least 44 px high. From 768 px the table shows its two columns; from 1024 px the right column holds "Prazos de pagamento" and "Quem é da casa".

## Accessibility

- `h1` "Capacidade de recebimento"; every block is an `h2`; `<title>` "Capacidade de recebimento · {APP_NAME}". The alarm and the risk are `h2`s too, so a screen reader user finds them by heading.
- The alarm is `role="alert"`, with the icon, the words, and the solid color together; the risk is `role="status"`. The text is plain characters (no `text-transform`), so "SEM CAIXA — NÃO RECEBA" is read as words.
- The figure and every value are text with their unit and sign ("−R$ 140.000,00", "−1.166,67 sc"); the table has a hidden caption and `th scope`; the "+" and "−" of the main lines are `aria-hidden`, and the hidden words "Soma:" and "Subtrai:" say the same.
- "Atualizado às 14:32" is not a live region (it changes silently every minute); only the **change of state** (the alarm appears or goes away, the risk appears or goes away, the page has no fresh data) is announced, and only once.
- Contrast: the alarm pair 6:1 or better; the `text-destructive` figure on the page background passes 4.5:1; no information in color alone.
- Keyboard: the order is the header, the alerts, the figure, the table, the right blocks, the collapsible; all buttons and links reachable; the collapsible is a `button` with `aria-expanded`.
- Respects reduced motion (nothing animates); the refresh never moves the layout (the blocks keep their height while `aria-busy`).
- The page makes no sound and never auto-focuses the alarm: it is announced, and the focus stays where the person put it.

## Acceptance criteria covered

From `docs/product/features/receiving-capacity-panel.md`:

| AC | Where |
|---|---|
| AC-1 (the parts and the figure in R$, sc, and kg) | blocks 2 and 3 |
| AC-2 (the sócios' grain does not count; a sócio taken off shows the alarm) | block 3's third-party rows and block 5; the setting is in `settings.md` |
| AC-3, AC-4, AC-6 (what moves between caixa, a receber, a pagar; what counts and what does not) | the lines of block 3 and the sentence "Cada real aparece uma vez"; the screen shows the API's figures, no rule of its own |
| AC-5 (negative, the alarm, exactly 0 without it) | block 1 and block 2 |
| AC-7 (two grains) | the rows of block 2 and the line "não some as linhas" |
| AC-8 (no lousa) | "Não calculado" and the `Alert` with the API's sentence |
| AC-9, AC-10 (every harvest and sem safra; valued once; 2 decimals and whole kg) | the label "De todas as safras e sem safra." and the formats of 7.2 |
| AC-11 (the terms, dates, folga, risk) | block 4 and block 1 |
| AC-12 (terms not set, the link for the owner) | block 4; the fields are in `settings.md` |
| AC-13 (the sócios saved by the owner) | `settings.md` |
| AC-14 (403 without the permission) | `ForbiddenState` |
| AC-15 (a farm does not see the panel) | the menu rule (not shown) and `NotAvailableState` for a direct link |
| AC-16 (opening writes nothing) | the page has no write call |
| AC-17 (deliveries posted before the final-weight release count at the net weight) | the item in "O que esta conta não considera" |
| AC-18 (service clients' grain left out, listed) | block 5a; with `service-contracts.md` AC-6a |

## Open points

- **Where the person at the scale finds it (decided).** The menu entry is in the group Comercial (finance's), after the Lousa, with `kinds: grain_merchant` on its row. For the person at the scale there is also the link "Ver capacidade de recebimento" in the header of the tickets list (`screens/weighing/tickets.md`), shown to an owner or a holder of `receiving_capacity:read`. The panel has no breadcrumb: coming from the tickets, the browser's Back returns to the list.
- **The refresh every 60 seconds** is the design's choice so that a calm screen is never an old one; the cost is one computation per open panel per minute, which `backend-dev` confirms is acceptable (the computation reads accounts, titles, contracts, and the stock's balances). The interval is one constant.
- **Null figures** are settled by the module's doc (a missing lousa: the product's price and value, `pending_purchases_value`, `producer_payables`, `capacity`, `per_product`, and `no_cash` are `null`; the rest is always answered). The page shows "sem lousa" or "—" for any `null` and never computes a figure itself.
- The operation ids follow the module's pattern and are confirmed when the backend is built.
- The caps of the two titles are the exact strings of the feature; the exception to the sentence-case rule is named in 2.2 and in voice and tone (Q149).
