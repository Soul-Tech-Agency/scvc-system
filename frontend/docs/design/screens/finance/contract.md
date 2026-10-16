# Um contrato

**Route:** `/comercial/contratos/{id}` · **Layout:** App · **Users:** the grain buyer and the office clerk (registers fixations and deliveries, links contracts), the owner or manager (how much is delivered, covered, and what the margin is) · **Permission to open:** owner or `contract:read`; the actions need `fixation:create`, `fixation:delete`, `purchase:create`, `contract_link:create`, `contract_link:update`, `contract_link:delete`, `contract:update`, `contract:delete`; the lists inside need `fixation:read`, `contract_link:read`, `purchase:read`, `sale:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/contracts.md` (Contract, Fixation, ContractLink, Contract, Fixation, and ContractLink usecases), `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Purchase and Sale usecases), `docs/product/features/contract-payment-modalities.md`, `backend/crates/finance/docs/stock-and-pricing.md` (Registering a purchase, Pricing, Titles, Examples). Contract: `src/infra/http/contract.rs`, `fixation.rs`, `contract_link.rs`, `purchase.rs`, and `sale.rs` (operation ids `finance_contract_*`, `finance_fixation_*`, `finance_contract_link_*`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (contracts), 7.1, 7.2, 7.12, 8, 9.

## Purpose

The contract's own page: what was agreed, how far it went, and the three things that happen under it.

- **Entregas:** the purchases (or the sales) priced by this contract. A purchase is registered here by the buyer; a sale follows the stock and is only allocated to the contract.
- **Fixações:** the moments a price was closed. In a purchase contract a fixação is a purchase at the lousa of that moment plus the adicional, so the page sends the person to the purchase form. In a sale contract a fixação is typed here, with the buyer's price (`fixation-dialog.md`).
- **Ligações:** which purchase contracts cover this sale contract (or the other way around), for how much, and the margin that gives (`contract-link-dialog.md`).

The page also closes the contract, and removes it while nothing happened to it. Nothing here moves stock or money by itself: the movements are the deliveries', and a link never touches stock, purchases, sales, or contas (AC-16).

```mermaid
stateDiagram-v2
    direction LR
    state "Aberto" as Open
    state "Encerrado" as Closed
    [*] --> Open: Cadastrar contrato
    Open --> Open: entregas, fixações, ligações
    Open --> Closed: Encerrar contrato
    Open --> [*]: Remover (sem entregas nem fixações)
    Closed --> Closed: só leitura
```

## Layout

Desktop, a sale contract a fixar, open, with one link:

```
+------------------------------------------------------------------------------+
| Contratos / Empresa B                                                        |
|                                                                              |
| Contrato de venda · Empresa B  [Venda] [Aberto]                              |
|                      [ Registrar fixação ] [ Editar ] [Mais ações v]         |
| Soja · Soja 2025/26 · 10.000,00 sc                                           |
|                                                                              |
| O contrato                                                                   |
|   Comprador      Empresa B                                                   |
|   Produto        Soja                                                        |
|   Safra          Soja 2025/26                                                |
|   Quantidade     10.000,00 sc  (600.000 kg)                                  |
|   Preço          [A fixar]                                                   |
|   Pagamento      Cada fixação gera uma cobrança que vence 10 dias depois dela. |
|   Entrega        01/03/2026 a 30/04/2026                                     |
|   Observações    —                                                           |
|                                                                              |
| Andamento                                                                    |
|   Entregue            2.000,00 de 10.000,00 sc   [barra]                     |
|   Fixado              1.000,00 de 10.000,00 sc   [barra]                     |
|   Entregue sem preço  1.000,00 sc                                            |
|   Coberto             500,00 de 10.000,00 sc     [barra]                     |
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
|   Margem  R$ 5,00 por saca · R$ 2.500,00 no total  [Parcial]                |
|   Preço médio do outro lado  R$ 60,00 / sc                                   |
| +--------------------------------------------------------------------------+ |
| | Contrato ligado           Preço            Quantidade ligada        [..] | |
| | Produtor A [Compra]       R$ 60,00 / sc    500,00 sc                [..] | |
| +--------------------------------------------------------------------------+ |
| [ Ligar a contrato de compra ]                                               |
| A ligação é só de planejamento: não muda estoque, compras, vendas nem contas.|
| A margem é bruta: sem frete, secagem, impostos nem o custo do prazo.         |
|                                                                              |
| Ver o histórico deste contrato                                               |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the tables may use the full width. The order of the sections follows the work: for a sale contract a fixar, "Fixações" comes before "Entregas"; for the others "Entregas" comes first. A purchase contract a fixar has "Fixações" in place of "Entregas" (its fixations are its purchases, with the columns "Lousa usada" and "Adicional"). A contract with a fixed price has "Entregas" only.

