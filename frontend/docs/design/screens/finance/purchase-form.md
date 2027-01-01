# Registrar compra

**Route:** `/comercial/compras/nova` (optional `contrato`, `produtor`, `produto`, `safra`, `ticket`, `nota` in the URL) · **Layout:** App · **Users:** the grain buyer and the office clerk, at the counter and by phone (a producer calls to fix part of a contract), the owner · **Permission to open:** owner or `purchase:create`; the pickers need `partner:read`, `product:read`, `harvest:read`, and, for the price, `board_price:read` and `contract:read`; the installments' conta needs nothing more · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Purchase, Purchase and Sale usecases), `backend/crates/finance/docs/board-price-and-settings.md` (BoardPrice), `backend/crates/finance/docs/contracts.md` (Contract), `backend/crates/finance/docs/stock-and-pricing.md` (A producer's grain is one balance, Registering a purchase, Pricing, Titles, Examples), `docs/product/features/contract-payment-modalities.md` (AC-2, AC-4 to AC-6, AC-8, AC-11). Contract: `src/infra/http/purchase.rs` (`finance_purchase_register`) and `board_price.rs` (`finance_board_price_list`). Patterns: `design-system.md` 6.3, 6.12 (finance pickers), 6.13, 6.14, 7.1, 7.2, 7.5, 8, 9.

## Purpose

Register the purchase of grain a producer already has in the warehouse: who, what, from which harvest, how much, when, at what price, and how it is paid. In one step the system prices it, makes the conta a pagar, and moves the grain from the producer's balance to the company's own stock.

The price is the heart of the screen, and the form offers exactly the three ways the business has:

1. **Pela lousa do dia:** the lousa in effect plus an adicional that the clerk types (zero when there is none).
2. **Por um contrato:** the producer's open purchase contract for this product and this harvest. A fixed price takes the contract's price; a contract a fixar takes the lousa in effect plus the contract's adicional, and the purchase **is** the fixation (AC-4).
3. **Definir depois:** the purchase is registered without a price and waits (Sem preço); the grain already moves.

The lousa is never chosen: the form takes the last one posted, whatever the purchase's date and time (CVR-05). The sections "Free price" and "The sacks above a fixed-price contract", at the end, win over what the text before them says of the lousa of a moment.

**The taxes withheld** (`docs/product/features/purchase-tax-withholding.md`, `backend/crates/finance/docs/withholdings.md`) come between the price and the payment. The company withholds some taxes from what it pays the producer (the Funrural, today) and pays them to the government itself. Each active tax starts checked or not by the producer's own setting ("retido na nota" or "na folha") or, without one, by the tax's default; the clerk can change it for this purchase. The **gross value stays** what the grain costs; the producer's conta a pagar is the **net value**, the gross minus what was withheld, and the parcelas must add up to it. A company that registered no active tax sees none of this: the block and the extra lines of the "Resumo" are absent.

**The producer's note** (user, 2026-12-29, FIS-P1) comes before the taxes, because the company withholds only on a purchase that has one. The question "A compra tem nota do produtor?" starts with nothing chosen and must be answered. Without a note nothing is withheld: the taxes leave the form, the producer is paid the gross value, and the clerk must press "Confirmar que não haverá retenção de Funrural" before saving.

```mermaid
flowchart TD
    A["Produtor, produto, safra, quantidade, data e hora"] --> B{"Preço"}
    B -->|"Pela lousa do dia"| C["Lousa do horário + adicional"]
    B -->|"Por um contrato"| D{"Contrato"}
    D -->|"Preço fixo"| E["preço do contrato"]
    D -->|"A fixar"| F["Lousa usada + adicional do contrato (é a fixação)"]
    B -->|"Definir depois"| G["compra sem preço"]
    C --> H["Como pagar: uma conta no vencimento, ou parcelas"]
    E --> H
    F --> H
    G --> I["POST /purchases"]
    H --> I
    I -->|"201"| J["/comercial/compras/{id}: o estoque move o grão (6.13)"]
    I -->|"422 purchase_above_balance"| K["recusa na quantidade, com o que fazer"]
    I -->|"422 board_price_missing"| L["erro na lousa, com o atalho Lançar lousa"]
```

## Layout

A spot purchase, desktop:

```
+------------------------------------------------------------------+
| Compras de grão / Registrar compra                               |
|                                                                  |
| Registrar compra                                                 |
|                                                                  |
| A compra                                                         |
| Produtor                           Produto                       |
| [ João da Silva           v ]      [ Milho                 v ]   |
| Safra                              Data da compra   Hora da compra |
| [ Milho 2025 · 600,00 sc  v ]      [ 09/03/2026 ][cal]  [ 11:00 ] |
|                                      A compra usa a última lousa lançada. |
| Quantidade                                  Disponível: 600,00 sc |
| [ 360,00 ] [ sc v ]  (21.600 kg)                     Usar tudo   |
|                                                                  |
| O preço                                                          |
| (•) Pela lousa do dia   ( ) Por um contrato   ( ) Definir depois |
| Lousa usada                                                      |
| Lousa usada: R$ 59,00 · em vigor às 11:00 de 09/03/2026          |
| Adicional por saca                                               |
| [ R$ 2,00 ] por saca                                             |
|                                                                  |
| Nota do produtor                                                 |
| A compra tem nota do produtor?                                   |
| (•) Sim, a nota já está aqui                                     |
| ( ) Sim, a nota ainda vai chegar                                 |
| ( ) Não tem nota                                                 |
|                                                                  |
| Impostos retidos                                                 |
| [x] Funrural · 1,63%                                             |
|     Padrão do produtor: retido na nota.                          |
|                                                                  |
| O pagamento                                                      |
| (•) Uma conta no vencimento    ( ) Parcelar                      |
| Vencimento                                                       |
| [ 16/03/2026 ]                                                   |
| A conta a pagar vence em 16/03/2026: 5 dias úteis depois da      |
| compra, o prazo padrão da companhia.                             |
|                                                                  |
| Resumo                                                           |
|   Preço                 R$ 61,00 / sc  (lousa R$ 59,00 + adicional R$ 2,00) |
|   Valor da compra       R$ 21.960,00                             |
|   Funrural (1,63%)      − R$ 357,95                              |
|   A pagar ao produtor   R$ 21.602,05                             |
|   Vencimento            16/03/2026                               |
| Vai para a guia do mês: R$ 357,95.                               |
|                                                                  |
|     [ Cancelar ] [ Registrar e adicionar outra ] [ Registrar compra ] |
+------------------------------------------------------------------+
```

With "Não tem nota", the block "Impostos retidos" gives way to this, inside "Nota do produtor":

```
| (•) Não tem nota                                                 |
| +--------------------------------------------------------------+ |
| | O produtor recebe o valor cheio da compra: R$ 21.960,00.     | |
| | Nada vai para a guia do mês.                                 | |
| | [ Confirmar que não haverá retenção de Funrural ]            | |
| +--------------------------------------------------------------+ |
```

