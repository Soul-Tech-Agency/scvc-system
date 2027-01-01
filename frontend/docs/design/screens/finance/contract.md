# Um contrato

**Route:** `/comercial/contratos/{id}` · **Layout:** App · **Users:** the grain buyer and the office clerk (registers fixations and deliveries, links contracts), the owner or manager (how much is delivered, covered, and what the margin is) · **Permission to open:** owner or `contract:read`; the actions need `fixation:create`, `fixation:delete`, `purchase:create`, `contract_link:create`, `contract_link:update`, `contract_link:delete`, `contract:update`, `contract:delete`; the lists inside need `fixation:read`, `contract_link:read`, `purchase:read`, `sale:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/contracts.md` (Contract, Fixation, ContractLink, Contract, Fixation, and ContractLink usecases), `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Purchase and Sale usecases), `docs/product/features/contract-payment-modalities.md`, `backend/crates/finance/docs/stock-and-pricing.md` (Registering a purchase, Pricing, Titles, Examples). Contract: `src/infra/http/contract.rs`, `fixation.rs`, `contract_link.rs`, `purchase.rs`, and `sale.rs` (operation ids `finance_contract_*`, `finance_fixation_*`, `finance_contract_link_*`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (contracts), 7.1, 7.2, 7.12, 8, 9.

## Purpose

The contract's own page: what was agreed, how far it went, and the three things that happen under it.

- **Entregas:** the purchases (or the sales) priced by this contract. A purchase is registered here by the buyer; a sale follows the stock and is only allocated to the contract.
- **Fixações:** the moments a price was closed. In a purchase contract a fixação is a purchase at the lousa of that moment plus the adicional, so the page sends the person to the purchase form. In a sale contract a fixação is typed here, with the buyer's price (`fixation-dialog.md`).
- **Ligações:** which purchase contracts cover this sale contract (or the other way around), for how much, and the margin that gives (`contract-link-dialog.md`).

The page also closes the contract, and removes it while nothing in force is tied to it; a removed one has a page of its own, read only (`contract-by-mistake.md`). Nothing here moves stock or money by itself: the movements are the deliveries', and a link never touches stock, purchases, sales, or contas (AC-16).

```mermaid
stateDiagram-v2
    direction LR
    state "Aberto" as Open
    state "Encerrado" as Closed
    state "Removido" as Removed
    [*] --> Open: Cadastrar contrato
    Open --> Open: entregas, fixações, ligações
    Open --> Closed: Encerrar contrato
    Open --> Removed: Remover (nada em vigor)
    Closed --> Removed: Remover (nada em vigor)
    Removed --> Open: Trazer de volta
    Removed --> Closed: Trazer de volta
    Closed --> Closed: só leitura
```

**Contract by value (#149):** a contract without a quantity follows `contract-by-value.md`, section 2.

## How a contract is named

A contract has a **number** (`number`, `docs/product/features/contract-number.md`), like "004/2026", that the office uses on paper; the screens speak of a contract the way the office does. One rule serves every screen that names a contract (this page, the lists, the pickers, the dialogs, the chips, the purchases and sales, the commissions, the links):

| Form | With a number | Without one (`number` is `null`) |
|---|---|---|
| Full (a title, a picker option, a link's text) | "Contrato de venda 004/2026 · Empresa B" | "Contrato de venda · Empresa B" |
| In a sentence (a confirmation, a dialog's line) | "o contrato de venda 004/2026 com Empresa B" | "o contrato de venda com Empresa B" |
| Short (a chip, a table cell) | "004/2026" | the partner's name, "Empresa B", and the words "sem número" in `text-muted-foreground` where there is room |

The number is shown as the API sends it, never reformatted, in `tabular-nums`. A contract registered before numbers existed shows **sem número** until someone types its real number (`contract-number-dialog.md`): the system does not invent one, because the real ones are on paper.

## Layout

Desktop, a sale contract a fixar, open, with one link:

```
+------------------------------------------------------------------------------+
| Contratos / Empresa B                                                        |
|                                                                              |
| Contrato de venda 004/2026 · Empresa B  [Venda] [Aberto]                     |
|                      [ Registrar fixação ] [ Editar ] [Mais ações v]         |
| Soja · Soja 2025/26 · 10.000,00 sc                                           |
|                                                                              |
| O contrato                                                                   |
|   Número         004/2026                              [ Mudar o número ]    |
|   Comprador      Empresa B                                                   |
|   Outros compradores (when there are any: see contract-buyers.md)            |
|   Produto        Soja                                                        |
|   Safra          Soja 2025/26                                                |
|   Quantidade     10.000,00 sc  (600.000 kg)                                  |
|   Preço          [A fixar]                                                   |
|   Pagamento      Cada fixação gera uma cobrança que vence 10 dias depois dela. |
|   Entrega        01/03/2026 a 30/04/2026                                     |
|   Observações    —                                                           |
|                                                                              |
| Padrão de classificação                                    [ Mudar os itens ]|
|   Umidade: até 14,00 %                                                       |
|   Matérias estranhas e impurezas: até 0,00 %                                 |
|   Ardidos e avariados (total): até 8,00 %                                    |
|   Insetos vivos: não permitido                                               |
|                                                                              |
| Andamento                                                                    |
|   Entregue            2.000,00 de 10.000,00 sc   [barra]                     |
|   Fixado              1.000,00 de 10.000,00 sc   [barra]                     |
|   Entregue sem preço  1.000,00 sc                                            |
|   Coberto             500,00 de 10.000,00 sc     [barra]                     |
|                                                                              |
| Corretor e comissão                                                          |
|   Corretor            Valdemar                                               |
|   Comissão            R$ 0,10 por saca de cada venda                         |
|   Pagamento ao corretor  [Sem data]  [ Definir a data de pagamento ]         |
|   Comissões ganhas    R$ 95,75                                               |
|   Conta a pagar       Ainda não há: ela nasce quando você definir a data.    |
|   Ver as comissões deste contrato                                            |
|                                                                              |
| Fixações                                              [ Registrar fixação ]  |
| +--------------------------------------------------------------------------+ |
| | Data         Quantidade        Preço            Usada     Conta a receber| |
| | 10/03/2026   1.000,00 sc       R$ 130,00 / sc   600 de 1.000  R$ 78.000,00 [Em aberto] [..] | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Entregas (vendas)                                                            |
| +--------------------------------------------------------------------------+ |
| | Data         Quantidade   Preço            Valor          Situação        | |
| | 12/03/2026   600,00 sc    R$ 130,00 / sc   R$ 78.000,00   [Precificada]   | |
| | 14/03/2026   400,00 sc    —                —              [Pendente]      | |
| +--------------------------------------------------------------------------+ |
| Ver todas as vendas deste contrato                                           |
|                                                                              |
| Ligações                                                                     |
|   Margem bruta  R$ 5,00 por saca · R$ 2.500,00 no total  [Parcial]          |
|   Preço médio do outro lado  R$ 60,00 / sc                                   |
| +--------------------------------------------------------------------------+ |
| | Contrato ligado           Preço            Quantidade ligada        [..] | |
| | Produtor A [Compra]       R$ 60,00 / sc    500,00 sc                [..] | |
| +--------------------------------------------------------------------------+ |
| [ Ligar a contrato de compra ]                                               |
| A ligação é só de planejamento: não muda estoque, compras, vendas nem contas.|
| Quando há corretor, a margem depois da comissão aparece ao lado.             |
|                                                                              |
| Ver o histórico deste contrato                                               |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the tables may use the full width. The order of the sections follows the work: for a sale contract a fixar, "Fixações" comes before "Entregas"; for the others "Entregas" comes first. A purchase contract a fixar has "Fixações" in place of "Entregas" (its fixations are its purchases, with the columns "Lousa usada" and "Adicional"). A contract with a fixed price has "Entregas" only.