The numbers in the wireframe follow the feature's examples (AC-9, AC-12): the sale contract is for 10.000 sacas; 1.000 sacas were fixed at R$ 130,00; 600 sacas were delivered and priced; a link of 500 sacas covers it.

Phone (360 px): the pairs stack; the title area is two lines (the kind and the partner, then the badges); the primary button goes under it, full width, with "Editar" and the menu side by side below it; each table becomes blocks, one per row.

## Components

`PageHeader` with `Breadcrumb`, `Badge` (6.9), `Alert`, `LabeledValue` (`dl`), `Progress`, `Table`, `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `Dialog` (fixation, link), `ConfirmDialog` (`simple`: encerrar, remover a fixação, remover a ligação, remover o contrato), `Empty`, `Skeleton`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Contratos / {parceiro}"; below 640 px a single link "Contratos" |
| Title | "Contrato de venda · {parceiro}" or "Contrato de compra · {parceiro}" |
| Badges | the kind and the situation (6.9) |
| Description | "{produto} · {safra} · {quantidade} sc" |
| Primary button (one at most) | a sale contract a fixar, open: "Registrar fixação" (owner or `fixation:create`) · a purchase contract, open: "Registrar compra" (a contract a fixar: "Registrar fixação"; owner or `purchase:create`), which goes to `/comercial/compras/nova?contrato={id}` · any other open contract: "Ligar a contrato de {venda\|compra}" (owner or `contract_link:create`) |
| Button "Editar" | `outline`; owner or `contract:update`; goes to `/comercial/contratos/{id}/editar` |
| Menu "Mais ações" | "Ligar a contrato de …" (when it is not already the primary); "Encerrar contrato" (owner or `contract:update`; open); "Ver as compras (vendas) deste contrato" (goes to `/comercial/compras?contrato={id}&periodo=todos`, or vendas; with `purchase:read` or `sale:read`); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Remover" (owner or `contract:delete`, `text-destructive`; disabled with the second line "Tem entregas ou fixações." when `delivered` or `fixed` is above zero) |

On a closed contract there is no primary button, no "Editar", no "Registrar", no "Ligar", and no "Encerrar".

## Notices

Above "O contrato", only the ones that apply (each an `Alert`, `role="status"`):

| Notice | Shown when | Text |
|---|---|---|
| Closed | the contract is closed | `info`: "Este contrato foi encerrado em {data}. Ele não recebe mais entregas, fixações nem ligações. O que foi feito continua aqui." |
| Fixed date passed | the payment is "A prazo" with a fixed date that is before today, and the contract is open | `info`: "A data de vencimento do contrato ({data}) já passou. As próximas contas vencem no dia de cada {compra\|venda\|fixação}." (the default of Q40) |
| More than the contract | `delivered` or `fixed` is above `quantity` | `warning`: "As entregas passam do que o contrato prevê em {x} sc." (Q45) |

## Content

### O contrato

| Label | Content | API field |
|---|---|---|
| Produtor or Comprador | the partner's name as a link to `/parceiros/{partner_id}` (with `partner:read`); "Parceiro removido" when `partner_name` is `null` | `partner_id`, `partner_name` |
| Produto | the name, as a link to `/estoque/produtos/{product_id}` (with `product:read`) | `product_id`, `product_name` |
| Safra | the name, as a link to `/estoque/safras/{harvest_id}` (with `harvest:read`) | `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos beside it in parentheses | `quantity` |
| Preço | "R$ 65,00 / sc"; or the badge "A fixar" and, for a purchase contract, "Lousa do momento mais R$ 1,00 / sc" | `pricing`, `price_per_sack`, `premium` |
| Pagamento | the sentence of `contract-form.md`, "How the payment is told" | `payment_modality`, `payment_term_days`, `payment_due_on` |
| Entrega | "{de} a {até}" and, when the period is over and the contract is open, "O prazo de entrega passou." | `delivery_from`, `delivery_until` |
| Observações | the text; "—" when none | `notes` |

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

### Fixações (sale contract a fixar)