`max-w-2xl`. Six blocks divided by `h2` and a `Separator`: "A compra", "O preço", "Nota do produtor", "Impostos retidos" (absent when the company has no active tax or the purchase has no note), "O pagamento", and "Resumo". "Produtor" and "Produto", "Safra" and the pair "Data da compra" and "Hora da compra" share a row from 768 px; the pair stays side by side at 360 px too (`grid grid-cols-2 gap-4`, top aligned; `sm:max-w-sm` in the form of a locked contract). The "Resumo" is a `dl` (not a card): it repeats what the clerk typed as the number that will be saved, so they can check the price and the value against the paper before registering.

Chosen "Por um contrato" (a contract a fixar), the price block becomes:

```
| O preço                                                          |
| ( ) Pela lousa do dia   (•) Por um contrato   ( ) Definir depois |
| Contrato                                                         |
| [ Contrato de compra 004/2026 · Ana · Soja 2025/26 · A fixar v ] |
| Falta entregar 500,00 sc. Adicional do contrato: R$ 1,00 / sc.   |
| Lousa usada                                                      |
| Lousa usada: R$ 120,00 · em vigor às 11:00 de 10/03/2026         |
```

With a fixed-price contract the block shows the contract's price read-only: "Preço do contrato: R$ 60,00 / sc." When the purchase passes what is left of it, the sacks above may have another price ("The sacks above a fixed-price contract", at the end).

Phone (360 px): one column; the three price options stack as 44 px rows; the quantity's unit `Select` sits beside the number; "Resumo" sits right above the sticky bar.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `FieldSet`, `PartnerCombobox`, `ProductCombobox` (grain), `HarvestSelect` (with "Sem safra" and the producer's balance in each harvest), `QuantityInput`, `DateInput`, `TimeInput`, `RadioGroup` (price and payment, bordered options), `BoardPriceSelect`, `ContractSelect`, `MoneyInput`, `WithholdingTaxesField` (specified in `purchase-withholding-form.md`), `InstallmentsField` (6.14), `Button` (`link`: "Usar tudo", "Lançar lousa"), `Alert`, `LabeledValue`, `FormActions`, `Skeleton`, `Spinner`, and the dialog of `board-prices.md` ("Lançar lousa").

## Fields

