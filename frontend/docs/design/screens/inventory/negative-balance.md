# Saldo negativo do produtor (#72, ADR 0013)

**Surfaces:** the ticket page (`weighing/ticket.md`), the stock screen (`stock-balances.md`), the home "Resumo" (`contract-signed-copies.md`), the hand-posting forms (`movement-form.md`, `finance/purchase-form.md`) and the harvest position (`finance/harvest-position.md`) · **Users:** the scale operator and clerk (ticket), the office and the owner (cover the producer) · **Permissions:** `stock_balance:read` for any number, `movement:create` for "Registrar transferência"

Rules: `docs/adr/0013-negative-producer-balance.md` (D1 to D9; texts there are proposals, this document fixes them), the spec of the PO (in progress). Patterns: `design-system.md` 6.4, 6.9, 7.2, 8, 9. A balance below zero is a **fact to resolve**, not an error: the grain left on a producer's name beyond what he had, and the clerk covers it with a transfer (from another producer, "Correção"; or from the company's stock, "Venda"). Only a producer's grain can be negative (D1); the company's own stock never is.

## 1. The ticket (`weighing/ticket.md`, "The status block")

A ticket **No estoque** whose API answer has `stock_negative_balance` (not `null`) gets, **inside the status block, under the usual sentence**, an `Alert` (warning, icon `TriangleAlert`):

| Part | Text |
|---|---|
| Title | "Saldo do produtor negativo" |
| With `quantity_kg` (the member has `stock_balance:read`) | "Este ticket deixou o saldo de {produtor} em −{x} sc de {produto} na safra {safra}. Registre uma transferência para ele: de outro produtor ou do estoque da companhia (venda)." (`x` in sacas, the kilos in parentheses as everywhere, 7.2; "Sem safra" when the harvest is none) |
| Without it (`quantity_kg` is `null`) | "Este ticket deixou o saldo de {produtor} negativo na safra {safra}. Registre uma transferência para ele: de outro produtor ou do estoque da companhia (venda)." **No number anywhere in the block, in the title attribute or in the hidden text.** |
| Buttons | "Registrar transferência" (`outline`; needs `movement:create`; link to `/estoque/movimentos/novo?tipo=transfer&produto={id}&destino={produtor}&safra={id}` and, with the quantity known, `quantidade`; see section 6) and "Ver saldo" (`outline`; needs `stock_balance:read`; link to `/estoque/saldos?produto={id}&dono={produtor}&safra={id}`). Neither shows without its permission; with neither, the alert has text only |