One row per fixation, oldest first. Registered with `fixation-dialog.md`.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Data | `fixed_on` | left | `fixed_on` |
| Quantidade | `Quantity` in sacas | right, `tabular-nums` | `quantity` |
| Preço | `Money` with `per="sc"`: the buyer's, typed | right | `price_per_sack` |
| Usada | how much of the fixation sales took: "600,00 de 1.000,00 sc" (the API also gives `free_quantity`, the part no sale took yet) | right | `used_quantity`, `quantity` |
| Conta a receber | the receivable's value as a link to `/financeiro/contas-a-receber/{receivable_id}` (with `title:read`), and its situation badge; "—" when the fixation has none yet | right | `receivable_id`, `receivable_amount`, `receivable_status` (`open`, `partial`, `settled`) |
| (Ações) | "Remover" (`ghost`, `sm`; owner or `fixation:delete`): disabled with "Uma venda usa esta fixação." when `used_quantity` is above zero | right | — |

**Remover a fixação (`simple`):** title "Remover a fixação de {quantidade} sc a {preço}?"; text "Ela sai do contrato, e a conta a receber dela também. Só é possível enquanto nenhuma venda usa esta fixação. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Fixação removida." If the API refuses with `fixation_in_use`, its message shows in an `Alert` inside the dialog with the line "Uma venda já usa esta fixação. Para removê-la, desfaça antes essa venda." and the link "Ver as vendas deste contrato".

### Fixações (purchase contract a fixar) and Entregas (the others)

