# Saldo negativo do produtor (#72, ADR 0013)

**Surfaces:** the ticket page (`weighing/ticket.md`), the stock screen (`stock-balances.md`), the home "Resumo" (`contract-signed-copies.md`), the form of a movement typed by hand (`movement-form.md`) and the harvest position (`finance/harvest-position.md`) · **Users:** the scale operator and clerk (ticket), the office and the owner (cover the producer) · **Permissions:** `stock_balance:read` for any number, `movement:create` for "Registrar transferência"

Rules: `docs/adr/0013-negative-producer-balance.md` (D1 to D9; texts there are proposals, this document fixes them), the spec of the PO (in progress). Patterns: `design-system.md` 6.4, 6.9, 7.2, 8, 9. A balance below zero is a **fact to resolve**, not an error: the grain left on a producer's name beyond what he had, and the clerk covers it with a transfer (from another producer, "Correção"; or from the company's stock, "Venda"). **Since 2026-11-15 (ADR 0013 Amendment 1; spec `docs/product/features/negative-producer-balance.md`, amendment 2026-11-15): a partner's balance of any product can be negative**, not only grain; the company's own can only for grain, since 2026-12-30 (EST-10). Sections 1, 2 and 4 are written for any product. Sections 3 and 5 still carry the grain texts of 2026-11-04; their non-grain variants come with slice H2.

## 1. The ticket (`weighing/ticket.md`, "The status block")

A ticket **No estoque** whose API answer has `stock_negative_balance` (not `null`) gets, **inside the status block, under the usual sentence**, an `Alert` (warning, icon `TriangleAlert`). Built on 2026-12-31 (`negative-balance-notice.tsx`), with the company's own grain too (EST-10). The field is the balance **right after the posting** and never changes, so the texts are in the past and stay true once somebody covers it:

