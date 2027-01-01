# Uma venda

**Route:** `/comercial/vendas/{id}` · **Layout:** App · **Users:** the grain buyer and the office clerk (defines the buyer and the price of a sale that waits, checks the receivables), the owner or manager · **Permission to open:** owner or `sale:read`; the actions need `sale:update` (define the buyer and the price, cancel the sale) and `movement:create` (estornar) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Sale, Purchase and Sale usecases, The stock and the money), `backend/crates/finance/docs/contracts.md` (Fixation, Contract), `backend/crates/finance/docs/stock-and-pricing.md` (Applying a movement, Pricing, Items, Later, Titles), `backend/crates/inventory/docs/transfers-and-reversals.md` (Reversing a movement, Transfer purposes). Contract: `src/infra/http/sale.rs` (`finance_sale_get`, `finance_sale_update`, `finance_sale_cancel`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (finance), 6.13, 6.15 (operations that follow the stock), 7.1, 7.2, 8, 9.

## Purpose

Show one sale completely and say, in one block at the top, whether it already made its conta a receber, what is missing if not, and what to do. A sale is created by the stock and priced by one of three things: a price typed here, a sale contract (a fixed price, or the prices of its fixations), or, for a sale to a producer, the lousa plus the acréscimo da retirada. The page does the one thing a sale needs from a person: while it is **Pendente**, define its buyer and its price, or say it was not a sale.

It follows the anatomy of 6.15.

## Layout

Desktop, a sale of a contract a fixar, partly priced (the example of AC-9: the 600 delivered sacas are priced by a fixation, the 400 delivered later wait):

```
+------------------------------------------------------------------------------+
| Vendas / Venda de Soja                                                       |
|                                                                              |
| Venda de Soja  [Pendente]                                [Mais ações v]      |
| Empresa B · 14/03/2026                                                       |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (!) Pendente                                                             | |
| |     A venda ainda não tem preço em 400,00 sc, então essa parte não       | |
| |     gerou conta a receber.                                               | |
| |     O que falta:                                                         | |
| |       • O preço de 400,00 sc: elas esperam uma fixação do contrato com   | |
| |         Empresa B.                                                       | |
| |     [ Registrar fixação no contrato ]                                    | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| A venda                                                                      |
|   Comprador    Empresa B                                                     |
|   Produto      Soja                                                          |
|   Safra        Soja 2025/26                                                  |
|   Quantidade   1.000,00 sc  (60.000 kg)                                      |
|   Data         14/03/2026                                                    |
|   Contrato     Contrato de venda 004/2026 · Empresa B (10.000,00 sc, a fixar) |
|   Origem       Ticket 48230                                                  |
|                                                                              |
| Valores                                                                      |
| +--------------------------------------------------------------------------+ |
| | Quantidade   Preço             De onde vem o preço          Valor         | |
| | 600,00 sc    R$ 130,00 / sc    Fixação de 10/03/2026        R$ 78.000,00 | |
| | 400,00 sc    —                 Sem preço                    —             | |
| | Valor da parte com preço                                    R$ 78.000,00 | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| No financeiro e no estoque                                                   |
|   Contas a receber  O valor está na conta da fixação:                        |
|                     Fixação de Soja em 10/03/2026 · R$ 78.000,00 [Em aberto] |
|   Movimento         Ver o movimento                                          |
|   Ticket            Ver o ticket 48230                                       |
|                                                                              |
| Como corrigir                                                                |
|   (texto conforme a origem; ver abaixo)                                      |
|                                                                              |
| Ver o histórico desta venda                                                  |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the table may use the full width. A sale with a typed price, a fixed contract, or the lousa has one row in "Valores" and one conta a receber (a link to it, with its value and situation). The title is "Venda de {produto}"; a sale without a buyer says "Sem comprador" in the description.

Phone (360 px): the status block comes first and is the largest thing on the page (`text-base`, buttons full width); the pairs stack; "Valores" becomes one block per item (quantity and price on a line, the origin of the price below, the value last).

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the status block, with `AlertTitle` as an `h2`), `Badge` (6.9), `LabeledValue` (`dl`), `Table`, `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `Dialog` (define buyer and price; cancelar venda of an exit), `ConfirmDialog` (`simple`: cancelar venda of a transfer), `ReverseMovementDialog` (`components/shared`), `OperationInvoices` (`components/shared`, the block "Notas fiscais"), `PartnerCombobox`, `ContractSelect`, `MoneyInput`, `Skeleton`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Vendas / Venda de {produto}"; below 640 px a single link "Vendas" |
| Title | "Venda de {produto}" |
| Badge | the situation (6.9: Pendente, Precificada, Cancelada, Desfeita) |
| Description | "{comprador} · {data}", or "Sem comprador · {data}" |
| Button "Definir comprador e preço" | `default`; owner or `sale:update`; only while Pendente. It is also in the status block, next to the words that explain it, and the header shows it only below 768 px (`md:hidden`), so a desktop page has one primary button (6.15) |
| Menu "Mais ações" | "Dividir entre contratos" (owner or `sale:update`; Pendente or Precificada, not a sale to a producer; goes to `/comercial/vendas/{id}/dividir`, `sale-split.md`); "Ver o ticket" (owner or `ticket:read`; when it came from one); "Ver o movimento" (owner or `movement:read`); "Ver conta a receber" (when there is one); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Cancelar venda" (owner or `sale:update`, `text-destructive`; only while Pendente); "Estornar venda" (owner or `movement:create`, `text-destructive`; only for a Precificada sale that came from a sale transfer) |

## The status block

One block, always first. Its title is the situation's word, with the hidden prefix "Situação: ". The variant follows 6.15.

| Situation | Sentence | Buttons |
|---|---|---|
| Pendente | "A venda ainda não gerou conta a receber." (or, when part is priced, "A venda ainda não tem preço em {x} sc, então essa parte não gerou conta a receber.") then "O que falta:" and a list with one item per missing thing (below) | "Definir comprador e preço" (`default`), and, for a missing price of a contract a fixar, "Registrar fixação no contrato" (`outline`, a link to the contract, with `contract:read`) |
| Precificada | "A venda está registrada: {valor} a receber de {comprador}." and the link(s) to the conta(s): "Ver a conta a receber" for one; when several fixations made the contas, one link per conta, each worded "Fixação de {produto} em {data}"; when several allocations made them (#121), one link per conta, each worded "Contrato {número}" (below) | none |
| Cancelada | "Esta venda foi cancelada e não gera cobrança." | "Ver retirada da companhia", when the exit is in "Retiradas da companhia" (`/comercial/vendas/retiradas?movimento={id}&periodo=todos`); none for a sale to a producer |
| Desfeita | `warning`: "O estoque desfez o movimento desta venda, mas a conta a receber já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la." and the link "Ver a conta a receber" | none |

**What is missing** (worked out from the sale: no buyer; an item with no price):

| Missing | Item | Note |
|---|---|---|
| the buyer | "O comprador." | |
| the price, with no contract | "O preço: digite o preço do comprador, ou escolha um contrato de venda." | |
| a part with no contract and no price (`unallocated_quantity` above 0 and no `price_per_sack`, #121 AC-8) | "{x} sc ({kg} kg) do ticket sem contrato e sem preço: divida entre contratos ou dê um preço a essa parte." and the line "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado." | the button "Dividir entre contratos" (`outline`, owner or `sale:update`) |
| the price, with a contract a fixar | "O preço de {x} sc: elas esperam uma fixação do contrato com {parceiro}." | |
| the price, a sale to a producer that came from a transfer and has no lousa to use (grain merchant; a farm has no lousa: it reads the text of "the price, with no contract" and never sees "Lançar lousa") | "O preço: não havia lousa de {produto} em vigor naquele momento." and the line "Informe o preço em "Definir comprador e preço". Uma lousa de {produto} lançada agora não precifica esta venda." (only a lousa dated at or before the sale prices it) with the button "Lançar lousa" (owner or `board_price:create`, opens the dialog of `board-prices.md`) | the screen knows the sale came from a transfer from the movement; without it, the line is not shown |

**Waiting:** after the dialog or a fixation, the sale is priced in the same transaction as the change, so the page does not wait; it asks for the sale again once and shows the result. After a lousa is posted from here, the sale is priced by the same rule, and the page asks for it again every 5 seconds for up to 30 seconds (6.13) and says when it settles, in a hidden polite status ("Situação da venda: Precificada."; the same form after an estorno, with the new situation). If the sale is still Pendente after the 30 seconds, the status block adds, under the list, "O financeiro ainda não respondeu. Isso pode levar alguns minutos." and the `outline` `sm` button "Atualizar", which reads the sale again and restarts the 30 seconds.

## Content below the block

### A venda

| Label | Content | API field |
|---|---|---|
| Comprador | the name as a link to `/parceiros/{buyer_id}` (with `partner:read`); "Sem comprador" when `buyer_id` is `null`; "Parceiro removido" when it is set and `buyer_name` is `null` | `buyer_id`, `buyer_name` |
| Produto | the name as a link to `/estoque/produtos/{product_id}` (with `product:read`); "Produto removido" when `product_name` is `null` | `product_id`, `product_name` |
| Safra | the name as a link to `/estoque/safras/{harvest_id}` (with `harvest:read`), "Sem safra" (`harvest_id` is `null`), or "Safra removida" (`harvest_id` is set and `harvest_name` is `null`) | `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos beside it | `quantity` |
| Data | `sold_on` | `sold_on` |
| Contrato | **Replaced by the section "Contratos" below (#121)**. Was: the full name of `contract.md`, "How a contract is named" ("Contrato de venda 004/2026 · {parceiro}"; "Contrato de venda · {parceiro}" without a number) with its quantity and price, as a link to `/comercial/contratos/{contract_id}` (with `contract:read`); absent without a contract (`contract_id` is `null`) | `contract_id`, `contract_number`, `contract_partner_name`, `contract_quantity`, `contract_pricing`, `contract_price_per_sack`, `contract_payment_modality` |
| Origem | "Ticket {ticket_scale_code}" (a link with `ticket:read`), "Venda a produtor (transferência no estoque)" (`movement_kind` is `transfer`), or "Saída manual" (`movement_kind` is `exit`, no ticket) | `ticket_id`, `ticket_scale_code`, `movement_id`, `movement_kind` |
| Comissão do corretor | shown only when `commission` is not `null`. The API sends it **only to a caller with `commission:read`** and `null` to anyone else, exactly as for a sale that has none (Q121, decided), so the screen has no permission check of its own and **the row is simply absent in both cases**: nothing says that a commission exists to a member who may not see it. When present: "{valor} · {situação}" ("R$ 50,00 · Ganha"; "Aguardando o preço" while the value is `null`, which is a percentage commission waiting for the sale's price), with the link "Ver as comissões deste contrato" (to `/financeiro/comissoes?contrato={contract_id}&periodo=todos`). The situations are those of `commissions.md` | `commission` (`id`, `value`, `status`) |

### Contratos (#121, `sale-split.md`)

The sale's active allocations (`allocations[]`, by `position`) and what is left. Drawn for every sale that is not to a producer; a sale without allocation shows only the empty line.

```
Contratos                                              [ Dividir entre contratos ]
+-------------------------------------------------------------------------------+
| Contrato                        Quantidade             Preço         Valor          Conta a receber                |
| 007/2026 · Agro Comercial       19.219,8 kg (320,33 sc) R$ 120,00/sc  R$ 38.439,60   Vence 05/03/2026 [Em aberto]   |
| 008/2026 · Agro Comercial       57.280,2 kg (954,67 sc) R$ 122,00/sc  R$ 116.469,74  Vence 04/04/2026 [Em aberto]   |
|   Comissão do corretor R$ 95,47 · Ganha                                                                           |
| Não alocado                     0,0 kg (0,00 sc)        [Alocada]                                                  |
+-------------------------------------------------------------------------------+
```

| Column | Content | API field |
|---|---|---|
| Contrato | the short name of `contract.md` ("008/2026 · {comprador}") as a link to `/comercial/contratos/{contract_id}` (`contract:read`); the badge **Acima do contrato** (`warning`, `TriangleAlert`) when `over_contract`; a `Lock` icon with hidden text "Travada: tem nota ou recebimento" when the line is locked | `allocations[].contract_id`, `contract_number`, `contract_partner_name`, `over_contract`, `locked` |
| Quantidade | "{kg} kg ({sc} sc)" (decision 9: kg first here, as the ticket) | `allocations[].quantity` |
| Preço | `Money` `per="sc"` for a fixed contract; for a contract a fixar, "A fixar" and, under it, "{x} sc pela fixação · {y} sc sem preço" when part waits | `contract_pricing`, `allocations[].unpriced_quantity` |
| Valor | `Money` of the priced part; "—" when none | `allocations[].value` |
| Conta a receber | "Vence {data}" with the situation badge, as a link to the conta (`title:read`); for a contract a fixar "Nas contas das fixações" (the fixation lines of "No financeiro"); "—" while the sale has no buyer | `allocations[].title_*` |
| (under the row) | "Comissão do corretor {valor} · {situação}" only when `allocations[].commission` is present (the API sends it only with `commission:read`, as Q121) | `allocations[].commission` |

The last row, "Não alocado", is the `tfoot`: "{kg} kg ({sc} sc)" and, in the price cell, the badge **Alocada** at 0 (the sale's allocation status, below), "Preço digitado: R$ {x} / sc" for a typed remainder price (venda avulsa), or "Sem contrato e sem preço" (`text-warning`). The section header carries the sale's **allocation status** badge (approved 2026-12-01 17:40): **Alocada** (`success`, `CheckCircle2`; `unallocated_quantity` 0 and at least one allocation), **Parcialmente alocada** (`warning`, `TriangleAlert`; some allocated, some not), **Não alocada** (`outline` neutral, `CircleDashed`; no allocation), and, beside any of them, **Acima do contrato** (`warning`, `TriangleAlert`) when an allocation has `over_contract`. The button **Dividir entre contratos** (`outline`, owner or `sale:update`, Pendente or Precificada) sits in the section header; the empty state is "Esta venda ainda não está em nenhum contrato." with the same button. Phone: one block per contract (name and badge; quantity; price and value; the conta), then the "Não alocado" block.

### Valores

One row per item, `text-base`, right-aligned numbers.

| Column | Content | API field |
|---|---|---|
| Quantidade | `Quantity` in sacas | `items[].quantity` |
| Preço | `Money` with `per="sc"`; "—" when the item has none | `items[].price_per_sack` |
| De onde vem o preço | "Preço digitado" (the sale has `price_per_sack`; with allocations, "Preço digitado da parte sem contrato") · "Preço do contrato {número}" (the item's allocation is to a fixed contract) · "Fixação de {data}" (the item has a `fixation_id`; the date is `fixation_fixed_on`; a link to the contract) · "Lousa de {preço} (desde {data e hora}) mais acréscimo da retirada de {acréscimo}" (the item has `board_price_id`; the entry is `board_price` and `board_price_effective_at`; the acréscimo is the item's price minus the entry's, which the screen shows only as the difference) · "Sem preço" (a contract a fixar: "Sem preço: espera uma fixação") | `price_per_sack` of the sale, `contract_pricing`, `items[].fixation_id`, `items[].fixation_fixed_on`, `items[].board_price_id`, `items[].board_price`, `items[].board_price_effective_at` |
| Valor | `Money`; "—" when the item has no price | `items[].value` |

The last row, "Valor da parte com preço", is the sum of the items that have one. For a sale to a producer by the lousa, a line under the table says "A lousa muda ao longo do dia. Esta venda guarda a que usou." (the same rule as the purchase's).

### No financeiro e no estoque

| Label | Content | API field |
|---|---|---|
| Conta a receber | **With allocations (#121):** the label is "Contas a receber" and there is one line per conta of the sale, each the link "Venda de {produto} em {data} · contrato {número}" (the conta's description) with its value and its badge, then the fixation lines below, then the typed remainder's conta "Venda de {produto} em {data}". **Without allocations, as before:** the description as a link to `/financeiro/contas-a-receber/{title_id}` with its value and situation badge (`title_description`, `title_amount`, `title_status`, `title_overdue`). For a sale priced by fixations there is no conta of its own (`title_id` is `null`): the label becomes **"Contas a receber"** (plural, even for one), the value starts with "O valor está na conta da fixação:" and has one line per fixation that priced an item, from the item's `fixation_receivable_id`, `fixation_receivable_amount`, and `fixation_receivable_status`. Each line is the link "Fixação de {produto} em {data}" ("Fixação de Soja em 10/03/2026"; "Fixação em 10/03/2026" when the product's name is not known; plain text without `title:read`), then "· {valor}" and the situation badge. "Ainda não há: ela nasce quando a venda tiver comprador e preço." while Pendente | `title_*`, `items[].fixation_receivable_*` |
| Movimento | "Ver o movimento" (a link to `/estoque/movimentos/{movement_id}` with `movement:read`) | `movement_id` |
| Ticket | "Ver o ticket {ticket_scale_code}" (a link to `/balanca/tickets/{ticket_id}` with `ticket:read`; a grain merchant only) | `ticket_id`, `ticket_scale_code` |

Under each conta with an advance to deduct (`title_advance_available`, on the sale or on its allocation), "Abater adiantamento" (`outline`, `sm`): `contract-advances.md`, section 5. After "Definir comprador e preço" or "Dividir entre contratos" the dialog opens by itself, once per conta.

### Notas fiscais

The block `OperationInvoices` (`components/shared`, specified in `screens/fiscal/issue-invoice-dialog.md`), for `operation="sale"`. It lists the notes of this sale, issued here or outside the system, and has the button "Emitir nota fiscal" (owner or `invoice:create`), enabled only when the sale is Precificada and has no note Processando or Autorizada, and "Anexar nota" (same permission, always) for a note issued outside the system. One note per ticket, with one item per price and every conta's parcelas (#121 AC-21); while part of the ticket has no contract and no price the button is disabled with the line "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado." It is drawn for a member who is an owner or holds `invoice:read` or `invoice:create`; for anyone else it is absent. The sale gives the block its buyer (id and name), product, quantity text, and whether it is Precificada; the dialog and the refusals are in the fiscal spec. The block is not part of the status block: a sale is Precificada without a note, and the note is the fiscal side of it.

### Como corrigir

| The sale | Text | Action |
|---|---|---|
| Pendente | "Defina o comprador e o preço para gerar a conta a receber. Se esta saída não foi uma venda (uso próprio, doação, amostra), cancele a venda e diga o motivo." Without `sale:update`: "Peça a quem pode definir o comprador e o preço, para gerar a conta a receber. Se esta saída não foi uma venda (uso próprio, doação, amostra), peça para cancelar a venda, com o motivo." A sale to a producer (a transfer) keeps the old end: "(uma doação, um consumo), cancele a venda: ela não gera cobrança e o estoque não muda." | "Definir comprador e preço", "Cancelar venda" |
| Precificada, an allocation's conta has a baixa (#121 AC-31) | first line: "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão." While part of the ticket has no contract and no price, that part can still be divided: "Uma parte desta venda já tem recebimento. Estorne as baixas para mudar essa parte." With only deductions of an advance in what was received (`title_advance_amount` equal to `title_settled_amount`): "Esta venda tem abatimento de adiantamento. Desfaça o abatimento para mudar a divisão." and "Uma parte desta venda tem abatimento de adiantamento. Desfaça o abatimento para mudar essa parte." | the link "Ver a conta a receber" |
| Precificada, with or without allocations, no note and no baixa (#121 AC-29) | first line: "A divisão entre contratos ainda pode mudar: as contas e as comissões são refeitas." | "Dividir entre contratos" |
| Precificada, with a note Processando or Autorizada (#121 AC-30 to AC-32) | first line: "Esta venda já tem nota fiscal: a divisão só muda como correção, com o motivo, sem mudar o valor total nem as parcelas." (Q-10 (a), decided) | "Dividir entre contratos" |
| Precificada, from a ticket | "Esta venda veio de um ticket. Para desfazer, desfaça o lançamento no ticket: o financeiro cancela a venda e estorna o valor dela na conta a receber, que continua no histórico." | the link "Ver o ticket" (with `ticket:read`; without it the text stays and there is no link) |
| Precificada, from a sale transfer | "Se esta venda foi registrada por engano, você pode estornar. O estoque volta ao que era, e o valor da venda é estornado na conta a receber, que continua no histórico." | "Estornar venda" |
| Precificada, from the charge of a grain debt (`grain_debt_charge`) | "Esta venda veio da cobrança de uma dívida de grão. Por enquanto a cobrança não pode ser estornada." | the link "Ver o histórico das dívidas" (with `stock_balance:read`); never "Estornar venda", here or in "Mais ações". When `inventory` turns the undo of a charge on (`GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE`), the text becomes "Esta venda veio da cobrança de uma dívida de grão e não é estornada por aqui. Veja a cobrança em Dívidas de grão, na aba Histórico." and the alert of the baixa, below, shows here too |
| Precificada, from a manual exit | "Esta saída foi registrada à mão. Para desfazer, abra o movimento e use Estornar. O preço de uma venda já precificada não muda." | the link "Ver o movimento" (with `movement:read`) |
| Precificada, and a conta has a baixa (not the charge of a grain debt) | the text above and an `Alert` (warning): "A conta a receber desta venda tem baixa. Estorne a baixa antes: com baixa, a venda não é desfeita." | the same action stays available |
| Cancelada | "Nada a corrigir: esta venda não vale." | none |
| Desfeita | "Estorne as baixas da conta a receber." | the link "Ver a conta a receber" |

## Dialog: Definir comprador e preço

```
+--------------------------------------------------------------+
| Definir o comprador e o preço                           [x]  |
| 450,00 sc de Milho · Milho 2025 · 11/03/2026                 |
|                                                              |
| Comprador                                                    |
| [ Escolha o comprador                                    v ] |
|                                                              |
| Como cobrar                                                  |
| (•) Preço digitado       ( ) Contrato de venda               |
| Preço por saca                                               |
| [ R$ 58,00 ] por saca                                        |
| Lousa de 11/03/2026: R$ 58,00 por saca.                      |
| Vencimento                                                   |
| [ 18/03/2026 ]                                               |
| A conta a receber vence em 18/03/2026: 5 dias úteis depois   |
| de hoje, o prazo padrão da companhia.                        |
|                                                              |
| Valor: R$ 26.100,00.                                         |
|                                                              |
|                  [ Cancelar ] [ Definir comprador e preço ]  |
+--------------------------------------------------------------+
```

`sm:max-w-lg`. Below 640 px it is full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4).

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Comprador | `PartnerCombobox` | yes | the sale's buyer, when it has one | "Escolha o comprador." | `buyer_id` |
| Como cobrar | `RadioGroup`: "Preço digitado", "Contrato de venda" | yes | "Preço digitado"; "Contrato de venda" when the sale already has a contract | "Escolha como cobrar." | the shape of the price (below) |
| Preço por saca | `MoneyInput` with the addon "por saca"; a price the sale already has is selected on the first click or tap, so what is typed replaces it (2026-12-24) | when "Preço digitado" | a suggestion the person may change (user, 2026-12-29, EST-15): the last lousa posted for the product, whatever the sale's date (CVR-05, CVR-06), with "Lousa de {data da lousa}: {R$} por saca." under the field. In a sale to a producer that came from a transfer, that lousa plus the acréscimo da retirada, the price the server gives it (CVR-24), with "Lousa de {data} ({R$}) mais o acréscimo da retirada ({R$}): {R$} por saca."; while the acréscimo cannot be read, empty, never the lousa alone. A newer lousa changes the suggestion until the person changes the field. Empty when the product never had a lousa, or without `board_price:read` | "Informe o preço por saca." · "Informe um valor maior que zero." | `price_per_sack` (cents) |
| Vencimento | `DateInput` (`default-term.md`); only for a typed price (user, 2026-12-29) | when "Preço digitado" | the company's term for buyers, from today (the price is given now); the sale's date without a term; for a split sale, the date of the conta it replaces | "Informe uma data." · "Data inválida. Use dd/mm/aaaa." · "O vencimento não pode ser antes da data da venda." | `due_on`: the date shown, typed or not, whenever `price_per_sack` goes; only shown when the sale already had its price and just the buyer changes |
| Contrato | `ContractSelect`: the buyer's open **sale** contracts for the product and the sale's harvest | when "Contrato de venda" | the only one, when there is one | "Escolha o contrato." · from the API: `contract_harvest_mismatch` | `contract_id` |

- **One contract only (#121):** "Contrato de venda" here puts the **whole** ticket on one contract (the `PATCH` shortcut, only while Pendente). Under the radio, the line "Para dividir o ticket entre contratos, use “Dividir entre contratos”." with that link. A sale that already has two or more allocations opens the dialog with "Contrato de venda" disabled and the line "Esta venda está dividida entre contratos. Mude a divisão em “Dividir entre contratos”."
- **Above the contract** (CON-P1, user, 2026-12-29): when the whole load takes the contract past its quantity the API saves nothing (422 `allocation_over_contract`), and a `ConfirmDialog` (`default`) opens over this one: title "Lançar acima do contrato?", the API's message ("Esta alocação passa a quantidade do contrato 038/2026 em 16.500,0 kg (275,00 sc). Confirme para lançar assim."; without `contract:read` it comes without the excess), and the buttons "Cancelar" and "Lançar assim mesmo". Confirming sends the same change with `confirm_over_contract: true`. "Cancelar" saves nothing, keeps what was chosen, and returns the focus to "Contrato". When the change also ends a split, "Desfazer a divisão desta venda?" comes first, and the second request keeps its `version` and `confirm_end_allocations: true`.
- **Contract a fixar chosen:** the line says "O preço virá das fixações do contrato. A parte sem fixação continua pendente." With a fixed contract: "Preço do contrato: R$ 65,00 / sc." and the value.
- **The contracts offered** are only those of the sale's harvest. With none: "Nenhum contrato aberto de {comprador} para a safra {safra}." (a buyer or a harvest whose name the screen does not know reads "Parceiro removido" or "Safra removida" in its place, as everywhere). If the sale has no harvest: "Esta venda saiu sem safra, e contratos são de uma safra." And, in both cases, "Se a venda saiu de outra safra, corrija a safra no estoque: no ticket, desfaça o lançamento e relance com a safra do contrato." (`contract_harvest_mismatch` explains why, from the module).
- **The line under the fields** is the value (`valueOf`, 7.1) and, with a contract, when the conta falls due: with a typed price, "Valor: R$ 26.100,00." (the due line is under "Vencimento", `default-term.md`); with a fixed contract, "Preço do contrato: R$ 65,00 / sc. Valor: R$ 29.250,00." and the due line of the contract's modality, worded as in the table of `purchase-form.md` with "A conta a receber" and "venda" ("…vence em 10/04/2026, 30 dias depois da venda."; the words are "vence", not "cobrada"). It is a preview; the API prices.
- **Announcements and pending:** choosing "Preço digitado" announces "Campos do preço digitado mostrados" and "Contrato de venda" announces "Campos do contrato mostrados". The submit's pending label is "Salvando…"; the buyer's placeholder is "Escolha o comprador".

| Action | What it does | Call |
|---|---|---|
| Definir comprador e preço (submit) | on 200 the dialog closes; toast "Venda precificada." when the answer's `status` is `priced` ("Venda precificada para {comprador}." when the answer's buyer is not the one the dialog showed), otherwise "Alterações salvas."; the page asks for the sale again. It sends only what the person changed, compared with the sale the dialog last read; when nothing changed it sends nothing and says "Alterações salvas." | `PATCH /sales/{id}` with `buyer_id` and either `price_per_sack` (cents) or `contract_id`; all three optional, any other field is a 400 (`finance_sale_update`) |
| Cancelar, `X`, Esc | closes with no question | none |

**A sale reread with the dialog open** ("Atualizar" after a `conflict`, or a reread behind, 2026-12-24): the buyer and the way to charge that the person did not change take the reread values; the lousa the form wrote and nobody touched counts as not changed, and stays when the reread brings no price; what they changed stays, with the current value under the field when it differs: "Hoje: Empresa C", "Hoje: sem comprador", "Hoje: R$ 58,00 por saca", or "Hoje: contrato 003/2026". When the reread brings another buyer, a contract the person had chosen goes back to empty, unless it is the reread sale's own. When the sale cannot be read the alert stays.

Errors: `sale_not_pending` ("Esta venda já tem preço ou foi cancelada.") as an `Alert` destructive inside the dialog with "Atualizar"; `contract_harvest_mismatch`, `contract_mismatch` ("O contrato não é deste parceiro e deste produto, ou não é do tipo desta operação."), and `contract_closed` under "Contrato"; `title_has_settlements` ("A conta já tem baixas. Estorne as baixas antes.", a fixation's receivable already settled) as an `Alert` inside the dialog; 404 `not_found` (buyer or contract removed) as an `Alert` with the API's message, since it names no field; 409 `conflict` as an `Alert` with "Atualizar"; the rest as in section 9.

## Cancelar venda

A sale made by an exit (`movement_kind` `exit`): a `Dialog` that asks what the grain left for, and the exit becomes a "retirada da companhia" (#156).

```
+--------------------------------------------------------------+
| Cancelar esta venda?                                         |
| A saída de 450,00 sc de Milho não foi uma venda. Ela não     |
| gera conta a receber. O estoque não muda. Diga para que o    |
| grão saiu.                                                   |
| Para quê   ( ) Uso próprio  ( ) Doação                       |
|            ( ) Amostra      ( ) Outro                        |
| Motivo     [                                        ]  0/200 |
| Quem recebeu (opcional) [ Escolha o parceiro               v]|
|                     [ Voltar ] [ Cancelar venda ]            |
+--------------------------------------------------------------+
```

- The fields and their messages are in `company-withdrawals.md`, "The answer". The focus starts on the first purpose, not on the link to the exit.
- A sale to a producer (`transfer`) keeps the `ConfirmDialog` (`simple`) with no question: "A saída de 100,00 sc de Soja não foi uma venda. A venda é cancelada e não gera conta a receber. O estoque não muda."
- A sale in a contract adds "Se a comissão do corretor já foi paga, o pagamento continua registrado e o sistema não cobra a devolução. Acerte com o corretor." (always there: the page doesn't know whether it was paid). While `BROKER_DEBIT_ACTIVE` is off no screen shows the return proposed to the broker; the sentence changes when it is turned on.
- Because the action is named "Cancelar venda", the dismiss button is "Voltar" (6.5).
- The confirm is `destructive`; pending "Cancelando…", both buttons disabled. **Success:** toast "Venda cancelada."; the badge becomes Cancelada. The answer of a cancel carries every name as `null` (the API returns the sale without them), so the page reads the sale again instead of using it. **Error:** `sale_not_pending` and `title_has_settlements` as an `Alert` inside the dialog with "Atualizar"; the rest as in section 9.
- Call: `POST /sales/{id}/cancel` (`finance_sale_cancel`; needs `sale:update`), with `purpose`, `reason`, and `recipient_id` for an exit, and no body for a transfer.

## Estornar venda

Opens the `ReverseMovementDialog` (kind "sale") of `screens/inventory/movement.md` on the sale's movement, with its sentences about what the financeiro does; the dialog is the same one the movement's page uses. It is offered only for a sale that came from a sale transfer; a sale from a ticket is undone from the ticket. Call: `POST /movements/{id}/reverse`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the sale with its items, buyer, contract, contas, and movement | `GET /sales/{id}` (`finance_sale_get`) |
| Definir comprador e preço | the dialog above | `PATCH /sales/{id}` |
| Cancelar venda | the confirmation above | `POST /sales/{id}/cancel` |
| Estornar venda | the stock's estorno | `POST /movements/{id}/reverse` |
| Lançar lousa | opens the dialog of `board-prices.md` | `POST /board-prices` |
| Registrar fixação no contrato | goes to the contract | none |
| Ver o ticket; Ver o movimento; Ver as contas; Ver histórico | navigate | none |
| Emitir nota fiscal; ver as notas da venda | the block "Notas fiscais" and its dialog | `GET /invoices?operation=sale&operation_id={id}`, `POST /invoices/issue` (fiscal; `screens/fiscal/issue-invoice-dialog.md`) |

## What the response carries

As built (flat names; Q34 answered):

| Part | Fields |
|---|---|
| Sale | `id`, `movement_id`, `movement_kind` (`exit`, `transfer`), `ticket_id`, `ticket_scale_code`, `buyer_id`, `buyer_name`, `product_id`, `product_name`, `harvest_id`, `harvest_name`, `quantity`, `sold_on`, `status`, `price_per_sack` (typed), `unpriced_quantity`, `value`, `created_at`, and the contract fields `contract_id`, `contract_number`, `contract_kind`, `contract_partner_name`, `contract_quantity`, `contract_pricing`, `contract_price_per_sack`, `contract_premium`, `contract_payment_modality` |
| Item | `quantity`, `price_per_sack`, `value`, `fixation_id`, `fixation_fixed_on`, `fixation_receivable_id`, `fixation_receivable_amount`, `fixation_receivable_status`, `board_price_id`, `board_price`, `board_price_effective_at` |
| Conta | `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, `title_has_settlements` (all `null` without one) |
| Broker | `commission` (`id`, `value`, `status`), or `null` (no commission, or a caller without `commission:read`) |
| Allocations (#121, ADR 0037 D6) | `allocations[]`: `id`, `contract_id`, `contract_number`, `contract_partner_name`, `contract_pricing`, `quantity`, `value`, `unpriced_quantity`, `over_contract`, `title_*`, `commission` (only with `commission:read`), and the requested `locked`; `unallocated_quantity`; `contract_*` stay as the mirror of a single whole allocation (D5) and the screen no longer reads them |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then the skeleton of the status block, of a `dl`, and of the table |
| Loaded | as in the layout |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para vendas" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open | plain text instead of the link |
| Success | the toasts of the actions and the new state of the page |

## Responsive

360 px as above. Dialogs are full width at the bottom, with rounded top corners and stacked footers; the buyer and contract pickers open as bottom sheets (6.12). The menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` "Venda de Soja" (`<title>` "Venda de Soja · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`; the table has a hidden `caption` "Valores da venda"; the "Valor da parte com preço" row is the `tfoot`.
- The situation is a word with an icon in the block and in the header; the block's variant color is a second signal. The list "O que falta" is a real list.
- Dialogs return focus to the button that opened them, or to the status block's heading when that button is gone.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-9 (a fixation of 1.000 sacas at R$ 130,00 with 600 sacas delivered prices the 600 and makes one receivable; a later delivery of 400 raises it) | "Valores": the priced part with "Fixação de …", the part that waits, and the conta of the fixation in "No financeiro" |
| AC-2 (a sale of one harvest allocated to a contract of another is `contract_harvest_mismatch`) | the contract picker offers only the sale's harvest; the note on how to fix the harvest |
| AC-11 (the due date by the modality) | the due-date line of the dialog and the conta's page |

From `docs/product/features/contract-broker.md`: AC-2 (a sale allocated to a contract with a broker earns a commission, R$ 50,00 for 500 sacas at R$ 0,10 per saca), AC-7 (an undone sale reverses it: Estornada; one still without a value is canceled), and AC-10 (a percentage commission is valued once the sale is priced) are the row "Comissão do corretor" and the list `commissions.md`.

Derived from the finance rules: a sale gets its price from a typed price, a sale contract, or (for a producer) the lousa plus the markup; it is Priced when it has a buyer and every item has a price; `update` and `cancel` only while Pending (`sale_not_pending`); a sale is undone by reversing its movement, and the conta is removed, or kept with the sale marked Reverted when it has a baixa.

From `docs/product/features/sale-allocations.md` (#121): AC-6 and AC-8 (the "Não alocado" row and the status block's missing part), AC-16 to AC-19 (a conta per fixed allocation, the fixations for a contract a fixar, the commission per allocation), AC-21 (one note per ticket), AC-24 (the allocations read), AC-29 to AC-32 ("Como corrigir"); the editor itself is `sale-split.md`.

## Open points

- The sale's response carries `commission` only for a caller with `commission:read` (Q121, decided in the backend docs), so the row needs no check on the screen.
- Answered by the API as built: names, the movement's kind, the items, and the contas (Q34), and the `ticket_id` and `contract_id` filters (Q36). Still open in `design-system.md`, 14.2: a conta kept by an undone sale (Q38) and a quantity above the contract (Q45).

## Warnings before saving (AV-11)

Inline, warning color with the `TriangleAlert` icon and text (`components/shared/warning-note.tsx`); never blocks saving and takes no focus.

- Dialog "Definir comprador e preço", with a contract chosen whose quantity the sale passes (`delivered` + the sale's quantity above `quantity`; not for the sale's own contract, nor a contract by value): "Passa {qtd} sc do contrato. Confira o preço das sacas a mais." under the value line, also announced politely.
- "Cancelar esta venda?": "O grão não volta sozinho para o estoque. Para voltar, é preciso desfazer a saída ou registrar um ajuste.", part of the dialog's description.

The over-contract warning counts once what this sale, split, already has on the chosen contract.

With `movement:create`, the cancel dialog links the exit to undo: "Ir para o ticket da saída" (`ticket:read`), or "Ir para o movimento da saída" (`movement:read`) when there is no ticket.

## A price far from the lousa (CVR-17)

In "Definir o comprador e o preço", a typed price more than 10% above or below the price the dialog suggests (the last lousa posted; in a sale to a producer by transfer, plus the acréscimo) shows "Preço {n}% abaixo (acima) da lousa ({R$} por saca). Confira antes de salvar.", or "… da lousa mais o acréscimo ({R$} por saca). …" with the sum. The first press on the button does not send; it becomes "Salvar mesmo assim". Never refused. No suggestion (no lousa, no `board_price:read`, or the acréscimo not read): no warning.
