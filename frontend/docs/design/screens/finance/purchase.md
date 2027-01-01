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
| Ana · 10/03/2026 às 11:00                                                    |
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
|   Data         10/03/2026 às 11:00                                           |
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
|   Conta a pagar   Compra de Soja em 10/03/2026  vence em 10/03/2026 [Em aberto] |
|   Movimento       Aguardando o estoque                                       |
|                                                                              |
| Como corrigir                                                                |
|   Se esta compra foi registrada por engano, você pode estornar. O estoque    |
|   volta ao que era e a conta a pagar fica como Estornada. Para mudar o       |
|   preço ou a quantidade, estorne e registre de novo. [ Estornar compra ]     |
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
|   Mês do imposto       03/2026                                               |
| +--------------------------------------------------------------------------+ |
| | Imposto       Percentual        Valor        Situação                    | |
| | Funrural      1,63%             R$ 394,46    [Retido]                    | |
| +--------------------------------------------------------------------------+ |
| (i) Mantida no mês já pago                                                   |
|     O imposto desta compra continua em 03/2026, porque a guia desse mês já   |
|     tinha pagamento. Pela nota, o mês seria 04/2026.                         |
|     [ Simular a mudança ]                                                    |
| Guias que mudam                                                              |
| | Guia                 | Antes      | Depois     | Diferença  |              |
| | Funrural de 03/2026  | R$ 720,46  | R$ 326,00  | -R$ 394,46 |              |
| | Funrural de 04/2026  | R$ 326,00  | R$ 720,46  | R$ 394,46  |              |
| [ Aplicar a mudança ]                                                        |
| O imposto vai para a guia do mês. A companhia retém e paga.                  |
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
| Badge | the situation (6.9: Sem preço, Precificada, Cancelada, Desfeita) |
| Description | "{produtor} · {data} às {hora}" (only the date without a time) |
| Button "Definir preço" | `default`; owner or `purchase:update`; only while Sem preço; **below 768 px only** (`md:hidden`). From 768 px the one primary button is the status block's "Definir preço", next to the words that explain it, so a desktop page never has two (6.15) |
| Menu "Mais ações" | "Ver o movimento" (owner or `movement:read`; when it exists); "Ver conta a pagar" (owner or `title:read`; when it exists); "Mudar os impostos retidos" (owner or `purchase:update` **and** `withholding_tax:read`; the purchase is Sem preço, or Precificada with a conta that has no baixa; goes to `/comercial/compras/{id}/impostos`); "Ver os impostos retidos do mês" (owner or `purchase:read`; when the purchase has a withholding; goes to `/financeiro/impostos-retidos?periodo=personalizado&de={primeiro dia}&ate={último dia}` of the tax's month, `competence`, never the month of `purchased_on`); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Estornar compra" (owner or `movement:create`, `text-destructive`; only when the purchase has a movement and is Precificada or Sem preço) |

## The status block

One block, always first. Its title is the situation's word, with the hidden prefix "Situação: ". The variant follows 6.15.

| Situation | Sentence | Buttons |
|---|---|---|
| Sem preço | "A compra ainda não tem preço, então não gerou conta a pagar." then "O que falta:" and the list "O preço: pela lousa do dia ou por um contrato." | "Definir preço" (`default`) |
| Precificada | "A compra está registrada: {valor} a pagar a {produtor}." and the link "Ver a conta a pagar" (with `title:read`). **With taxes withheld** the value is the net and the sentence goes on: "A compra está registrada: R$ 29.511,00 a pagar a Pedro (R$ 30.000,00 menos R$ 489,00 de impostos retidos)." | none |
| Cancelada, with `rejection_code` | "O estoque recusou esta compra." + the cause (table below) | "Registrar compra" (`outline` link to `/comercial/compras/nova?produtor=…&produto=…&safra=…`, with `purchase:create`; a purchase that had no harvest sends `safra=sem`, which opens the form on "Sem safra") |
| Cancelada, without a cause, the grain never moved | "Esta compra foi cancelada e não gera conta a pagar." | none |
| Cancelada, the movement was undone | "O estoque desfez o movimento desta compra. A conta a pagar foi estornada e o grão voltou ao saldo do produtor." | none |
| Desfeita | `warning`: "O estoque desfez o movimento desta compra, mas a conta a pagar já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la." and the link "Ver a conta a pagar" | none |

**Waiting for the stock** (6.13): while the purchase is Sem preço or Precificada and has no movement, the block adds the line "Aguardando o estoque: o grão ainda não passou para a companhia. Costuma levar poucos segundos." and the page asks for it every 3 seconds, up to 40 times, paused while the tab is hidden. When the movement appears, a polite status says "O estoque registrou a compra." (no second toast); when the stock refuses, the badge becomes Cancelada and the block turns into the refusal, as an `Alert` with `role="alert"` only if the person was on the page when it happened. After 2 minutes: "O estoque ainda não respondeu. Isso pode levar alguns minutos." and the `outline` `sm` button "Atualizar".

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

**A note that arrived late** (`late_note`): under the block, an `Alert` says what the tax would change and offers "Reter o imposto", or only warns when the producer was already paid (`missing-notes.md`, section 3).

## Content below the block

### A compra

| Label | Content | API field |
|---|---|---|
| Produtor | the name as a link to `/parceiros/{producer_id}` (with `partner:read`); "Produtor removido" when `producer_name` is `null` | `producer_id`, `producer_name` |
| Produto | the name as a link to `/estoque/produtos/{product_id}` (with `product:read`); "Produto removido" when `product_name` is `null` | `product_id`, `product_name` |
| Safra | the name as a link to `/estoque/safras/{harvest_id}` (with `harvest:read`), "Sem safra" (`harvest_id` is `null`), or "Safra removida" (`harvest_id` is set and `harvest_name` is `null`) | `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos beside it | `quantity` |
| Data | `purchased_on`, with the hour of `purchased_at` when known | `purchased_on`, `purchased_at` |
| Nota do produtor | "Tem nota", "A nota ainda vai chegar" ("A nota já chegou" once a note is linked to the purchase or is on its bill, as "Notas fiscais" below finds it: only the words change, not the stored answer), "Não tem nota", or "Não informado" (a purchase registered before the question existed: it is a neutral text, with no warning). Beside it, with `purchase:update` and `withholding_tax:read` and while the producer was not paid (Sem preço, or a conta with no baixa), the link "Informar se há nota" (no answer yet) or "Mudar a resposta", to `purchase-withholding-form.md` | `producer_note` (`with_note`, `note_to_come`, `without_note`, `null`) |
| Motivo do imposto tirado | the text typed when a tax was taken off; absent without one | `withholding_reason` |
| Contrato | the full name of `contract.md`, "How a contract is named" ("Contrato de compra 004/2026 · {produtor}"; "Contrato de compra · {produtor}" without a number) with the quantity and the price ("500,00 sc, a fixar"), as a link to `/comercial/contratos/{contract_id}` (with `contract:read`); absent without a contract (`contract_id` is `null`) | `contract_id`, `contract_number`, `contract_partner_name`, `contract_quantity`, `contract_pricing` (`fixed`, `to_be_fixed`), `contract_price_per_sack`, `contract_premium`, `contract_payment_modality` |
| Comissão do corretor | shown only when `commission` is not `null`. The API sends it **only to a caller with `commission:read`** and `null` to anyone else, exactly as for a purchase that has none (Q121, decided), so the screen has no permission check of its own and **the row is simply absent in both cases**: nothing says that a commission exists to a member who may not see it. When present: "{valor} · {situação}" ("R$ 50,00 · Ganha"; "Aguardando o preço" while the value is `null`), with the link "Ver as comissões deste contrato" (to `/financeiro/comissoes?contrato={contract_id}&periodo=todos`). The situations are those of `commissions.md` (Aguardando preço, Ganha, Cancelada, Revertida) | `commission` (`id`, `value`, `status`) |

### Valores

A table of one row (a purchase has one item), `text-base`, right-aligned numbers. A purchase with two prices (`over_contract`, below) has a row for each part:

| Column | Content | API field |
|---|---|---|
| Quantidade | `Quantity` in sacas | `items[0].quantity` |
| Preço | `Money` with `per="sc"`; "—" while Sem preço | `items[0].price_per_sack` |
| De onde vem o preço | by origin: "Lousa de {preço da lousa} (desde {data e hora}) mais adicional de {adicional}" (a `spot_price`: `spot_price.board_price`, `spot_price.board_price_effective_at`, `spot_price.premium`) · "Lousa de {…} mais adicional do contrato de {adicional}" (a contract a fixar: `items[0].board_price`, `items[0].board_price_effective_at`, `contract_premium`) · "Preço do contrato" (`contract_pricing` is `fixed`) · "—" (no price) | `spot_price`, `items[0]`, `contract_*` |
| Valor | `Money` | `items[0].value` (and `value` of the purchase) |

**Two prices** (`purchase-form.md`, "The sacks above a fixed-price contract"): the row "300,00 sc · R$ 110,00 / sc · Preço do contrato · R$ 33.000,00", the row "100,00 sc · R$ 120,00 / sc · Acima do contrato · R$ 12.000,00", and the total "Valor da compra · R$ 45.000,00" (`value`). The second row is `over_contract` (`quantity`, `price_per_sack`, `value`); the first is the rest of `quantity` and `value` at `over_contract.contract_price_per_sack`, and is absent when no sack is left for it. `items[0].price_per_sack` is then a rounded average and is not shown, except to who has no `contract:read`: `over_contract.quantity` and `value` come `null`, and the single row says "Preço médio". On a phone each part is a card, with the total under them.

Under it, when the price came from the lousa: "A lousa muda ao longo do dia. Esta compra guarda a que usou: se uma lousa nova for lançada depois, o preço dela não muda." (AC-5).

### Impostos retidos

Shown when the purchase has withholdings (`withholdings` is not empty). The **value of the purchase stays gross** (the grain costs the company the gross), and the producer's conta a pagar is the net:

| Row | Content | API field |
|---|---|---|
| Valor da compra | `Money`: the gross value; "—" while Sem preço | `gross_value` |
| Impostos retidos | `Money`: the sum of the amounts; "—" while Sem preço | `withheld_value` |
| A pagar ao produtor | `Money`: the net value; "—" while Sem preço | `net_value` |
| Mês do imposto | `mm/aaaa`: the month of the guide the tax is in (from the nota fiscal; it can differ from the purchase's date) | `competence` |

And a table, one row per tax:

| Column | Content | Alignment | API field |
|---|---|---|---|
| Imposto | the name the purchase copied | left | `withholdings[].name` |
| Percentual | the rate it copied ("1,63%", 7.3): a later change of the tax never changes it | right, `tabular-nums` | `withholdings[].rate` |
| Valor | `Money`; "—" while Sem preço (it is worked out when the price is defined) | right, `tabular-nums` | `withholdings[].amount` |
| Situação | the badge of 6.9: **Retido**, **Cancelado**, or **Revertido** | left | `withholdings[].status` (`withheld`, `canceled`, `reverted`) |

Under the table: "O imposto vai para a guia do mês. A companhia retém e paga." and, with a link for a member who may read it, "Ver os impostos retidos de {mm/aaaa}" (the month of `competence`). While **Sem preço**, a line says "O valor retido é calculado quando o preço for definido." When a withholding is **Revertido** (the purchase was undone after its month was paid), the line "A compra foi desfeita, ou deixou de reter o imposto, depois de a guia do mês ser paga, mesmo em parte. O valor continua nessa guia, para o contador compensar." explains it; a **Cancelado** one says "Saiu da guia do mês." in its `title`.

**Why the tax stayed in a month** (#172, slice 1). When `competence_pending` is not `null`, an `Alert` (`info`, `role="status"`, icon `Info`) sits under the table: the mark is its `AlertTitle` and the sentence its text. The list "Impostos retidos" uses the same marks and sentences (`taxMonthNotice` in `lib/withholdings.ts`). `{mes}` is `competence`, `{nota}` is `competence_pending`:

| `competence_pending_reason` | Mark | Sentence |
|---|---|---|
| `held_leaving_settled`, `emptying_settled_month` | Mantida no mês já pago | "O imposto desta compra continua em {mes}, porque a guia desse mês já tinha pagamento. Pela nota, o mês seria {nota}." |
| `held_entering_settled` | Não mudou de mês | "O imposto desta compra continua em {mes}, porque a guia de {nota} já tinha pagamento. Pela nota, o mês seria {nota}." |
| `held_installments` | Não mudou de mês | "O imposto desta compra continua em {mes}, porque as parcelas da guia desse mês não deixam tirar o valor. Acerte as parcelas e simule de novo." |
| `held_period_closed`, one of the two months closed now | Mês fechado | "O imposto desta compra continua em {mes}, porque um dos dois meses, {mes} ou {nota}, está fechado. O dono precisa reabrir o mês e simular a mudança." |
| `held_period_closed`, both open now (reopened) | Passa para {nota} | the sentence of `awaiting_recompute` |
| `held_period_closed`, for who can't read the months (`account:read`) | Não mudou de mês | "O imposto desta compra continua em {mes}, porque um dos dois meses, {mes} ou {nota}, estava fechado. Com os dois abertos, o dono simula a mudança." (*proposed*) |
| `awaiting_recompute` | Passa para {nota} | "Pela nota, o mês é {nota}. Falta o dono confirmar a mudança." |
| any other | Passa para {nota} | "As notas fiscais indicam a competência {nota}, mas esta compra ainda não foi movida para lá." |

When `competence_pending` equals `competence` the purchase was undone, checked before the reasons, and the mark is always "Compra desfeita": with the guide paid, "Esta compra foi desfeita, mas a guia de {mes} já foi paga, então o valor continua no mês. Confira com o contador."; with `held_installments`, "Esta compra foi desfeita, mas as parcelas da guia de {mes} não permitem tirar o valor. Acerte as parcelas e simule de novo." (*proposed*); any other, "Esta compra foi desfeita depois que o mês {mes} fechou, e o valor continua na guia do mês." and what is left: closed now, "O dono precisa reabrir o mês e simular a mudança."; reopened, "O mês já foi reaberto: falta o dono confirmar a mudança."; not known, "Com o mês aberto, o dono simula a mudança." (*proposed*).

The server keeps the reason until the owner applies the change: reopening a month or undoing a payment does not erase it. So whether a month is closed is read now, from `GET /period-closes/months?year={aaaa}` (one read per year, only when a purchase on the screen has `held_period_closed`), and the payment is told in the past ("já tinha pagamento"): the simulation says what holds today.

**A tax on more than one guide of the month** (#155) has its own notice under this one: `guides-history.md`, section 3.

**Correcting the month** (#172, slice 2). While the mark shows, the owner has "Simular a mudança" (`outline`) under the sentence; anyone else reads "Só o dono pode corrigir o mês do imposto.", with no button. It is the simulation of "Funrural deste mês" (`period-close-month.md`) for this purchase alone: one call, nothing saved. Under the alert, `role="status"`:

- "Guias que mudam" (Guia, Antes, Depois, Diferença) and "Guias que não serão alteradas" (Guia, Hoje, Pelo recálculo, Diferença, Motivo), with the texts of that page; a closed month says "Há um mês fechado nesta mudança. Reabra-o e simule de novo." (*proposed*). Below 768 px each guide is a list item with its values as pairs.
- No guide changes: "Nenhuma guia muda. Não há o que corrigir nesta compra."; only the month written in the purchase: "Nenhuma guia muda de valor. Só o mês registrado na compra é acertado."
- "Aplicar a mudança", only when there is something to apply, opens a `ConfirmDialog`: "Aplicar a mudança do mês?", with the text of that page. It sends exactly what was simulated. Success: toast "Mês do imposto corrigido.", the purchase is read again, the alert goes away, and the focus goes to the heading "Impostos retidos". A refusal (`recompute_plan_changed` when something was saved after the simulation) stays in the dialog, and nothing changes. After a refusal or a lost answer the purchase is read again behind the dialog: if the change had already been saved, the alert goes away, and closing the dialog takes the simulation away too.
- The simulation failed: `ErrorAlert` with the API's message and "Tentar de novo".

**Correcting a month already paid** (#172, slice 5; owner only). The simulation above never changes a guide with a payment. When a reason could free it, the owner goes on from the same result. The month's page has the same step (`period-close-month.md`). The texts of this part are *proposed*, except the API's and the ones already on the page.

*When it appears.* Under "Guias que não serão alteradas", the text "O dono pode corrigir mesmo assim, com um motivo. Simule antes: nada muda sem você confirmar." and the button "Corrigir mesmo com guia paga" (`outline`; 44 px and full width below 768 px). Only when the answer has `guides` and at least one holds:

| What is held | How the screen knows |
|---|---|
| a tax that would leave a partly paid guide, and fits in what it still owes | a guide with `held` > 0, `before.paid` > 0, `held` ≤ `before.open`, and no guide of the same tax and month with a higher `number` |
| a tax that would enter a month already paid | an item with `outcome` `held_entering_settled` |

In every other case (guide paid in full, amount that doesn't fit, newer guide, parcelas, closed month) the button is absent, because no reason frees it. The screen never decides by comparing the text of `notice`. Where `held` is above 0 and the button is absent, the guide's "Motivo" is the server's `notice`, so the owner knows why. `guides` comes only with the server's switches of the guides (`GUIDE_REVERSAL_ACTIVE` and `SECOND_GUIDE_ACTIVE`, off for now and turned on together). Without it nothing of this part is drawn and the page is the one of slice 2.

*The reason.* The button gives way, in place, to:

```
Motivo da correção
[ A nota do João é de dezembro.                      ]
[                                                    ]
Fica no histórico, com o seu nome.
[ Simular com o motivo ]  [ Voltar ]
```

- `Textarea`, 3 rows, required, no counter and no limit shown. Line breaks and repeated spaces become one space before sending (the API refuses line breaks).
- Empty: "Informe o motivo para mover meses já pagos." Above 10.000: "Use no máximo 10.000 caracteres." Both under the field, checked on the button. An API `invalid` on `note` goes to the same place.
- "Simular com o motivo" (`outline`, pending "Simulando…") asks the dry run again for the same purchases, with the reason. Nothing is saved. Another failure: `ErrorAlert` with the API's message and "Tentar de novo"; the reason stays.
- "Voltar" (`ghost`) closes the field; the normal result is still there.

*The result.* It takes the place of the normal result and its button. The field becomes the line "Motivo: {texto}" (`shortText`) with "Mudar o motivo" (`outline` `sm`), which brings the field back with the text and takes this result away, so what is applied always has the reason that was simulated. "Voltar à simulação sem motivo" (`ghost`) brings back the normal result.

```
Simulação com o motivo
2 guias mudam. Nada foi alterado ainda.
Motivo: A nota do João é de dezembro.   [ Mudar o motivo ]

Guias que mudam
  Funrural retido em 11/2026
                     Antes        Depois
  Original       R$ 489,00     R$ 489,00
  Estornado        R$ 0,00     R$ 163,00
  Pago           R$ 200,00     R$ 200,00
  A pagar        R$ 289,00     R$ 126,00

  Funrural retido em 12/2026
                     Antes        Depois
  Original       R$ 326,00     R$ 489,00
  Estornado        R$ 0,00       R$ 0,00
  Pago             R$ 0,00       R$ 0,00
  A pagar        R$ 326,00     R$ 489,00

[ Aplicar a mudança ]  [ Voltar à simulação sem motivo ]
```

- One list item per guide, named by `description`, with a small `Table` of three columns (the figure, "Antes", "Depois") and four rows. The same layout at every width: three short columns fit in 390 px with no sideways scroll, so there is no second version for the phone. Values are `Money`, right-aligned, `tabular-nums`; the "Depois" that changed is `font-medium`, and the two columns already say it in numbers.
- "Guias que mudam": the guides whose `before` and `after` differ. A guide that neither changes nor holds anything is not shown, though the server sends it.
- **The guide that will open** (`title_id` null): it has no `description` yet, so the screen writes the name its bill will have, from the tax, the month and the `number` ("Funrural retido em 11/2026 (guia 2)"), with the badge "Será aberta" (`outline`, icon `Plus`) and, under the table, "O vencimento aparece depois de aplicar. Ela pode já nascer vencida." Its "Antes" is R$ 0,00 in every row.
- "Guias que não serão alteradas": the guides with `held` > 0, each with its name, "Valor que fica: R$ 326,00" (`held`) and the server's `notice`, word for word ("R$ 326,00 não cabem no que falta pagar desta guia (R$ 289,00). A guia não muda. Confira com o contador.").
- An item with `held_period_closed` adds once, under that heading: "Há um mês fechado nesta mudança. Reabra-o e simule de novo."
- Nothing changes and nothing can be applied: "Mesmo com o motivo, nenhuma guia muda.", the kept guides with their reasons, and no "Aplicar a mudança".
- No guide changes but the purchase does: for an undone purchase (`resolved` null), "Nenhuma guia muda de valor. O imposto da compra desfeita continua na guia, como Revertido."; otherwise the text that exists ("Nenhuma guia muda de valor. Só o mês registrado na compra é acertado."). Both can be applied.

*The confirmation.* "Aplicar a mudança" opens the same `ConfirmDialog` (`default`), with:

> **Corrigir mesmo com guia paga?**
> 2 guias mudam:
> - Funrural retido em 11/2026: saem R$ 163,00, como estorno. A pagar: de R$ 289,00 para R$ 126,00.
> - Funrural retido em 12/2026: entram R$ 163,00. A pagar: de R$ 326,00 para R$ 489,00.
>
> O que já foi pago não muda. Não há botão para desfazer: o mês só muda de novo se o mês da nota fiscal mudar.
>
> [ Cancelar ] [ Aplicar a mudança ]

One line per guide that changes, of any month: what entered is the growth of `original`; what left is the growth of `reversed` ("saem {valor}, como estorno") or, when the guide shrinks in place, the fall of `original` ("saem {valor}"). One that opens: "Funrural retido em 11/2026 (guia 2): é aberta com R$ 97,80." One guide: "1 guia muda:". None: the text of the result takes the list's place. The reason is not repeated in the dialog.

*After applying, and refusals.*

| Case | What happens |
|---|---|
| Applied | toast "Mês do imposto corrigido."; the reason, the result and the mark go away; the purchase and its guides are read again; focus to the heading "Impostos retidos". The toast never carries the reason |
| 409 `recompute_plan_changed` | in the dialog: "Os dados mudaram desde a simulação. Simule de novo antes de aplicar." Nothing changed. Closing it takes the result away and brings the field back with the reason, focus on "Simular com o motivo" |
| 422 `period_closed` (today's month is closed: the reversal has today's date) | in the dialog: the API's message and "O estorno da guia leva a data de hoje. Nada foi alterado." The result and the reason stay, to try again after the month is reopened |
| One of the two months is closed | not freed by a reason: the button is absent; the sentences that exist say to reopen it |
| 403 (no longer the owner) | the API's message in the dialog or in the `ErrorAlert`; nothing changed |
| Lost answer | as in the normal correction: the purchase is read again behind the dialog |
| Not the owner | "Só o dono pode corrigir o mês do imposto.", as today; no button, no field |

*Accessibility.* Opening the field puts the focus in it; "Voltar" gives it back to "Corrigir mesmo com guia paga"; "Mudar o motivo" puts it in the field. After simulating, the focus goes to the `h3` "Simulação com o motivo" (`tabIndex={-1}`), and a `role="status"` that is always in the page says only the line under it ("2 guias mudam. Nada foi alterado ainda."; with kept guides, "1 guia muda e 1 fica como está. Nada foi alterado ainda."). The tables are outside the status, so they are not read out whole. "Guias que mudam" and "Guias que não serão alteradas" are `h4`; each table has a hidden `caption` with the guide's name, `th scope="row"` and `scope="col"`. An error in the field has `aria-invalid` and `aria-describedby`, and takes the focus. What changes, opens or stays is always said in words.

The button "Mudar os impostos retidos" (`outline` `sm`, owner or `purchase:update` and `withholding_tax:read`) sits in the section's header and goes to `purchase-withholding-form.md`. It is disabled with the reason "A conta a pagar desta compra já tem baixa. Estorne as baixas para mudar os impostos." when `title_has_settlements` is true, and absent on a Cancelada or Desfeita purchase. A purchase with **no** withholdings shows no section; the same button is in the menu "Mais ações" for the cases where a tax should be added.

### No financeiro e no estoque

| Label | Content | API field |
|---|---|---|
| Conta a pagar | the description as a link to `/financeiro/contas-a-pagar/{title_id}`, "vence em {title_next_due_on}" (or "{title_installments_count} parcelas") and the situation badge (`title_status`, with the mark Vencida when `title_overdue`); "Ainda não há: ela nasce quando o preço for definido." while Sem preço; when Cancelada, the reversed conta with the badge "Estornada", or "Nada a pagar: a compra foi cancelada." when the API sends no `title_id` | `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, `title_has_settlements` (all `null` without a conta) |
| Movimento | "Ver o movimento" (a link to `/estoque/movimentos/{stock_movement_id}`, with `movement:read`); "Aguardando o estoque" while it does not exist | `stock_movement_id` |

With an advance to deduct from the conta (`title_advance_available`), "Abater adiantamento" (`outline`, `sm`) under it: `contract-advances.md`, section 5. The dialog opens by itself once after "Registrar compra", when the conta appears.

### Notas fiscais

The block `OperationInvoices` (`components/shared`, specified in `screens/fiscal/issue-invoice-dialog.md`), for `operation="purchase"`: the notes the company received about this purchase (the producer's note, for example) and the button "Anexar nota" (owner or `invoice:create`), which opens `screens/fiscal/invoice-attach-form.md` with the purchase already set as the link. The producer issues the note of what he sells and not every purchase has one, so an empty block says only "Nenhuma nota anexada a esta compra." When the note is not linked to the purchase but is on its bill, the block says where: "A nota está na conta a pagar desta compra." and the link "Ver a conta a pagar" (`title:read`); "Anexar nota" stays. The page knows it from the purchase's `late_note` or, with `title:read`, from the bill's `indicators.missing_invoice: false`; a reversed bill is not asked, because it never counts as missing a note. Nothing is said while that is being read. A purchase registered from a note (`fiscal_note`) and not canceled has its note on the way: until the list brings it, the block says "Ligando a nota 4821…", never that there is none (`issue-invoice-dialog.md`). The block is drawn for a member who is an owner or holds `invoice:read` or `invoice:create`.

### Como corrigir

| Situation | Text | Action |
|---|---|---|
| Sem preço | "Defina o preço para gerar a conta a pagar. Se a compra foi registrada por engano, estorne." Each half is asked of who can: "Peça a quem pode definir o preço para gerar…" without `purchase:update`, "…peça a quem pode estornar." without `movement:create` | "Definir preço" (`outline`: the primary one is in the status block), "Estornar compra" (`outline`, `text-destructive`) |
| Precificada | "Se esta compra foi registrada por engano, você pode estornar. O estoque volta ao que era e a conta a pagar fica como Estornada. Para mudar o preço ou a quantidade, estorne e registre a compra de novo. Para mudar só os impostos retidos, use “Mudar os impostos retidos” enquanto a conta a pagar não tem baixa." Who can't reverse and register again (`movement:create`, `purchase:create` and what the form reads) sees "…peça a quem pode estornar e registrar a compra de novo." | "Estornar compra" |
| Precificada, and the conta has a baixa | the text above and, in an `Alert` (warning): "A conta a pagar desta compra tem baixa. Estorne a baixa antes: com baixa, a compra não é desfeita." and the link "Ver a conta a pagar" | "Estornar compra" stays available |
| Cancelada | "Nada a corrigir: esta compra não vale. Registre outra, se for o caso." | "Registrar compra" (`outline` link, as in the status block) |
| Desfeita | "Estorne as baixas da conta a pagar." | "Ver a conta a pagar" |

## Dialog: Definir preço

```
+--------------------------------------------------------------+
| Definir o preço da compra de Soja                       [x]  |
| Magno · 100,00 sc · 08/03/2026 às 11:00                      |
|                                                              |
| (•) Pela lousa do dia      ( ) Por um contrato               |
| Lousa usada                                                  |
| Lousa usada: R$ 120,00 · em vigor às 11:00 de 08/03/2026     |
| Adicional por saca                                           |
| [ R$ 0,00 ] por saca                                         |
| Vencimento                                                   |
| [ 17/03/2026 ]                                               |
| A conta a pagar vence em 17/03/2026: 5 dias úteis depois de  |
| hoje, o prazo padrão da companhia.                           |
|                                                              |
| Preço: R$ 120,00 / sc · Valor: R$ 12.000,00                  |
| Para dividir a conta a pagar em parcelas, edite a conta      |
| depois.                                                      |
|                                                              |
|                     [ Cancelar ] [ Definir preço ]           |
+--------------------------------------------------------------+
```

The fields are the price block of `purchase-form.md` ("Pela lousa do dia" or "Por um contrato", the lousa used, the adicional, the contract), for this purchase's producer, product, harvest, and date; the same messages, errors, and due-date lines, and the field "Vencimento" of `default-term.md` (only "Pela lousa do dia"; the term counts from today, because the price is given now). With `purchased_at`, the description is "João Exemplo · 100,00 sc · 08/03/2026 às 11:00" and the lousa is the read-only line of that moment; without it, the description has only the date and the lousa is chosen among the entries of the day, as in "The lousa used" of `purchase-form.md`. There is no date or time field here, so with no lousa at that moment the submit says only "Lance a lousa." Two things differ in the dialog. "Lançar lousa", offered when no lousa is in effect (or when the API answers `board_price_missing`), is a **link** to `/comercial/lousa?produto={id}`, not a second dialog on top of this one; and a purchase without a harvest has "Por um contrato" disabled (contracts are of a harvest) and the dialog cannot choose a harvest, so its note reads "Contratos são de uma safra, e esta compra não tem safra." (Q107). The announcements are those of the form ("Campos da lousa mostrados", "Campos do contrato mostrados"). `sm:max-w-lg`. The API has no way to clear a price choice and a pending purchase has none to clear, so the dialog has no "Tirar a escolha atual" button (removed: it assumed a `PATCH` that sends the price as none, which the API does not take).

| Action | What it does | Call |
|---|---|---|
| Definir preço (submit; pending "Salvando…") | on 200 the dialog closes, toast "Preço definido.", the page asks for the purchase again and shows the new block (and the conta); with an advance to deduct from the new conta, "Abater adiantamento" opens (`contract-advances.md`, section 5) | `PATCH /purchases/{id}` with **one** of `spot_price: { board_price_id, premium }` (both optional: the lousa in effect at the end of the purchase's date, and no adicional) with `due_on` (the date shown), or `contract: { contract_id, board_price_id }` (`board_price_id` only for a contract a fixar); both together is a 422 `invalid` on `contract`, neither changes nothing; never `purchased_at`: any other field is a 400 (`finance_purchase_update`). Above a fixed-price contract, also `price_per_sack`, `over_contract_quantity` and `confirm_over_contract` (`purchase-form.md`) |
| Cancelar, `X`, Esc | closes with no question | none |

Errors: `purchase_not_pending` ("Esta compra já tem preço ou foi cancelada.") as an `Alert` destructive inside the dialog with the button "Atualizar"; `board_price_missing`, `board_price_not_in_effect`, `contract_mismatch`, `contract_harvest_mismatch`, and `contract_closed` under their fields, as in the form; 409 `conflict` (the purchase or the contract changed at the same time) as an `Alert` with "Atualizar"; the rest as in section 9.

## Estornar compra

Opens the `ReverseMovementDialog` (kind "purchase") of `screens/inventory/movement.md`, on the purchase's movement, with its sentences about what the financeiro does. The dialog is the same one the movement's page uses, and asks the required "Motivo do estorno". When the conta has a baixa the dialog adds the warning of "Como corrigir". On success the page reloads: the badge becomes Cancelada (or Desfeita), and focus goes to the status block's heading. Call: `POST /movements/{id}/reverse` (inventory, reverse movement).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the purchase with its item, the lousa entry, the contract, the conta, and the movement | `GET /purchases/{id}` (`finance_purchase_get`) |
| Definir preço | the dialog above | `PATCH /purchases/{id}` |
| Estornar compra | the dialog above | `POST /movements/{id}/reverse` |
| Simular a mudança; Aplicar a mudança (owner) | the month of the tax, in "Impostos retidos" | `POST /purchase-withholdings/recompute-competence` with `purchase_ids: [id]`: `mode: "dry_run"`, then `mode: "apply"` with the simulation's `plan_digest` |
| Corrigir mesmo com guia paga; Simular com o motivo (owner) | the month of the tax, moving what a payment held | the same route with `purchase_ids: [id]`, `force: true` and `note`: `mode: "dry_run"`, then `mode: "apply"` with the same `force` and `note` and that simulation's `plan_digest` |
| Atualizar (after the wait ran out) | asks the purchase again | `GET /purchases/{id}` |
| Ver o movimento; Ver a conta a pagar; Ver histórico | navigate | none |
| Anexar nota; ver as notas da compra | the block "Notas fiscais" | `GET /invoices?operation=purchase&operation_id={id}&direction=received`; the attach form (fiscal) |

## What the response carries

As built (flat names; Q34 and Q37 answered):

| Part | Fields |
|---|---|
| Purchase | `id`, `producer_id`, `producer_name`, `product_id`, `product_name`, `harvest_id`, `harvest_name` (both `null` for sem safra), `quantity`, `purchased_on`, `purchased_at` (`null` when unknown), `status`, `stock_movement_id` (`null` until the grain moved), `rejection_code` (when the stock refused), `producer_note` (`null` when it was never asked), `value`, `created_at` |
| Price | `spot_price: { board_price_id, board_price, board_price_effective_at, premium }` or `null`; `contract_id`, `contract_number` (`null` without a number), `contract_kind`, `contract_partner_name`, `contract_quantity`, `contract_pricing`, `contract_price_per_sack`, `contract_premium`, `contract_payment_modality` (all `null` without a contract) |
| Item (one) | `items[0]`: `quantity`, `price_per_sack`, `board_price_id`, `board_price`, `board_price_effective_at`, `value` |
| Above the contract | `over_contract: { contract_price_per_sack, price_per_sack, quantity, value }`, only with two prices (`quantity` and `value` are `null` without `contract:read`) |
| Conta | `title_id`, `title_description`, `title_amount` (the **net** value when taxes were withheld), `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, `title_has_settlements` (all `null` without one) |
| Taxes and values | `withholdings` (`tax_id`, `name`, `rate`, `amount`, `status`), `gross_value`, `withheld_value`, `net_value` (the last three `null` while Sem preço), `competence`, `competence_pending`, `competence_pending_reason` (both `null` while no other month waits) |
| Broker | `commission` (`id`, `value`, `status`), or `null` (no commission, or a caller without `commission:read`) |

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

360 px as above. Dialogs are full width at the bottom, with rounded top corners and stacked footers (6.4). The menu opens as a normal dropdown with items at least 44 px high.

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

From `docs/product/features/month-correction.md`: AC-9 to AC-15, in "Correcting a month already paid".

From `docs/product/features/contract-broker.md`: AC-3 (a purchase under a contract with a broker earns a commission) and AC-7 (an undone purchase cancels it) are the row "Comissão do corretor" and the list `commissions.md`.

Derived from the finance rules: a purchase is priced when its item has a price and then generates its payable; `purchase update` only while Pending (`purchase_not_pending`); a purchase is undone by reversing its movement, and the conta is removed, or kept with the purchase marked Reverted when it has a baixa; a purchase is never removed.

## Open points

- `stock_movement_id` and `rejection_code` (Q37) and the flat names and the conta fields (Q34) are answered by the API as built. A conta kept by an undone purchase (Q38) is open in `design-system.md`, 14.2.
- The module's docs add the way to undo a paid purchase: estornar the baixa first, which the "Como corrigir" row already says.
- The purchase's response carries `commission` only for a caller with `commission:read` (Q121, decided in the backend docs), so the row needs no check on the screen. A purchase keeps a tax that was deactivated later when its taxes change (Q114, decided; `purchase-withholding-form.md`).