The numbers in the wireframe follow the feature's examples (AC-9, AC-12): the sale contract is for 10.000 sacas; 1.000 sacas were fixed at R$ 130,00; 600 sacas were delivered and priced; a link of 500 sacas covers it.

Phone (360 px): the pairs stack; the title area is two lines (the kind and the partner, then the badges); the primary button goes under it, full width, with "Editar" and the menu side by side below it; each table becomes blocks, one per row.

**Vias assinadas (#68 slice 6):** the mark "Assinado" / "Sem via assinada" in the header and the section "Vias assinadas" (after "O contrato") are specified in `contract-signed-copies.md`.

**Imprimir contrato (#87 v6 slice 1, #67):** the button in the header and the dialog "Qual modelo?" are specified in `contract-print.md`. On a phone the second button row reads "Editar", "Imprimir contrato" and the menu side by side.

**Troca por insumos (barter, #60 slice 1):** the section "Troca por insumos" (after "O contrato") and the payment line's prefix is specified in `contract-barter.md`.

## Components

`PageHeader` with `Breadcrumb`, `Badge` (6.9), `Alert`, `LabeledValue` (`dl`), `Progress`, `Table`, `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `Dialog` (fixation, link, "Qual modelo?"), `ConfirmDialog` (`simple`: encerrar, remover a fixação, remover a ligação, remover o contrato), `Empty`, `Skeleton`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Contratos / {parceiro}"; below 640 px a single link "Contratos" |
| Title | the full name of "How a contract is named": "Contrato de venda 004/2026 · {parceiro}" or "Contrato de compra 004/2026 · {parceiro}"; without a number, "Contrato de venda · {parceiro}" |
| Badges | the kind and the situation (6.9) |
| Description | "{produto} · {safra} · {quantidade} sc" |
| Primary button (one at most) | a sale contract a fixar, open: "Registrar fixação" (owner or `fixation:create`) · a purchase contract, open: "Registrar compra" (a contract a fixar: "Registrar fixação"; owner or `purchase:create`), which goes to `/comercial/compras/nova?contrato={id}` · any other open contract: "Ligar a contrato de {venda\|compra}" (owner or `contract_link:create`) |
| Button "Editar" | `outline`; owner or `contract:update`; goes to `/comercial/contratos/{id}/editar` |
| Button "Imprimir contrato" | `outline`, `Printer`, **after "Editar"**; owner or (`contract:read` and `printable_form:issue`), and only when the company has a published, not archived document template for this contract's kind; one template goes to its issue with this contract chosen, several ask "Qual modelo?"; **also on a closed contract**. Specified in `contract-print.md` (#87 v6, AC-65) |
| Menu "Mais ações" | "Ligar a contrato de …" (when it is not already the primary); "Encerrar contrato" (owner or `contract:update`; open); "Ver as compras (vendas) deste contrato" (goes to `/comercial/compras?contrato={id}&periodo=todos`, or vendas; with `purchase:read` or `sale:read`); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Remover" (owner or `contract:delete`, `text-destructive`; never disabled) |

On a closed contract there is no primary button, no "Editar", no "Registrar", no "Ligar", and no "Encerrar". It keeps "Imprimir contrato" (a closed contract can be printed, M-13 of #87 v6) and the broker's payment date ("Definir a data de pagamento" in the section "Corretor e comissão", Q120, decided), because a broker may be paid after the contract is closed. It keeps a second one, the contract's number (`contract-number-dialog.md`), which is changed at any time, also on a closed contract.

The menu also has, when the contract has a broker, "Ver as comissões deste contrato" (owner or `commission:read`), which goes to `/financeiro/comissoes?contrato={id}&periodo=todos`.

## Notices

Above "O contrato", only the ones that apply (each an `Alert`, `role="status"`):

| Notice | Shown when | Text |
|---|---|---|
| Closed | the contract is closed | `info`: "Este contrato foi encerrado em {data}. Ele não recebe mais entregas, fixações nem ligações. O que foi feito continua aqui." |
| Fixed date passed | the payment is "A prazo" with a fixed date that is before today, and the contract is open | `info`: "A data de vencimento do contrato ({data}) já passou. As próximas contas vencem no dia de cada {compra\|venda\|fixação}." (the default of Q40) |
| More than the contract | `delivered` or `fixed` is above `quantity` | `warning`: "As entregas passam do que o contrato prevê em {x} sc." (Q45). A sale contract adds the badge **Acima do contrato** in the header (#121 AC-11: an allocation confirmed above the quantity) |

## Content

### Adiantamentos

`contract-advances.md`, sections 1 to 8. With any advance, live or reversed, it is the first section, right after the notices; with none, it comes after "Andamento".

### O contrato

| Label | Content | API field |
|---|---|---|
| Número | the number in `tabular-nums`, then the `link` `Button` "Mudar o número" (owner or `contract:update`; **also on a closed contract**); a contract without one reads "sem número" in `text-muted-foreground` with the button "Dar um número" and the line "Digite o número que ele tem no papel." Both open `contract-number-dialog.md` | `number` |
| Produtor or Comprador | the partner's name as a link to `/parceiros/{partner_id}` (with `partner:read`); "Parceiro removido" when `partner_name` is `null` | `partner_id`, `partner_name` |
| Produto | the name, as a link to `/estoque/produtos/{product_id}` (with `product:read`) | `product_id`, `product_name` |
| Safra | the name, as a link to `/estoque/safras/{harvest_id}` (with `harvest:read`) | `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos beside it in parentheses | `quantity` |
| Preço | "R$ 65,00 / sc"; or the badge "A fixar" and, for a purchase contract, "Última lousa lançada mais R$ 1,00 / sc" | `pricing`, `price_per_sack`, `premium` |
| Pagamento | the sentence of `contract-form.md`, "How the payment is told" | `payment_modality`, `payment_term_days`, `payment_due_on` |
| Entrega | "{de} a {até}" and, when the period is over and the contract is open, "O prazo de entrega passou." | `delivery_from`, `delivery_until` |
| Cobrança da diferença | only on a contract closed with a charge (#148): the amount and the link "Ver a conta a receber" | `shortfall.amount`, `shortfall.title_id` |
| Observações | the text; "—" when none | `notes` |

### Padrão de classificação (a sale contract)

Shown only on a sale contract, right after "O contrato", because it is part of what was agreed. A `QualityItemsList` (6.21): one line per item in the order saved, in the form of 6.21 ("Umidade: até 14,00 %", "Insetos vivos: não permitido", "Tipo de produto: Declarado Intacta"). With no items: "Este contrato não tem padrão de classificação." and, for an open contract and a member with `contract:update`, the link "Definir os itens" (goes to `/comercial/contratos/{id}/editar`). With items and the same rights, the link "Mudar os itens" goes to the same place. A purchase contract has no such section (AC-7). The items follow `contract:read`: no other permission is needed to read them.

| Label | Content | API field |
|---|---|---|
| Itens | the list above | `quality_items[]` (`position`, `name`, `limit: { kind, value, unit, allowed, text }`) |

### Andamento

Each line is a label, "{x} de {quantidade} sc", and a `Progress` bar (decoration; the numbers carry the meaning).

| Line | Shown when | API field |
|---|---|---|
| Entregue | always | `delivered` |
| Falta entregar | always: `quantity − delivered` (0 when above) | derived |
| Fixado | a contract a fixar: for a sale contract, the sum of its fixations; for a purchase contract the line reads "Fixado e entregue" and is the same number as "Entregue", because each purchase is priced when it is registered | `fixed` |
| Entregue sem preço | a sale contract a fixar: the part delivered that no fixation priced yet (`null` for any other contract, and then the line is not drawn) | `unpriced_delivered` |
| Coberto (sale) or Com destino (purchase) | always | `covered` |
| Descoberto (sale) or Sem destino (purchase) | always | `uncovered` |

### A contract without a quantity

`quantity`, `missing`, and `uncovered` may come `null` (#149; nothing creates such a contract yet). No screen turns that into 0 or into a warning:

- "Quantidade", "Falta entregar", and "Descoberto" (or "Sem destino") show "—"; the header, the selects, and the phone rows show "—" in the place of the quantity.
- "Entregue", "Fixado", and "Coberto" show only their own number ("300,00 sc", without "de …") and no `Progress` bar; the list's "Cobertura" shows "—".
- The notice "As entregas passam do que o contrato prevê" and the purchase form's "Esta compra passa do que falta no contrato" are not drawn.
- The fixação and link dialogs say "Falta fixar —." and "Livre neste contrato: —."; the API refuses both.

### Corretor e comissão

Shown only when the contract has a broker (`brokerage` is not `null`), after "Andamento". A `dl`:

| Label | Content | API field |
|---|---|---|
| Corretor | the broker's name as a link to `/parceiros/{broker_id}` (with `partner:read`); "Parceiro removido" when `broker_name` is `null` | `brokerage.broker_id`, `brokerage.broker_name` |
| Comissão | the commission in words: "R$ 0,10 por saca de cada {entrega}" (`per_sack`), "0,50% do valor de cada {entrega}" (`percentage`), "R$ 500,00 por este contrato" (`fixed`); `{entrega}` is "compra" or "venda" | `brokerage.rate` (`kind`, `value`) |
| Pagamento ao corretor | the date ("30/06/2026") or the badge **Sem data** (`warning`, `CalendarX2`) with the line "As comissões ficam a pagar, sem data, até você definir a data." and the button "Definir a data de pagamento" (`outline` `sm`; owner or `contract:update`; also on a closed contract, Q120, decided) | `brokerage.due_on` |
| Comissões ganhas | `Money`: what the deliveries have earned so far; "R$ 0,00" while none. **Only with `commission:read`**, see below | `brokerage.commissions_total` |
| Conta a pagar | with a date and something earned: the description as a link to `/financeiro/contas-a-pagar/{title_id}` (with `title:read`), "{valor}" and the situation badge of 6.9; "Ainda não há: ela nasce quando houver uma comissão ganha." with a date and nothing earned; "Ainda não há: ela nasce quando você definir a data." without a date. **Only with `commission:read`**, see below | `brokerage.title_id`, `brokerage.title_amount`, `brokerage.title_status` |

**The broker's terms and the broker's debts are read with different permissions** (Q121, decided). The broker, his rate, his date, `commission_per_sack`, and the margin after the commission are the contract's terms and come with `contract:read`. The commissions' total and the conta's fields (`commissions_total`, `title_id`, `title_status`, `title_amount`, `title_has_settlements`) are what the company owes him, and they are `null` for a caller without `commission:read` (the owner has it). So **a `null` here never means "none"**: a member who may read commissions sees "R$ 0,00" and "Ainda não há…" as above, and a member who may not has the two rows "Comissões ganhas" and "Conta a pagar" **replaced by one row**, "Comissões e conta a pagar", with the line "Você não tem permissão para ver as comissões do corretor." in `text-muted-foreground`. The member's own permission tells the two cases apart, and no figure, no "R$ 0,00", and no "Ainda não há conta" is drawn for the second. The rows "Corretor", "Comissão", and "Pagamento ao corretor" show as always, and so does the margin after the commission in "Ligações".

Under the `dl`: the link "Ver as comissões deste contrato" (owner or `commission:read`; absent without it) and, when a payment was made (`brokerage.title_has_settlements`), the line "A conta do corretor já tem pagamento. Se o valor ou a data mudarem, a mudança vale só para as cargas com data a partir de hoje." A member without `commission:read` cannot know it, so, **if the member may change the broker** (`contract:update`), the line is replaced by the neutral one "Você não vê os pagamentos do corretor. Se a conta dele já tem pagamento, mudar o corretor, o valor ou a data vale só para as cargas com data a partir de hoje." With a **fixed** amount, which is one bill, the two lines are "A comissão deste corretor já tem pagamento. Mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago. A data não muda." and "Você não vê os pagamentos do corretor. Se a comissão dele já tem pagamento, mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago, e a data não muda." Brokers and terms that ended stay in the list of commissions (`commissions.md`), not here: this section shows the **current** brokerage.

The button "Definir a data de pagamento" opens `broker-due-date-dialog.md`. When the brokerage already has a date and no payment, the section shows a `link` button "Mudar a data" that opens the same dialog; after a payment the date changes only in the form (`contract-form.md`). A member without `commission:read` does not get `title_has_settlements`, so the button "Mudar a data" is shown to them whenever there is a date, and the dialog says what happens if a payment was made.

### Fixações (sale contract a fixar)

One row per fixation, oldest first. Registered with `fixation-dialog.md`.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Data | `fixed_on` | left | `fixed_on` |
| Quantidade | `Quantity` in sacas | right, `tabular-nums` | `quantity` |
| Preço | `Money` with `per="sc"`: the buyer's, typed | right | `price_per_sack` |
| Usada | how much of the fixation sales took: "600,00 de 1.000,00 sc" (the API also gives `free_quantity`, the part no sale took yet) | right | `used_quantity`, `quantity` |
| Conta a receber | the receivable's value as a link to `/financeiro/contas-a-receber/{receivable_id}` (with `title:read`), and its situation badge; "—" when the fixation has none yet | right | `receivable_id`, `receivable_amount`, `receivable_status` (`open`, `partial`, `settled`) |
| (Ações) | "Remover" (`ghost`, `sm`; owner or `fixation:delete`): always enabled | right | — |

**Remover a fixação (`simple`):** title "Remover a fixação de {quantidade} sc a {preço}?"; text "Ela sai do contrato, e a conta a receber dela também. Esta ação não pode ser desfeita.", or, when `used_quantity` is above zero, "As cargas que ela precificou voltam a aguardar preço, e o que a conta a receber dela tem em aberto é estornado. Com algum valor já recebido, estorne a baixa antes. Se a comissão percentual do corretor já foi paga, o pagamento continua registrado e o sistema não desconta sozinho: se a carga ganhar preço de novo, a comissão pode ser lançada inteira. Acerte a diferença com o corretor. Esta ação não pode ser desfeita." (a commission per saca or of a fixed amount doesn't move; the page doesn't know whether a percentage one of those loads was paid, also to an earlier broker, so the sentence is always there; "pode" because the commission of a broker who left with a choice doesn't move; while `BROKER_DEBIT_ACTIVE` is off no screen shows the suggested return and the next price is owed whole, so this sentence changes when it is turned on); the reason "Motivo da remoção" is required; buttons "Cancelar" and "Remover". Success: toast "Fixação removida." A refusal (`title_has_settlements`, `title_has_offset_history`, `sale_invoiced`) shows its message in an `Alert` inside the dialog; `sale_invoiced` (loads it priced have an NF-e, FIS-P6) brings one link "Ver a nota {número}" per note, for who has `invoice:read`.

### Fixações (purchase contract a fixar) and Entregas (the others)

The rows are the contract's purchases (or sales), the latest 10, newest first, with the link "Ver todas as compras deste contrato" (or "vendas") to the list filtered by `contrato` and `periodo=todos`. The section's heading says which: "Entregas (compras)" for a purchase contract with a fixed price, "Entregas (vendas)" for a sale contract, and "Fixações" for a purchase contract a fixar (the table's hidden caption is "Entregas do contrato" or "Fixações do contrato").

On a contract with a live advance, each row is a block, at every width, with the figures of its bill and "Abater adiantamento": `contract-advances.md`, section 6.

Purchase contract a fixar, "Fixações":

| Column | Content | Alignment | API field |
|---|---|---|---|
| Data | `purchased_on`, as a link to `/comercial/compras/{id}` | left | `purchased_on` |
| Quantidade | `Quantity` in sacas | right | `quantity` |
| Lousa usada | "R$ 120,00 · 10/03/2026 08:00" | right | `items[0].board_price` and `items[0].board_price_effective_at` (the entry the item used and its moment; `null` while the purchase has no price) |
| Adicional | `Money` with `per="sc"` | right | `spot_price.premium` (a purchase of a contract a fixar carries the contract's premium in `contract_premium` instead) |
| Preço | `Money` with `per="sc"` | right | `items[0].price_per_sack` |
| Valor | `Money` | right | `value` |
| Situação | the badge of 6.9 (a purchase: Sem preço, Precificada, Cancelada, Desfeita; a sale: Pendente, Precificada, Cancelada, Desfeita) | left | `status` (`pending`, `priced`, `canceled`, `reverted`) |

**A sale contract's "Entregas (vendas)" read the allocations (#121, `sale-split.md`).** Each row is a sale with an active allocation to this contract, and its "Quantidade" and "Valor" are **this contract's part**, never the whole ticket: `Quantity` of the allocation in sacas with the kilos under it, and, when the ticket is split, under that the muted line "de {kg} kg do ticket {código}" (a link to the sale) so the clerk sees the truck. Ticket 732 shows on 007/2026 as "320,33 sc (19.219,8 kg) · de 76.500,0 kg do ticket 732" and on 008/2026 as "954,67 sc (57.280,2 kg)". "Preço" is this contract's price (or the fixations' for a contract a fixar), "Valor" the allocation's `value`. A row whose allocation passed the contract carries **Acima do contrato** (`warning`, `TriangleAlert`) beside the situation. The quantity and value come from the sale's `allocations[]` entry whose `contract_id` is this contract (the `GET /sales?contract_id=` answer carries the allocations).

**Dividir ticket** (`outline`, `Split`; owner or `sale:update` and `sale:read`; open sale contracts only) sits where purchases have "Registrar compra": it opens the dialog of `sale-split.md` ("Dividir ticket from a contract"), which picks an existing sale of this contract's product and harvest, of one of its buyers, and opens the editor with this contract's line. It never creates a sale (AC-28).

A purchase or sale with a fixed price: "Entregas", the same without "Lousa usada" and "Adicional"; a purchase with two prices (`over_contract`) shows a line for each part in "Preço" ("300,00 sc a R$ 110,00 (preço do contrato)", "100,00 sc a R$ 120,00 (acima do contrato)"), never their average; a sale shows "Preço" and "Valor" as "—" while Pendente (`value` and the item's `price_per_sack` are `null`). A sale's columns come from `sold_on`, `quantity`, `price_per_sack` (or its items' prices when a fixation priced it), `value`, `status`, and `unpriced_quantity`. When fixations at **different** prices priced one sale, "Preço" shows "—" (a single figure would be wrong; the sale's own page lists each price and the list of sales says "Vários preços"), and "Valor" still shows the total of the priced part. When every priced item has the same price, that price shows. A canceled one stays in the list with its badge (it does not count in "Entregue").

The button "Registrar compra" (or "Registrar fixação") above the table goes to `/comercial/compras/nova?contrato={id}`. Sales are never created here: they follow the stock; the only sale button is "Dividir ticket" (above).

### Ligações

The summary (a `dl`) and the table, from the contract's computed figures and its links:

| Line | Content | API field |
|---|---|---|
| Margem bruta por saca | `Money` with `per="sc"`, with the marks of 6.9: **Parcial** (`margin_partial` is true) or **Preço a fixar** (there are links and `margin_per_sack` is `null`); below it, always: "Diferença entre o preço de venda e o preço médio de compra. Não desconta frete, secagem, impostos, comissões nem o custo do prazo de pagamento." | `margin_per_sack`, `margin_partial` |
| Margem bruta total | `Money`; **Valor muito grande** (7.12) when `margin_total` is `null` and `margin_per_sack` has a value (the API leaves the total out when it does not fit in 64 bits, with absurd quantities), with the tooltip "O total passa do que o sistema consegue calcular. A margem por saca está certa." | `margin_total` |
| Preço médio do outro lado | `Money` with `per="sc"`: "dos contratos ligados, pesado pela quantidade de cada ligação" | `average_linked_price` |
| Comissão por saca | `Money` with `per="sc"`; shown only when this contract has a broker, with the line "A comissão do corretor deste contrato, por saca." | `commission_per_sack` |
| Margem por saca após a comissão | `Money` with `per="sc"`, with the same marks (Parcial, Preço a fixar) as the margin | `margin_after_commission_per_sack` |
| Margem total após a comissão | `Money`, with the same rules as "Margem bruta total" (7.12 for a value too large) | `margin_after_commission_total` |

The three lines of the commission are drawn **when any commission is part of the margin**: this contract has a broker (`commission_per_sack` is not `null`) or the linked contract on the other side has one, which shows as `margin_after_commission_per_sack` being different from `margin_per_sack`. Without any broker the margin after the commission is the margin itself, so the lines are left out and nothing is repeated. The margin stays **gross** and keeps its place and its marks; the margin after the commission is shown **beside** it, never instead (AC-12): "R$ 5,00 por saca · R$ 2.500,00 no total" and, under it, "Depois da comissão: R$ 4,90 por saca · R$ 2.450,00 no total".

When a mark shows, a line explains it: **Parcial**: "A margem usa só a parte que já tem preço." (for a sale contract a fixar the page adds "Faltam {unpriced_delivered} sc entregues sem preço." from `unpriced_delivered`); **Preço a fixar**: "Ainda não há preço de um dos lados, então não há margem para mostrar." Nothing is invented: the numbers are the API's.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Contrato ligado | the other contract's number and partner as a link to it ("004/2026 · Produtor A"; without a number, the partner's name alone), with the kind badge and, in `text-muted-foreground`, "{produto} · {safra}" (the same product and harvest as this contract: the link carries them once) | left | the other side's `purchase_contract` (on a sale contract's page) or `sale_contract` (on a purchase contract's): `id`, `partner_id`, `partner_name`; and the link's `product_name`, `harvest_name`. The kind is the opposite of this contract's |
| Preço | the linked contract's price ("R$ 60,00 / sc", or "A fixar" with the average so far: `effective_price`, "R$ 60,00 / sc até agora") | right | the other side's `pricing`, `price_per_sack`, `effective_price` |
| Quantidade ligada | `Quantity` in sacas | right | `quantity` of the link |
| (Ações) | menu "Ações da ligação com {parceiro}": "Alterar a quantidade" (owner or `contract_link:update`; opens `contract-link-dialog.md` in edit mode; its accessible name is "Alterar a quantidade da ligação com {parceiro}", which starts with the visible words), "Remover a ligação" (owner or `contract_link:delete`, `text-destructive`) | right | — |

**Remover a ligação (`simple`):** title "Remover a ligação com {parceiro}?"; text "Os dois contratos deixam de contar essa quantidade como coberta. Estoque, compras, vendas e contas não mudam. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Ligação removida." On a closed contract the links stay as history and the table has no actions.

Under the table: "A ligação é só de planejamento: não muda estoque, compras, vendas nem contas." and "Quando há corretor, a margem depois da comissão aparece ao lado."

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the contract with its figures, then its fixations, links, and latest deliveries | `GET /contracts/{id}`, `GET /fixations?contract_id={id}`, `GET /contract-links?sale_contract_id={id}` or `?purchase_contract_id={id}`, `GET /purchases?contract_id={id}&per_page=10` or `GET /sales?contract_id={id}&per_page=10` (the delivery lists take `contract_id`; Q36 answered) |
| Registrar fixação (sale) | opens the dialog | see `fixation-dialog.md` |
| Registrar compra, Registrar fixação (purchase) | goes to the purchase form with the contract chosen | none |
| Ligar a contrato, Alterar a quantidade | opens the dialog | see `contract-link-dialog.md` |
| Remover a ligação | the confirmation above | `DELETE /contract-links/{id}` (finance, contract link remove) |
| Remover a fixação | the confirmation above | `DELETE /fixations/{id}` (finance, fixation remove) |
| Registrar adiantamento, Estornar (an advance) | opens the dialog | see `contract-advances.md` |
| Encerrar contrato | `simple` `ConfirmDialog` as in `contracts.md`, with "Cobrar a diferença" on a purchase contract closed short (pending "Encerrando…"); success: toast "Contrato encerrado." or "Contrato encerrado. Cobrança de {valor} criada." ("Contrato encerrado. Já há uma cobrança de {valor}." when another person charged it first) and the page reloads as closed | `POST /contracts/{id}/close` |
| Remover | the windows of `contract-by-mistake.md`; success: toast "Contrato removido." and back to the list. When the contract has a broker, the text adds "O corretor, as comissões e a conta a pagar dele também saem e não voltam." If the API refuses with `title_has_settlements` (the broker's conta already has a baixa, AC-13), its message shows in an `Alert` inside the dialog, with the line "A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato." and the link "Ver a conta a pagar" | `DELETE /contracts/{id}` |
| Definir ou mudar a data de pagamento ao corretor | opens the dialog | see `broker-due-date-dialog.md` |
| Ver as comissões deste contrato | navigates | none |
| Imprimir contrato | one template: goes to `/formularios/modelos/{template_id}/emitir?contrato={id}`; several: opens "Qual modelo?" (`contract-print.md`) | `GET /printable-forms/templates?...` to know whether and which |
| Editar; Ver histórico; the links to the deliveries | navigate | none |

After any of them the contract and its sub-lists are fetched again, so the figures are the API's.

## What the response carries

As built (flat names; Q34 and Q42 answered):

| Part | Fields |
|---|---|
| Contract | as in `contracts.md`, with `number` (`null` for a contract registered before numbers existed), `notes`, and the figures |
| Brokerage (the current one, or `null`) | `brokerage`: `id`, `broker_id`, `broker_name`, `rate` (`kind`: `per_sack`, `percentage`, `fixed`; `value`: cents, or a decimal string for `percentage`), `due_on`, the commissions' total (`commissions_total`), and the conta (`title_id`, `title_status`, `title_amount`, `title_has_settlements`); plus `commission_per_sack`, `margin_after_commission_per_sack`, and `margin_after_commission_total`. The module documents these as the contract's brokerage fields; the exact names are confirmed when it is built. **`commissions_total` and the four `title_*` fields are `null` for a caller without `commission:read`** (the broker, the rate, the date, `commission_per_sack`, and the margin after the commission stay with `contract:read`; Q121, decided) |
| Standard | `quality_items`: `position`, `name`, `limit: { kind, value, unit, allowed, text }`, in order; an empty list for none |
| Fixation | `id`, `contract_id`, `fixed_on`, `quantity`, `price_per_sack`, `used_quantity`, `free_quantity`, `receivable_id`, `receivable_amount`, `receivable_status` (the last three `null` without a receivable), `created_at` |
| Link | `id`, `sale_contract_id`, `purchase_contract_id`, `quantity`, `product_name`, `harvest_name`, and the two contracts as `sale_contract` and `purchase_contract`: `id`, `number` (`null` without one), `partner_name`, `quantity`, `pricing`, `price_per_sack`, `effective_price`, `covered`, `uncovered`, `status` |
| Purchase (latest) | `id`, `purchased_on`, `quantity`, `status`, `value`, `items[0]` (`price_per_sack`, `board_price`, `board_price_effective_at`, `value`), `spot_price` (`board_price`, `board_price_effective_at`, `premium`) |
| Sale (latest) | `id`, `sold_on`, `quantity`, `status`, `price_per_sack`, `value`, `unpriced_quantity`, `items` |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then skeleton pairs and a skeleton for each table |
| Loaded | as in the layout |
| Empty "Fixações" | `Empty` inside the section: "Nenhuma fixação ainda." with, for a sale contract a fixar and `fixation:create`, the button "Registrar fixação" |
| Empty "Entregas" | "Nenhuma entrega ainda." with the sentence "As {compras\|vendas} deste contrato aparecem aqui." |
| Empty "Ligações" | "Nenhuma ligação." with "Ligue este contrato a um contrato de {compra\|venda} da mesma safra para ver a cobertura e a margem." and the button "Ligar a contrato de …" (only with `contract_link:create`, open contract) |
| A list without permission | the section is replaced by "Você não tem permissão para ver as {fixações\|entregas\|ligações}." |
| The broker's conta without `title:read` | the conta is plain text (a member who holds `commission:read` still has the figures); the rest of "Corretor e comissão" shows |
| Without `commission:read` (the commissions' total and the conta's fields are `null`, Q121) | "Comissões e conta a pagar": "Você não tem permissão para ver as comissões do corretor."; no link "Ver as comissões deste contrato"; the broker, the rate, the date, and the margin after the commission show as always |
| A contract with no broker, or a purchase contract | "Corretor e comissão" is not drawn (and "Padrão de classificação" is not drawn for a purchase contract) |
| Removed | who removed it, when and why, the terms and the signed copies, and "Trazer de volta" (`contract-by-mistake.md`) |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para contratos" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open | plain text instead of the link |
| Success | the toasts of the actions and the new state of the page |

## Responsive

360 px as above. The tables become blocks: a fixation is a block with the date as its heading, then "Quantidade", "Preço", "Usada", and "Conta a receber" as pairs and "Remover" at 44 px; a link is a block with the partner's name as a link, the price and the quantity as pairs, and its menu button. Dialogs are full width at the bottom, with rounded top corners and stacked footers.

## Accessibility

- `h1` is the title ("Contrato de venda 004/2026 · Empresa B", `<title>` "Contrato de venda 004/2026 · Empresa B · {APP_NAME}"); the sections are `h2`; the pairs are `dl`; the tables are real, with hidden `caption`s ("Fixações do contrato", "Entregas do contrato", "Ligações do contrato").
- Each `Progress` bar is `aria-hidden`, and its numbers are text. The marks Parcial and Preço a fixar are words with icons.
- Every row button names its object ("Remover a fixação de 10/03/2026", "Alterar a quantidade da ligação com Produtor A").
- "Corretor e comissão" and "Padrão de classificação" are `h2` sections with `dl` and `ul`; **Sem data** is a word with the `CalendarX2` icon; "Definir a data de pagamento" is named "Definir a data de pagamento ao corretor {nome}". The margin after the commission is plain text beside the margin, with its label.
- Focus after "Encerrar" goes to the page heading; after removing a fixation or a link, to the heading of its section.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-4, AC-5 (a fixation of a purchase contract is a purchase at the lousa of its moment plus the adicional; a later lousa does not change it) | "Fixações" of a purchase contract a fixar shows the entry used and its price on each purchase; the button leads to `purchase-form.md` |
| AC-9 (a sale fixation prices the delivered sales and makes one receivable; a later delivery raises it) | "Fixações" of a sale contract: the column "Conta a receber" and "Usada" |
| AC-10 (a purchase contract has no fixation: a fixation is a purchase) | no "Registrar fixação" dialog on a purchase contract; its button opens the purchase form |
| AC-12 (covered, uncovered, margin per saca and in total) | "Andamento" and "Ligações" |
| AC-15 (a partly fixed contract shows a partial margin; with nothing fixed, no margin) | the marks Parcial and Preço a fixar and their lines |
| AC-16 (links change no stock, no purchase or sale, no conta) | the sentence under "Ligações" and the confirmation of removing a link |
| AC-11 (due dates) | the sentence in "Pagamento" |

From `docs/product/features/contract-broker.md`:

| AC | Where |
|---|---|
| AC-1 (the contract shows its brokerage) | "Corretor e comissão" |
| AC-2 (the commissions of two sales raise the payable to R$ 95,75) | "Comissões ganhas" and "Conta a pagar"; the rows are in `commissions.md` |
| AC-4 (no date: "a pagar, sem data"; setting the date generates one payable) | "Pagamento ao corretor" and the dialog `broker-due-date-dialog.md` |
| AC-12 (the margin of R$ 5,00 per saca and R$ 2.500,00, and beside it the commission of R$ 0,10 per saca and the margin after it, R$ 4,90 and R$ 2.450,00) | the three lines of the commission in "Ligações" |
| AC-13 (removing a contract whose broker's conta has a baixa is `title_has_settlements`) | the `Alert` of "Remover" |

From `docs/product/features/sale-contract-quality-standard.md`:

| AC | Where |
|---|---|
| AC-3 (the contract keeps its own limits when the standard changes) | "Padrão de classificação" shows the contract's items, never the company's |
| AC-7 (a purchase contract has none) | the section is absent for it |

From `docs/product/features/contract-number.md`:

| AC | Where |
|---|---|
| AC-8 (a closed contract's number changes, with the same rules) | "Mudar o número", also on a closed contract |
| AC-9 (the contracts in production show "sem número" until someone types the real one) | the row "Número" and "Dar um número" |
| AC-10 (a contract, a link, a purchase, and a sale carry the number) | the title, the row "Número", the table of links, and "How a contract is named" |

Stories: "As an owner, I want to link purchase contracts to sale contracts, so that I see how much of each sale is covered, what is still uncovered, and the margin per saca and in total."

## Open points

- Answered by the API as built: the figures `effective_price` and `unpriced_delivered` (Q42) and the filter `contract_id` on the delivery lists (Q36) exist. Still open in `design-system.md`, 14.2: reopening a contract (Q44). The API refuses a fixation above the contract (`fixation_exceeds_contract`); a purchase above it is saved after a confirmation (Q45; `purchase-form.md`), so the warning "As entregas passam do que o contrato prevê" stays.
- A sale fixation removal that the API refuses (money received) is shown as above; `contract_in_use` on removing the contract is in `contract-by-mistake.md`.
## On a farm

Decided by the user, 2026-10-26 (AC-4). For a farm the page works for a **sale contract** only.

- A **purchase contract** opened by address (`/comercial/contratos/{id}` whose response has `kind: purchase`) shows `NotAvailableState` (6.7), as does `/comercial/compras?contrato=` (the grain purchases' pages are a grain merchant's).
- The section "Ligações", its button "Ligar a contrato de compra", the menu item with the same name, the margin and coverage lines ("Coberto", "Descoberto", "Margem bruta") are not drawn: a link needs a purchase contract.
- "Fixações", "Entregas" (the sales allocated to the contract), the broker, the quality standard, and the commission stay as for any sale contract.