| Part | Text |
|---|---|
| Title | "O saldo do produtor ficou negativo"; for the company's own grain, "O estoque da companhia ficou negativo" |
| With `quantity_kg` (the member has `stock_balance:read`) | "Este ticket deixou o saldo de {produtor} em −{x} kg (−{y} sc) de {produto}, na safra {safra}." For the company, "… deixou o estoque da companhia em …". Grain without a harvest ends in ", sem safra", and a harvest removed since in ", em uma safra já removida"; a product that isn't grain has no sacas and no harvest |
| Without it (`quantity_kg` is `null`) | "Este ticket deixou negativo o saldo de {produtor} em {produto}, na safra {safra}." **No number anywhere in the alert, in the title attribute or in the hidden text.** |
| What covers it | "registre a entrada que faltou, a venda da empresa para ele ou uma transferência de outro parceiro."; for the company, "registre a entrada que faltou, uma compra de grão ou uma transferência de outro saldo." (a farm buys no grain: without the purchase). It starts with "Para cobrir," when today's balance was read and is still below zero, and with "Se ainda não foi coberto," when the page can't know. Without `movement:create` and `stock_entry_exit:create`, "peça a quem lança no estoque" takes the place of "registre" |
| Buttons | "Registrar transferência" (`outline`; needs `movement:create`; the link of section 6 with today's balance as the quantity, left out when the page can't read it) and "Ver saldo" (`outline`; needs `stock_balance:read`; link to `/estoque/saldos?produto={id}&dono={produtor}&safra={id}`, with `companhia`, `sem-safra` and, for what isn't grain, `todas`). On a phone they are one above the other, each as wide as the alert |

- **Whose balance.** The one the ticket moved: `stock_negative_balance.of` keeps the owner and the product of the posting. When the ticket's code is linked to somebody else, or to another product, since then, the alert, today's balance and the button stay with the ones of the posting, and may differ from the sentence above it. A partner or a product removed since comes without a name: "um parceiro removido", "um produto removido", never the one the code is linked to today. Without `of` (its movement wasn't found), it is the ticket's producer and product, as in the sentence above.
- **Already settled.** Whether it is still negative comes from `GET /stock-balances?negative=true&product_id&owner_id&harvest_id&per_page=1` (`company_stock` for the company, `without_harvest` for grain without a harvest; only with `stock_balance:read`). With no balance in the answer, the alert becomes `info` (icon `CircleCheck`) with the title unchanged and the text "Hoje o saldo de {produtor} não está negativo em {produto}, na safra {safra}." ("Hoje o estoque da companhia…") and no button: it never says that somebody settled it, because without `of` the code's link may have changed after the ticket was posted. Without `stock_balance:read`, or when the read fails, the screen cannot know, so it keeps the alert. It does not poll.
- **Where.** Only in **No estoque** (an outbound ticket). In every other situation the alert is not drawn. It does not replace the sentence "O estoque registrou a saída…".
- **Own stock refused** (`Recusado pelo estoque`, `insufficient_stock`, the producer is the company's own stock): the cause row of the refusal table for `insufficient_stock` is split by `own_stock` and, for the company, by grain:
  - producer is the company (`own_stock`), grain (refused before the rule of 2026-12-30, EST-10, and not yet relaunched): "O estoque recusou este ticket pela regra antiga, quando o estoque da companhia não podia ficar negativo. Se o grão saiu mesmo, relance o ticket: ele entra no estoque e, se faltar grão, o estoque da companhia fica negativo com um aviso em Estoque." Any other product of the company, which can't go below zero: "O estoque da companhia não tem essa quantidade. Depois de lançada a entrada que faltou, relance o ticket." Button "Relançar no estoque" stays; "Registrar a venda" is **not** offered (a sale of the company's own grain to itself makes no sense);
  - a partner, any product (a ticket refused before the 2026-11-15 rule and not yet relaunched): the spec's AC-24 text, "O estoque recusou este ticket pela regra antiga, quando o saldo do parceiro não podia ficar negativo. Relance o ticket: ele entra no estoque e, se faltar saldo, o saldo fica negativo com um aviso em Estoque." Button "Relançar no estoque" stays. The old row ("O produtor não tem essa quantidade no estoque. …") and the "só grão" text are gone.
- **The re-sent tickets** (D6) simply appear as No estoque, with the alert; the audit line says "Relançado pelo sistema". Nothing to draw.
- **In the tickets list** the ticket has the mark "Saldo negativo", and the filter "Saldo negativo" finds it (`weighing/tickets.md`, Filters and Columns; built on 2026-12-31).

## 2. The stock screen (`stock-balances.md`)

Any balance of a **partner** (producer or sócio) can be below zero, whatever the product, and so can the company's own grain (EST-10; user, 2026-12-30); its other products never are. Built in S3 (`build/fe-negative-any-product-s3`); the row action, on 2026-12-31.

- **The list shows negatives** by default (the API hides only zero; "Mostrar saldos zerados" never hides a negative).
- **The row** (AC-18):
  - Quantity with the minus sign (U+2212), `tabular-nums`, `text-destructive`, in the product's unit: "−1.200 kg" with "−20,00 sc" under it for grain; "−300 L", "−12 un", "−450 kg" otherwise. The hidden word "negativo:" comes before the number.
  - In the "Dono" cell, after the name: `Badge variant="warning"` **"Saldo negativo"** with icon `TriangleAlert` (the same pattern as "Cadastro incompleto"). The sign, the badge and the hidden word carry the meaning, not the color. On 360 px the badge ends the "Dono · Safra" line.
  - "Custo médio" is "—". "Valor" is **"R$ 0,00"** for a product that is not grain (the value is really zero, AC-4c) and "—" for grain, which has no cost here (PO, 2026-11-15).
- **The notice** (AC-19), between the page header and the filter bar, only while the company has at least one negative balance:
  - `Alert variant="warning"`, icon `TriangleAlert`, `role="status"`.
  - Title: "{n} saldos negativos." ("1 saldo negativo."). The count is company-wide, whatever filter is on, and leaves out the partners' balances of closed harvests (user, 2026-12-27); the company's own always count (user, 2026-12-30): `GET /stock-balances?negative=true&exclude_closed_harvests=true&per_page=1`, `meta.total`. A reopened harvest counts again; "Sem safra" always counts.
  - Text: "Saiu mais do que havia no estoque. Para cobrir o saldo de um parceiro, registre a entrada, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o da companhia, registre a entrada que faltou ou uma transferência de outro saldo."
  - Button **"Ver saldos negativos"** (`outline`, `sm`, `text-foreground`) under the text; it turns the filter on and clears every other one, the remembered ones and "Mostrar safras fechadas" included, so the list has exactly the balances the notice counted. Full width and 44 px high on a phone. Hidden while the filter is already on; the notice stays.
  - **Focus after the button:** the button leaves the page when the filter turns on, so the focus goes to the control that now holds the same state: the switch "Só saldos negativos" (now on). On a phone, where the switch is inside the sheet, it goes to the "Filtros" button, whose text now carries the count ("Filtros (1)"). The sheet does not open by itself. The focus never falls to the page body.
  - The bell shows this count on every page, less what the person hid with "Estou ciente", which hides nothing on this screen, as "Saldos negativos" in the category Estoque (`app-shell.md` 3.3; 2026-12-29). Each new one sounds and shows a toast, and the company's own stock says so in both, also when a partner is already below zero. It opens this list with `negativo=sim&safra=todas`.
  - No "dismiss". It disappears by itself when no balance is negative (AC-21).
  - **The count and the list are independent requests**, and each one fails alone:
    - the count loads or fails: no notice, no error text and no retry for it; the list shows as usual. The notice is a help, and the list (with the badge and the switch) still shows every negative balance. The count is asked again with the next load of the page;
    - the list fails and the count comes: the notice shows above the filters with its button, and the list area shows its own error (`Alert` destructive, the API's message, "Tentar de novo"). The button still turns the filter on and the list is asked again with it;
    - both fail: only the list's error.
- **Closed harvests (user, 2026-12-27).** "Ver saldos negativos" opens the same balances the notice counted, so it sends `exclude_closed_harvests=true` with `negative=true`. It isn't sent when a harvest is chosen in the filters, or a closed one would look empty.
  - A `Switch` **"Mostrar safras fechadas"**, off, comes right after "Só saldos negativos" and shows only while that filter is on and no harvest is chosen, when it has an effect. URL `fechadas=true`; on, `exclude_closed_harvests` isn't sent, and the chip reads "Safras fechadas: mostrar". "Ver saldos negativos" and turning "Só saldos negativos" off turn it off.
  - While the closed harvests are left out, both empty states end with "Saldos de parceiros em safras fechadas não aparecem; ligue "Mostrar safras fechadas" para vê-los."
  - Closing or reopening a harvest reads the balances, the notice's count and the dashboard again.
- **The filter** (AC-20): a `Switch` **"Só saldos negativos"**, off, in the main filter row after "Categoria" (inside the "Filtros" sheet on a phone), so the filter the notice applies is in sight. URL `negativo=sim`, API `negative=true`.
  - On, it applies at once and goes back to page 1. The chip reads "Saldo negativo: só negativos". The helper under the title reads "Mostrando só os saldos abaixo de zero."
  - "Mostrar saldos zerados" (under "Mais filtros") has no effect: it is disabled, shown off, with the line "Não vale com saldos negativos." linked by `aria-describedby`. `include_zero` is never sent with `negative`.
  - "Limpar filtros" turns it off. It combines with product, owner, harvest, category and type.
- **Empty with only this filter:** `EmptyState` (`CircleCheck`), title "Nenhum saldo negativo", text "Nenhum saldo está negativo agora." (and the closed harvests' sentence above), button "Limpar filtros" (`outline`). Combined with other filters, the usual "Nada encontrado" applies.
- **Row action:** "Registrar transferência" (needs `movement:create`; shown only on a negative row), above "Registrar movimento". It is the link of section 6, with the whole balance as the quantity.
- The sentence "A balance is never negative" in the criteria of that page is replaced by "Only a partner's balance, of any product, and the company's own grain can be negative (#72; EST-10)".

## 3. The home card (`/`, "Resumo")

Card **"Saldos negativos"** (`h3`, a `section` with `aria-labelledby`) in the "Avisos" grid, one column, after "Contratos sem via assinada" and the contracts-totals card. Data: `GET /stock-balances?negative=true&exclude_closed_harvests=true&per_page=1`, the count is `meta.total`; **the card shows only a count** (the list is one click away), so it needs no name and no quantity.

```
+--------------------------------------------+
| Saldos negativos                           |
| (!) 3 saldos de produtores abaixo de zero  |
| Cada um precisa de uma transferência: de   |
| outro produtor ou do estoque da companhia. |
| Ver saldos                                 |
+--------------------------------------------+
```

| State | What the user sees |
|---|---|
| 1 or more | icon `TriangleAlert` (warning), "{n} saldos de produtores abaixo de zero" ("1 saldo de produtor abaixo de zero"), the call "Cada um precisa de uma transferência: de outro produtor ou do estoque da companhia." and the `link` button **"Ver saldos"** to `/estoque/saldos?negativo=sim` (the rows there have "Registrar transferência") |
| Zero | icon `CheckCircle2`, "Nenhum produtor com saldo negativo.", no link |
| Loading / error | skeleton of two lines / one line "Não foi possível ver os saldos negativos." with "Tentar de novo" (`link`) |
| Permission | owner or `stock_balance:read`. Without it, no card and no gap. The "Resumo" page shows when the member has `contract:read` **or** `stock_balance:read` (ADR 0013), so a member with only `stock_balance:read` now sees a page with this card alone; the page's other rules (`contract-signed-copies.md`) are unchanged |

## 4. Posting by hand: confirm before the balance goes negative

Applies to a **retirada/saída typed by hand** (`movement-form.md`, kind exit) of a **partner's product, grain or not** (AC-4a). **A purchase or a fixation is never asked about: above the balance it is refused** (user, 2026-12-29 and 2026-12-30; `finance/purchase-form.md`, "More than the producer has"). Everything else the form refused still answers `insufficient_stock` under "Quantidade" ("Saldo insuficiente." or, for the company's stock, "Saldo insuficiente no estoque da companhia."); a hand transfer's origin, a loss, "Diminuir o saldo", a field application and every reversal are not negative-able, and neither is the company's own stock (AC-4b). **From the release that lets the company's own grain go below zero (EST-10)**, the API asks the same way for its exit, correction, decrease, loss and sale by transfer; the dialog's title is then "O saldo do estoque da companhia vai ficar negativo" ("mais negativo" when it already is). **Exception (#83, Q-2):** the estorno of a manual **increase** adjustment of a partner's balance uses this same confirmation inside the estorno dialog ("Estornar assim"; `movement.md`, Estorno of a manual movement).

**Built** on the movement form, with the dialog `components/shared/negative-balance-confirm.tsx`: the question (S4), and the balance before and after (2026-12-31). The form always asks the API first, also when it has read the balance, so both numbers are the API's, of that moment, and the screen computes none. A correction, "Diminuir o saldo" and the company's own grain keep the fuller dialog of #82 (today's balance, the one after, the quantity and the destination).

`ConfirmDialog` (6.4, `simple`, **not destructive**), opened by the submit button, **initial focus on "Voltar"**:

| Case | Text |
|---|---|
| The API's 422 `negative_balance_unconfirmed` says the balance the exit would leave (`error.balance.resulting`, for who has `stock_balance:read`) | title "O saldo do produtor vai ficar negativo"; grain: "O saldo de {produtor} em {produto} na safra {safra} vai ficar em −{x} sc (−{kg} kg)." ("em {produto} sem safra" without a harvest); not grain (no harvest, the product's unit): "O saldo de {produtor} em {produto} vai ficar em −{x} {unidade}."; then, in a second paragraph, "Lançar assim? Depois, transfira grão para ele." ("transfira o produto para ele" when it is not grain) |
| It doesn't say it (no permission to read) | same title; the API's message as the body, as it comes (grain: "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo."; not grain: the API's variant without "nesta safra"), then, in a second paragraph, "Lançar assim? Depois, transfira grão para ele." ("transfira o produto para ele" when it is not grain) |
| Buttons | "Lançar assim" (`default`) and "Voltar" (`outline`) |

- "Lançar assim" sends the same request with `confirm_negative_balance: true`; the dialog shows "Lançando…" and both buttons are disabled until the answer (no duplicate). "Voltar" and Esc close the dialog and put the focus on "Quantidade". The server decides (the flag is checked even if the form never asked, D7).
- After success, on every kind of movement that left the balance it took from below zero (the 201's `negative_balances`), the toast carries the balance: "Movimento registrado. O saldo de {produtor} ficou em −{x} sc." (in the product's unit when it is not grain; "O saldo de {produtor} ficou negativo." if the quantity is missing; "O estoque da companhia ficou em −{x} sc." for the company's own grain). With "Registrar e adicionar outro" the status of the cleared form says the same before "Formulário limpo.". Otherwise the form's usual toast ("Saída registrada."). The usual way out.
- The title says "produtor" for every partner, a sócio included, to match the API's message. Changing both to "parceiro" is an open point for the PO.
- A 409 or any other error on the confirmed request closes the dialog and shows in the form's usual place for it (409: toast; `insufficient_stock`: under "Quantidade"). Another 422 on the first request opens no dialog.

## 5. The harvest position (`finance/harvest-position.md`, "De quem é o grão no silo")

The API now sends negative owners and `owing_total`; `house_total` and `third_party_total` sum only positives; `silo_total` is net.

- **Layout:** the owners table keeps "Da casa" and "Terceiros" with their totals (positives only). A third row group **"Devendo"** (a `th scope="rowgroup"`) appears **only when someone is negative**, after "Terceiros": one row per owner with `quantity < 0` (the screen moves them out of their group; they are not summed in it), the quantity as "−800,00 sc" (`text-destructive`, minus sign, kilos in parentheses), and the row **"Total devendo"** = `owing_total`. The last row **"Total no silo"** = `silo_total`, which is the **net** (the house and third-party grain minus what is owed).
- **Explanation under the table**, shown only with a "Devendo" group: "Devendo: produtores que retiraram mais grão do que tinham. O total no silo já desconta esse valor. Para acertar, registre uma transferência no saldo de cada um." Each owner's name keeps the link to the balances (the row action there is "Registrar transferência").
- Without `stock_balance:read` nothing changes (the group is absent). The same layout is used in the closing preview and in a closed harvest's stored owners (history, the same table).
- 360 px: "Devendo" is a block like the others; the net total last. Hidden caption: "De quem é o grão de {produto} no silo, incluindo quem está devendo".

## 6. Preset of the transfer form (new parameters)

`/estoque/movimentos/novo?tipo=transfer&produto=&destino=&safra=&quantidade=` opens the transfer that covers a balance (built on 2026-12-31; the ticket's alert and the row action take it from `coveringTransferHref`, in `lib/records/stock-balances.ts`).

- **The parameters.** `destino` is whose balance it is: the partner's id, or `companhia` for the company's own stock. `safra` is the harvest's id or `sem-safra`, and is left out for a product that isn't grain. `quantidade` is an integer in the product's base unit (grams, milliliters or units), so no locale is read; "Quantidade" stays editable, and what somebody writes in the address follows the rules of the field: a text that isn't a whole number leaves it empty, and zero is refused as a typed zero is.
- **What comes filled.** The form opens on "Tipo", as every transfer does, and the balance goes to the side the type gives it:
  - "Correção de dono ou safra": the owner and the harvest of "Para". "De" is empty: the clerk chooses another producer or "Estoque da companhia" (ADR 0013). When only one of the two is the company's stock, "Motivo" is required (`movement-form.md`).
  - "Venda" and "Transferência sem cobrança": the partner of "Para" and the one "Safra" of both sides. The company is never the buyer, so its own balance fills nothing.
  - "Para outra companhia", or another kind of movement: nothing.
  - The quantity comes only with a type that receives the balance. The others leave it empty, because they would move the grain the wrong way.
- Choosing a product, or "Registrar e adicionar outro", forgets the whole balance: the quantity, the harvest and the owner in "Para". A quantity or a partner the person put in its place stays.
- **Covered meanwhile.** Going back, reloading or an old list would cover the balance twice. In "Para onde", while "Para" is still that owner and harvest and the balance is zero or above, an `Alert` `warning` says "O saldo de quem recebe já não está negativo. Confira antes de registrar." It never blocks, and needs `stock_balance:read`.
- A `destino`, `produto` or `safra` that is not found clears the field (as `dono` does today). No new transfer purpose is created.
- Whoever isn't the owner of the company covers a partner's balance only with "Venda": for the other types the form shows "Só o dono pode lançar entrada em saldo negativo de parceiro. …" (AC-14a of `inventory-reality.md`).

## Accessibility

- The ticket alert is `role="status"` only when it appears after "Atualizar"; on load it is plain content. The sign is "−" (U+2212) with the hidden word "negativo"; the badge has text. Nothing depends on color.
- The card's count and the call are one `section`; "Ver saldos" has the name "Ver saldos negativos". The confirm dialog is the standard `ConfirmDialog` (6.4) with the focus on "Voltar" and returned to "Quantidade".
- Targets 44 px; the new switch has a visible label; 360 px has no sideways scroll.

## Open points

- The texts of the ADR's table D9 are adopted as they are; "Devendo" and "Total no silo" (net) are the PO's labels (ADR open question 3): confirm.
- Whether a member without `stock_balance:read` should see the card count is decided here as no (the count is a stock read).

**Implementation:** Vitral (frontend against ADR D9 on MSW), QA Frontend; PO confirms the texts.