The rows are the contract's purchases (or sales), the latest 10, newest first, with the link "Ver todas as compras deste contrato" (or "vendas") to the list filtered by `contrato` and `periodo=todos`. The section's heading says which: "Entregas (compras)" for a purchase contract with a fixed price, "Entregas (vendas)" for a sale contract, and "Fixações" for a purchase contract a fixar (the table's hidden caption is "Entregas do contrato" or "Fixações do contrato").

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

A purchase or sale with a fixed price: "Entregas", the same without "Lousa usada" and "Adicional"; a sale shows "Preço" and "Valor" as "—" while Pendente (`value` and the item's `price_per_sack` are `null`). A sale's columns come from `sold_on`, `quantity`, `price_per_sack` (or its items' prices when a fixation priced it), `value`, `status`, and `unpriced_quantity`. When fixations at **different** prices priced one sale, "Preço" shows "—" (a single figure would be wrong; the sale's own page lists each price and the list of sales says "Vários preços"), and "Valor" still shows the total of the priced part. When every priced item has the same price, that price shows. A canceled one stays in the list with its badge (it does not count in "Entregue").

The button "Registrar compra" (or "Registrar fixação") above the table goes to `/comercial/compras/nova?contrato={id}`. Sales have no button: they follow the stock.

### Ligações

The summary (a `dl`) and the table, from the contract's computed figures and its links:

| Line | Content | API field |
|---|---|---|
| Margem por saca | `Money` with `per="sc"`, with the marks of 6.9: **Parcial** (`margin_partial` is true) or **Preço a fixar** (there are links and `margin_per_sack` is `null`) | `margin_per_sack`, `margin_partial` |
| Margem total | `Money`; **Valor muito grande** (7.12) when `margin_total` is `null` and `margin_per_sack` has a value (the API leaves the total out when it does not fit in 64 bits, with absurd quantities), with the tooltip "O total passa do que o sistema consegue calcular. A margem por saca está certa." | `margin_total` |
| Preço médio do outro lado | `Money` with `per="sc"`: "dos contratos ligados, pesado pela quantidade de cada ligação" | `average_linked_price` |

When a mark shows, a line explains it: **Parcial**: "A margem usa só a parte que já tem preço." (for a sale contract a fixar the page adds "Faltam {unpriced_delivered} sc entregues sem preço." from `unpriced_delivered`); **Preço a fixar**: "Ainda não há preço de um dos lados, então não há margem para mostrar." Nothing is invented: the numbers are the API's.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Contrato ligado | the partner's name as a link to that contract, with the kind badge and, in `text-muted-foreground`, "{produto} · {safra}" (the same product and harvest as this contract: the link carries them once) | left | the other side's `purchase_contract` (on a sale contract's page) or `sale_contract` (on a purchase contract's): `id`, `partner_id`, `partner_name`; and the link's `product_name`, `harvest_name`. The kind is the opposite of this contract's |
| Preço | the linked contract's price ("R$ 60,00 / sc", or "A fixar" with the average so far: `effective_price`, "R$ 60,00 / sc até agora") | right | the other side's `pricing`, `price_per_sack`, `effective_price` |
| Quantidade ligada | `Quantity` in sacas | right | `quantity` of the link |
| (Ações) | menu "Ações da ligação com {parceiro}": "Alterar a quantidade" (owner or `contract_link:update`; opens `contract-link-dialog.md` in edit mode; its accessible name is "Alterar a quantidade da ligação com {parceiro}", which starts with the visible words), "Remover a ligação" (owner or `contract_link:delete`, `text-destructive`) | right | — |

**Remover a ligação (`simple`):** title "Remover a ligação com {parceiro}?"; text "Os dois contratos deixam de contar essa quantidade como coberta. Estoque, compras, vendas e contas não mudam. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Ligação removida." On a closed contract the links stay as history and the table has no actions.

Under the table: "A ligação é só de planejamento: não muda estoque, compras, vendas nem contas." and "A margem é bruta: sem frete, secagem, impostos nem o custo do prazo."

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the contract with its figures, then its fixations, links, and latest deliveries | `GET /contracts/{id}`, `GET /fixations?contract_id={id}`, `GET /contract-links?sale_contract_id={id}` or `?purchase_contract_id={id}`, `GET /purchases?contract_id={id}&per_page=10` or `GET /sales?contract_id={id}&per_page=10` (the delivery lists take `contract_id`; Q36 answered) |
| Registrar fixação (sale) | opens the dialog | see `fixation-dialog.md` |
| Registrar compra, Registrar fixação (purchase) | goes to the purchase form with the contract chosen | none |
| Ligar a contrato, Alterar a quantidade | opens the dialog | see `contract-link-dialog.md` |
| Remover a ligação | the confirmation above | `DELETE /contract-links/{id}` (finance, contract link remove) |
| Remover a fixação | the confirmation above | `DELETE /fixations/{id}` (finance, fixation remove) |
| Encerrar contrato | `simple` `ConfirmDialog` as in `contracts.md` (pending "Encerrando…"); success: toast "Contrato encerrado." and the page reloads as closed | `POST /contracts/{id}/close` |
| Remover | `simple` `ConfirmDialog` as in `contracts.md`; success: toast "Contrato removido." and back to the list | `DELETE /contracts/{id}` |
| Editar; Ver histórico; the links to the deliveries | navigate | none |

After any of them the contract and its sub-lists are fetched again, so the figures are the API's.

## What the response carries

As built (flat names; Q34 and Q42 answered):

| Part | Fields |
|---|---|
| Contract | as in `contracts.md`, with `notes` and the figures |
| Fixation | `id`, `contract_id`, `fixed_on`, `quantity`, `price_per_sack`, `used_quantity`, `free_quantity`, `receivable_id`, `receivable_amount`, `receivable_status` (the last three `null` without a receivable), `created_at` |
| Link | `id`, `sale_contract_id`, `purchase_contract_id`, `quantity`, `product_name`, `harvest_name`, and the two contracts as `sale_contract` and `purchase_contract`: `id`, `partner_name`, `quantity`, `pricing`, `price_per_sack`, `effective_price`, `covered`, `uncovered`, `status` |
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
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para contratos" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open | plain text instead of the link |
| Success | the toasts of the actions and the new state of the page |

## Responsive

360 px as above. The tables become blocks: a fixation is a block with the date as its heading, then "Quantidade", "Preço", "Usada", and "Conta a receber" as pairs and "Remover" at 44 px; a link is a block with the partner's name as a link, the price and the quantity as pairs, and its menu button. Dialogs are full width with 16 px margins and stacked footers.

## Accessibility

- `h1` is the title ("Contrato de venda · Empresa B", `<title>` "Contrato de venda · Empresa B · {APP_NAME}"); the sections are `h2`; the pairs are `dl`; the tables are real, with hidden `caption`s ("Fixações do contrato", "Entregas do contrato", "Ligações do contrato").
- Each `Progress` bar is `aria-hidden`, and its numbers are text. The marks Parcial and Preço a fixar are words with icons.
- Every row button names its object ("Remover a fixação de 10/03/2026", "Alterar a quantidade da ligação com Produtor A").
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

Stories: "As an owner, I want to link purchase contracts to sale contracts, so that I see how much of each sale is covered, what is still uncovered, and the margin per saca and in total."

## Open points

- Answered by the API as built: the figures `effective_price` and `unpriced_delivered` (Q42) and the filter `contract_id` on the delivery lists (Q36) exist. Still open in `design-system.md`, 14.2: reopening a contract (Q44) and a quantity above the contract (Q45). The API refuses a fixation above the contract (`fixation_exceeds_contract`); the module names no refusal for a purchase or a sale above the contract's quantity, so the warning "As entregas passam do que o contrato prevê" stays.
- A sale fixation removal that the API refuses (`fixation_in_use`) is shown as above; `contract_in_use` on removing the contract is in `contracts.md`.