"Grain" below is a product of the `grain` category. The unit of the quantity is `sc` by default (7.2, finance).

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Produtor | `PartnerCombobox` (every partner, Q31) | yes | the URL's `produtor`, or the contract's partner; an id the registry does not find clears the field | "Escolha o produtor." | `producer_id` |
| Produto | `ProductCombobox` limited to grain | yes | the URL's `produto`, or the contract's; an id the registry does not find clears the field (and the harvest with it) | "Escolha o produto." · from the API: `product_not_grain` | `product_id` |
| Safra | `HarvestSelect` of the product's crop, with "Sem safra" last; each option shows the producer's balance in it ("Milho 2025 · Disponível: 600,00 sc", needs `stock_balance:read`). Disabled until the product is chosen | yes (a harvest or "Sem safra") | the URL's `safra` or the contract's (it counts only together with `produto`; `safra=sem` opens the form on "Sem safra", which is how "Registrar compra" leads here from a refused purchase that had no harvest; any other id the registry does not find clears the field); else the harvest with the producer's largest balance above zero, marked "Sugerida" until the person chooses, the suggested one again too. The suggestion is only ever a harvest: "Sem safra" is never suggested, not even when it holds the producer's largest balance, so the field is never silently "Sem safra" (Q104) | "Escolha a safra ou marque Sem safra." · from the API: `harvest_crop_mismatch` | `harvest_id` (null for sem safra) |
| Quantidade | `QuantityInput`, `sc` by default (7.2); the kilos are shown beside it | yes | empty | "Informe a quantidade." · "A quantidade deve ser maior que zero." · "Use até 2 casas decimais." · from the API: `purchase_above_balance` | `quantity` (grams) |
| Data da compra | `DateInput` | yes | today | "Informe a data da compra." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." | `purchased_on` |
| Hora da compra | `TimeInput`, hh:mm, 44 px below 768 px; help "A compra usa a última lousa lançada." | yes | now, in Brasília | "Informe a hora da compra." · "Hora inválida. Use hh:mm." · "A data e a hora da compra não podem estar no futuro." (a moment typed after now) · from the API: `invalid` on `purchased_at` | `purchased_at`, sent for the three ways of pricing, "Definir depois" included |
| Preço | `RadioGroup`: "Pela lousa do dia", "Por um contrato", "Definir depois" | yes | "Por um contrato" when the URL has `contrato`; else "Pela lousa do dia" | "Escolha como a compra será precificada." | the shape of the price (below) |
| Lousa usada | read-only text (below) | yes (lousa and contract a fixar) | the entry in effect at the purchase's moment | "Lance a lousa ou mude a data ou a hora." · "A lousa ainda não foi carregada." · from the API: `board_price_missing`, `board_price_not_in_effect` | `spot_price.board_price_id` (the contract case: `contract.board_price_id`); both are optional in the API, but the form always sends the one shown |
| Adicional por saca | `MoneyInput` with the addon "por saca", zero allowed | yes (lousa) | R$ 0,00 | "Informe o adicional. Use R$ 0,00 se não houver." | `spot_price.premium` (cents; optional in the API, where it defaults to 0) |
| Contrato | `ContractSelect`: the producer's open purchase contracts for the product and the chosen harvest | yes (contract) | the URL's `contrato`; else, once the producer is chosen, the only open contract when there is exactly one (preselected only while the field is empty, so the person's own choice is never replaced); a `contrato` the registry does not find is dropped and the form opens as a common purchase | "Escolha o contrato." · from the API: `contract_harvest_mismatch`, `contract_mismatch`, `contract_closed` | `contract.contract_id` |
| A compra tem nota do produtor? | `RadioField`: "Sim, a nota já está aqui", "Sim, a nota ainda vai chegar", "Não tem nota" | yes | nothing chosen | "Diga se a compra tem nota do produtor." · from the API: `invalid` on `producer_note` | `producer_note`: `with_note`, `note_to_come` (the form asks no date of the note), `without_note` |
| Confirmar que não haverá retenção de Funrural | `Button` with `aria-pressed` (outline; pressed: secondary with a check). Only with "Não tem nota"; a change of the answer or of the producer undoes it (the taxes depend on the producer, not on the product) | yes, when shown | not pressed | "Confirme que não haverá retenção de Funrural." | none |
| Impostos retidos | `WithholdingTaxesField` (`purchase-withholding-form.md`): one `Checkbox` per active tax, each with the percentage and where its starting choice came from. Shown only after the producer is chosen, only when the company has an active tax, and (to be read) only with `withholding_tax:read` | no (none is valid) | the producer's own setting for each tax (`GET /producer-withholdings/{producer_id}`: "retido na nota" or "na folha"), else the tax's default | "Os impostos retidos somam 100% ou mais do valor da compra." (the sum of the checked rates reaching 100%) · from the API: `withholding_tax_inactive` | `withholding_tax_ids` (the whole list shown, empty when none) |
| Por que esta compra fica sem o imposto? | `WithholdingReasonField`: one line, no limit shown, right under the taxes, with "Pelo menos 10 caracteres. Os donos da companhia recebem um aviso com este motivo." Shown only while a tax the producer would have withheld is unchecked; never with "Não tem nota", which is its own reason (user, 2026-12-29) | while shown | empty | "Diga por que esta compra fica sem o imposto." · "Escreva o motivo com pelo menos 10 caracteres." | `withholding_reason` (sent only while shown) |
| Como pagar | `RadioGroup`: "Uma conta, no vencimento" and "Parcelar" | yes (when priced) | "Uma conta, no vencimento" | — | `installments` present or absent |
| Vencimento | `DateInput` (`default-term.md`), only with "Pela lousa do dia" and a single conta | yes | the company's term for producers, from the day of the purchase; that day without a term | "Informe uma data." · "Data inválida. Use dd/mm/aaaa." · "O vencimento não pode ser antes da data da compra." | `due_on`: the date shown, typed or not |
| Parcelas | `InstallmentsField` (6.14), expected total = the purchase's **net value** (the value of the purchase minus the taxes checked; the value itself when none is) | when "Parcelar" | one parcela | the messages of 6.14 · from the API: `installments_total_mismatch` ("O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos).") | `installments[]` |

**Rules the screen follows (the API enforces them):**

- **A purchase belongs to a harvest or to none,** and a contract belongs to one harvest: with "Sem safra", "Por um contrato" is disabled with the line "Contratos são de uma safra. Escolha a safra da compra." (AC-2). Only contracts of the chosen harvest are offered; the API refuses another (`contract_harvest_mismatch`, "A safra da compra ou da venda não é a safra do contrato.").
- **The balance:** a purchase never passes what the producer has in that harvest. With `stock_balance:read` the line "Disponível: 600,00 sc" shows under the quantity and, above zero, "Usar tudo" fills it; a quantity above it shows "O produtor tem 600,00 sc nesta safra." as a hint ("Ele deve 20,00 sc nesta safra." below zero; "sem safra" when none was chosen). The API decides ("More than the producer has", at the end). Without the permission the line is absent.
- **A contract's quantity:** a purchase above what the contract still has ("Falta entregar") shows a non-blocking line "Esta compra passa do que falta no contrato: {x} sc."; the API then asks for a confirmation ("The sacks above a fixed-price contract", at the end).
- **The installments** exist only when the purchase is priced at once; "Definir depois" hides the whole block. They replace the contract's own term: with a contract and "Parcelar", the line says "As parcelas que você definir valem no lugar do prazo do contrato."
- **The adicional of a contract a fixar** is the contract's, not typed: it is shown as text ("Adicional do contrato: R$ 1,00 / sc").
- **The producer's note:** with "Não tem nota" the block "Impostos retidos" is hidden, the request goes with `withholding_tax_ids: []` (also from a member who cannot read the taxes), and the parcelas must add up to the gross value. The taxes the clerk had checked come back if the answer changes to one of the "Sim". Before there is a price or a quantity the text is "O produtor recebe o valor cheio da compra, calculado quando houver preço e quantidade. Nada vai para a guia do mês."
- **The taxes** (the block "Impostos retidos"):
  - The form **always sends what it shows**: the list of checked taxes, empty when none, so the producer's setting changing meanwhile never changes what the clerk saw. A member who cannot read the taxes (`withholding_tax:read`) sends nothing, and the API applies the producer's own setting (AC-2, AC-3); the block then says "Os impostos do produtor serão retidos como o cadastro dele manda. Você não tem permissão para ver quais são." and the "Resumo" has no tax lines.
  - **Each amount** is `gross × rate ÷ 10.000`, rounded half up to the cent, for each tax on its own and never on another tax's amount; the net is the gross minus the amounts. The screen works it out as the backend does (`lib/units.ts`, next to `valueOf`) and shows it in the "Resumo"; the API's number is the one saved (AC-5, AC-6).
  - **Under 100%.** The rates of the checked taxes together must stay below 100%; at 100% or more the field says "Os impostos retidos somam 100% ou mais do valor da compra." and the net would not be above zero.
  - **"Definir depois"** keeps the block: the taxes are chosen now and copied with their rates, and the amounts are worked out when the price is defined (AC-9). The "Resumo" then says "O valor retido é calculado quando o preço for definido."
  - **A contract a fixar** (a fixation) withholds the same way; the contract's own margin stays gross (AC-10).
  - The taxes can be changed later while the producer's conta has no baixa (`purchase-withholding-form.md`).

### The moment of the purchase

| State | When | Shown | Lousa picked | Sent `purchased_at` |
|---|---|---|---|---|
| Automatic | time never typed and date is today | today and the current minute, refreshed when the minute turns, up to a second late (not while the time has the focus, so the caret never moves, except at midnight, when date and time turn together) | the latest entry of the day | the exact instant of the click, never before the start of the entry shown |
| Typed | time typed | what was typed | the latest entry with `effective_at` at or before the moment | that moment, with the Brasília offset |
| Past date | date typed other than today, time not typed | time empty | none yet | nothing: the time is required |
| Incomplete | the date is not a date or the time not a time | as typed | none | nothing |

- **"Now" is the server's.** The screen corrects the device's clock with the `Date` header of a small file of the app itself, read when the form opens, every 5 minutes, and when the window gets the focus. Each reading uses an address of its own and adds the `Age` header when there is one, so an answer kept by a cache on the way never gives an old time. The estimate is up to a second or so ahead, never behind, so a lousa posted seconds ago is not missed; the API accepts up to 5 minutes ahead and saves its own time. When the header can't be read, the device's clock is used.
- Automatic `purchased_on` is the Brasília day of the instant sent. A date the person never typed follows the day after midnight, and "future" is checked when the form is sent, not when it was opened.
- **The API refuses the automatic moment** (a device's clock far ahead): nothing is saved; under "Hora da compra", the API's message and, only when the time was not typed, "Confira o relógio deste aparelho ou digite a hora da compra." The form never sends again without the time.
- **Lost answer:** see "Sending again".
- "Registrar e adicionar outra" keeps the date; the time goes back to never typed (today: automatic again; a past date: empty). A typed hour is never carried to the next purchase.

### The lousa used (`BoardPriceSelect`)

The lousa in effect at a moment is the product's entry with the latest start at or before that moment (`BoardPrice` in the module). The field shows it as one read-only line:

| Case | What the field shows |
|---|---|
| An entry at the moment (one or several in the day) | "Lousa usada: R$ 120,00 · em vigor às 11:00 de 10/03/2026" (the purchase's hour, not the lousa's start) |
| Date or time incomplete | muted text "Informe a data e a hora para ver a lousa."; price and value "—"; on submit only the error of the date or the time |
| No entry at the moment (also when all of the day's start later) | `Alert` (warning) inside the field: "Não há lousa de {produto} em vigor nesse momento." ("Não há lousa deste produto em vigor nesse momento." while the product's name is not known) and the button "Lançar lousa" (owner or `board_price:create`), which opens the dialog of `board-prices.md` on this page; when it succeeds, the field is fetched again and takes the new entry if it is in effect at the purchase's moment (otherwise the warning stays). Without the permission: "Peça a quem lança a lousa." In both cases the submit is blocked: "Lance a lousa ou mude a data ou a hora." Inside the "Definir preço" dialog of `purchase.md` the button is a link to `/comercial/lousa?produto={id}` instead (a second dialog would stack on the first) |
| Loading, or the list failed | a skeleton with the hidden text "Carregando…"; on a failed read, a button "Não foi possível carregar. Tentar de novo." that asks again. On submit, with no lousa read yet: "A lousa ainda não foi carregada.", also in the "Definir preço" dialog when the purchase has a time; when the read ends, the text gives way to the lousa or to the warning's |

The entries come from `GET /board-prices?product_id={id}&in_effect_on={purchased_on}` (the entries in effect at some moment of that day in Brasília time), read again only when the product or the date changes; the screen picks the entry by comparing instants. The entry's price is copied into the purchase and never changes after (AC-5): `purchase.md` shows it. An error of the lousa focuses the line. A lousa that changed with the form open updates the line, the price and the "Resumo" as soon as it is read.

A purchase without a time (registered before the field existed), only in the "Definir preço" dialog of `purchase.md`, keeps the choice: a `Select` of the day's entries, oldest first ("R$ 118,00 · até 08:00 (vinda do dia anterior)", "R$ 120,00 · das 08:00 às 14:00", "R$ 121,50 · desde 14:00 (a última do dia)", or "(em vigor agora)" when the date is today), with the last one preselected and "Se o preço foi combinado em outro horário do dia, escolha a lousa daquele horário." under it; with one entry, the text "Lousa usada: R$ 120,00 · desde 08:00 de 09/03/2026".

### The summary and the due date

"Resumo" is computed on the screen as the backend does (7.1, `valueOf`): the price per saca is the entry's price plus the adicional; the value is `quantity × price ÷ 60.000` rounded half up. It is a `dl` with two rows, **Preço** and **Valor**, and a last one, **Vencimento**: the date of the field above, or the sentence of the due line for "Definir depois" (absent with a contract or parcelas, whose line is right above). **With taxes checked** (and a price), "Valor" is called **Valor da compra** and is followed by one row per checked tax ("{nome} ({percentual}%)", the amount with the minus sign, `text-destructive` not used: the sign and the word carry it) and a last row, **A pagar ao produtor**, the net value. A company or a purchase with no tax checked keeps the two-row summary of before. The price row carries its detail in `text-muted-foreground` beside the figure:

| Priced by | Detail beside "Preço" |
|---|---|
| The lousa of the day | "(lousa R$ 59,00 + adicional R$ 2,00)" |
| A fixed contract | "(preço do contrato)" |
| A contract a fixar | "(lousa R$ 120,00 + adicional do contrato R$ 1,00)" |

**What goes to the guide** is a line under the `dl`: "Vai para a guia do mês: R$ 357,95." (the sum of the checked taxes), or "Nada vai para a guia do mês." when the note was answered and no tax is checked, or there is no note. Without a note the `dl` keeps "Valor da compra" and "A pagar ao produtor", equal. The line is absent when the company has no active tax and the purchase has a note, and when the member cannot read the taxes.

With no price yet the row is "—", and so is "Valor" until the quantity is typed. A hidden polite status repeats the summary in one sentence, at most once per second ("Preço R$ 61,00 / sc (lousa R$ 59,00 + adicional R$ 2,00). Valor da compra R$ 21.960,00. Funrural R$ 357,95. A pagar ao produtor R$ 21.602,05. Vai para a guia do mês: R$ 357,95. A conta a pagar vence em 09/03/2026.").

The **due line** says when the conta falls due, from the table of "Titles". It sits in "O pagamento", under the options of "Como pagar" and tied to them by `aria-describedby` (with the lousa and a single conta, under the field "Vencimento" and tied to it); the block is absent for "Definir depois", where "Vencimento" in the Resumo says it instead. A sale's dialog (`sale.md`) writes the same lines with "A conta a receber" and "venda".

| Priced by | Due line |
|---|---|
| The lousa of the day | the lines of `default-term.md`; without a term, "A conta a pagar vence em {data da compra}." |
| A fixed contract, a prazo with days | "…vence em {data + dias}, {N} dias depois da compra." (1 day: "1 dia depois da compra"; 0 days: "…vence em {data da compra}." with no tail) |
| A contract with a fixed date | "…vence em {data do contrato}." (when it has passed: "…vence em {data da compra}: a data do contrato já passou.", Q40) |
| A contract sobre rodas | "…vence em {data da compra}." |
| A contract a fixar, por fixação | "…vence em {data da compra + dias}." (no tail) |
| With "Parcelar" | "…em {n} parcelas, de {primeira} a {última}." (one parcela: the line of a single conta) |
| Definir depois | "A conta a pagar nasce quando o preço for definido." |

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar compra (a contract a fixar: "Registrar fixação"; submit; Enter) | on 201: toast "Compra registrada." ("Fixação registrada."), goes to `/comercial/compras/{id}`, where the page waits for the stock (6.13) | `POST /purchases` (`finance_purchase_register`) |
| Registrar e adicionar outra | registers, shows the toast, keeps the product, the harvest, the date, and the way of pricing; the time is not carried; clears the producer, the quantity, the contract, the adicional, the answer about the note, the due date typed and the parcelas; focus on "Produtor" | `POST /purchases` |
| Usar tudo | fills the quantity with the producer's exact balance in the chosen harvest | none |
| Lançar lousa | opens the dialog of `board-prices.md` | `POST /board-prices` |
| Cancelar | back to `/comercial/compras` (or to the contract, when it came from one); with unsaved changes, asks "Descartar as alterações?"; a new one without `purchase:read` goes to `/`, and the list in the breadcrumb is not a link | none |

**The request** is `producer_id`, `product_id`, `harvest_id` (`null` for sem safra), `quantity` (grams), `purchased_on` (`yyyy-MM-dd`, not in the future), `purchased_at` (the moment, with the Brasília offset), and **one** of `spot_price: { board_price_id, premium }`, `contract: { contract_id, board_price_id }` (`board_price_id` only for a contract a fixar), or neither; `due_on` with `spot_price` and no `installments` (the date shown; absent while the default isn't known); `withholding_tax_ids` (the checked taxes, possibly empty; absent when the member cannot read the taxes); and `installments` (`[{ due_on, amount }]`) when the person chose to split, only with a price and adding up to the purchase's **net value** (the purchase's value minus the taxes withheld). The answer (201) is the purchase, with `stock_movement_id` still `null`. When it came from a contract, the producer, product, and harvest are the contract's and are shown as `LabeledValue`s with the link "Esta compra não é deste contrato? Registrar uma compra comum" (which drops `contrato` and unlocks the three).

## States and texts

| State | What the user sees |
|---|---|
| Loading a prefilled contract or partner | the field shows a `Skeleton` for the name |
| Loading the balance | "Disponível:" with a short `Skeleton`; the form is usable meanwhile |
| A closed harvest chosen (also one filled in by the address) | at the top, as soon as it is chosen, a `warning` `Alert` (`role="status"`): "A safra {nome} está fechada. Esta compra só será aceita depois que a safra for reaberta.", with the link "Ver a safra" (`harvest:read` and `finance_report:read`) and, for who isn't the owner, "Só o dono da companhia pode reabrir o fechamento.". From `GET /harvest-closings?harvest_id=&per_page=1`, only with `finance_report:read`; nothing while it loads or fails. It does not stop the form: the API is the one that refuses. After that refusal the warning leaves, because the refusal says the same (row below) |
| Submitting | "Registrando…" with `Spinner` on the button; the form disabled |
| 422 `purchase_above_balance` | under "Quantidade", which takes the focus: the API's message and what to do ("More than the producer has", at the end); what was typed stays, and nothing is asked |
| 422 `board_price_missing` | under "Lousa usada": the API's message and the button "Lançar lousa" |
| 422 `board_price_not_in_effect` | under "Lousa usada": the API's message and "Confira o preço e envie de novo."; the list is fetched again and the line and the price updated; nothing is sent by itself |
| 422 `contract_harvest_mismatch`, `contract_mismatch`, `contract_closed` | under "Contrato": the API's message; the contracts are fetched again |
| 422 `harvest_closing_in_force` | said once, under "Safra", which takes the focus: the API's message, which names the closed harvest and says to reopen it, with "Só o dono da companhia pode reabrir o fechamento." for who isn't the owner and the link "Ver a safra" (`harvest:read` and `finance_report:read`); after it the harvest no longer follows the suggestion, and the message leaves with the harvest it is about (another one chosen, or another product, which empties the field). When the harvest is the contract's, with no field, the message is the form's `Alert` and the same hint is right below it. The closings are read again, so the warning above is right for the next harvest chosen; what was typed stays |
| 422 `installments_total_mismatch` ("O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos).") | under the sum line: the API's message |
| 422 `withholding_tax_inactive` ("O imposto {nome} está inativo e não é retido em novas compras.") | under "Impostos retidos": the API's message; the taxes are fetched again (an owner turned one off while the form was open) |
| 422 `invalid` on `withholding_tax_ids` ("Os impostos retidos somam 100% ou mais do valor da compra.") | under "Impostos retidos": the API's message |
| The taxes without permission | the block says "Os impostos do produtor serão retidos como o cadastro dele manda. Você não tem permissão para ver quais são."; it does not stop the form |
| 422 `harvest_crop_mismatch`, `product_not_grain` | under "Safra" and "Produto": the API's message; the pickers are refreshed |
| 404 `not_found` (producer, product, harvest, contract, or lousa removed) | the API answers with no `field`, so the screen does not guess: an `Alert` at the top with the API's message, and the pickers are refreshed (section 9) |
| 409 `conflict` (the contract changed at the same time) | toast with the API's message; the contracts are fetched again and the person registers again |
| 422 `invalid` | the API's message under the field in `field`; a field not in the form goes to an `Alert` at the top |
| 403 `forbidden` | `Alert` destructive at the top with the API's message |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver compras de grão", in another tab (only with `purchase:read`), and the button "Registrar outro"; what was typed stays |
| A picker without permission | the field says "Você não tem permissão para ver os produtos." (or "os parceiros", "as safras", "os contratos", "a lousa"); a required one keeps the button disabled, with an `Alert` info at the top |
| No permission | `ForbiddenState` |
| Success | the toasts above; a member without `purchase:read` goes to `/`, which opens the first page he can read |

## Sending again

The same rules as in `title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/purchases`, one for the form with and without a contract.
- **Above the contract:** `confirm_over_contract` is part of the request, so after the confirmed purchase loses its answer, the same values go again already confirmed, and the dialog doesn't come twice. Any other answer, or a change in the form, makes the next request ask again. A form opened again doesn't know that it was confirmed: if the purchase was saved, the answer is `idempotency_key_reused`; if not, the dialog asks again.
- **The quantity** goes again in the same grams, also when it was typed as the balance shown and that balance is now zero.
- After a lost answer or an earlier record the purchases, the contas a pagar, the contracts, the commissions and the stock balances are read again. "Disponível:" shows the new balance, but the harvest already in the form stays, also when it was the suggested one, so what goes again is the same purchase.
- The stock and what is left in the contract are the API's to check: a purchase already saved is answered as such, also when its grain no longer fits.
- **Lost answer:** the clock stops. Date and time keep the instant that was sent, and the resend carries the same `purchased_on`, `purchased_at`, `due_on` and lousa, so the same key finds the same request. Released when the person edits the date or the time, or on any other answer. A confirmation above the contract resends the same instant.
- A date the person never typed follows the day after midnight. A form opened again after a lost answer has a new instant (unless the same date and time are typed), so the API answers `idempotency_key_reused` when the purchase was saved.

## Responsive

360 px: one column, every field full width at 44 px; "Produtor" and "Produto" stacked; the quantity's unit beside it; the comboboxes ("Produtor", "Produto", "Contrato") open as bottom sheets with the search at the top (6.12), while "Safra" is a `Select` with a 44-px trigger whose list opens under the field; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side, "Registrar e adicionar outra" as an `outline` button under the title; "Usar tudo" and "Lançar lousa" are 44 px high. `inputMode="decimal"` on the quantity, `numeric` on the money fields.

## Accessibility

- "A compra tem nota do produtor?" is a `fieldset` with a legend and real radios. The confirmation is a toggle button described by the text above it; its error is tied to it and the focus goes to it on a refused submit.
- The price and the payment are `fieldset`s with legends and real radios; the fields that appear or go away are announced politely and focus stays on the radio the person used. The five announcements: "Campos da lousa mostrados" (Pela lousa do dia), "Campos do contrato mostrados" (Por um contrato), "Campos do preço ocultos" (Definir depois, or "Sem safra" taking the contract choice away), "Campos das parcelas mostrados" (Parcelar), and "Campos das parcelas ocultos" (Uma conta, no vencimento).
- "Disponível", the due-date line, and the summary are plain text tied to their fields by `aria-describedby`; the summary updates politely, at most once per second.
- The lousa `Select` options are written in full ("R$ 120,00, das 08:00 às 14:00"), so the interval is read, not just shown.
- After "Registrar e adicionar outra" focus lands on "Produtor" and a polite status says "Compra registrada. Formulário limpo."
- "Impostos retidos" is a `fieldset` with a legend and real checkboxes; each checkbox's line about the producer's default is tied to it by `aria-describedby`. When the producer is chosen the block appears and a polite status says "Impostos retidos mostrados"; a change of producer re-reads the defaults and says "Impostos retidos atualizados para o novo produtor." only when the person had not touched them. The tax lines of the "Resumo" are part of the same polite summary.
- After a lost answer or an earlier record found, focus lands on the `Alert`; the next stops are the link and "Registrar outro", when they are shown.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-2 (a purchase of one harvest allocated to a contract of another is `contract_harvest_mismatch`) | only contracts of the chosen harvest are offered; "Sem safra" disables the contract choice; the API's refusal under "Contrato" |
| AC-4 (a fixation of 200 sacas at 11:00, with the lousa of R$ 120,00 from 08:00 and R$ 121,50 from 14:00 and an adicional of R$ 1,00, is a purchase at R$ 121,00, R$ 24.200,00, keeping the 08:00 entry) | "Por um contrato" a fixar with the lousa used preselected (the 08:00 entry at 11:00, or chosen from the day's list at 15:00); the summary shows R$ 121,00 / sc and R$ 24.200,00 |
| AC-5 (a later lousa does not change the purchase) | the entry is chosen here and copied; `purchase.md` shows it |
| AC-6 (no lousa in effect is `board_price_missing`) | the warning with "Lançar lousa", and the API's refusal |
| AC-8 (a fixation above the producer's balance is refused; since 2026-12-30, `purchase_above_balance`) | "Disponível", and the refusal under the quantity |
| AC-11 (the due date by the modality) | the due-date line of the summary |

Stories: "As a grain buyer, I want a producer's fixation to take the lousa in effect at that moment, so that I don't type the price, and a later change of the lousa doesn't change it." and "As a financial clerk, I want each purchase, sale, or fixation to generate its payable or receivable on the right due date, so that the cash flow is right."

From `docs/product/features/purchase-tax-withholding.md`:

| AC | Where |
|---|---|
| AC-2 (a producer without a setting: 500 sacas at R$ 60,00 start with the Funrural, gross R$ 30.000,00, Funrural R$ 489,00, payable R$ 29.511,00) | the block's default and the "Resumo" |
| AC-3 (a producer with the Funrural "na folha": nothing withheld, payable R$ 30.000,00; a request with `withholding_tax_ids` overrides the setting for that purchase) | the default unchecked with its line; the form sends the list it shows |
| AC-5 (two taxes at 1,50% and 0,20% withhold R$ 450,00 and R$ 60,00 each on the gross; payable R$ 29.490,00) | the rows of the "Resumo", each tax on its own |
| AC-6 (R$ 21.960,00 at 1,63% is R$ 357,95, 357,948 rounded half up; payable R$ 21.602,05) | the example of the layout, rounded as the backend does |
| AC-7 (installments of R$ 15.000,00 and R$ 15.000,00 are refused against a net of R$ 29.511,00; two of R$ 14.755,50 are accepted) | the expected total of `InstallmentsField` is the net, and the API's message |
| AC-8 (rates together at 100% or more are refused) | the field's message |
| AC-9 (an unpriced purchase with the Funrural computes it when priced) | "Definir depois" keeps the block; the amounts wait |
| AC-10 (a fixation of a purchase contract a fixar withholds as any purchase; the margin stays gross) | the same block on a fixation |
| AC-15 (the purchase carries `gross_value`, `withheld_value`, `net_value`; the payable's description is unchanged) | `purchase.md` shows them |
| AC-17 (choosing a purchase's taxes is part of `purchase:create`) | the block is part of the form; only the list of taxes needs `withholding_tax:read` |

## When the form is converted to steps (6.20)

The form is already above the threshold of 6.20 (13 questions before the taxes). The taxes make the price step "Preço e impostos": the price and the taxes together are what the producer is paid, and together they have 4 questions. The steps:

| # | Etapa | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | A compra | "Produtor", "Produto", "Safra", "Quantidade", "Data da compra", "Hora da compra" | always | `producer_id`, `product_id`, `harvest_id`, `quantity`, `purchased_on`, `purchased_at` |
| 2 | Preço e impostos | "Preço", then "Lousa usada" and "Adicional por saca" or "Contrato"; "Impostos retidos" (absent when no active tax) | always | `spot_price`, `contract`, `withholding_tax_ids` |
| 3 | O pagamento | "Como pagar", "Parcelas" | when priced (dropped for "Definir depois", 6.20) | `installments` |
| 4 | Conferir | the groups of the steps, the "Resumo" (price, value, each tax, net), the due line, and the move of the stock | always | none |

The review keeps the consequence sentence (what the stock and the conta do). **Draft:** `formId` is `compra-de-graos`; nothing is `sensitive`. **Errors to steps:** `producer_id`, `product_id`, `harvest_id`, `quantity`, `purchased_on`, `purchased_at`, `purchase_above_balance` to 1; `board_price_*`, `contract_*`, `withholding_tax_*` to 2; `installments_total_mismatch` to 3. **Link parameters** (`contrato`, `produtor`, `produto`, `safra`, `ticket`, `nota`) answer step 1, so a form opened from a contract opens on step 2. "Registrar e adicionar outra" keeps the product, the harvest, the date, and the way of pricing, and so reopens on step 1 (the producer is cleared).

## Open points

- The list of the day's lousa entries (Q36) is answered by `in_effect_on`. The due date after a contract's fixed date (Q40) stays open in `design-system.md`, 14.2. A quantity above the contract (Q45) is answered at the end.
- The harvest suggestion (the largest balance of the producer) is the screen's convenience, not a rule; the field always lets the person choose.
- The installments' count limit (60) is the screen's.

## Free price (user, 2026-12-29)

Wins over the text above, on the form and on "Definir preço":
- "Lousa usada" is the last lousa posted ("Lousa usada: R$ 121,50 · desde 14:00 de 10/03/2026"), whatever the date and the time of the purchase (CVR-05). The day's list and "Não há lousa nesse momento" for a past time are gone; the time's help is "A compra usa a última lousa lançada.".
- "Preço por saca" replaces "Adicional por saca": filled with that lousa (plus the contract's adicional for one a fixar), editable above or below; a different price shows "R$ 1,50 por saca abaixo da lousa." (or "acima"). Empty without any lousa, and it may be typed. Errors: "Informe o preço por saca.", "Lance a lousa ou digite o preço.".
- "Registrar e adicionar outra" also drops a typed price: the next purchase starts from the last lousa.
- Read-only without "Negociar preço" is written and off until CVR-04 is answered.

## The sacks above a fixed-price contract (user, 2026-12-29 and 2026-12-30)

Wins over the text above, on the form and on "Definir preço". Rule: `backend/crates/finance/docs/purchases-sales-withdrawals.md`, "Above a fixed-price contract". Example: 400 sc bought, 300 sc left in contract 015.

```
| Contrato                                                         |
| [ Contrato de compra 015 · João da Silva                     v ] |
| Preço do contrato: R$ 110,00 / sc.                               |
| Esta compra passa do que falta no contrato: 300,00 sc.           |
| Preço das sacas acima do contrato                                |
| [ R$ 120,00 ] por saca                                           |
| São 100,00 sc.                                                   |
```

- **The field** "Preço das sacas acima do contrato" exists only with a fixed-price contract and a quantity above what is left of it. It starts filled in with the contract's price; empty or zero is "Informe o preço por saca.". Another contract starts from that contract's price. "Negociar preço", while off, does not lock it; once on, it does, as for "Preço por saca".
- **Resumo:** with two prices, "Preço" has a line for each part ("300,00 sc a R$ 110,00 (preço do contrato)", "100,00 sc a R$ 120,00 (acima do contrato)") and "Valor" is the sum, each part rounded on its own. The taxes and the parcelas use that sum. A part with no sack (a contract already full) is not shown. "Definir preço" says the same in its one line: "Preço: 300,00 sc a R$ 110,00 (preço do contrato) e 100,00 sc a R$ 120,00 (acima do contrato) · Valor: R$ 45.000,00".
- **The request** gains `price_per_sack` and `over_contract_quantity` (the grams above the contract that the screen shows), only when the price typed is not the contract's.
- A person without `contract:read` never sees the field: the contract cannot be chosen.

| State | What the user sees |
|---|---|
| 422 `allocation_over_contract` | the dialog "Lançar acima do contrato?" with the API's message and, for a fixed-price contract, "Ficam 300,00 sc a R$ 110,00 (preço do contrato) e 100,00 sc a R$ 120,00 (acima do contrato): total R$ 45.000,00." ("Ficam 400,00 sc a R$ 110,00 (preço do contrato): total R$ 44.000,00." with one price). "Lançar assim mesmo" sends the same request with `confirm_over_contract: true`; "Cancelar" saves nothing |
| 409 `over_contract_changed` (another purchase entered, or was undone, meanwhile) | the contract is read again and the same dialog comes back with the API's message and the new parts and total; confirming sends the new grams. "Cancelar" saves nothing and leaves the new figures on the screen. When the contract can't be read, only the message, in a toast |
| The refusal came and the field was not on the screen (another purchase entered first) | no question: the API's message in a toast, and the field, now on the screen, takes the focus |
| The total changed and the purchase has parcelas | no question: the API's message in a toast, and "A soma das parcelas deve ser igual a R$ 48.000,00." in the parcelas |
| 422, and the contract was never read (it can't be read now either) | the question with the API's message alone |
| 422 `invalid` on `price_per_sack` with a fixed-price contract (nothing passes it any more) | the API's message in the `Alert` at the top; the contract is read again and the field goes away |
| Lost answer | the figures that were sent stay on the screen, although the contract read again may already count the purchase, so the same request goes again |

## More than the producer has (user, 2026-12-29 and 2026-12-30)

`docs/product/features/purchase-above-balance.md`, AC-5 and AC-7. Example: João has 100,00 sc in Milho 2026 and 50,00 sc without harvest, and 150 sc were typed. The conversion to the other unit, "(9.000 kg)", is not shown together with this message, which already has the weights.

```
| Quantidade                                                       |
| [ 150 ] [ sc v ]                                                 |
| (!) O produtor tem 100,00 sc (6.000 kg) nesta safra. A compra    |
|     não pode passar disso.                                       |
| [ Comprar 100,00 sc ]                                            |
| Ele também tem 50,00 sc sem safra. Faça uma compra para cada     |
| saldo.                                                           |
| Falta entrar algum ticket dele? Ver tickets                      |
| O grão ainda vai chegar? Registre um contrato de compra.         |
```

| Line | When | What it does |
|---|---|---|
| "Comprar 100,00 sc" (`outline`) | he has more than zero in this harvest, and less than was typed | fills in the exact balance, takes the refusal away and puts the focus on "Quantidade"; nothing is sent |
| "Ele deve 20,00 sc nesta safra." and "Ver dívidas de grão" | he has less than zero | opens "Dívidas de grão" on that debt |
| "Ele também tem 50,00 sc sem safra e 30,00 sc em Milho 2025. Faça uma compra para cada saldo." | he has the same grain elsewhere; a balance that reads 0,00 sc is left out | text only |
| "Falta entrar algum ticket dele?" and "Ver tickets" | always; the link needs `ticket:read` | opens the tickets with the producer in the filter, of every period |
| "O grão ainda vai chegar? Registre um contrato de compra." | always, except in a purchase under a contract; the link needs `contract:create`, without it the sentence is text | opens a new purchase contract with the producer, the product and the harvest filled in |

- The figures need `stock_balance:read`. Without it the API's message has no figure and only the last two lines show.
- The links open in another tab, and say so to a screen reader, so nothing typed is lost.
- After the refusal the balances are read again and the harvest stays the one that was refused, also when it was suggested. Another producer, product or harvest, or another quantity, takes the refusal away.
- **A figure that reads as the balance is the balance.** 33.442,5 kg reads "557,38 sc", which is 33.442,8 kg: "Usar tudo", "Comprar 557,38 sc" and 557,38 typed all buy the 33.442,5 kg, and the form shows "(33.442,5 kg)"; 557,39 is refused. Only in sacas (kilos go as typed), and never when it would pass what is left of the contract by some grams.
- A grain already bought may take some seconds to leave the balance shown; the API counts it, so its figure is then the smaller one. "Comprar" is not offered with a figure that covers what was refused.

## Opened from a scale ticket (user, 2026-12-29)

`docs/product/features/note-on-ticket.md`, AC-1 to AC-5. "Registrar compra" on the ticket's page (`screens/weighing/ticket.md`) opens `/comercial/compras/nova?ticket={id}`. Reads `GET /tickets/{id}` (`ticket:read`) and `GET /purchases` (`purchase:read`). The request says nothing about the ticket, and the ticket doesn't change.

```
| (i) Preenchido pelo ticket 48213, de 28/10/2026. Confira antes   |
|     de registrar: nada foi salvo ainda.                          |
| Produtor [ João da Silva v ]   Produto [ Milho v ]               |
| Safra    [ Milho 2026    v ]   Data e hora: as in any purchase   |
| (i) João da Silva já vendeu Milho desde 28/10/2026:              |
|     495,00 sc em 30/10/2026. Ver a compra                        |
| Quantidade [ 495,00 ] [ sc v ]                                   |
```

| Field | Comes from |
|---|---|
| Produtor, Produto | the partner and the grain linked to the ticket |
| Safra | the harvest where the stock posted the grain (`posted_harvest_id`, or "Sem safra" with `posted_without_harvest`), chosen by a person or picked by the date; when the ticket doesn't say it, the harvest chosen on it, or "Sem safra" when a person left it so; otherwise today's suggestion, with "Sugerida" |
| Quantidade | the final weight that went to the stock (`stock_weight_kg`; the net weight on a ticket posted before it was kept). In sacas, or in quilos when 2 decimals would round it (29.710,5 kg) |

- The price, the date, the time and the answer about the note are never filled in from the ticket. Every field can be changed.
- The day is the second weighing's, in Brasília.
- The first notice goes away when the form is cleared for another purchase, and when a save may have happened (a lost answer, an earlier record): "nada foi salvo ainda" would no longer be true.
- **Already sold:** the three latest purchases of the producer and the product from the ticket's day on, without the canceled and the undone ones, while the two fields are still the ticket's. It never blocks, and the links open in another tab. Without `purchase:read`, or when the list can't be read, it is absent.
- With `contrato` in the same address the ticket is not read.

| State | What the user sees |
|---|---|
| Reading the ticket | the page's skeleton, as for `contrato` |
| Removed, of another company, or one that no purchase comes from (an exit, a pesagem avulsa, the company's grain, a product that isn't grain, out of the stock: only by an address typed by hand) | the empty form and the warning "Ticket não encontrado." |
| The ticket can't be read | the empty form, "Não foi possível ler o ticket." and "Tentar de novo". What was typed stays, while it fails and after: once the ticket is read, it fills only what the person didn't change (the harvest too, unless the person chose one for that product). The message and the button go away when a save may have happened, so that the same load isn't bought twice |
| Without `ticket:read` | the empty form, with no request and no message |

## Opened from a received note (user, 2026-12-29)

`docs/product/features/note-to-purchase.md`, AC-8 to AC-20, AC-31 to AC-37 and AC-44. "Registrar compra de grão a partir da nota" on the note's page (`screens/fiscal/invoice.md`) opens `/comercial/compras/nova?nota={id}`. It needs `purchase:create` and `invoice:read` (without the second, `ForbiddenState` and no request). Reads `GET /invoices/{id}/purchase-draft` once, and never again after the purchase is saved, when the note is no longer free; and `GET /tickets/{id}` (`ticket:read`) when the note is tied to a ticket. Nothing is saved before "Registrar compra", whose request also carries `fiscal_invoice_id`. With `ticket` or `contrato` in the same address, the note wins.

```
| (i) Preenchido pela nota 4821. Confira antes de registrar:       |
|     nada foi salvo ainda.                                        |
|     Item: MILHO EM GRAOS · 30.000 KG a R$ 1,00                   |
|     Natureza: VENDA DE PRODUCAO DO ESTABELECIMENTO               |
|     [Assinatura não verificada]                                  |
| Produtor, Produto, Safra, Data, Hora, Quantidade, Preço          |
| A compra tem nota do produtor?                                   |
|     Sim, a nota já está aqui · Nota 4821                         |
| Resumo: O total da nota é R$ 30.000,00: R$ 500,00 a mais que     |
|     esta compra.                                                 |
|                         [ Cancelar ] [ Registrar compra ]        |
```

| Field | Comes from |
|---|---|
| Produtor | the partner with the issuer's CPF or CNPJ |
| Produto | the only grain product with the item's NCM |
| Safra | today's suggestion, with "Sugerida" |
| Quantidade | the item's, when it is in KG, TON or SC of 60 kg. In sacas, or in quilos when 2 decimals would round it |
| Data, Hora | the note's, in Brasília, and never after the note's own day: one issued at 23:30 in -04:00, already the next day in Brasília, opens with its day and 23:59, so that both stay in the same month. A note without the hour (no XML) asks it; a late note (below) leaves both on now |
| Preço | "Pela lousa do dia" with the note's price per saca, and the usual "R$ 2,00 por saca acima da lousa." Choosing "Por um contrato" replaces it by the contract's, and coming back to "Pela lousa do dia", from there or from "Definir depois", brings back the price that was in the field, typed or the note's. It is never the price of the sacas above a contract |
| A compra tem nota do produtor? | "Sim, a nota já está aqui · Nota 4821", as text: it is the only answer that can't be changed |

**The notice** (`Alert` `info`, `role="status"`): the item as the note has it, or "Itens da nota:" and the list (the first 20 and "e mais 2 itens"); the natureza; and the marks "Sem XML" and "Assinatura não verificada". Without readable items: "Os itens desta nota não puderam ser lidos. Total da nota: R$ 30.000,00.", and, when the note has an XML that can't be read (`items_state` `unreadable`), "Confira se é uma venda para você antes de registrar.": then not even the server can tell the entry note of another company, which bought from here, so its money is to receive and not to pay. After a save that may have happened (a lost answer) only "Preenchido pela nota 4821." stays of the first sentence. A note of a future delivery has a second `Alert` (`warning`) with the text of `docs/product/features/future-delivery-note.md`, and the form stays open.

**A note tied to its scale ticket** (`ticket_id`; AC-25 to AC-27, and `docs/product/features/note-on-ticket.md`, AC-7 and AC-8). The harvest and the weight come from the ticket, as in "Opened from a scale ticket", and so does the product when the note doesn't tell which one it is; the price, the date and the time stay the note's.

- The notice: "Preenchido pela nota 4821 e pelo ticket 48213. Confira antes de registrar: nada foi salvo ainda."
- Under "Quantidade", always: "Peso na nota: 30.000 kg. Peso final do ticket 48213: 29.700 kg, 300 kg a menos." ("a mais"; equal weights: no difference). A note of three trucks opens with the weight of the one it is tied to, and the person types the total. When the note's weight isn't known, only the ticket's sentence, after the note's own text.
- The producer, or the product, isn't the same in the two: that field opens empty, with "Na nota: João Exemplo. No ticket: Maria Exemplo." An issuer who isn't registered: "O emitente da nota não está cadastrado: João Exemplo. No ticket: Maria Exemplo."
- What the producer already sold since the ticket shows as there.
- A ticket that was removed, or that no purchase comes from (out of the stock, an exit), fills nothing and nothing is said of it: the form is the note's. Without `ticket:read` it isn't read. When it can't be read, the form opens by the note, with "Não foi possível ler o ticket." and "Tentar de novo"; once it is read, it fills only what the person didn't change, as there.

**Lines under a field**, tied to it by `aria-describedby`, only while the field says something else:

| When | Under | Text |
|---|---|---|
| another producer chosen | Produtor | "Na nota: João Exemplo." |
| the issuer isn't registered | Produtor | "O emitente da nota não está cadastrado: João Exemplo." and, with `partner:create`, "Cadastrar parceiro", to `/parceiros/novo?nota={id}&retorno={this form}` in another tab, so that nothing typed here is lost. Once he is saved, that tab opens this form with `parceiro={id}` in the address: the new partner is chosen, and the parameter leaves the address. In this tab the list of "Produtor", whose own "Cadastrar parceiro" also opens another tab, is read again when the person comes back |
| no product found, more than one, or another one chosen, and the note has one item | Produto | "Na nota: MILHO EM GRAOS, NCM 1005.90.10." |
| another unit | Quantidade | "Na nota: 25 BAG a R$ 1.200,00." |
| the note's month was closed before the note arrived | Data da compra | "A nota é de 28/10/2026, 09:30. O mês 10/2026 está fechado: a compra sai com a data de hoje." Once another date is typed, it ends in "está fechado." |
| the value isn't the note's total | Resumo | "O total da nota é R$ 30.000,00: R$ 500,00 a mais que esta compra." (or "a menos"), with the attention icon of "acima da lousa" (`TriangleAlert`, `text-warning`). Never blocks; absent without a price |

- The focus starts on the first field the note couldn't fill; when it filled all, on "Produtor".
- "Registrar e adicionar outra" is absent: a note has one purchase.
- "Cancelar" goes back to the note. Once saved, the purchase's page takes the place of the form in the history; without `purchase:read`, the note's page does.
- **The note was used, closed or removed meanwhile:**

| State | What the user sees |
|---|---|
| Reading the note | the page's skeleton, as for `contrato` |
| 422 on opening: `invoice_has_purchase`, `invoice_has_title`, `invoice_linked_to_title`, `invoice_operation_has_title`, `period_closed` (the note arrived in a month that was closed later), `invalid` (a note that opens no purchase), `fiscal_note_is_entry` (the entry note of another company) | no form: the API's message, "Voltar para a nota" and, for `invoice_has_purchase` with `purchase:read`, "Ver a compra" (the refusal names it in `purchase_id`) |
| 404 | no form: "Nota não encontrada." and "Ver as notas" |
| The note can't be read | no form, never a half-filled one: "Não foi possível carregar a nota." and "Tentar de novo" |
| The first four codes on "Registrar compra" (somebody was faster) | the form's `Alert` with the API's message and, for `invoice_has_purchase` with `purchase:read`, "Ver a compra" in another tab; what was typed stays, and the notes are read again. `fiscal_note_is_entry` shows in the same place |

"Voltar para a nota", "Ver as notas", "Itens da nota:", "e mais 2 itens" and "Nota não encontrada." are **proposed**.
