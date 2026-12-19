# Fechar safra

**Route:** `/comercial/fechamentos-de-safra/novo` (the harvest in `?safra={id}`, required) · **Layout:** App · **Users:** the owner (closes the harvest at its end); anyone who holds `harvest_closing:create` · **Permission to open:** owner or `harvest_closing:create`; the page also reads the harvest's closings with `finance_report:read` (a member with only `harvest_closing:create` can still preview and close, but the module hides the position and the closings from him, see the states) · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md) (the sobra técnica comes from the scale, so only a cerealista has one; a farm's page has no sobra section)

Rules: `backend/crates/finance/docs/harvest-position.md` (The position, The sobra técnica, The closing, Usecases, Routes, Errors), `backend/crates/finance/docs/integration.md` (Ports: `TicketDirectory.refused_own_stock_exits`, Events), `backend/crates/inventory/docs/tickets-and-purchases.md` (A harvest's sobra técnica), `backend/crates/weighing/docs/stock.md` (a harvest closing's sobra técnica), `docs/product/features/harvest-close.md` (#32, slice 1; slice 2 as the module's docs now describe it, `harvest-closing.md`). Contract: `GET /harvest-closings/preview?harvest_id=` and `POST /harvest-closings`; the operation ids follow the module's pattern (`finance_harvest_closing_preview`, `finance_harvest_closing_close`) and are confirmed when the backend is built. Patterns: `design-system.md` 3.5 (Form), 6.3, 6.4, 6.5, 6.8, 6.13, 7.1, 7.2, 8, 9; `HarvestProductFigures` (`harvest-position.md`).

## Purpose

"The harvest close is when it ends; in the system we click a button 'Fechar safra'." One job on this page: **see what the closing will keep, adjust the two things only the owner knows (which refused loads are really the sobra, and the price of the sobra), and confirm.** Nothing is saved until the confirmation.

The closing:

- keeps the harvest's position as it is at the moment of the confirmation (bought, sold, averages, gain, result, coverage, and the balance of every owner as it was before the sobra) and never recomputes it;
- finds the **sobra técnica** by itself, in the company's own loads that the stock refused for lack of balance (the grain that went out beyond the ledger), and records it as an increase of the company's own stock; the company's own negative grain balance (#145) is **never** turned into sobra by itself: the page shows it apart, per product, and the owner chooses "Sobra técnica" or "Cobrir com entrada" (section "The company's negative balance" below); then the refused loads are posted again and become sales to their buyers, like any sale;
- saves the closing as **Parcial** when some purchase or sale still has no price;
- blocks nothing afterwards: purchases, sales, withdrawals, fixations, and tickets of the harvest are accepted as before.

## Flow

```mermaid
flowchart TD
    P["Posição da safra: Fechar safra"] --> V["Esta página: prévia do fechamento"]
    V --> C{"A safra já foi fechada?"}
    C -->|"sim"| F["Aviso e Ver o fechamento"]
    C -->|"não"| E["Conferir os números, tirar cargas, digitar o preço da sobra"]
    E --> N{"Algum produto com saldo negativo no estoque da companhia?"}
    N -->|"não"| B["Botão Fechar safra"]
    N -->|"sim"| Q["Escolher por produto: Sobra técnica (só o dono) ou Cobrir com entrada"]
    Q -->|"todos escolhidos"| B
    B --> D{"Hoje é antes do fim da safra?"}
    D -->|"sim"| G["Confirmação: A safra termina em dd/mm/aaaa. Fechar mesmo assim?"]
    D -->|"não"| H["Confirmação: Fechar a safra X?"]
    G --> I["POST /harvest-closings"]
    H --> I
    I -->|"201"| J["Página do fechamento: sobra Aguardando o estoque"]
    I -->|"422 harvest_already_closed"| F
    I -->|"409 conflict"| K["Aviso na confirmação e Ver a posição"]
    J -->|"HarvestSurplusRecorded"| L["Sobra lançada; tickets lançados de novo como vendas"]
    J -->|"HarvestSurplusRejected"| M["Sobra não lançada no estoque: o que fazer"]
```

The last two steps are on the closing's page (`harvest-closing.md`); the stock answers a moment after the closing is saved.

## Layout

Desktop, a cerealista, Soja 2025/26, with the example of AC-1 (two refused loads, a sobra of 21.399 kg) and 300 sc sold without a price:

```
+------------------------------------------------------------------------------+
| Posição da safra / Fechar safra                                              |
|                                                                              |
| Fechar safra Soja 2025/26                                                    |
| 01/09/2025 a 30/04/2026                                                      |
|                                                                              |
| (i) O fechamento guarda a posição da safra como ela está agora. Depois dele, |
|     compras, vendas, retiradas e tickets continuam sendo aceitos, mas o que  |
|     foi guardado não muda.                                                   |
|                                                                              |
| (!) Há 300,00 sc vendidas sem preço: o resultado fica parcial.               |
|     Ver vendas sem preço                                                     |
|                                                                              |
| Soja                                                                         |
| [ the result, the coverage and the owners: HarvestProductFigures, preview ]  |
|                                                                              |
| Sobra técnica de Soja                                                        |
| O grão que saiu do silo da companhia além do que o estoque tinha: cargas do  |
| estoque da companhia que o estoque recusou por falta de saldo.               |
| +--------------------------------------------------------------------------+ |
| | [x]  Ticket   Pesado em          Comprador         Quantidade            | |
| | [x]  1201     12/04/2026 08:12   Agro Comércio     250,00 sc  15.000 kg  | |
| | [x]  1202     15/04/2026 10:40   Agro Comércio     106,65 sc   6.399 kg  | |
| +--------------------------------------------------------------------------+ |
| 2 de 2 cargas incluídas. As que você tirar continuam recusadas pelo estoque. |
|                                                                              |
|   Cargas incluídas                                  356,65 sc   21.399 kg    |
|   Menos o estoque da companhia na safra               0,00 sc        0 kg    |
|   Sobra técnica                                     356,65 sc   21.399 kg    |
|                                                                              |
| Preço da sobra                                                               |
| [ R$ 120,00 ] por saca                                                       |
| Começa pela lousa de agora (R$ 120,00 / sc). Entra no resultado do           |
| fechamento; o dinheiro de verdade vem das vendas das cargas.                 |
| Valor da sobra                                              R$ 42.798,00     |
|                                                                              |
| Resultado total                                                              |
| R$ 61.798,00                                                                 |
| Resultado bruto R$ 19.000,00  +  Sobra técnica R$ 42.798,00                  |
|                                                                              |
|------------------------------------------------------------------------------|
|                                         [ Cancelar ] [ Fechar safra ]        |
+------------------------------------------------------------------------------+
```

`max-w-3xl`, the Form template (3.5): the sections stacked with `gap-8`, the `FormActions` bar sticky at the bottom. The three groups of `HarvestProductFigures` are those of the position page, in `preview` mode: the same words and the same layout, so the owner reads here what he read there. A harvest with several products repeats the product section (figures, then its sobra) for each one, in the API's order, and "Resultado total" comes once, at the end, as the sum of the products' gross result, their "Sobra já lançada" (slice 2, when there is one: "Resultado bruto R$ 19.000,00 + Sobra já lançada R$ 42.798,00 + Sobra técnica R$ 10.000,00"), and their new sobra's value; each part is written only when it exists.

A farm, or a cerealista with no refused load, has no table in "Sobra técnica":

```
| Sobra técnica de Soja                                                        |
| Nenhuma carga da companhia foi recusada por falta de saldo. Não há sobra     |
| técnica nesta safra.                                                         |
```

(On a farm the whole section is absent: there is no scale, so the line would only confuse.)

Phone (360 px): one column at 44 px. The tickets become blocks: the checkbox and "Ticket 1201" on the first line (the label is one 44 px target), "12/04/2026 08:12 · Agro Comércio" below, the quantity on the right of a third line ("250,00 sc · 15.000 kg"); the three sums as labelled pairs; "Preço da sobra" full width with the addon "por saca"; "Resultado total" as the largest figure; the bar at the bottom has "Cancelar" and "Fechar safra" side by side. The figures of the product are those of the position's phone layout.

## The company's negative balance (#145, S2, AC-17 to AC-22; texts N27 to N35 and N39 to N46; rule of 2026-12-18, answers of 2026-12-19, ADR 0052 Amendment 1 A2 to A5)

The closing **never turns the company's negative grain balance into sobra técnica by itself** (user, 2026-12-18). For each product of the harvest whose own-stock balance is below zero (`negative_quantity` above 0 in the preview; made by a confirmed manual movement, `inventory/negative-balance.md`, section 7), the page draws **one line** below the product's sobra block, with two choices for the whole negative (no split, Q-9), **nothing preselected** (Q-11):

- **"Sobra técnica"**: the negative joins the product's sobra at the sobra's price, enters "Valor da sobra" and "Resultado total", and the stock records the adjustment that brings the balance to 0. **Only the owner may choose it** (the result grows with no cash or grain coming in).
- **"Cobrir com entrada"**: the harvest closes with the negative kept in the stock, out of the sobra and the result. The stored closing keeps the line and the choice as history; the missing entry is posted later from the closing's page (`harvest-closing.md`, "A negative covered with an entry"). Whoever may close may choose it.

A product with no negative has no line and needs no choice. A product with a positive or zero company balance keeps the line "Menos o estoque da companhia na safra" and its formula as today (AC-5, AC-6). **The loads' sobra is not this choice**: refused loads are still proposed, checked or left out, and still become the sobra (with a negative balance the loads' sobra is the loads' weight; with no loads, 0; AC-17). With "Cobrir com entrada" and refused loads, the loads are still recorded as sobra and reposted as sales, and the company keeps the same negative (AC-22; the netting is the backend's, no screen text).