- **Already settled.** The alert is the fact of the posting; whether it is still negative comes from `GET /stock-balances?product_id&owner_id&harvest_id` (only with `stock_balance:read`). If the balance is no longer below zero, the alert becomes `info` (icon `CheckCircle2`) with the title unchanged and the text "O saldo de {produtor} já foi acertado." and no buttons. Without `stock_balance:read` the screen cannot know, so it keeps the alert as it is and adds nothing about being settled. The read is made when the page opens and on "Atualizar"; it does not poll.
- **Where.** Only in **No estoque** (an outbound ticket). In every other situation the alert is not drawn. It does not replace the sentence "O estoque registrou a saída…".
- **Own stock refused** (`Recusado pelo estoque`, `insufficient_stock`, the producer is the company's own stock): the cause row of the refusal table for `insufficient_stock` is split by `own_stock`:
  - producer is the company (`own_stock`): "O estoque da companhia não tem essa quantidade. Se o grão saiu mesmo, o ticket entra na sobra técnica no fechamento da safra." Button "Relançar no estoque" stays; "Registrar a venda" is **not** offered (a sale of the company's own grain to itself makes no sense);
  - a partner whose product is not grain: the old row stays ("O produtor não tem essa quantidade no estoque. …").
- **The re-sent tickets** (D6) simply appear as No estoque, with the alert; the audit line says "Relançado pelo sistema". Nothing to draw.

## 2. The stock screen (`stock-balances.md`)

- **The list now shows negatives** by default (the API hides only zero). **The row:** the quantity is written with the minus sign "−1.200 kg" and "−20,00 sc" under it (U+2212, `tabular-nums`, `text-destructive`); in the "Dono" cell, after the name, an outline `Badge` **"Saldo negativo"** with icon `TriangleAlert` (6.9; the badge and the sign carry the meaning, not the color). Hidden text of the quantity: "negativo: menos 1.200 quilos". On 360 px the badge ends the "Dono · Safra" line. A negative row never has "Valor" or "Custo médio" (grain: "—").
- **The filter:** a `Switch` **"Só saldos negativos"**, off, in the filter bar beside "Mostrar saldos zerados" (inside the "Filtros" sheet on a phone); URL `negativo=sim`, API `negative=true`. On, it applies at once; "Mostrar saldos zerados" has no effect and is disabled with the line "Não vale com saldos negativos." While on, the helper under the title reads "Mostrando só os saldos abaixo de zero." and "Limpar filtros" turns it off. It combines with product, owner and harvest.
- **Row action:** "Registrar transferência" (needs `movement:create`; shown only on a negative row), above "Registrar movimento". Link: `/estoque/movimentos/novo?tipo=transfer&produto={id}&destino={dono}&safra={id}&quantidade={|saldo| in grams}`.
- **Empty with the filter:** `Empty` (`CheckCircle2`), title "Nenhum saldo negativo", text "Nenhum produtor está devendo grão agora.", button "Limpar filtros".
- The sentence "A balance is never negative" in the criteria of that page is replaced by "Only a producer's grain can be negative (#72)".

## 3. The home card (`/`, "Resumo")

Card **"Saldos negativos"** (`h3`, a `section` with `aria-labelledby`) in the "Precisa de atenção" grid, one column, after "Contratos sem via assinada" and the contracts-totals card. Data: `GET /stock-balances?negative=true&per_page=1`, the count is `meta.total`; **the card shows only a count** (the list is one click away), so it needs no name and no quantity.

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

Applies to a **grain purchase or fixation** (`finance/purchase-form.md`) and a **retirada/saída** (`movement-form.md`, kind exit, grain of a partner). Everything else the form refused still answers `insufficient_stock` under "Quantidade" ("Saldo insuficiente." or, for the company's stock, "Saldo insuficiente no estoque da companhia."); a hand transfer's origin, a loss and "Diminuir o saldo" are not negative-able.

`ConfirmDialog` (6.4, `simple`, **not destructive**), opened by the submit button, **initial focus on "Voltar"**:

| Case | Text |
|---|---|
| The form knows the result (the member has `stock_balance:read`, the balance was read, quantity above it) | title "O saldo do produtor vai ficar negativo"; "O saldo de {produtor} em {produto} na safra {safra} vai ficar em −{x} sc. Lançar assim? Depois, faça uma transferência para ele." |
| The form did not know (no permission to read, or the balance changed meanwhile: the API answers 422 `negative_balance_unconfirmed`) | same title; the API's message as the body, "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.", then "Lançar assim?" and the same last sentence |
| Buttons | "Lançar assim" (`default`) and "Voltar" (`outline`) |

- "Lançar assim" sends the same request with `confirm_negative_balance: true`; the dialog shows "Lançando…" and both buttons are disabled until the answer (no duplicate). "Voltar" and Esc close the dialog and put the focus on "Quantidade". The server decides (the flag is checked even if the form never asked, D7).
- After success: the movement's toast "Movimento registrado. O saldo de {produtor} ficou em −{x} sc." (from `negative_balances`; "O saldo de {produtor} ficou negativo." if the quantity is missing); the purchase's toast "Compra registrada. O saldo do produtor ficou negativo." when the clerk confirmed.
- **In `purchase-form.md`** the hint "O produtor tem {x} sc nesta safra." and "Disponível" stay, but are **no longer an error** (the 422 `insufficient_stock` row of the purchase is replaced by this dialog). The same for a fixation of a purchase contract.
- A 409 or any other error leaves the dialog and shows the form's usual place for it.

## 5. The harvest position (`finance/harvest-position.md`, "De quem é o grão no silo")

The API now sends negative owners and `owing_total`; `house_total` and `third_party_total` sum only positives; `silo_total` is net.

- **Layout:** the owners table keeps "Da casa" and "Terceiros" with their totals (positives only). A third row group **"Devendo"** (a `th scope="rowgroup"`) appears **only when someone is negative**, after "Terceiros": one row per owner with `quantity < 0` (the screen moves them out of their group; they are not summed in it), the quantity as "−800,00 sc" (`text-destructive`, minus sign, kilos in parentheses), and the row **"Total devendo"** = `owing_total`. The last row **"Total no silo"** = `silo_total`, which is the **net** (the house and third-party grain minus what is owed).
- **Explanation under the table**, shown only with a "Devendo" group: "Devendo: produtores que retiraram mais grão do que tinham. O total no silo já desconta esse valor. Para acertar, registre uma transferência no saldo de cada um." Each owner's name keeps the link to the balances (the row action there is "Registrar transferência").
- Without `stock_balance:read` nothing changes (the group is absent). The same layout is used in the closing preview and in a closed harvest's stored owners (history, the same table).
- 360 px: "Devendo" is a block like the others; the net total last. Hidden caption: "De quem é o grão de {produto} no silo, incluindo quem está devendo".

## 6. Preset of the transfer form (new parameters)

`/estoque/movimentos/novo?tipo=transfer&produto=&destino=&safra=&quantidade=` opens the transfer with the product, the **destination ("Para") owner** and the harvest already filled and the quantity set to `quantidade` (an integer in the product's base unit, here grams, so no locale is read); "Quantidade" stays editable. The origin ("De") is empty: the clerk chooses another producer (purpose "Correção") or "Estoque da companhia" (purpose "Venda") (ADR 0013). A `destino`, `produto` or `safra` that is not found clears the field (as `dono` does today). No new transfer purpose is created.

## Accessibility

- The ticket alert is `role="status"` only when it appears after "Atualizar"; on load it is plain content. The sign is "−" (U+2212) with the hidden word "negativo"; the badge has text. Nothing depends on color.
- The card's count and the call are one `section`; "Ver saldos" has the name "Ver saldos negativos". The confirm dialog is a `alertdialog`-free `Dialog` (6.4) with the focus on "Voltar" and returned to "Quantidade".
- Targets 44 px; the new switch has a visible label; 360 px has no sideways scroll.

## Open points

- The texts of the ADR's table D9 are adopted as they are; "Devendo" and "Total no silo" (net) are the PO's labels (ADR open question 3): confirm.
- The tickets list could filter `?negative_balance=true` (the API has it); not designed in this slice.
- Whether a member without `stock_balance:read` should see the card count is decided here as no (the count is a stock read).

**Implementation:** Vitral (frontend against ADR D9 on MSW), QA Frontend; PO confirms the texts.
