# Uma compra

**Route:** `/comercial/compras/{id}` · **Layout:** App · **Users:** the grain buyer and the office clerk (checks the price and the conta, defines a missing price, undoes a mistake), the owner or manager · **Permission to open:** owner or `purchase:read`; the actions need `purchase:update` (define the price) and `movement:create` (estornar) · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Purchase, Purchase and Sale usecases), `backend/crates/finance/docs/board-price-and-settings.md` (BoardPrice), `backend/crates/finance/docs/contracts.md` (Contract), `backend/crates/finance/docs/integration.md` (Events), `backend/crates/finance/docs/stock-and-pricing.md` (Registering a purchase, Applying a movement step 2 and 5, Pricing, Titles), `backend/crates/inventory/docs/tickets-and-purchases.md` (Purchases), `backend/crates/inventory/docs/transfers-and-reversals.md` (Reversing a movement). Contract: `src/infra/http/purchase.rs` (`finance_purchase_get`, `finance_purchase_update`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (finance), 6.13, 6.15 (operations that follow the stock), 7.1, 7.2, 8, 9.

## Purpose

Show one purchase completely and say, in one block at the top, where it stands: priced or waiting for a price, whether the stock already moved the grain, and what conta it made. A purchase is never edited after it is priced. What the page does:

- **Sem preço:** define the price (by the lousa or by a contract) so the conta a pagar is made.
- **Precificada:** show the price, the lousa entry it used, the conta, and the movement; offer the estorno if it was a mistake.
- **Waiting for the stock:** say so, and update by itself (6.13).
- **Cancelada** or **Desfeita:** say why and what to do.

It follows the anatomy of 6.15.

## Layout

Desktop, a purchase priced by a contract a fixar (the example of AC-4):

```
+------------------------------------------------------------------------------+
| Compras de grão / Compra de Soja                                             |
|                                                                              |
| Compra de Soja  [Precificada]                              [Mais ações v]    |
| Ana · 10/03/2026                                                             |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (v) Precificada                                                          | |
| |     A compra está registrada: R$ 24.200,00 a pagar a Ana.                | |
| |     Aguardando o estoque: o grão ainda não passou para a companhia.      | |
| |     Ver a conta a pagar                                                  | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| A compra                                                                     |
|   Produtor     Ana                                                           |
|   Produto      Soja                                                          |
|   Safra        Soja 2025/26                                                  |
|   Quantidade   200,00 sc  (12.000 kg)                                        |
|   Data         10/03/2026                                                    |
|   Contrato     Contrato de compra 004/2026 · Ana (500,00 sc, a fixar)        |
|                                                                              |
| Valores                                                                      |
| +--------------------------------------------------------------------------+ |
| | Quantidade    Preço             De onde vem o preço                  Valor | |
| | 200,00 sc     R$ 121,00 / sc    Lousa de R$ 120,00 (desde 08:00 de        | |
| |                                 10/03/2026) mais adicional do contrato     | |
| |                                 de R$ 1,00                    R$ 24.200,00 | |
| +--------------------------------------------------------------------------+ |
| A lousa muda ao longo do dia. Esta compra guarda a que usou: se uma lousa    |
| nova for lançada depois, o preço dela não muda.                              |
|                                                                              |
| No financeiro e no estoque                                                   |
|   Conta a pagar   Compra de Soja em 10/03/2026 · vence em 10/03/2026 [Em aberto] |
|   Movimento       Aguardando o estoque                                       |
|                                                                              |
| Como corrigir                                                                |
|   Se esta compra foi registrada por engano, você pode estornar. O estoque    |
|   volta ao que era e a conta a pagar é removida. Para mudar o preço ou a     |
|   quantidade, estorne e registre a compra de novo.   [ Estornar compra ]     |
|                                                                              |
| Ver o histórico desta compra                                                 |
+------------------------------------------------------------------------------+
```

`max-w-3xl`. When the movement exists, the "Movimento" line becomes the link "Ver o movimento", and the status block's waiting sentence goes away. A purchase with a fixed-price contract says "Preço do contrato" in "De onde vem o preço"; one by the lousa of the day says "Lousa de R$ 59,00 (desde 08:00 de 09/03/2026) mais adicional de R$ 2,00".

A purchase with a tax withheld (the Funrural at 1,63%) adds the status block's net sentence and the section "Impostos retidos" under "Valores":

```
| +--------------------------------------------------------------------------+ |
| | (v) Precificada                                                          | |
| |     A compra está registrada: R$ 23.805,54 a pagar a Ana (R$ 24.200,00   | |
| |     menos R$ 394,46 de impostos retidos).                                | |
| |     Ver a conta a pagar                                                  | |
| +--------------------------------------------------------------------------+ |
| ...                                                                          |
| Impostos retidos                              [ Mudar os impostos retidos ]  |
|   Valor da compra      R$ 24.200,00                                          |
|   Impostos retidos     R$ 394,46                                             |
|   A pagar ao produtor  R$ 23.805,54                                          |
| +--------------------------------------------------------------------------+ |
| | Imposto       Percentual        Valor        Situação                    | |
| | Funrural      1,63%             R$ 394,46    [Retido]                    | |
| +--------------------------------------------------------------------------+ |
| O imposto vai para a conta do governo do mês. A companhia retém e paga.      |
| Ver os impostos retidos de 03/2026                                           |
```

Phone (360 px): the status block comes first and is the largest thing on the page (`text-base`, buttons full width); the pairs stack; "Valores" is a block (quantity and price on a line, the origin below, the value last); "Estornar compra" is an `outline` button, full width, 44 px.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the status block, with `AlertTitle` as an `h2`), `Badge` (6.9), `LabeledValue` (`dl`), `Table`, `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `Dialog` (define the price), `ReverseMovementDialog` (`components/shared`), `OperationInvoices` (`components/shared`, the block "Notas fiscais"), `Skeleton`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Compras de grão / Compra de {produto}"; below 640 px a single link "Compras de grão" |
| Title | "Compra de {produto}" |
| Badge | the situation (6.9: Sem preço, **A fixar** (#130: `awaiting_fixation`), Precificada, Cancelada, Desfeita); beside it the mark **Ticket estornado** (`warning`) when `ticket_alert` is set |
| Description | "{produtor} · {data}"; with a ticket, "{produtor} · {data} · Ticket {código}" (the code is a link with `ticket:read`) |
| Button "Definir preço" | `default`; owner or `purchase:update`; only while Sem preço (**never for a part "A fixar"**: there the primary button is "Registrar fixação", below); **below 768 px only** (`md:hidden`). From 768 px the one primary button is the status block's "Definir preço", next to the words that explain it, so a desktop page never has two (6.15) |
| Menu "Mais ações" | "Registrar fixação" (owner or `purchase:update`; "A fixar" only; opens `purchase-fixation-dialog.md`; below 768 px the header's primary button is this one instead); "Ver o ticket" (owner or `ticket:read`; with a ticket); "Ligar a um ticket" (owner or `purchase:update`; no ticket and not Cancelada; opens the dialog below) or "Desligar do ticket" (with a ticket; the confirmation below); "Ver o movimento" (owner or `movement:read`; when it exists); "Ver conta a pagar" (owner or `title:read`; when it exists); "Mudar os impostos retidos" (owner or `purchase:update` **and** `withholding_tax:read`; the purchase is Sem preço, or Precificada with a conta that has no baixa; goes to `/comercial/compras/{id}/impostos`); "Ver os impostos retidos do mês" (owner or `purchase:read`; when the purchase has a withholding; goes to `/financeiro/impostos-retidos?periodo=personalizado&de={primeiro dia}&ate={último dia}` of the purchase's month); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Estornar compra" (owner or `movement:create`, `text-destructive`; only when the purchase has a movement and is Precificada or Sem preço) |

## The status block

One block, always first. Its title is the situation's word, with the hidden prefix "Situação: ". The variant follows 6.15.

| Situation | Sentence | Buttons |
|---|---|---|
| Sem preço | "A compra ainda não tem preço, então não gerou conta a pagar." then "O que falta:" and the list "O preço: pela lousa do dia ou por um contrato." | "Definir preço" (`default`) |
| A fixar (#130 AC-3a; `awaiting_fixation`; `info`, `CircleHelp`) | "Esta parte entrou a fixar no contrato {número}: o preço vem na fixação. Sem preço, ela ainda não gerou conta a pagar." then "O que falta:" and the list "A fixação do produtor: a data e a lousa do dia." The grain already passed to the company's stock (the waiting-for-stock line below applies as for any purchase). | "Registrar fixação" (`default`, owner or `purchase:update`; opens `purchase-fixation-dialog.md`) |
| Precificada | "A compra está registrada: {valor} a pagar a {produtor}." and the link "Ver a conta a pagar" (with `title:read`). **With taxes withheld** the value is the net and the sentence goes on: "A compra está registrada: R$ 29.511,00 a pagar a Pedro (R$ 30.000,00 menos R$ 489,00 de impostos retidos)." | none |
| Cancelada, with `rejection_code` | "O estoque recusou esta compra." + the cause (table below) | "Registrar compra" (`outline` link to `/comercial/compras/nova?produtor=…&produto=…&safra=…`, with `purchase:create`; a purchase that had no harvest sends `safra=sem`, which opens the form on "Sem safra") |
| Cancelada, without a cause, the grain never moved | "Esta compra foi cancelada e não gera conta a pagar." | none |
| Cancelada, the movement was undone | "O estoque desfez o movimento desta compra. A conta a pagar foi removida e o grão voltou ao saldo do produtor." | none |
| Desfeita | `warning`: "O estoque desfez o movimento desta compra, mas a conta a pagar já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la." and the link "Ver a conta a pagar" | none |

**Waiting for the stock** (6.13): while the purchase is Sem preço, A fixar or Precificada and has no movement, the block adds the line "Aguardando o estoque: o grão ainda não passou para a companhia. Costuma levar poucos segundos." and the page asks for it every 3 seconds, up to 40 times, paused while the tab is hidden. When the movement appears, a polite status says "O estoque registrou a compra." (no second toast); when the stock refuses, the badge becomes Cancelada and the block turns into the refusal, as an `Alert` with `role="alert"` only if the person was on the page when it happened. After 2 minutes: "O estoque ainda não respondeu. Isso pode levar alguns minutos." and the `outline` `sm` button "Atualizar".

**Causes of a refusal** (`rejection_code`, Q37; the stock's own codes, all five handled the same way by finance, which cancels the purchase and keeps the code). The data export writes the same causes in words, so these texts are the product's one wording:

| Code | Text |
|---|---|
| `invalid` | "A quantidade da compra é inválida." |
| `insufficient_stock` | "O produtor não tinha mais essa quantidade no estoque." |
| `product_not_found` | "O produto não existe mais no estoque." |
| `owner_not_found` | "O produtor não existe mais no sistema." |
| `harvest_not_found` | "A safra não existe mais, ou não é a do produto." |
| any other | "O estoque recusou a compra." and, in `text-muted-foreground`, "Código: {código}" (the export writes it as one sentence: "O estoque recusou a compra. Código: {código}") |

`rejection_code` is only on a canceled or reverted purchase and is `null` otherwise; a Cancelada purchase with no code is the row "Cancelada, without a cause" of the status table.

## Content below the block

### A compra

| Label | Content | API field |
|---|---|---|
| Produtor | the name as a link to `/parceiros/{producer_id}` (with `partner:read`); "Produtor removido" when `producer_name` is `null` | `producer_id`, `producer_name` |
| Produto | the name as a link to `/estoque/produtos/{product_id}` (with `product:read`); "Produto removido" when `product_name` is `null` | `product_id`, `product_name` |
| Safra | the name as a link to `/estoque/safras/{harvest_id}` (with `harvest:read`), "Sem safra" (`harvest_id` is `null`), or "Safra removida" (`harvest_id` is set and `harvest_name` is `null`) | `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos beside it | `quantity` |
| Data | `purchased_on` | `purchased_on` |
| Contrato | the full name of `contract.md`, "How a contract is named" ("Contrato de compra 004/2026 · {produtor}"; "Contrato de compra · {produtor}" without a number) with the quantity and the price ("500,00 sc, a fixar"), as a link to `/comercial/contratos/{contract_id}` (with `contract:read`); absent without a contract (`contract_id` is `null`) | `contract_id`, `contract_number`, `contract_partner_name`, `contract_quantity`, `contract_pricing` (`fixed`, `to_be_fixed`), `contract_price_per_sack`, `contract_premium`, `contract_payment_modality` |
| Ticket (#130 AC-7, AC-8, AC-9a) | "Ticket {ticket_scale_code}" as a link to `/balanca/tickets/{ticket_id}` (with `ticket:read`; plain text without it) and, when the producer's ticket has other purchases, "· uma de {n} compras do ticket"; **"Sem ticket"** in `text-muted-foreground` for a purchase taken from the producer's balance (valid as always) with the link-button "Ligar a um ticket" (`purchase:update`). When `ticket_alert` is `ticket_reverted`, an `Alert` `warning` sits right under the status block: "Ticket estornado na balança: confira as compras deste ticket." with the link "Ver o ticket"; when `purchases_exceed_ticket`: "As compras deste ticket passam do peso dele em {kg} kg." (the purchase stays as it is: it took from the producer's balance) | `ticket_id`, `ticket_scale_code`, `ticket_alert` |
| Comissão do corretor | shown only when `commission` is not `null`. The API sends it **only to a caller with `commission:read`** and `null` to anyone else, exactly as for a purchase that has none (Q121, decided), so the screen has no permission check of its own and **the row is simply absent in both cases**: nothing says that a commission exists to a member who may not see it. When present: "{valor} · {situação}" ("R$ 50,00 · Ganha"; "Aguardando o preço" while the value is `null`), with the link "Ver as comissões deste contrato" (to `/financeiro/comissoes?contrato={contract_id}&periodo=todos`). The situations are those of `commissions.md` (Aguardando preço, Ganha, Cancelada, Revertida) | `commission` (`id`, `value`, `status`) |

### Valores

A table of one row (a purchase has one item), `text-base`, right-aligned numbers:

| Column | Content | API field |
|---|---|---|
| Quantidade | `Quantity` in sacas | `items[0].quantity` |
| Preço | `Money` with `per="sc"`; "—" while Sem preço | `items[0].price_per_sack` |
| De onde vem o preço | by origin: "Lousa de {preço da lousa} (desde {data e hora}) mais adicional de {adicional}" (a `spot_price`: `spot_price.board_price`, `spot_price.board_price_effective_at`, `spot_price.premium`) · "Lousa de {…} mais adicional do contrato de {adicional}" (a contract a fixar: `items[0].board_price`, `items[0].board_price_effective_at`, `contract_premium`) · "Preço do contrato" (`contract_pricing` is `fixed`) · "—" (no price) · **"A fixar: o preço vem na fixação."** while "A fixar" · **"Fixação de {fixed_on}: lousa de {…} (desde {data e hora}) mais adicional do contrato de {adicional}"** once a part was priced by its fixação (#130: the lousa entry is `items[0].board_price`; the date is `fixed_on`) | `spot_price`, `items[0]`, `contract_*`, `fixed_on` |
| Valor | `Money` | `items[0].value` (and `value` of the purchase) |

**A part priced by a negotiated fixação** (`negotiated_difference` not 0, ADR 0041 PS4 rev 4): "De onde vem o preço" reads "Fixação de {fixed_on}: preço combinado de {preço}", and under it, in `text-muted-foreground`, the reference and the difference: "Lousa de {fixation_board_price} mais adicional do contrato de {fixation_premium} = {referência}. {R$ x} acima da lousa." (or "abaixo da lousa"; a word, never color alone). When `price_note` is set, a line "Observação: {price_note}" follows (the note is free text typed by the buyer: shown as plain text, never as a link or markup, and not put in a toast). When the difference is 0 the line is the plain "Fixação de {fixed_on}: lousa de … mais adicional do contrato de …". The same two values come from the audit entry `finance.purchase.fix` (`change-record.md`) and are not editable here.

Under it, when the price came from the lousa: "A lousa muda ao longo do dia. Esta compra guarda a que usou: se uma lousa nova for lançada depois, o preço dela não muda." (AC-5).

### Impostos retidos

Shown when the purchase has withholdings (`withholdings` is not empty). The **value of the purchase stays gross** (the grain costs the company the gross), and the producer's conta a pagar is the net:

| Row | Content | API field |
|---|---|---|
| Valor da compra | `Money`: the gross value; "—" while Sem preço | `gross_value` |
| Impostos retidos | `Money`: the sum of the amounts; "—" while Sem preço | `withheld_value` |
| A pagar ao produtor | `Money`: the net value; "—" while Sem preço | `net_value` |

And a table, one row per tax:

| Column | Content | Alignment | API field |
|---|---|---|---|
| Imposto | the name the purchase copied | left | `withholdings[].name` |
| Percentual | the rate it copied ("1,63%", 7.3): a later change of the tax never changes it | right, `tabular-nums` | `withholdings[].rate` |
| Valor | `Money`; "—" while Sem preço (it is worked out when the price is defined) | right, `tabular-nums` | `withholdings[].amount` |
| Situação | the badge of 6.9: **Retido**, **Cancelado**, or **Revertido** | left | `withholdings[].status` (`withheld`, `canceled`, `reverted`) |

Under the table: "O imposto vai para a conta do governo do mês. A companhia retém e paga." and, with a link for a member who may read it, "Ver os impostos retidos de {mm/aaaa}". While **Sem preço**, a line says "O valor retido é calculado quando o preço for definido." When a withholding is **Revertido** (the purchase was undone after its month was paid), the line "A compra foi desfeita depois de o imposto do mês ser pago com ela. O valor continua na conta do governo daquele mês, para o contador compensar." explains it; a **Cancelado** one says "Saiu da conta do governo do mês." in its `title`.

The button "Mudar os impostos retidos" (`outline` `sm`, owner or `purchase:update` and `withholding_tax:read`) sits in the section's header and goes to `purchase-withholding-form.md`. It is disabled with the reason "A conta a pagar desta compra já tem baixa. Estorne as baixas para mudar os impostos." when `title_has_settlements` is true, and absent on a Cancelada or Desfeita purchase. A purchase with **no** withholdings shows no section; the same button is in the menu "Mais ações" for the cases where a tax should be added.

### No financeiro e no estoque

| Label | Content | API field |
|---|---|---|
| Conta a pagar | the description as a link to `/financeiro/contas-a-pagar/{title_id}`, "vence em {title_next_due_on}" (or "{title_installments_count} parcelas") and the situation badge (`title_status`, with the mark Vencida when `title_overdue`); "Ainda não há: ela nasce quando o preço for definido." while Sem preço; "Removida." when Cancelada | `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, `title_has_settlements` (all `null` without a conta) |
| Movimento | "Ver o movimento" (a link to `/estoque/movimentos/{stock_movement_id}`, with `movement:read`); "Aguardando o estoque" while it does not exist | `stock_movement_id` |
| Nota (#130 AC-10, `split-note-basis.md`) | `NoteCover` (6.28.6): "NF {número} · por sacas", "NF {número} · por ticket" or "Sem nota"; for a purchase without a ticket, "Sem nota" or the notes linked to it as today; absent on a Cancelada purchase | `note` |

### Notas fiscais

The block `OperationInvoices` (`components/shared`, specified in `screens/fiscal/issue-invoice-dialog.md`), for `operation="purchase"`: the notes the company received about this purchase (the producer's note, for example) and the button "Anexar nota" (owner or `invoice:create`), which opens `screens/fiscal/invoice-attach-form.md` with the purchase already set as the link. The producer issues the note of what he sells and not every purchase has one, so an empty block says only "Nenhuma nota anexada a esta compra." It is drawn for a member who is an owner or holds `invoice:read` or `invoice:create`.

### Como corrigir

| Situation | Text | Action |
|---|---|---|
| Sem preço | "Defina o preço para gerar a conta a pagar. Se a compra foi registrada por engano, estorne." | "Definir preço" (`outline`: the primary one is in the status block), "Estornar compra" (`outline`, `text-destructive`) |
| A fixar (#130) | "Registre a fixação quando o produtor fixar: o preço, a conta a pagar e os impostos nascem nela. A fixação vale para a parte inteira. Se a compra foi registrada por engano, estorne: a parte volta para o peso livre do ticket." | "Registrar fixação" (`outline`: the primary one is in the status block), "Estornar compra" |
| Precificada | "Se esta compra foi registrada por engano, você pode estornar. O estoque volta ao que era e a conta a pagar é removida. Para mudar o preço ou a quantidade, estorne e registre a compra de novo. Para mudar só os impostos retidos, use «Mudar os impostos retidos» enquanto a conta a pagar não tem baixa." | "Estornar compra" |
| Precificada, and the conta has a baixa | the text above and, in an `Alert` (warning): "A conta a pagar desta compra tem baixa. Estorne a baixa antes, para a conta sair junto: senão a compra fica como «Desfeita» e a conta é mantida." and the link "Ver a conta a pagar" | "Estornar compra" stays available |
| Cancelada | "Nada a corrigir: esta compra não vale. Registre outra, se for o caso." | "Registrar compra" (`outline` link, as in the status block) |
| Desfeita | "Estorne as baixas da conta a pagar." | "Ver a conta a pagar" |

## Dialog: Definir preço

```
+--------------------------------------------------------------+
| Definir o preço da compra de Soja                       [x]  |
| Marco · 100,00 sc · 08/03/2026                               |
|                                                              |
| (•) Pela lousa do dia      ( ) Por um contrato               |
| Lousa usada                                                  |
| [ R$ 120,00 · desde 08:00 de 08/03/2026                  v ] |
| Adicional por saca                                           |
| [ R$ 0,00 ] por saca                                         |
|                                                              |
| Preço: R$ 120,00 / sc · Valor: R$ 12.000,00                  |
| A conta a pagar vence em 08/03/2026. Para dividi-la em       |
| parcelas, edite a conta depois.                              |
|                                                              |
|                     [ Cancelar ] [ Definir preço ]           |
+--------------------------------------------------------------+
```

The fields are the price block of `purchase-form.md` ("Pela lousa do dia" or "Por um contrato", the lousa used, the adicional, the contract), for this purchase's producer, product, harvest, and date; the same messages, errors, and due-date lines. Two things differ in the dialog. "Lançar lousa", offered when no lousa is in effect (or when the API answers `board_price_missing`), is a **link** to `/comercial/lousa?produto={id}`, not a second dialog on top of this one; and a purchase without a harvest has "Por um contrato" disabled (contracts are of a harvest) and the dialog cannot choose a harvest, so its note reads "Contratos são de uma safra, e esta compra não tem safra." (Q107). The announcements are those of the form ("Campos da lousa mostrados", "Campos do contrato mostrados"). `sm:max-w-lg`. The API has no way to clear a price choice and a pending purchase has none to clear, so the dialog has no "Tirar a escolha atual" button (removed: it assumed a `PATCH` that sends the price as none, which the API does not take).

| Action | What it does | Call |
|---|---|---|
| Definir preço (submit; pending "Salvando…") | on 200 the dialog closes, toast "Preço definido.", the page asks for the purchase again and shows the new block (and the conta) | `PATCH /purchases/{id}` with **one** of `spot_price: { board_price_id, premium }` (both optional: the lousa in effect at the end of the purchase's date, and no adicional) or `contract: { contract_id, board_price_id }` (`board_price_id` only for a contract a fixar); both together is a 422 `invalid` on `contract`, neither changes nothing; any other field is a 400 (`finance_purchase_update`) |
| Cancelar, `X`, Esc | closes with no question | none |

Errors: `purchase_not_pending` ("Esta compra já tem preço ou foi cancelada.") as an `Alert` destructive inside the dialog with the button "Atualizar"; `board_price_missing`, `board_price_not_in_effect`, `contract_mismatch`, `contract_harvest_mismatch`, and `contract_closed` under their fields, as in the form; 409 `conflict` (the purchase or the contract changed at the same time) as an `Alert` with "Atualizar"; the rest as in section 9.

## Dialog: Ligar a um ticket (#130 AC-8)

For a purchase **with no ticket** (old purchases are never linked by themselves; a purchase taken from the producer's balance stays valid without one). `sm:max-w-lg`, `Dialog`; owner or `purchase:update`; the purchase is not Cancelada.

```
+--------------------------------------------------------------+
| Ligar a compra a um ticket                              [x]  |
| Compra de Soja · Ana · 100,00 sc · 10/03/2026                |
|                                                              |
| Ticket                                                       |
| [ Ticket 48213 · 10/03/2026 · livre 400,00 sc            v ] |
| Só aparecem entradas lançadas no estoque de Ana, de Soja     |
| 2025/26, com peso livre.                                     |
|                                                              |
| Depois de ligar: 300,00 sc livres no ticket.                 |
|                                                              |
|                       [ Cancelar ] [ Ligar ao ticket ]       |
+--------------------------------------------------------------+
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Ticket | `Select`/combobox of the producer's posted inbound tickets of the purchase's product and harvest, newest first, each "Ticket {código} · {data} · livre {sc} sc"; a ticket whose free weight is below the purchase's quantity is shown disabled with "Peso livre menor que a compra." | yes | none (the only candidate is preselected) | "Escolha o ticket." | `ticket_id` |

- The line "Depois de ligar: {sc} sc livres no ticket." is computed on the screen (free weight minus the purchase); the API decides.
- Empty: "Nenhum ticket de entrada de {produtor} com peso livre nesta safra." and the link "Ver os tickets" (`/balanca/tickets`, with `ticket:read`).
- A purchase of a **different** producer, product or harvest than the ticket is never offered (the list is filtered).
- **Call:** `PATCH /purchases/{id}` with `{ ticket_id }` → 200; toast "Compra ligada ao ticket {código}."; the page is read again. Errors in the dialog (`Alert`): 422 `purchase_already_linked` "Esta compra já está ligada ao ticket {código}." (with "Atualizar"); 422 `purchase_split_exceeds_ticket` "A soma passa do peso do ticket em {kg} kg."; 422 `ticket_note_basis_conflict` the API's message (the purchase has notes that clash with the ticket's basis; "por ticket"/"por sacas", `split-note-basis.md`); 422 `ticket_not_purchasable` "Este ticket não pode receber compras: precisa ser uma entrada de produtor lançada no estoque."; 404 and 409 `conflict` with "Atualizar".

## Desligar do ticket (`ConfirmDialog`, `simple`)

The way back from a wrong manual link (ADR 0041 PS2). Title "Desligar a compra do ticket {código}?"; text "A compra continua valendo, com o mesmo preço e a mesma conta a pagar. Ela só deixa de aparecer entre as compras do ticket, e os {sc} sc voltam a ficar livres nele."; buttons "Cancelar" and "Desligar" (`default`: nothing is lost). Call: `PATCH /purchases/{id}` with `{ ticket_id: null }`; toast "Compra desligada do ticket." Error: 422 `ticket_note_basis_conflict` (the last purchase of a ticket that has a "por ticket" note: "A nota {número} cobre as compras deste ticket: desligue a nota antes." text proposed, the API's message wins); 409 `conflict` with "Atualizar". Audited (`finance.purchase.ticket_link`).

## Estornar compra

Opens the `ReverseMovementDialog` (kind "purchase") of `screens/inventory/movement.md`, on the purchase's movement, with its sentences about what the financeiro does. The dialog is the same one the movement's page uses. When the conta has a baixa the dialog adds the warning of "Como corrigir". For a purchase with a ticket (#130 AC-9) the dialog adds "Os {sc} sc voltam a ficar livres no ticket {código}: você pode dividir a entrega de novo." and, for a part "A fixar", nothing about a conta (it has none). On success the page reloads: the badge becomes Cancelada (or Desfeita), and focus goes to the status block's heading. Call: `POST /movements/{id}/reverse` (inventory, reverse movement).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the purchase with its item, the lousa entry, the contract, the conta, and the movement | `GET /purchases/{id}` (`finance_purchase_get`) |
| Definir preço | the dialog above (never for "A fixar": `purchase_awaiting_fixation`, "Esta compra está num contrato a fixar: o preço vem na fixação.") | `PATCH /purchases/{id}` |
| Registrar fixação (#130) | `purchase-fixation-dialog.md` | `POST /purchases/{id}/fixation` |
| Ligar a um ticket, Desligar do ticket (#130) | the dialog and the confirmation above | `PATCH /purchases/{id}` with `ticket_id` |
| Estornar compra | the dialog above | `POST /movements/{id}/reverse` |
| Atualizar (after the wait ran out) | asks the purchase again | `GET /purchases/{id}` |
| Ver o movimento; Ver a conta a pagar; Ver histórico | navigate | none |
| Anexar nota; ver as notas da compra | the block "Notas fiscais" | `GET /invoices?operation=purchase&operation_id={id}&direction=received`; the attach form (fiscal) |

## What the response carries

As built (flat names; Q34 and Q37 answered):

| Part | Fields |
|---|---|
| Purchase | `id`, `producer_id`, `producer_name`, `product_id`, `product_name`, `harvest_id`, `harvest_name` (both `null` for sem safra), `quantity`, `purchased_on`, `status`, `stock_movement_id` (`null` until the grain moved), `rejection_code` (when the stock refused), `value`, `created_at` |
| Price | `spot_price: { board_price_id, board_price, board_price_effective_at, premium }` or `null`; `contract_id`, `contract_number` (`null` without a number), `contract_kind`, `contract_partner_name`, `contract_quantity`, `contract_pricing`, `contract_price_per_sack`, `contract_premium`, `contract_payment_modality` (all `null` without a contract) |
| Item (one) | `items[0]`: `quantity`, `price_per_sack`, `board_price_id`, `board_price`, `board_price_effective_at`, `value` |
| Conta | `title_id`, `title_description`, `title_amount` (the **net** value when taxes were withheld), `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, `title_has_settlements` (all `null` without one) |
| Taxes and values | `withholdings` (`tax_id`, `name`, `rate`, `amount`, `status`), `gross_value`, `withheld_value`, `net_value` (the last three `null` while Sem preço) |
| Broker | `commission` (`id`, `value`, `status`), or `null` (no commission, or a caller without `commission:read`) |
| Ticket and fixação (#130, ADR 0041 PS2/PS4) | `ticket_id`, `ticket_scale_code`, `ticket_alert` (`ticket_reverted`, `purchases_exceed_ticket`, or `null`; `null` also when `weighing` did not answer: the screen then says nothing), `awaiting_fixation`, `fixed_on`, `note` (`invoice_id`, `number`, `basis`, `status`, or `null`) |

The product's category and unit are not in the response: a purchase is always of a grain, written in sacas and kilos.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then the skeleton of the status block (a tall bar), of a `dl`, and of the table |
| Loaded | as in the layout |
| Waiting for the stock | the block with the waiting line and the live refetch above; after 2 minutes the line and "Atualizar" |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para compras" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open | plain text instead of the link |
| Success | the toasts of the actions and the new state of the page |

## Responsive

360 px as above. Dialogs are full width with 16 px margins and stacked footers (6.4). The menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` "Compra de Soja" (`<title>` "Compra de Soja · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`; the table has a hidden `caption` "Valores da compra".
- The situation is a word with an icon in the block and in the header; the block's variant color is a second signal. When the situation changes after a wait, a polite status says it ("Situação da compra: Precificada.").
- Disabled or absent actions keep their reason as visible text. Dialogs return focus to the button that opened them, or to the status block's heading when that button is gone.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-4 (a purchase of 200 sacas at the lousa of R$ 120,00 plus R$ 1,00 is R$ 121,00, R$ 24.200,00, keeping the 08:00 entry) | the "Valores" table and "De onde vem o preço" |
| AC-5 (a later lousa does not change the purchase) | the line under "Valores" |
| AC-8 (the producer must have the quantity) | the refusal cause `insufficient_stock` of a purchase the stock canceled |
| AC-11 (the due date) | "Conta a pagar … vence em" |

From `docs/product/features/purchase-tax-withholding.md`:

| AC | Where |
|---|---|
| AC-2, AC-5, AC-6 (the gross value, each tax on its own, and the payable that is the net) | "Impostos retidos" and the status block's sentence |
| AC-4 (a later change of the rate does not change a purchase already registered) | the column "Percentual" is the rate the purchase copied |
| AC-9 (a purchase registered unpriced with the Funrural computes it when priced) | the "—" amounts and the line while Sem preço |
| AC-12 (changing the taxes of a priced purchase while its conta has no baixa) | the button "Mudar os impostos retidos" and its disabled reason |
| AC-13 (a purchase undone: its withholdings are canceled, or stay when the conta already has a baixa) | the badges Cancelado, Retido, and Revertido and the line about Revertido |
| AC-15 (the purchase carries its withholdings, `gross_value`, `withheld_value`, and `net_value`; the conta's description is unchanged) | the same section; the "Conta a pagar" line keeps "Compra de {produto} em {data}" |

From `docs/product/features/contract-broker.md`: AC-3 (a purchase under a contract with a broker earns a commission) and AC-7 (an undone purchase cancels it) are the row "Comissão do corretor" and the list `commissions.md`.

Derived from the finance rules: a purchase is priced when its item has a price and then generates its payable; `purchase update` only while Pending (`purchase_not_pending`); a purchase is undone by reversing its movement, and the conta is removed, or kept with the purchase marked Reverted when it has a baixa; a purchase is never removed.

From `docs/product/features/purchase-split.md` (#130):

| AC | Where |
|---|---|
| AC-3a, US-5 | the status block "A fixar", "Registrar fixação" (`purchase-fixation-dialog.md`), the price origin "Fixação de {data}" |
| AC-7 | the row "Ticket" ("Sem ticket" for a purchase without one) |
| AC-8 | "Ligar a um ticket" and "Desligar do ticket" |
| AC-9, AC-9a | "Estornar compra" with the ticket's free weight; the `Alert` "Ticket estornado na balança: confira as compras deste ticket." |
| AC-10 | the row "Nota" (`split-note-basis.md`) |

## Open points

- A "Ligar a um ticket" picker needs a list of the producer's tickets with free weight: not in ADR 0041 (see `purchase-split.md`, API needs).
- `stock_movement_id` and `rejection_code` (Q37) and the flat names and the conta fields (Q34) are answered by the API as built. A conta kept by an undone purchase (Q38) is open in `design-system.md`, 14.2.
- The module's docs add the way to undo a paid purchase: estornar the baixa first, which the "Como corrigir" row already says.
- The purchase's response carries `commission` only for a caller with `commission:read` (Q121, decided in the backend docs), so the row needs no check on the screen. A purchase keeps a tax that was deactivated later when its taxes change (Q114, decided; `purchase-withholding-form.md`).