The screen reads `negative_quantity` (grams, `null` without a negative) from the preview. The preview's `surplus_quantity` is the loads' sobra only; the screen adds the negative's part when "Sobra técnica" is chosen (the sums below). Sem safra is never in a closing.

What changes on the page (N27 to N35 redrafted; N39 to N46 new):

| # | Where | Text | Before (the held draft or the original) |
|---|---|---|---|
| N27 | Description under "Sobra técnica de {produto}" | back to the original, the loads only: "O grão que saiu do silo da companhia além do que o estoque tinha: cargas do estoque da companhia que o estoque recusou por falta de saldo." (the negative is no longer in this block) | held draft: "…cargas recusadas por falta de saldo e saldo negativo do estoque da companhia." (withdrawn) |
| N28 | The sums, only when "Sobra técnica" is chosen for the negative (the line is absent otherwise, and "Sobra técnica" is then the loads' sobra only) | a line between "Cargas incluídas" and "Sobra técnica": "Mais o saldo negativo, como sobra   406,90 sc   24.414 kg" (with no load, "Cargas incluídas   0,00 sc   0 kg" stays above it) | held draft: "Mais o estoque da companhia negativo na safra" (always) |
| N29 | A product with no refused load | with no negative: "Nenhuma carga da companhia foi recusada por falta de saldo. Não há sobra técnica nesta safra." (the original). With a negative: only "Nenhuma carga da companhia foi recusada por falta de saldo." (the second sentence would be false if the owner chooses "Sobra técnica") | held draft: "…e o estoque da companhia não está negativo…" (withdrawn) |
| N30 | A product whose loads are all left out | "Nenhuma carga incluída: não há sobra técnica." Not shown when "Sobra técnica" is chosen for the negative (there is a sobra) | unchanged; the condition is new |
| N31 | Helper under "Preço da sobra" when the sobra is only the negative (no load included) | "Começa pela lousa de agora (R$ 120,00 / sc). Entra no resultado do fechamento." (with loads: the original, "…; o dinheiro de verdade vem das vendas das cargas.") | same |
| N32 | A line of the confirmation, when "Sobra técnica" is chosen for the negative | no loads: "O estoque da companhia ganha {406,90 sc} de {Milho} (sobra técnica) e o saldo negativo volta para 0,00 sc." With loads: "O estoque da companhia ganha {506,90 sc} de {Milho} (sobra técnica): {406,90 sc} do saldo negativo e {100,00 sc} das cargas. O saldo volta para 0,00 sc." The line about the tickets stays as today (absent when none is included) | "O estoque da companhia ganha {356,65 sc} de {Soja} (sobra técnica)." (kept when there is no negative) |
| N33, N34 | the closing's page | `harvest-closing.md` | |
| N35 | Sentence under the description (which loads come), only for a product with a negative | adds: "O saldo negativo do estoque da companhia fica à parte, logo abaixo: ele só entra na sobra se o dono escolher «Sobra técnica»." | held draft: "…entra sempre na sobra." (withdrawn) |
| N39 | "Sobra técnica" for a member who is not the owner (user, 2026-12-19) | the option is **disabled** (a disabled radio, still in the reading order), with the short reason on its label line in `text-muted-foreground`: "Só o dono pode escolher." and, as its visible description in place of N41, the full sentence: "Só o dono pode escolher «Sobra técnica»: ela entra no resultado da safra sem entrada de dinheiro nem de grão." It is the same sentence as the server's 403 message (ADR 0052 A4), so the screen and the server say one thing. Not a `Tooltip` (a disabled control gets no hover or focus). The PO's variant ("Só o dono da empresa pode escolher sobra técnica, porque ela entra…", spec AC-21a) is not used | none |
| N40 | The line's group: legend and helper | legend: "Saldo negativo de {Milho}: {406,90 sc} ({24.414,13 kg})"; helper: "Saiu mais grão do que o estoque tinha. Escolha o que fazer com ele neste fechamento." | none |
| N41 | Option "Sobra técnica", description (owner) | "Entra na sobra e no resultado da safra, ao preço da sobra. O saldo do estoque da companhia volta para 0,00 sc." | none |
| N42 | Option "Cobrir com entrada", description | "Não entra na sobra nem no resultado. O saldo continua negativo até você lançar a entrada que faltou." | none |
| N43 | Why "Fechar safra" is disabled (AC-21): visible beside the bar and tied to the button | "Falta escolher o que fazer com o saldo negativo de {Milho}." (two products: "…de {Milho e Soja}."; three or more: "…de {Milho, Soja e Trigo}.") | none |
| N44 | 422 `negative_choice_required` (a stale page), under the line's legend | the API's message: "Escolha «Sobra técnica» ou «Cobrir com entrada» para o saldo negativo de {Milho}." | none |
| N45 | 403 `forbidden` on a close with "Sobra técnica" by a non-owner (a stale session) | an `Alert` destructive in the dialog with the API's message: "Só o dono pode escolher «Sobra técnica»: ela entra no resultado da safra sem entrada de dinheiro nem de grão."; the choice of that line is cleared, the option becomes disabled, and the member's permissions are refreshed (section 8) | none |
| N46 | A line of the confirmation, "Cobrir com entrada" | "O saldo negativo de {Milho}, {406,90 sc}, continua no estoque da companhia e fica fora da sobra e do resultado. Lance a entrada que faltou depois, na página do fechamento." | none |

Layout, a cerealista with the real case's figures, no refused load, signed in as the owner, before any choice (Milho safrinha 2026). The figures block above it is `HarvestProductFigures` in `preview` mode, which draws N25 without its last sentence (the choice is right here):

```
| Sobra técnica de Milho                                                       |
| O grão que saiu do silo da companhia além do que o estoque tinha: cargas do  |
| estoque da companhia que o estoque recusou por falta de saldo.               |
| Nenhuma carga da companhia foi recusada por falta de saldo.                  |
|                                                                              |
| Saldo negativo de Milho: 406,90 sc (24.414,13 kg)                            |
| Saiu mais grão do que o estoque tinha. Escolha o que fazer com ele neste     |
| fechamento.                                                                  |
|   ( ) Sobra técnica                                                          |
|       Entra na sobra e no resultado da safra, ao preço da sobra. O saldo do  |
|       estoque da companhia volta para 0,00 sc.                               |
|   ( ) Cobrir com entrada                                                     |
|       Não entra na sobra nem no resultado. O saldo continua negativo até     |
|       você lançar a entrada que faltou.                                      |
|                                                                              |
| Resultado total                                                              |
| R$ 0,00                                                                      |
|------------------------------------------------------------------------------|
| Falta escolher o que fazer com o saldo negativo de Milho.                    |
|                                           [ Cancelar ] [ Fechar safra ]      |
```

After "Sobra técnica" is chosen (the sums, the price and the value appear; 406,90 sc × R$ 120,00 = R$ 48.828,00, an example):

```
|   (o) Sobra técnica                                                          |
|   ( ) Cobrir com entrada                                                     |
|                                                                              |
|   Cargas incluídas                                    0,00 sc          0 kg  |
|   Mais o saldo negativo, como sobra                 406,90 sc     24.414 kg  |
|   Sobra técnica                                     406,90 sc     24.414 kg  |
|                                                                              |
| Preço da sobra  [ R$ 120,00 ] por saca                                       |
| Começa pela lousa de agora (R$ 120,00 / sc). Entra no resultado do           |
| fechamento.                                                                  |
| Valor da sobra                                               R$ 48.828,00    |
```

For a member who is not the owner, the first option reads (N39):

```
|   ( ) Sobra técnica (desativada)                Só o dono pode escolher.     |
|       Só o dono pode escolher «Sobra técnica»: ela entra no resultado da     |
|       safra sem entrada de dinheiro nem de grão.                             |
|   ( ) Cobrir com entrada                                                     |
```

Behavior:

- The line is a `RadioGroup` per product with a negative, required, with no `defaultValue`. "Cobrir com entrada" changes nothing in the sums; "Sobra técnica" adds N28 and, if there was no sobra before, the price field. The person may change it freely until the close.
- "Fechar safra" is `disabled` while any line has no choice (Q-12), with N43 as visible text beside the bar, tied to the button by `aria-describedby`. The server refuses too (N44).
- The sums, "Valor da sobra" and "Resultado total" never include the negative until "Sobra técnica" is chosen for it (AC-17).
- A hidden polite status names the choice: "Saldo negativo de Milho: sobra técnica." or "Saldo negativo de Milho: cobrir com entrada."
- The choices stay in the form's state only, as the checks and the prices do.
- The close sends the choice per product in `negative_choice` (`surplus` or `cover`); a product with no negative sends none. If the balance changed since the preview, the server ignores a choice for a product no longer negative and applies the choice to the whole negative as it is then (Q-9); the page needs no text for it.
- The price is sent as today: required while the product's sobra (loads plus a negative chosen as "Sobra técnica") is above 0, never 0 (#113); `excluded_ticket_ids` is `[]` when there is no load. With "Sobra técnica" and no load the closing publishes `HarvestClosed` with empty `ticket_ids` and nothing is reposted; with "Cobrir com entrada" and no load there is no sobra and no event. The stock's answer shows on the closing's page (status "Aguardando o estoque", then "Lançada no estoque").
- After a reopening: a "Sobra técnica" that was recorded is "Sobra já lançada" and never counted twice (AC-18, no new text). A "Cobrir com entrada" line shows again in the new closing while the balance is still below zero, with its current quantity and **no choice preselected**; if an entry brought it to 0 or above, there is no line.

## The confirmation

`ConfirmDialog` (`simple`, an `AlertDialog`: it closes only by its buttons and Esc) opens from "Fechar safra". Its title and its list depend on the case; the buttons are always "Cancelar" and "Fechar safra" (`default`, not destructive: nothing is removed), pending "Fechando…" with both disabled.

```
+--------------------------------------------------------------+
| Fechar a safra Soja 2025/26?                                 |
| A posição de agora fica guardada e não muda mais.            |
|                                                              |
| • O estoque da companhia ganha 356,65 sc de Soja (sobra      |
|   técnica).                                                  |
| • Os tickets 1201 e 1202 voltam para o estoque e viram       |
|   vendas para os compradores.                                |
| • O resultado fica parcial: há 300,00 sc vendidas sem preço. |
| • Compras, vendas, retiradas e tickets da safra continuam    |
|   sendo aceitos depois.                                      |
| • Por enquanto, um fechamento não pode ser desfeito. O ajuste|
|   da sobra não tem estorno; se estiver errado, corrija com   |
|   outro ajuste.                                              |
|                                                              |
|                        [ Cancelar ] [ Fechar safra ]         |
+--------------------------------------------------------------+
```

| Case | Title | Lines |
|---|---|---|
| Today (Brasília) is before the harvest's end (`harvest_ends_on` of the preview; AC-14) | "A safra termina em 30/04/2026. Fechar mesmo assim?" | the description is "Você está fechando antes do fim da safra." and then the same lines |
| Otherwise | "Fechar a safra Soja 2025/26?" | description "A posição de agora fica guardada e não muda mais." |

The list, with each line shown only when it applies:

- **Sobra above 0, per product:** "O estoque da companhia ganha {356,65 sc} de {Soja} (sobra técnica)." With a negative chosen as "Sobra técnica": N32 (above).
- **A negative chosen as "Cobrir com entrada", per product:** N46, "O saldo negativo de {Milho}, {406,90 sc}, continua no estoque da companhia e fica fora da sobra e do resultado. Lance a entrada que faltou depois, na página do fechamento." (with refused loads too, the sobra line of the loads comes before it).
- **Tickets taken** (included, whatever the sobra): "Os tickets {1201 e 1202} voltam para o estoque e viram vendas para os compradores." (up to three codes, then "e mais {n}"; one ticket: "O ticket 1201 volta para o estoque e vira venda para o comprador."). With tickets and a sobra of 0 (the company's balance covers them): "Os tickets {1201 e 1202} são lançados de novo e viram vendas: o estoque da companhia já cobre essas cargas." (one ticket: "O ticket 1201 é lançado de novo e vira venda: o estoque da companhia já cobre essa carga."; same cut at three codes, then "e mais {n}") These lines are absent when no load is included.
- **Unpriced** (AC-15): "O resultado fica parcial: há {300,00 sc} vendidas sem preço." and/or "…há {200,00 sc} compradas sem preço." When the closing has more than one product, each line names its product: "O resultado fica parcial: há {300,00 sc} de {Soja} vendidas sem preço." (one product: no name, the title already says it)
- **Always:** "Compras, vendas, retiradas e tickets da safra continuam sendo aceitos depois."
- **Always, about undoing: two texts, one per slice.** The wireframe above shows the first.

| Version | When it is shown | The sentence about undoing | When there is a sobra, it adds |
|---|---|---|---|
| Slice 1 | until reopening ships | "Por enquanto, um fechamento não pode ser desfeito." | "O ajuste da sobra não tem estorno; se estiver errado, corrija com outro ajuste." |
| Slice 2 | when reopening ships (`harvest-closing.md`, "Reopening") | "Um dono pode reabrir a safra depois: o fechamento fica no histórico, e a sobra e as vendas das cargas continuam como estão." | the same sentence about the adjustment (the reopening does not reverse it) |

The switch is made by the release of slice 2, not by a flag the person sees.
- **A closing after a reopening** (slice 2) adds the first line of the list: "Este fechamento só inclui as cargas recusadas depois do fechamento de {30/04/2026}. A sobra já lançada continua como está e entra no resultado total." (when the date of the earlier closing is not known, the sentence reads "…depois do fechamento anterior." instead of "…depois do fechamento de {data}."; shown when a product has `carried_surplus_quantity` above 0, or the harvest has an earlier closing that was reopened).

The same sentences appear in the order of the products. The dialog does not repeat the figures: the owner has just read them.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (intro, unpriced warning, already closed, errors), `HarvestProductFigures` (`preview`), `Table` (the loads), `Checkbox`, `MoneyInput`, `RadioGroup` (the negative's choice), `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Money`, `Quantity`, `Button`, `FormActions`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `Empty`, `RequirePermission`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Incluir (a checkbox per load; the header checkbox "Incluir todas as cargas de {produto}" is three-state) | `Checkbox`; the accessible name of a row is "Incluir o ticket {código}" | no | checked: every proposed load is in | none | the unchecked ones go in `products[i].excluded_ticket_ids` (the ticket ids) |
| Saldo negativo de {produto} (a radio group per product with `negative_quantity` above 0; options "Sobra técnica" and "Cobrir com entrada"; the accessible name of the group is N40's legend) | `RadioGroup`, two options, vertical, 44 px targets | yes, for each such product | none: nothing preselected | N44 (server). In the form, "Fechar safra" stays disabled with N43 instead of a message after a click. "Sobra técnica" is disabled for a member who is not the owner (N39) | `products[i].negative_choice` (`surplus` or `cover`); absent for a product with no negative |
| Preço da sobra (por saca) | `MoneyInput` with the addon "por saca" (7.1); shown only for a product whose sobra (loads plus a negative chosen as "Sobra técnica") is above 0 | yes, while the sobra is above 0 | the lousa in effect now for the product (`price_per_sack` of the preview); empty when the product has no lousa | "Informe o preço da sobra por saca." · "Informe um valor maior que zero." | `products[i].surplus_price_per_sack` (cents); `i` is the product's position in the request |

- **The sobra is computed, never typed.** Its sacas and kilos are displayed from the loads that are checked and the company's balance, as the module does: the sum of the checked loads' quantities minus the product's `company_stock`, when positive, otherwise 0; with a negative balance, the loads' weight alone, plus the negative only when "Sobra técnica" is chosen for it (N28) (AC-5, AC-6: 21.399 kg − 6.000 kg = 15.399 kg, 256,65 sc; leaving ticket 1202 out gives 15.000 kg, 250,00 sc). It is a preview of the API's number, and the line "Sobra técnica" is the one that changes when a box is ticked; a polite status says "Sobra de Soja: 250,00 sc." at most once per second. The closing's response has the figure the API computed, and the closing's page shows that one.
- **The value of the sobra** is `quantity in grams × price in cents ÷ 60.000`, half up, as `valueOf` does (7.1, "Value of a quantity"); a preview, replaced by the API's number after saving. It updates as the price is typed.
- **A price changed from the lousa** shows a `link` button under the field, "Voltar para a lousa (R$ 120,00)", that puts the lousa's price back. A product with no lousa in effect has the field empty and the helper "Não há lousa de {produto} em vigor. Digite o preço da sobra." (the field is required all the same).
- **A product whose loads are all left out** has no sobra: the price field disappears, the sums read 0, and the line "Nenhuma carga incluída: não há sobra técnica." appears. The ids of its loads still go in `excluded_ticket_ids` (the closing takes no ticket of that product).
- **Which loads are proposed** is the API's rule (AC-7: the company's own stock only; not a producer's or sócio's refused withdrawal; not a pesagem avulsa; not a removed ticket; not a ticket refused for another reason; not a ticket weighed before the harvest's start); the page says it in one sentence under the description, in `text-sm text-muted-foreground`: "Entram só cargas de saída do estoque da companhia, pesadas desde {01/09/2025} e recusadas por falta de saldo. Retiradas de produtores e de sócios, pesagens avulsas e tickets recusados por outro motivo não entram."
- **The loads' columns**: "Ticket" (the `ticket_scale_code` as a link that opens the ticket in a new tab, `target="_blank"` with `rel="noopener"` and the hidden words "abre em outra aba", so the price and the checks typed here are not lost), "Pesado em" (`DateTime` of the second weighing), "Comprador" (the buyer's name, "—" when the ticket has none), "Quantidade" (`Quantity` in sc with the kilos beside it, right-aligned). They come from the preview's tickets: `ticket_scale_code`, `second_weighing_at`, `customer_name` (`null` without a buyer, and also when `party` no longer finds him), and `quantity`; the module sends them so the owner can tell a load of the next harvest from the sobra by its date and its buyer.
- **The sobra already recorded** (slice 2, after a reopening): a product with `carried_surplus_quantity` above 0 shows, above its loads, the line "Sobra já lançada: {356,65 sc} (21.399 kg) · {R$ 42.798,00}" with the helper "Vem de um fechamento reaberto. Continua como está e não é lançada de novo; entra no resultado total." It is plain text (no field), and the proposal below it only holds loads refused since, because the module leaves out the loads of the reopened closings (those whose sobra was `Não lançada no estoque` are proposed again). The product's own sobra, price, and value are those of the new loads; "Resultado total" adds the bruto, "Sobra já lançada", and the new "Sobra técnica".
- The page keeps the checks and the prices in the form's state only (no draft in `sessionStorage`: the whole page is redone in a minute, and the loads can change by the next visit).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the preview. Opening writes nothing. When the preview answers 422 `harvest_already_closed` the page looks for the closing in force to offer the link (below). A member with `finance_report:read` also reads the harvest's closings (`per_page=1`), only to know whether the harvest was closed and reopened before (slice 2) | `GET /harvest-closings/preview?harvest_id=` → the same shape as a closing without `id`, `status`, `closed_at`, and the reopening: `harvest_id`, `harvest_name`, `harvest_starts_on`, `harvest_ends_on`, `partial`, `products` (the figures of the position, `carried_surplus_quantity` and `carried_surplus_value` for the sobra already recorded by reopened closings, `surplus_quantity` (the loads' sobra only), `negative_quantity` (grams, `null` without a negative balance), and the lousa in effect: `board_price_id` and `price_per_sack`, both `null` without one), `owners` (the balances per owner as before the sobra, each with `owner_name` and `group`; only for the owner or a member with `stock_balance:read`), `tickets` (the proposed loads, each with `ticket_id`, `product_id`, `quantity`, `ticket_scale_code`, `second_weighing_at`, and `customer_name`, `null` without a buyer); a harvest with a closing in force answers 422 `harvest_already_closed` ("A safra Soja 2025/26 já foi fechada em 30/04/2026. Reabra o fechamento para fechar de novo."). And, with `finance_report:read`, `GET /harvest-closings?harvest_id=&per_page=1` (`finance_harvest_closing_list`). Owner or `harvest_closing:create` |
| Fechar safra (the bar) | disabled until every negative line has a choice (N43); validates (a price above 0 for every product with a sobra), then opens the confirmation. With nothing wrong it does not call the API yet | none |
| Fechar safra (the dialog) | closes the harvest. On 201: the dialog closes, the person goes to the closing's page (`/comercial/fechamentos-de-safra/{id}`) and a toast says "Safra fechada." | `POST /harvest-closings` with `{ harvest_id, products: [{ product_id, surplus_price_per_sack, excluded_ticket_ids, negative_choice }] }`: one entry for each product that had proposed loads or a negative balance; the price is sent when the product has a sobra; `negative_choice` (`surplus` or `cover`) is sent for each product with a negative (ADR 0052 A2; 422 `negative_choice_required` without it, 403 `forbidden` for `surplus` by a non-owner); `excluded_ticket_ids` lists the unchecked ones. The API computes the position and the sobra again at that moment, saves the closing, and publishes `HarvestClosed` when it took tickets, in one transaction. Owner or `harvest_closing:create` |
| Cancelar | goes back to `/comercial/posicao-da-safra?safra={id}`; nothing was saved, so it asks nothing | none |
| Voltar para a lousa | puts the lousa's price back in the field | none |
| Ver vendas (ou compras) sem preço | opens the list already filtered, in a new tab | none |

The closing does not stop at the click: the stock and the scale answer a moment later, and the closing's page shows it (`harvest-closing.md`, 6.13).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the breadcrumb and the title at once; skeleton of the figures (a table of 4 rows and one of 3) and of the loads (3 rows) |
| Ready | as in the layout |
| Already closed (the preview, or the close, answers 422 `harvest_already_closed`; a reopened closing does not count, slice 2) | no form: an `Alert` `info` (`role="status"`) with the API's message as its text ("A safra Soja 2025/26 já foi fechada em 30/04/2026. Reabra o fechamento para fechar de novo.") and the button "Ver o fechamento" (the id comes from the harvest's closings, `finance_report:read`; the owner finds "Reabrir safra" there). The 422 of the close, inside the dialog, shows the same message in an `Alert` and the same button, and the confirm is disabled. A member without `finance_report:read` sees the message and no button |
| A harvest closed and reopened before (slice 2) | an `Alert` `info` under the intro: title "Esta safra já foi fechada e reaberta", text "A sobra e as vendas do fechamento anterior continuam como estão e entram no resultado total como «Sobra já lançada». Este fechamento guarda os números de agora e só inclui as cargas recusadas depois do anterior." with the link "Ver o histórico de fechamentos" (to the latest closing, which lists the others). Known from `GET /harvest-closings?harvest_id=&per_page=1` (a total above 0, with the preview open, means every earlier closing was reopened); a member without `finance_report:read` sees the same alert only when a product has a "Sobra já lançada", without the link |
| Unpriced operations | `Alert` `warning` (`role="status"`) above the figures, one line per case: "Há {300,00 sc} vendidas sem preço: o resultado fica parcial." (singular and plural by the quantity, as the whole page writes sacas) and "Há {200,00 sc} compradas sem preço: o resultado fica parcial."; with more than one product the line names it, "Há {300,00 sc} de {Soja} vendidas sem preço: …", one line per product and case, each with the link "Ver vendas sem preço" or "Ver compras sem preço"; the closing is not blocked. The closing page then carries the badge `Parcial` |
| No refused load | the line "Nenhuma carga da companhia foi recusada por falta de saldo. Não há sobra técnica nesta safra." (AC-8); the closing is saved with no sobra and nothing goes to the stock |
| Submitting | the dialog's button "Fechando…" with `Spinner`; both buttons disabled; the dialog does not close until the API answers |
| 422 `invalid` on `products.<i>.surplus_price_per_sack` | the dialog closes; the API's message under the price of that product, and focus on it |
| 422 `negative_choice_required` (`error.field` `products.negative_choice`) | the dialog closes; N44 under the legend of that product's line, and focus on its group |
| 403 `forbidden` ("Sobra técnica" by a non-owner) | N45 |
| A negative line, no choice yet | "Fechar safra" disabled, N43 beside the bar; "Cancelar" works |
| A negative line, a member who is not the owner | "Sobra técnica" disabled with N39; "Cobrir com entrada" works and closes the harvest |
| 422 `invalid` on `products.<i>.excluded_ticket_ids` | an `Alert` `warning` in the dialog: "As cargas propostas mudaram. A lista foi atualizada: confira e feche de novo." The page reads the preview again and resets the checks; the price typed stays |
| 409 `conflict` (two closings at the same moment, or the harvest changed) | an `Alert` destructive in the dialog with the API's message and the button "Ver a posição" (goes to the position, which then shows the closing if the other request won); the confirm is disabled |
| 404 `not_found` (the harvest was removed or is another company's) | `Not found` state (6.7): title "Safra não encontrada", text "Ela pode ter sido removida. Escolha outra safra.", button "Voltar para a posição" |
| Without `safra` in the URL | the person goes to `/comercial/posicao-da-safra`, where the harvest is chosen |
| 403 `forbidden` on the preview | `ForbiddenState`; on the close, a toast with the API's message and the member's permissions are refreshed (section 8) |
| Without `finance_report:read` (a member with only `harvest_closing:create`; the module means the two to go together) | the preview and the close work and show the figures they keep; the position, the closing's page, and the history are hidden from him (the module answers 403 for them), so there is no "Ver o fechamento", no "Cancelar" back to the position (it goes to the previous page), and after closing the page shows a `Alert` `success` "Safra fechada." with the text "Peça a quem pode ver os relatórios financeiros para abrir o fechamento." instead of going to the closing |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| Network failure on the close | an `Alert` destructive in the dialog "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays; the dialog stays open |
| Success | the toast "Safra fechada." and the closing's page |

## Responsive

360 px as above: the loads as blocks with 44 px checkboxes; the dialog is full width with 16 px margins and a stacked footer, the confirm on top (6.4); the sticky bar never hides the field in focus (`scroll-margin`).

## Accessibility

- `h1` "Fechar safra Soja 2025/26"; each product is an `h2` and its "Sobra técnica de Soja" an `h3`; the loads are in a real table with the hidden caption "Cargas recusadas por falta de saldo, de {produto}" and `th scope`; the header checkbox is named "Incluir todas as cargas de {produto}" and exposes `mixed` state.
- The sums are plain text; "Valor da sobra" and "Resultado total" update politely, at most once per second, with a hidden status that names the figure ("Resultado total: R$ 61.798,00.").
- The dialog has a title and a description, focus goes to "Cancelar" (an `AlertDialog`) and returns to "Fechar safra" on close; the list inside is a real `ul`.
- The links that open another tab say so ("abre em outra aba"); the unpriced warning is `role="status"`.
- The negative's choice is a `fieldset` with a `legend` (N40), a `RadioGroup` with the arrow keys, and each option's description tied by `aria-describedby`. The disabled "Sobra técnica" keeps its reason (N39) as visible text, never in a tooltip, and stays in the reading order. N43 is visible text tied to "Fechar safra" by `aria-describedby`, so the person who cannot focus a disabled button still reads why. Sums and the choice's status update politely.
- Errors tied to the price by `aria-describedby`, with an icon and words; the first invalid control takes focus.
- Colors: the warning and the info are alerts with icon and words, never color alone; the figures keep the position's contrast.

## Acceptance criteria covered

From `docs/product/features/harvest-close.md`:

| AC | Where |
|---|---|
| AC-1 (the preview proposes tickets 1201 and 1202, a sobra of 21.399 kg (356,65 sc), and the lousa as the price) | the loads table, the sums, and the price field with the lousa |
| AC-2, AC-3 (what the closing keeps, "Resultado total") | the figures in `preview` and "Resultado total"; the closing's page shows what was kept |
| AC-4 (the adjustment and the reposts) | the confirmation's lines; the result is on the closing's page |
| AC-5 (the company's own balance is discounted) | the line "Menos o estoque da companhia na safra" |
| AC-6 (leave a ticket out) | the checkboxes and the recomputed sobra |
| AC-7 (what the proposal leaves out) | the sentence under the description; the API decides |
| AC-8 (no refused ticket, no sobra) | the line "Nenhuma carga…" and no stock call |
| AC-9 (the stock refuses the sobra) | `harvest-closing.md` |
| AC-13 (a second closing: 422 `harvest_already_closed`; two at once: 409 `conflict`) | the "Already closed" state and the 409 row |
| AC-14 (before the harvest's end date) | the dialog's title "A safra termina em 30/04/2026. Fechar mesmo assim?" |
| AC-15 (300 sc sold without a price: warn, keep, mark "Parcial") | the warning above the figures, the dialog's line, and the badge on the closing |
| AC-16 (a price above 0; a left-out id that is not proposed) | the price field's messages and the 422 rows |
| AC-17 (403 without `harvest_closing:create`; 404) | `ForbiddenState`, the not-found state; the "Fechar safra" button on the position is absent without the permission |
| AC-10 to AC-12, AC-18, AC-19 | no interface of their own (the closing is a picture; a closed harvest still takes movements; the audit and the export are the API's) |

From `docs/product/features/company-negative-grain-balance.md` (#145, S2):

| AC | Where |
|---|---|
| AC-17 (the negative shown apart, never absorbed by itself) | the line with N40 to N42; the sums without it until chosen |
| AC-18 (reopening: "Sobra já lançada"; a "Cobrir com entrada" line comes back with no choice) | the last behavior bullet |
| AC-19 ("Sobra técnica": into the sobra, the value and the result) | N28, N32, the price field |
| AC-20 ("Cobrir com entrada": out of the sobra and the result) | N42, N46; the stored line is on `harvest-closing.md` |
| AC-21 (one line per product, no preselection, "Fechar safra" disabled, 422) | N43, N44, the field row |
| AC-21a (only the owner chooses "Sobra técnica") | N39, N45 |
| AC-22 (refused loads with "Cobrir com entrada") | no screen text; the loads stay in the table and become sales |
| AC-23 (the entry into the closed harvest) | `harvest-closing.md` |

## Open points

- **#145 S2 (2026-12-19):** the line's wording is the designer's draft for the user to see (N39 to N46); the user's own words are "Sobra técnica", "Cobrir com entrada" and "Só o dono pode escolher.".

- **Settled by the module's docs** (what was open before): the preview's tickets carry `second_weighing_at` and `customer_name`; the preview and the closing carry `harvest_starts_on` and `harvest_ends_on`, so the description, the explanation of the loads, and the early-closing question need no read of the harvest (and no `harvest:read`); the preview of a harvest with a closing in force answers 422 `harvest_already_closed`, as the close does.
- **Reopening** (slice 2) is designed on `harvest-closing.md` ("Reopening"), on the user's decision that the sobra and its sales stay. Until it ships the dialog says a closing cannot be undone; when it ships, the second text of the table in "The confirmation" replaces the first. After a reopening the preview proposes only the loads refused since (and those of a reopened closing whose sobra was `Não lançada no estoque`), and the sobra already recorded comes as "Sobra já lançada" and counts in "Resultado total".
- **Slice 1 and 2 are one backend**: the module's docs already contain the reopening (`harvest_closing_reopened`, `harvest_closing_surplus_pending`, `status`), so the texts of slice 2 can ship with the first release if `product-owner` and the user want it; the screens keep the two texts of the confirmation either way.
