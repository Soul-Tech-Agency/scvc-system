# Saldo negativo do produtor (#72, ADR 0013)

**Surfaces:** the ticket page (`weighing/ticket.md`), the stock screen (`stock-balances.md`), the home "Resumo" (`contract-signed-copies.md`), the hand-posting forms (`movement-form.md`, `finance/purchase-form.md`) and the harvest position (`finance/harvest-position.md`) · **Users:** the scale operator and clerk (ticket), the office and the owner (cover the producer) · **Permissions:** `stock_balance:read` for any number, `movement:create` for "Registrar transferência"

Rules: `docs/adr/0013-negative-producer-balance.md` (D1 to D9; texts there are proposals, this document fixes them), the spec of the PO (in progress). Patterns: `design-system.md` 6.4, 6.9, 7.2, 8, 9. A balance below zero is a **fact to resolve**, not an error: the grain left on a producer's name beyond what he had, and the clerk covers it with a transfer (from another producer, "Correção"; or from the company's stock, "Venda"). **Since 2026-11-15 (ADR 0013 Amendment 1; spec `docs/product/features/negative-producer-balance.md`, amendment 2026-11-15): a partner's balance of any product can be negative**, not only grain; the company's own stock was never. **Since 2026-12-17 (#145, `docs/product/features/company-negative-grain-balance.md`) the company's own stock of a grain product can also be negative, only through a confirmed manual movement; everything else of the company's stock still refuses. Section 7 holds that design and every text of it (approved by the user on 2026-12-18; the closing texts were redrafted on 2026-12-19 to the owner's choice "Sobra técnica" or "Cobrir com entrada").** Sections 2 and 4 are written for any product. Sections 1, 3, 5 and 6 still carry the grain texts of 2026-11-04; their non-grain variants come with slice H2.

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
  - a partner, any product (a ticket refused before the 2026-11-15 rule and not yet relaunched): the spec's AC-24 text, "O estoque recusou este ticket pela regra antiga, quando o saldo do parceiro não podia ficar negativo. Relance o ticket: ele entra no estoque e, se faltar saldo, o saldo fica negativo com um aviso em Estoque." Button "Relançar no estoque" stays. The old row ("O produtor não tem essa quantidade no estoque. …") and the "só grão" text are gone.
- **The re-sent tickets** (D6) simply appear as No estoque, with the alert; the audit line says "Relançado pelo sistema". Nothing to draw.

## 2. The stock screen (`stock-balances.md`)

Any balance of a **partner** (producer or sócio) can be below zero, whatever the product; the company's own **grain** stock too since #145 (section 7; the row, badge, filter and count are the same, the notice text changes). Built in S3 (`build/fe-negative-any-product-s3`), except the row action.

- **The list shows negatives** by default (the API hides only zero; "Mostrar saldos zerados" never hides a negative).
- **The row** (AC-18):
  - Quantity with the minus sign (U+2212), `tabular-nums`, `text-destructive`, in the product's unit: "−1.200 kg" with "−20,00 sc" under it for grain; "−300 L", "−12 un", "−450 kg" otherwise. The hidden word "negativo:" comes before the number.
  - In the "Dono" cell, after the name: `Badge variant="warning"` **"Saldo negativo"** with icon `TriangleAlert` (the same pattern as "Cadastro incompleto"). The sign, the badge and the hidden word carry the meaning, not the color. On 360 px the badge ends the "Dono · Safra" line.
  - "Custo médio" is "—". "Valor" is **"R$ 0,00"** for a product that is not grain (the value is really zero, AC-4c) and "—" for grain, which has no cost here (PO, 2026-11-15).
- **The notice** (AC-19), between the page header and the filter bar, only while the company has at least one negative balance:
  - `Alert variant="warning"`, icon `TriangleAlert`, `role="status"`.
  - Title: "{n} saldos negativos." ("1 saldo negativo."). The count is company-wide, whatever filter is on: `GET /stock-balances?negative=true&per_page=1`, `meta.total`.
  - Text (**changed by #145, text N19 of section 7; its closing sentence is for a cerealista only, a farm's notice ends after «Aumentar o saldo»**; before: "Algum parceiro tirou mais do que tinha no estoque. Para cobrir, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro."): "Algum saldo está abaixo de zero. Para cobrir o de um parceiro, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o do estoque da companhia, registre uma entrada ou um ajuste de «Aumentar o saldo»; no fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada." (a farm: the same text without the last "; no fechamento…" sentence, ending "…«Aumentar o saldo».")
  - Button **"Ver saldos negativos"** (`outline`, `sm`, `text-foreground`) under the text; it turns the filter on. Full width and 44 px high on a phone. Hidden while the filter is already on; the notice stays.
  - **Focus after the button:** the button leaves the page when the filter turns on, so the focus goes to the control that now holds the same state: the switch "Só saldos negativos" (now on). On a phone, where the switch is inside the sheet, it goes to the "Filtros" button, whose text now carries the count ("Filtros (1)"). The sheet does not open by itself. The focus never falls to the page body.
  - No "dismiss". It disappears by itself when no balance is negative (AC-21).
  - **The count and the list are independent requests**, and each one fails alone:
    - the count loads or fails: no notice, no error text and no retry for it; the list shows as usual. The notice is a help, and the list (with the badge and the switch) still shows every negative balance. The count is asked again with the next load of the page;
    - the list fails and the count comes: the notice shows above the filters with its button, and the list area shows its own error (`Alert` destructive, the API's message, "Tentar de novo"). The button still turns the filter on and the list is asked again with it;
    - both fail: only the list's error.
- **The filter** (AC-20): a `Switch` **"Só saldos negativos"**, off, in the main filter row after "Categoria" (inside the "Filtros" sheet on a phone), so the filter the notice applies is in sight. URL `negativo=sim`, API `negative=true`.
  - On, it applies at once and goes back to page 1. The chip reads "Saldo negativo: só negativos". The helper under the title reads "Mostrando só os saldos abaixo de zero."
  - "Mostrar saldos zerados" (under "Mais filtros") has no effect: it is disabled, shown off, with the line "Não vale com saldos negativos." linked by `aria-describedby`. `include_zero` is never sent with `negative`.
  - "Limpar filtros" turns it off. It combines with product, owner, harvest, category and type.
- **Empty with only this filter:** `EmptyState` (`CircleCheck`), title "Nenhum saldo negativo", text "Nenhum saldo está negativo agora." (before #145: "Nenhum parceiro está com saldo negativo agora."; N20), button "Limpar filtros" (`outline`). Combined with other filters, the usual "Nada encontrado" applies.
- **Row action (not built; after the hotfix):** "Registrar transferência" (needs `movement:create`; shown only on a negative row), above "Registrar movimento". Link: `/estoque/movimentos/novo?tipo=transfer&produto={id}&destino={dono}&safra={id}&quantidade={|saldo| in the product's base unit}` (no `safra` for a product that is not grain). It needs the preset of section 6.
- The sentence "A balance is never negative" in the criteria of that page is replaced by "Only a partner's balance can be negative, for any product (#72, amendment 2026-11-15)".

## 3. The home card (`/`, "Resumo")

**Superseded (decided 2026-11-26, `dashboard/home.md`): this alert card is not on the home.** What the home has is the informational dashboard card "Saldos negativos (quantidade)" (`dashboard/card.md`), a plain number with no producer wording; since #145 its number also counts the company's negative grain stock, with no change of title or text (see section 7, N23). The text below stays only as the wording to use **if the alert card is ever restored** (with #145 the wording is N24).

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

Applies to a **retirada/saída typed by hand** (`movement-form.md`, kind exit) of a **partner's product, grain or not** (AC-4a), and to a **purchase or fixation** from a partner (`finance/purchase-form.md`). Everything else the form refused still answers `insufficient_stock` under "Quantidade" ("Saldo insuficiente." or, for the company's stock, "Saldo insuficiente no estoque da companhia."); a hand transfer's origin, a loss, "Diminuir o saldo", a field application and every reversal are not negative-able, and neither is the company's own stock (AC-4b). **Reversed 2026-12-17 (#145) for the company's own GRAIN stock** in four manual movements (the transfer "Correção" origin, a manual exit, "Diminuir o saldo", the estorno of an "Aumentar o saldo"): same dialog and same confirmation, texts in section 7. The company's non-grain stock (inputs, parts, fuel, quirera and other residues) and every other movement of the company's own stock keep the refusal. **Exception (#83, Q-2):** the estorno of a manual **increase** adjustment of a partner's balance uses this same confirmation inside the estorno dialog ("Estornar assim"; `movement.md`, Estorno of a manual movement).

**Built:** the 422 case only, on the movement form (S4, `build/fe-negative-any-product-s4`) and on the purchase form, a fixation of a purchase contract included (H4, `build/fe-h4-purchase-confirm`). Both forms use the same dialog, `components/shared/negative-balance-confirm.tsx`. **Not built:** the case where the form already knows the result, and the toast with the balance.

`ConfirmDialog` (6.4, `simple`, **not destructive**), opened by the submit button, **initial focus on "Voltar"**:

| Case | Text |
|---|---|
| The form knows the result (the member has `stock_balance:read`, the balance was read, quantity above it) — not built | title "O saldo do produtor vai ficar negativo"; grain: "O saldo de {produtor} em {produto} na safra {safra} vai ficar em −{x} sc. Lançar assim? Depois, faça uma transferência para ele."; not grain (no harvest, the product's unit): "O saldo de {produtor} em {produto} vai ficar em −{x} {unidade}. Lançar assim? Depois, faça uma transferência para ele." |
| The form did not know (no permission to read, or the balance changed meanwhile: the API answers 422 `negative_balance_unconfirmed`) — built | same title; the API's message as the body, as it comes (grain: "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo."; not grain: the API's variant without "nesta safra"), then, in a second paragraph, "Lançar assim? Depois, faça uma transferência para ele." |
| Buttons | "Lançar assim" (`default`) and "Voltar" (`outline`) |

- "Lançar assim" sends the same request with `confirm_negative_balance: true`; the dialog shows "Lançando…" and both buttons are disabled until the answer (no duplicate). "Voltar" and Esc close the dialog and put the focus on "Quantidade". The server decides (the flag is checked even if the form never asked, D7).
- After success (built): the form's usual toast ("Saída registrada."; "Compra registrada." or "Fixação registrada." on the purchase form) and the usual way out. **Not built:** the toast with the balance, "Movimento registrado. O saldo de {produtor} ficou em −{x} sc." (in the product's unit when it is not grain; from `negative_balances`; "O saldo de {produtor} ficou negativo." if the quantity is missing), and the purchase's toast "Compra registrada. O saldo do produtor ficou negativo." when the clerk confirmed.
- The title says "produtor" for every partner, a sócio included, to match the API's message. Changing both to "parceiro" is an open point for the PO.
- **In `purchase-form.md`** the hint "O produtor tem {x} sc nesta safra." and "Disponível" stay, but are **no longer an error** (the 422 `insufficient_stock` row of the purchase is replaced by this dialog). The same for a fixation of a purchase contract.
- A 409 or any other error on the confirmed request closes the dialog and shows in the form's usual place for it (409: toast; `insufficient_stock`: under "Quantidade"). Another 422 on the first request opens no dialog.

## 5. The harvest position (`finance/harvest-position.md`, "De quem é o grão no silo")

The API now sends negative owners and `owing_total`; `house_total` and `third_party_total` sum only positives; `silo_total` is net.

- **Layout:** the owners table keeps "Da casa" and "Terceiros" with their totals (positives only). A third row group **"Devendo"** (a `th scope="rowgroup"`) appears **only when someone is negative**, after "Terceiros": one row per owner with `quantity < 0` (the screen moves them out of their group; they are not summed in it), the quantity as "−800,00 sc" (`text-destructive`, minus sign, kilos in parentheses), and the row **"Total devendo"** = `owing_total`. The last row **"Total no silo"** = `silo_total`, which is the **net** (the house and third-party grain minus what is owed).
- **Explanation under the table**, shown only with a "Devendo" group: "Devendo: produtores que retiraram mais grão do que tinham. O total no silo já desconta esse valor. Para acertar, registre uma transferência no saldo de cada um." Each owner's name keeps the link to the balances (the row action there is "Registrar transferência").
- Without `stock_balance:read` nothing changes (the group is absent). The same layout is used in the closing preview and in a closed harvest's stored owners (history, the same table).
- 360 px: "Devendo" is a block like the others; the net total last. Hidden caption: "De quem é o grão de {produto} no silo, incluindo quem está devendo".

## 6. Preset of the transfer form (new parameters)

`/estoque/movimentos/novo?tipo=transfer&produto=&destino=&safra=&quantidade=` opens the transfer with the product, the **destination ("Para") owner** and the harvest already filled and the quantity set to `quantidade` (an integer in the product's base unit, here grams, so no locale is read); "Quantidade" stays editable. The origin ("De") is empty: the clerk chooses another producer (purpose "Correção") or "Estoque da companhia" (purpose "Venda") (ADR 0013). A `destino`, `produto` or `safra` that is not found clears the field (as `dono` does today). No new transfer purpose is created.

## 7. The company's own grain stock below zero (#145, AC-1 to AC-18)

**Status (2026-12-19): the user approved texts N1 to N38 on 2026-12-18, with the changes already written in them. The closing rule changed on 2026-12-18: the closing no longer turns the negative into sobra técnica by itself; the owner chooses, per line, "Sobra técnica" or "Cobrir com entrada" (only the owner may choose "Sobra técnica"). On 2026-12-19 the user decided N9 (Q-14 (a)) and, for a farm, Q-15 (a): a farm sees only the cover advice, with no sentence about the closing (a farm has no closing). N19 and N25 follow the same wording. The closing screens (`finance/harvest-closing-form.md`, `finance/harvest-closing.md`, `finance/harvest-position.md`) are redrafted to the new rule (N27 to N35, N39 to N50).** Units in this section: sacas first, kilos in parentheses (the Saldos table too, since 2026-12-19). The same pattern as the producer's (section 4): no silent negative, the clerk sees the current and the resulting balance and confirms. What differs is the subject ("o estoque da companhia", not "o saldo do produtor"), the follow-up advice (there is no "transferência para ele"), and the closing (S2: the owner chooses what the negative becomes).

**When it applies (AC-1 to AC-6).** Owner = the company's own stock, product category `grain` (any crop), and the movement is one of: "Transferência → Correção de dono ou safra" (origin "De"), "Saída" (manual exit), "Ajuste → Diminuir o saldo", the estorno of an "Aumentar o saldo" adjustment. Everything else of the company's stock keeps the error under "Quantidade" or in the estorno dialog, with the API's text "Saldo insuficiente no estoque da companhia." (not grain; "Perda"; the "Venda" transfer; another company; field application; sócio grain-debt conversion; scale tickets, whose refusal texts are unchanged).

### The form (`movement-form.md`)

- **Early warning (AC-11).** Under "Quantidade", beside "Disponível", when owner = the company, product = grain, the kind is one of the three above, and the typed quantity is above the loaded balance, a line with icon `TriangleAlert` (`text-warning`, the same as the partner's warning; `text-warning-foreground` is near-white on the light theme and must not be used for text; not an error: no `aria-invalid`, no red; tied to the field by `aria-describedby`; `aria-live="polite"`, at most once per second):
  - N1 (approved): "O estoque da companhia vai ficar negativo." and under it, in `text-muted-foreground`, "Depois deste lançamento: −406,90 sc (−24.414,13 kg)."
  - N2 (approved), when the balance is already below zero: "O estoque da companhia vai ficar mais negativo." and "Depois deste lançamento: …" (same format, sacas first).
  - It needs `stock_balance:read` (the balance); without it there is no line and the 422 opens the dialog without numbers.
- **"Disponível" when the balance is zero or below:** N3 (approved), "Disponível: 0 sc. Saldo atual: −406,90 sc (−24.414,13 kg)." (no "nenhum"; with the balance exactly zero: "Disponível: 0 sc."); "Usar tudo" is disabled.
- **The submit never blocks** for these cases. It sends without the flag; the API answers 422 `negative_balance_unconfirmed` with `error.balance` (`owner_id` null) and the form opens the shared dialog. Any other case that the form blocked keeps `insufficient_stock` under "Quantidade".
- A "Perda" or a "Venda" transfer from the company's grain beyond its balance shows no warning: the 422 `insufficient_stock` text appears under "Quantidade" as today.

### The confirmation dialog (`components/shared/negative-balance-confirm.tsx`, same `ConfirmDialog`, `simple`, not destructive, focus on "Voltar")

The component chooses the variant by `error.balance.owner_id === null` (the company) and by `current < 0` (already negative). Buttons unchanged: "Lançar assim" and "Voltar" (the estorno dialog: "Estornar assim" and "Voltar").

```
+--------------------------------------------------------------+
| O estoque da companhia vai ficar negativo                    |
| Estoque da companhia em Milho, safra Milho safrinha 2026:    |
| hoje 1.874,97 sc (112.498,31 kg); depois deste lançamento,   |
| −406,90 sc (−24.414,13 kg).                                  |
| Marco Filho fica com 0,00 sc (0,00 kg).                      |
| Lançar assim? No fechamento da safra, você escolhe se ele    |
| vira sobra técnica ou se cobre com uma entrada.              |
|                         [ Voltar ] [ Lançar assim ]          |
+--------------------------------------------------------------+
```

| # | Where | Text (approved 2026-12-18 unless marked) | Before |
|---|---|---|---|
| N4 | Title | "O estoque da companhia vai ficar negativo" | company: none (refused) · partner: "O saldo do produtor vai ficar negativo" (stays) |
| N5 | Title, already negative (AC-9) | "O estoque da companhia vai ficar mais negativo" | none |
| N6 | Body 1, with the numbers, harvest | "Estoque da companhia em {produto}, safra {safra}: hoje {x} sc ({kg} kg); depois deste lançamento, −{y} sc (−{kg} kg)." For "mais negativo", "hoje" is written with the sign: "hoje −{x} sc (−{kg} kg)" | none |
| N7 | Body 1, no harvest (AC-8: never nets the two balances) | "Estoque da companhia em {produto}, sem safra: hoje {x} sc ({kg} kg); depois deste lançamento, −{y} sc (−{kg} kg)." | none |
| N8 | Body 2, only a transfer, only when the destination's resulting balance is known (the form already reads the destination balance for "Disponível"-like hints with `stock_balance:read`; else the line is absent) | "{destino} fica com {z} sc ({kg} kg)." (a negative destination is written with the sign). **Own-to-own correction (destination = the company's stock, another harvest or no harvest; approved):** "Estoque da companhia, safra {safra}, fica com {z} sc ({kg} kg)." and, without harvest, "Estoque da companhia, sem safra, fica com {z} sc ({kg} kg)." | none |
| N9 | Closing question, harvest, **cerealista (`GrainMerchant`)** | "Lançar assim? No fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada." (decided by the user, 2026-12-19, Q-14 (a)). **A farm (`Farm`, Q-15 (a), decided 2026-12-19)** has no closing and sees N10's text instead: "Lançar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo»." The shared component reads the active company's kind (the session; no API field) | producer: "Lançar assim? Depois, faça uma transferência para ele." |
| N10 | Closing question, no harvest | "Lançar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo»." | none |
| N11 | Without the numbers (`balance.resulting` null: no `stock_balance:read`) | the API's message (N12/N13) as it comes, then "Lançar assim?" (no advice sentence for the company; in the estorno dialog: the API's message, then "Estornar assim?") | producer: the API's message + "Lançar assim? Depois, faça uma transferência para ele." |
| N12 | API message, `negative_balance_unconfirmed`, company, harvest | "O estoque da companhia não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo." | company: "Saldo insuficiente no estoque da companhia." (`insufficient_stock`) |
| N13 | API message, company, no harvest | "O estoque da companhia não tem essa quantidade no saldo sem safra. Se lançar assim, o saldo dele fica negativo." (changed by the user, 2026-12-18) | same |
| N14 | Pending / buttons / Esc / focus | unchanged ("Lançando…", "Voltar" returns the focus to "Quantidade") | — |

- The estorno dialog (`movement.md`) uses the same body: N15, "Estoque da companhia em {produto}, safra {safra}: hoje {x} sc ({kg} kg); depois do estorno, −{y} sc (−{kg} kg). Estornar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo»." (title N4; "Estornar assim"; the reason typed stays). Without harvest (approved, N15 variant, mirrors N7): "Estoque da companhia em {produto}, sem safra: hoje {x} sc ({kg} kg); depois do estorno, −{y} sc (−{kg} kg). Estornar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo»." Without the numbers: the API's message (N12/N13) and "Estornar assim?". Before: 422 `insufficient_stock` with "Saldo insuficiente no estoque da companhia." and "O estoque já não tem a quantidade que este ajuste adicionou.", now only for non-grain.
- A 409 or another error on the confirmed request closes the dialog, as in section 4. `harvest_closing_in_force` is unchanged.

### After the movement is registered

- N16 (approved), estorno toast: "Ajuste estornado. O estoque da companhia ficou em −{x} sc." (before: none for the company; the partner's toast stays). Without the quantity: "O estoque da companhia ficou negativo." The user asked for "Lançamento estornado." unless only an adjustment can be reversed here: only an adjustment can. The company's grain stock goes below zero through a reversal only when the reversed movement is an "Aumentar o saldo" adjustment (spec #145 S1, "reversal of a manual increase adjustment"; `manual-movement-reversal.md`: the reversal of an exit or a loss gives grain back and never lowers a balance), and the toast of an adjustment reversal is "Ajuste estornado." So the text stays "Ajuste estornado."
- N17 (approved; not built), form toast, built only with the toast of section 4, which is **not built** yet: "{Saída|Transferência|Ajuste} registrada. O estoque da companhia ficou em −{x} sc." Until then the usual toasts stay ("Saída registrada.", "Transferência registrada.", "Ajuste registrado.").
- N18: the audit and the movement page need no new text; the movement's page already lists the lines.

### Saldos (`stock-balances.md`)

- The company's row: owner cell "Estoque da companhia", quantity "−24.414,13 kg" with "−406,90 sc" under it, `text-destructive`, hidden word "negativo:", badge "Saldo negativo" (the same badge as the partner's; the AC says "Negativo", the badge stays **"Saldo negativo"**: decided by the user, 2026-12-18, B1). "Valor" and "Custo médio" stay "—" (grain).
- N19, the notice text (title "{n} saldos negativos." unchanged), see section 2 for the old text: "Algum saldo está abaixo de zero. Para cobrir o de um parceiro, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o do estoque da companhia, registre uma entrada ou um ajuste de «Aumentar o saldo»" (approved up to here) and, **for a cerealista only** (proposed by the PO 2026-12-19, as Q-14 (a)): "; no fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada." **A farm (Q-15 (a), decided 2026-12-19): the notice ends after «Aumentar o saldo».** (The company kind comes from the session.) One text per company kind for any mix, so the count request stays one (no second request to tell who is negative).
- N20 (approved), empty with only the filter: "Nenhum saldo está negativo agora." (before: "Nenhum parceiro está com saldo negativo agora.")
- N21 (approved as designed, B2, 2026-12-18), row action rule, not a text: a negative **company** row has no "Registrar transferência" (that action covers a partner's balance, "Para" = the owner); it keeps "Registrar movimento" (link with `dono=companhia`, so the clerk can pick "Entrada" or "Ajuste").
- N22 (approved, unchanged), the row menu name stays: "Ações de Milho, Estoque da companhia, Milho safrinha 2026".

### Home (N23, N24)

- N23 (approved): the informational card "Saldos negativos (quantidade)" (`dashboard/card.md`) is a plain number; it counts the company's negative row by itself (the API's `negative=true` count). **No text change**; the card has no producer wording. The title is the member's.
- N24 (approved; used only if the alert card of section 3 comes back): "{n} saldos abaixo de zero" ("1 saldo abaixo de zero"), call "Cada um precisa de uma cobertura: de um produtor, uma transferência; do estoque da companhia, uma entrada ou um ajuste." (before: "{n} saldos de produtores abaixo de zero", "Cada um precisa de uma transferência: de outro produtor ou do estoque da companhia."); the empty state "Nenhum saldo negativo." (before: "Nenhum produtor com saldo negativo.").

### The harvest position and the closing (S2)

Texts N25 to N35 live in `finance/harvest-position.md` ("The company's negative stock") and `finance/harvest-closing-form.md` ("The company's negative balance"), `finance/harvest-closing.md`. N25 (its closing clause is now the PO's 2026-12-19 wording; the position page is the cerealista's only, so there is no farm variant), N27 to N35 and the new N39 to N50 are redrafted to the owner's per-line choice (2026-12-18, 2026-12-19). N26 is approved. The assistant's texts (N36 to N38) are listed below.

### The assistant (`backend/mcp/src/tools.rs`, no screen)

- N36 (approved), the tool description replaces "O estoque da companhia nunca fica negativo." with: "No estoque da companhia, só saída, ajuste para menos e correção de dono ou safra de grão podem deixá-lo negativo, e só depois da confirmação do usuário. Outros produtos e outros lançamentos recusam com «Saldo insuficiente no estoque da companhia.»"
- N37 (approved with the user's change), the preview item (AC-12), harvest: "Saldo negativo: este lançamento deixa o estoque da companhia em {produto}, safra {safra}, em -{y} sc (hoje: {x} sc). Ao confirmar, ele é lançado mesmo assim." (the assistant keeps the plain hyphen, B3; "sc" after {y} and {x}).
- N38 (approved with the same change), the preview item, no harvest: "Saldo negativo: este lançamento deixa o estoque da companhia em {produto}, sem safra, em -{y} sc (hoje: {x} sc). Ao confirmar, ele é lançado mesmo assim."
- The assistant's lines for no permission and for unreadable balances: approved as written (2026-12-18).
- Non-grain company stock keeps "Saldo insuficiente no estoque da companhia." and no token. Without `stock_balance:read` the preview shows no numbers and no flag (#82 AC-24a).

### Frontend changes (files named by the specs)

- `components/shared/negative-balance-confirm.tsx`: variants by `owner_id === null` and `current < 0` (N4 to N13); the "Estornar assim" variant (N15).
- Movement form (`features/inventory`, `movement-schema.ts` and the quantity step `produto`/`origem`): the warning N1/N2, "Disponível" N3, no client block, the 422 `negative_balance_unconfirmed` for the company opens the dialog; `apiErrors` keeps `insufficient_stock` to `quantity` for the non-grain cases.
- Reversal dialog (`ReverseMovementDialog`, `movement.md`): the company variant of the confirmation replaces the error for grain.
- Saldos: the notice text N19 and the empty text N20; the row action rule N21.
- Harvest position and closing screens: see their specs.
- MSW fixtures and tests: a company negative in `stock-balances`, in the harvest position (`company_stock` < 0) and in the closing preview.

## Accessibility

- The ticket alert is `role="status"` only when it appears after "Atualizar"; on load it is plain content. The sign is "−" (U+2212) with the hidden word "negativo"; the badge has text. Nothing depends on color.
- The card's count and the call are one `section`; "Ver saldos" has the name "Ver saldos negativos". The confirm dialog is the standard `ConfirmDialog` (6.4) with the focus on "Voltar" and returned to "Quantidade".
- Targets 44 px; the new switch has a visible label; 360 px has no sideways scroll.

## Open points

- The texts of the ADR's table D9 are adopted as they are; "Devendo" and "Total no silo" (net) are the PO's labels (ADR open question 3): confirm.
- The tickets list could filter `?negative_balance=true` (the API has it); not designed in this slice.
- Whether a member without `stock_balance:read` should see the card count is decided here as no (the count is a stock read).

**Implementation:** Vitral (frontend against ADR D9 on MSW), QA Frontend; PO confirms the texts.
