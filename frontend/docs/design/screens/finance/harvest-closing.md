# Fechamento da safra

**Route:** `/comercial/fechamentos-de-safra/{id}` · **Layout:** App · **Users:** the owner or manager (what did the harvest end at, exactly as it was closed; reopens it), the financial clerk (follows the sobra técnica and the tickets that became sales) · **Permission to open:** owner or `finance_report:read`; the links inside show only to those who may read their targets; **reopening (slice 2) is the owner's only**, with no permission code of its own · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/harvest-position.md` (The sobra técnica, The closing: `HarvestClosing`, `SurplusStatus`, `OwnerGroup`, Usecases: closing get, Routes, Errors), `backend/crates/inventory/docs/tickets-and-purchases.md` (A harvest's sobra técnica: the adjustment is not reversible), `backend/crates/weighing/docs/stock.md` (the repost of the sobra's tickets), `docs/product/features/harvest-close.md` (#32, slice 1; slice 2, reopening, as the user decided it: the owner reopens, the sobra and its sales stay, only the figures are redone; the module's docs describe it in `harvest-position.md`, The closing, Reopening). Contract: `GET /harvest-closings/{id}` (`finance_harvest_closing_get`, confirmed when the backend is built) and `POST /harvest-closings/{id}/reopen`. Patterns: `design-system.md` 3.5 (Detail), 6.6, 6.7, 6.9, 6.13, 7.1, 7.2, 7.4, 8, 9; `HarvestProductFigures` (`harvest-position.md`).

## Purpose

A closing is a picture: what the harvest's position was at the moment the owner closed it, kept and never recomputed. This page shows it **exactly as it was kept**, and follows the one part that is still moving after the click: the sobra técnica, which the stock records and the scale reposts a moment later. One job: **read what was closed, and know whether the sobra reached the stock.**

The position (`harvest-position.md`) keeps showing today's figures; this page never does. The two are told apart in words on both.

**Slice 2: reopening.** The user decided the owner can reopen a closing and close the harvest again, and that **reopening keeps the sobra and its sales** (the grain physically left, so nothing of it is undone) **and only redoes the figures**. So reopening here is small and honest: the closing leaves force and stays in the history with who reopened it, when, and why; the harvest can be closed again with the numbers of then; and the new closing adds only the loads refused after the earlier one, carrying the sobra already recorded as "Sobra já lançada". The page gets one new action ("Reabrir safra"), one dialog, a "reopened" state of the page, and the list of the harvest's closings.

## Layout

Desktop, the closing of the feature's example (AC-2), the sobra recorded:

```
+------------------------------------------------------------------------------+
| Posição da safra / Fechamento                                                |
|                                                                              |
| Fechamento da safra Soja 2025/26     [ Ver a posição de hoje ] [ Mais ações v]|
| Fechada em 30/04/2026 por Ana Souza.                                         |
|                                                                              |
| (i) Estes números ficaram guardados em 30/04/2026 e não mudam, mesmo que a   |
|     safra continue recebendo compras, vendas e tickets.                      |
|                                                                              |
| Resultado total                                                              |
| R$ 61.798,00                                                                 |
| Resultado bruto R$ 19.000,00  +  Sobra técnica R$ 42.798,00                  |
|                                                                              |
| Soja                                                                         |
| [ the result, the coverage and the owners of the position page, with the     |
|   numbers of AC-2: Comprado 4.000,00 sc a R$ 115,50 / sc, Vendido 4.000,00   |
|   sc a R$ 120,25 / sc, Ganho por saca R$ 4,75 / sc, Resultado bruto         |
|   R$ 19.000,00, A entregar 1.000,00 sc, A receber 500,00 sc, Faltam 500,00   |
|   sc para cobrir as vendas, Da casa 35.561,00 sc (Marco, Carlito),           |
|   Terceiros 2.000,00 sc (João, Pedro), Total no silo 37.561,00 sc ]          |
|                                                                              |
| Sobra técnica de Soja                      [Lançada no estoque]              |
| 356,65 sc (21.399 kg) × R$ 120,00 / sc = R$ 42.798,00                        |
| Ver o ajuste no estoque                                                      |
| +--------------------------------------------------------------------------+ |
| | Ticket    Quantidade                                                     | |
| | 1201      250,00 sc   15.000 kg     Ver o ticket                         | |
| | 1202      106,65 sc    6.399 kg     Ver o ticket                         | |
| +--------------------------------------------------------------------------+ |
| As cargas voltam para o estoque logo depois do ajuste e viram vendas aos     |
| compradores. Veja a situação de cada uma no ticket.                          |
|                                                                              |
| Cargas recusadas e saldo negativo do estoque da companhia depois do          |
| fechamento não entram aqui. Registre-os à mão: um ajuste de estoque e,       |
| depois, o relançamento do ticket.                                            |
+------------------------------------------------------------------------------+
```

`max-w-3xl`, the Detail template (3.5). "Resultado total" is the page's first figure (`text-3xl`, as on the capacity panel), with its two parts under it. The figures of each product are `HarvestProductFigures` in `kept` mode: the words and layout of the position page, **without** the links to today's lists, and with the owners' totals added up from the kept balances (integers of grams, so the sums are exact).

Phone (360 px): the title in two lines (the name, then the badge), "Ver a posição de hoje" under it as an `outline` button at 44 px; the figures as the position's phone layout; the sobra as labelled pairs with the badge on its own line; the loads as blocks ("Ticket 1201", the quantity, "Ver o ticket" at 44 px).

## The sobra's situation

Each product with a sobra has a status block with a badge (6.9) that follows what the stock answered:

```mermaid
stateDiagram-v2
    direction LR
    state "Aguardando o estoque (requested)" as Requested
    state "Lançada no estoque (recorded)" as Recorded
    state "Não lançada no estoque (rejected)" as Rejected
    [*] --> Requested: Fechar safra
    Requested --> Recorded: o estoque registrou o ajuste
    Requested --> Rejected: o estoque recusou
```

| `surplus_status` | Badge | The block says |
|---|---|---|
| `Requested` | **Aguardando o estoque** (`info`, `Hourglass`) | "O estoque está registrando a sobra. Costuma levar poucos segundos." plus the wait of 6.13 |
| `Recorded` | **Lançada no estoque** (`success`, `CheckCircle2`) | "O estoque da companhia ganhou {356,65 sc} de {Soja}." with the link "Ver o ajuste" (`/estoque/movimentos/{surplus_movement_id}`, owner or `movement:read`) and the sentence about the loads (below) |
| `Rejected` | **Não lançada no estoque** (`destructive`, `XCircle`) | the cause and what to do, below |
| none (no sobra) | no badge | "Sem sobra técnica nesta safra." (when the closing took loads and the company's balance covered them: "Sem sobra técnica: o estoque da companhia já cobria as cargas.") |

**The company's negative balance on the stored closing (#145, AC-19, AC-20, AC-23; texts N33, N34, N47, N48; redrafted 2026-12-19 to the owner's per-line choice).** The closing does not turn the negative into sobra by itself, so the page tells, per product, what the owner chose (`negative_choice`; `null` for a product with no negative at the close):

- **"Sobra técnica" (`surplus`).** The negative is part of the product's sobra (its quantity is `surplus_quantity` minus the loads' sum). When the sobra is `Recorded`, the block adds a second line (N33, revised): "Desta sobra, {406,90 sc} vieram do saldo negativo do estoque da companhia." (the amount is the absolute value of the kept `company_stock`). With no loads (empty `tickets`) the sentence about the loads below the table and the loads table are not drawn (the caption either). `Requested` and `Rejected` keep their texts; a rejected sobra's "Registrar ajuste" still works.
- **"Cobrir com entrada" (`cover`).** Nothing of the negative is in the sobra, "Valor da sobra" or "Resultado total". The page draws the block "Saldo negativo de {produto}" of the next section (N47, N48) and no N33. The product's own sobra block shows only its loads, or "Sem sobra técnica nesta safra." when there are none.
- The position block shown on this page (mode `kept`) **does not draw N25** ("O estoque da companhia está negativo…"): after the fact it is not true that the negative became sobra, and N33 or the block of the next section say what was chosen instead.

The last line of the page (N34; owner wording decided 2026-12-18, non-owner variant proposed): owner: "Cargas recusadas e saldo negativo do estoque da companhia depois do fechamento não entram aqui. Registre-os à mão (um ajuste de estoque e, depois, o relançamento do ticket) ou reabra a safra e feche de novo."; non-owner: "Cargas recusadas e saldo negativo do estoque da companhia depois do fechamento não entram aqui. Registre-os à mão: um ajuste de estoque e, depois, o relançamento do ticket." (before: "Cargas recusadas depois do fechamento não entram aqui. Registre-as à mão (um ajuste de estoque e, depois, o relançamento do ticket) ou, se for o dono, reabra a safra e feche de novo."). It speaks of what happens **after** the closing and stays true; the "Cobrir com entrada" line above it has its own button for the missing entry.

### A negative covered with an entry (AC-20, AC-23; ADR 0052 A3, A7)

For each product whose `negative_choice` is `cover`, below its sobra block, a block with an `h3` "Saldo negativo de {Milho}":

```
| Saldo negativo de Milho                                   [Falta cobrir]     |
| A cobrir com entrada: 406,90 sc (24.414,130 kg). Ficou fora da sobra e do    |
| resultado.                                                                   |
| Falta cobrir agora: 406,90 sc (24.414,130 kg)           [ Lançar entrada ]   |
```

| Part | Content |
|---|---|
| History line (N47) | "A cobrir com entrada: {406,90 sc} ({24.414,130 kg}). Ficou fora da sobra e do resultado." Kept at the close and never changes: the amount is the absolute value of the kept `company_stock`. Always drawn |
| Live line and badge (N48) | from `negative_remaining` (grams, live; sent only for a closing in force, `null` otherwise). Above 0: badge **Falta cobrir** (`warning`, `TriangleAlert`) and "Falta cobrir agora: {406,90 sc} ({24.414,130 kg})" ("agora" marks it as the one live figure on a page of kept numbers; the notice at the top is unchanged and the line is outside the kept figures). Equal to 0: badge **Coberto** (`success`, `CheckCircle2`) and "O saldo negativo já foi coberto com entradas. Não há mais entrada a lançar por este fechamento." (no button). `remaining` never exceeds the kept negative: a deeper negative made later is a new one for the next closing's choice, not for this block |
| A reopened closing | no live line, no badge, no button (`negative_remaining` is `null`); a short line in `text-muted-foreground`: "Este fechamento foi reaberto: a entrada que falta entra na safra como qualquer outra." (N48) |
| The button "Lançar entrada" | `default`, `size sm`; shown only while `negative_remaining` is above 0, to the owner or a member with `movement:create` (`RequirePermission`); opens the dialog below. A member without the permission sees the lines and no button |
| Failure to read the live figure | the closing is read as one request, so there is no separate failure: if `negative_remaining` is missing from a closing in force, the live line is not drawn and the button is not shown |

**The dialog "Lançar entrada" (`Dialog`, because it has fields).** It posts what the closing needs and leaves the rest of the closed harvest locked: it is **not** a general "post anything into a closed harvest".

```
+--------------------------------------------------------------+
| Lançar entrada de Milho                                 [x]  |
| Safra Milho safrinha 2026. Entrada no estoque da companhia.  |
|                                                              |
| Falta cobrir 24.414,130 kg (406,90 sc).                      |
|                                                              |
| Quantidade (kg)                                              |
| [ 24.414,130 ] kg               [ Usar o que falta ]         |
| = 406,90 sc. Pode lançar até 24.414,130 kg.                  |
|                                                              |
| Motivo                                                       |
| [ Entrada que faltou na safra Milho safrinha 2026 ]          |
|                                                      47/200  |
|                                                              |
|                     [ Cancelar ] [ Lançar entrada ]          |
+--------------------------------------------------------------+
```

`sm:max-w-lg`; below 640 px full width with 16 px margins and a stacked footer, the confirm on top (6.4). The confirm is `default`, pending "Lançando…" with both buttons disabled; the dialog closes only when the API answers. Focus starts in "Quantidade" and returns to "Lançar entrada" of the block (or to the heading when the button is gone).

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Quantidade (kg) | `QuantityInput` in kg with the decimal mask of the movement form (up to three decimals, gram precision, the same field as `inventory/movement-form.md`; two decimals would make the exact remaining impossible to post and leave a few grams uncovered forever), helper under it with the sacas ("= 406,90 sc") and the cap | yes | `negative_remaining` (what is left to cover), as kg with three decimals ("24.414,130") | "Informe a quantidade." · "Informe um valor maior que zero." · above the cap: "A entrada de {x} sc passa do que falta cobrir do saldo negativo de {Milho} na safra {Milho safrinha 2026}: {406,90} sc. Lance no máximo {406,90} sc." (the API's text for `negative_cover_exceeds`; the screen blocks a larger number before sending, with exactly the same text as the API: see "Text before sending" below) | `lines[0].quantity` (grams) |
| Motivo | `Input`, up to 200 characters, counter "47/200" (the default text has 47 characters with "Milho safrinha 2026"); each run of line breaks or control characters becomes one space before sending (as the movement form does) | yes | "Entrada que faltou na safra {Milho safrinha 2026}" | "Informe o motivo." · "Use no máximo 200 caracteres." | `reason` |

Fixed, not shown as fields: `kind` `adjustment`, `direction` `increase`, one line with `product_id`, `owner_id` null (the company's stock), `harvest_id` of the closing, and `covers_closing_id` = the closing's id. The date and time are "now" (the movement form's default).

- "Usar o que falta" (`link` button) puts the cap back in the field, in kg with three decimals.
- **Kg figures** (in the dialog and in the block's history and live lines) always have three fixed decimals, the same as the API ("24.414,130 kg").
- **Text before sending.** When the screen blocks an entry above the cap before sending, its text is identical to the API's `negative_cover_exceeds` message: in sc normally ("A entrada de {x} sc passa do que falta cobrir… Lance no máximo {406,90} sc."). Only when the entry passes the cap by less than 0,01 sc (600 g) do both figures switch to kg with three fixed decimals, e.g. "A entrada de 24.414,000 kg passa do que falta cobrir do saldo negativo de Soja na safra Soja 2025/26: 24.413,700 kg. Lance no máximo 24.413,700 kg." (the helper's cap line is unaffected).
- **A leftover under 0,005 sc** (a few grams) is shown in kg, never as "Falta cobrir 0,00 sc": the lines read "Falta cobrir 3,000 kg." and the helper "Pode lançar até 3,000 kg." without the sacas figure. The same applies to the live line of the block ("Falta cobrir agora: 3,000 kg") and to the toast ("Entrada lançada. Falta cobrir 3,000 kg.").
- **Success** (201; N49): the dialog closes, the block reads again (the closing is asked again), the toast says "Entrada lançada. Falta cobrir {x} sc." or, when it reached zero, "Entrada lançada. O saldo negativo foi coberto.", and a hidden polite status says the same. The toast has the link "Ver o ajuste" (`/estoque/movimentos/{id}`, owner or `movement:read`).
- **Errors (N50).** 422 `negative_cover_exceeds` (another entry came first): an `Alert` destructive in the dialog with the API's message ("A entrada de {x} sc passa do que falta cobrir…") and the button "Atualizar" (reads the closing again and puts the new cap in the field). 422 `negative_cover_settled`: an `Alert` `info` with "O saldo negativo de {Milho} na safra {Milho safrinha 2026} já foi coberto. Não há mais entrada a lançar por este fechamento." and "Atualizar" (closes the dialog and reads again). 422 `negative_cover_not_chosen`: an `Alert` destructive with the API's message ("Este fechamento não tem saldo negativo de {Milho} para cobrir com entrada.") and "Atualizar". 422 `invalid` on `reason` or `lines.0.quantity`: under the field. A closed month (#129) or any other refusal: the API's message in an `Alert` destructive. 404: the not-found state of the page. 403: a toast with the member's permissions refreshed (section 8). Network failure: `Alert` destructive "Sem conexão com o servidor. Confira a internet e tente de novo.", what was typed stays.
- **Nothing else is unlocked.** The reversal of this entry is a manual reversal and is refused while the harvest is closed (`harvest_closing_in_force`, as any adjustment of the closed harvest); the page does not offer it. The other ways of covering (a purchase, an inbound scale ticket, a correction from a producer, a plain increase adjustment) keep working as before and are not capped. The button is the one **capped** way, and the only one the closing's page offers.

**Reading order.** For each product: the figures, the sobra block (with its loads), then, if the choice was `cover`, the negative's block.

**A rejected sobra** (AC-9): an `Alert` `destructive` (`role="status"`) inside the block with the title "A sobra não foi lançada no estoque" and, by `surplus_rejection_code`:

| Code | Text |
|---|---|
| `invalid` | "O estoque não aceitou a quantidade da sobra." |
| `product_not_found` | "O produto {Soja} não existe mais no estoque." |
| `harvest_not_found` | "A safra {Soja 2025/26} não existe mais no estoque." |
| any other | "O estoque recusou a sobra." and, in `text-muted-foreground`, "Código: {código}" |

Then, always: "O fechamento continua guardado, mas as cargas continuam recusadas pelo estoque. Registre a sobra à mão com um ajuste de estoque e relance os tickets." with the buttons "Registrar ajuste" (`outline`; owner or `movement:create`; goes to `/estoque/movimentos/novo?tipo=adjustment&produto={product_id}&dono=companhia&safra={harvest_id}`, the form opens with the kind, the product, the owner, and the harvest chosen) and, per load, "Ver o ticket". The text says nothing about reopening (slice 2). With a negative chosen as "Sobra técnica" the manual adjustment is for the whole sobra shown (loads plus negative).

**The loads** ("Sobra técnica" lists the closing's tickets of the product): a small real table with the hidden caption "Cargas que formaram a sobra de {produto}", the columns Ticket (`ticket_scale_code`), Pesado em (`second_weighing_at`), Comprador (`customer_name`, "—" when there is none), Quantidade (`Quantity`, sc and kg), and the link "Ver o ticket" (`/balanca/tickets/{ticket_id}`, owner or `ticket:read`). The sentence under the table, when the status is `Recorded`: "As cargas voltam para o estoque logo depois do ajuste e viram vendas aos compradores. Veja a situação de cada uma no ticket." The page does not read the tickets' own situation (one call per ticket would be the price of a column); the link is the way.

## Reopening (slice 2)

Reopening takes a closing out of force. Nothing the closing did to the stock or to the sales is undone: the sobra stays recorded and its loads stay sold. What reopening does is let the owner close the harvest again with the figures of that day.

```mermaid
flowchart TD
    A["Fechamento em vigor"] -->|"Reabrir safra (dono) e motivo"| B["Fechamento reaberto: fica no histórico"]
    B --> C["Posição: a safra não tem fechamento em vigor"]
    C -->|"Fechar safra"| D["Prévia: só as cargas recusadas depois do fechamento anterior"]
    D -->|"Confirmar"| E["Novo fechamento em vigor"]
    B -.->|"a sobra e as vendas das cargas continuam"| F["Estoque e vendas: sem mudança"]
```

**Who and when.** Only an owner (`ReopenHarvestClosingUseCase`: owner only; there is no new permission). Only a closing in force (`status` `closed`) can be reopened. While a sobra of the closing is still `Aguardando o estoque`, the menu item is disabled with its reason, because the closing is about to change on its own (the API refuses too: 422 `harvest_closing_surplus_pending`). A closing with a sobra `Não lançada no estoque` can be reopened, and its loads are proposed again by the next closing. Reopening publishes no event and touches nothing in the stock or in the sales.

**The dialog "Reabrir a safra" (`Dialog`, because it has a field).** Opened from "Mais ações > Reabrir safra".

```
+--------------------------------------------------------------+
| Reabrir a safra Soja 2025/26?                           [x]  |
| O fechamento de 30/04/2026 sai de vigor e fica no histórico. |
|                                                              |
| • A sobra técnica e as vendas das cargas continuam como      |
|   estão: o grão já saiu.                                     |
| • Você poderá fechar a safra de novo, com os números de      |
|   então. A sobra já lançada entra no resultado do novo       |
|   fechamento; só as cargas recusadas depois formam sobra     |
|   nova.                                                      |
| • Compras, vendas, retiradas e tickets continuam sendo       |
|   aceitos, como antes.                                       |
|                                                              |
| Motivo da reabertura                                         |
| [__________________________________________________]        |
|                                                      0/500   |
| Fica registrado com o seu nome, a data e o motivo.           |
|                                                              |
|                     [ Cancelar ] [ Reabrir safra ]           |
+--------------------------------------------------------------+
```

`sm:max-w-lg`; below 640 px full width with 16 px margins and a stacked footer, the confirm on top (6.4). The confirm button is `default`, not destructive: nothing is removed, the closing is kept. Pending "Reabrindo…", both buttons disabled; the dialog does not close until the API answers. Focus starts in the reason and returns to the "Mais ações" button, or to the page heading when the button is gone.

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Motivo da reabertura | `Textarea`, 3 rows, counter "0/500" | yes | empty; autofocus | "Informe o motivo da reabertura." · "Use pelo menos 3 caracteres." · "Use no máximo 500 caracteres." (counted without the spaces at the ends, as in a ticket's correction) | `reason` |

The limits are the API's: 3 to 500 characters after trimming, line breaks allowed (so the field is a `Textarea` and Enter is a line break).

**Success** (200 with the closing now reopened): the dialog closes, the toast says "Safra reaberta.", and the page shows the reopened state below. **Errors:** 422 `invalid` on `reason` under the field; 422 `harvest_closing_reopened` ("Este fechamento já foi reaberto em {dd/mm/aaaa}."), 422 `harvest_closing_surplus_pending` ("O estoque ainda está lançando a sobra deste fechamento. Tente de novo em instantes."), and 409 `conflict` (a reopening and a closing at the same moment, by the closing's version) as an `Alert` destructive inside the dialog with the API's message and the button "Atualizar" (reads the closing again and closes the dialog); 404 `not_found` as the not-found state; 403 as a toast, with the member's permissions refreshed (section 8); network failure as an `Alert` destructive "Sem conexão com o servidor. Confira a internet e tente de novo." with what was typed kept.

**The reopened state of the page.** The closing stays readable, exactly as kept, with:

- the badge `Reaberto` (`secondary`, `Undo2`) in the header, beside `Parcial` when it applies;
- the notice (an `Alert` `warning`, `role="status"`) in place of the usual one: title "Este fechamento foi reaberto", text "Reaberto em {12/05/2026} por {Ana Souza}. Motivo: {texto}. Os números abaixo são os que ficaram guardados em {30/04/2026}; a sobra e as vendas das cargas continuam como estão." (`reopened_at`, `reopened_by_name`, `reopen_reason`; "Ex-membro" when the name is `null`). The reason is shown only on the page, never in a toast or a live message;
- "Fechar safra de novo" in the header (above), or, when the harvest already has another closing in force, the line "Esta safra já tem outro fechamento em vigor." with the link "Ver o fechamento em vigor";
- no "Reabrir safra" (it is already reopened).

**The harvest's closings (history).** When the harvest has two or more closings, a section "Fechamentos desta safra" ends the page: a real table with the hidden caption "Fechamentos da safra {nome}" and the columns Fechada em (`DateTime`), Por, Situação (`status` `closed` is `Em vigor`, `success`, `CheckCircle2`; `reopened` is `Reaberto`, `secondary`, `Undo2`), Resultado total (`Money`, right-aligned), and the link "Ver" to each closing (the page's own row is plain text with `aria-current="page"`). The newest is first. It is the history the user asked to keep: no closing is ever overwritten or removed.

**A new closing after a reopening** is the same page as any (`harvest-closing-form.md`): it keeps the numbers of its own day. Its preview proposes only the loads refused since, and the sobra the reopened closings already recorded comes in as **"Sobra já lançada"** (`carried_surplus_quantity`, `carried_surplus_value`): it is never recorded again, and it **counts in the new closing's "Resultado total"**, because its sales enter "Vendido" but the gross result counts only the sacas both bought and sold, so the harvest's result in force would otherwise lose the sobra's value. On the new closing's page the product's sobra block shows two lines: "Sobra já lançada: {356,65 sc} (21.399 kg) · {R$ 42.798,00}" (with the helper "Vem de um fechamento reaberto.") and, below it, the new "Sobra técnica" as any closing shows it.

**The API (settled in the module's docs).**

| Part | What it is |
|---|---|
| Route | `POST /harvest-closings/{id}/reopen` with `{ reason }`; `finance_harvest_closing_reopen` follows the module's pattern; owner only; no event |
| The closing | carries `status` (`closed`, the closing in force, or `reopened`), `reopened_at`, `reopened_by_name`, `reopen_reason`; `GET /harvest-closings?harvest_id=` answers every closing of the harvest, the one in force and the reopened ones, newest first, and filters by `status` |
| The position | `closing` is the one in force, or `null` after a reopening |
| Errors | 422 `harvest_closing_reopened`, 422 `harvest_closing_surplus_pending`, 409 `conflict` |
| Audit | the reopening is audited with who, when, and the reason; the reason is a text the user typed, so it is marked as personal data like any reason |

## Waiting for the stock (6.13)

While any product has `surplus_status` `Requested`, the page reads the closing again every 3 seconds, up to 40 times (2 minutes), paused while the tab is hidden. When each status settles, a hidden polite status says "Sobra de Soja: lançada no estoque." or "Sobra de Soja: não lançada no estoque." There is no second toast (the person got "Safra fechada." when they closed). When the time runs out the badge stays and the block adds "O estoque ainda não respondeu. Isso pode levar alguns minutos." with the `outline` `sm` button "Atualizar". The wait never blocks the page: the figures are final from the first second.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the notice, the rejection), `Badge` (6.9), `HarvestProductFigures` (`kept`), `Dialog` (the entry), `Input`, `Field`, `Sonner` toast, `Table`, `Money`, `Quantity`, `DateTime`, `Button`, `Skeleton`, `Spinner`, `Empty`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Posição da safra / Fechamento"; the first item goes to `/comercial/posicao-da-safra?safra={harvest_id}`; below 640 px a single link "Posição da safra" |
| Title | "Fechamento da safra {harvest_name}" |
| Badge | `Parcial` (`warning`, `TriangleAlert`; title "Havia compras ou vendas sem preço quando a safra foi fechada.") when `partial`; absent otherwise |
| Description | "Fechada em {closed_at} por {closed_by_name}." with the date as `dd/MM/yyyy`; "Ex-membro" when the name is `null` |
| Button | "Ver a posição de hoje" (`outline`) |
| Menu "Mais ações" (`MoreHorizontal`, slice 2, **owner only**) | "Reabrir safra" (opens the dialog below), shown while the closing is in force. Disabled with the second line "Espere o estoque responder." while any sobra is `Aguardando o estoque`. Absent for anyone who is not an owner (the menu itself is then absent). The menu button is named "Mais ações do fechamento" |
| Button on a reopened closing (owner or `harvest_closing:create`) | "Fechar safra de novo" (`default`), only when the harvest has no closing in force; goes to `/comercial/fechamentos-de-safra/novo?safra={harvest_id}`. When another closing is already in force, the page says so with the link "Ver o fechamento em vigor" |

A closing is never removed. In slice 1 (until reopening ships) the page has no menu and only the first button.

## Content

| Block | Content | API field |
|---|---|---|
| The notice | `Alert` `info`: "Estes números ficaram guardados em {30/04/2026} e não mudam, mesmo que a safra continue recebendo compras, vendas e tickets." | `closed_at` |
| Resultado total | `Money` in `text-3xl`; below, "Resultado bruto {R$ 19.000,00} + Sobra já lançada {R$ 42.798,00} + Sobra técnica {R$ 10.000,00}", each part shown only when it exists (a closing with no sobra shows only the bruto; "Sobra já lançada" only after a reopening; with no result, only the sobras); "—" with the hidden text "não calculado" when none exists | `total_result`, and the products' `gross_result`, `carried_surplus_value`, `surplus_value` |
| Per product (an `h2` with its name) | the figures (`kept`), then the sobra block, then (only for `cover`) the block "Saldo negativo de {produto}" (N47, N48) | `products[]` and `owners[]` filtered by `product_id` |
| A negative kept as "Cobrir com entrada" | the history line, the live line with its badge, the button "Lançar entrada" (above, "A negative covered with an entry") | `negative_choice`, `negative_remaining`, the kept `company_stock` |
| Parcial explanation | when `partial`, under the notice: "Havia {n} sc sem preço quando a safra foi fechada: o resultado é parcial." per product with `bought_unpriced` or `sold_unpriced` above 0 (the figures show them too) | `bought_unpriced`, `sold_unpriced` |
| The sobra | after a reopening, first the line "Sobra já lançada: {quantity} · {value}" (the sobra the reopened closings recorded); then the quantity in sc and kg, the price per saca, the value; the status; the loads | `carried_surplus_quantity`, `carried_surplus_value`, `surplus_quantity`, `surplus_price_per_sack`, `surplus_value`, `surplus_status`, `surplus_movement_id`, `surplus_rejection_code`, `tickets[]` |
| The last line | owner: "Cargas recusadas e saldo negativo do estoque da companhia depois do fechamento não entram aqui. Registre-os à mão (um ajuste de estoque e, depois, o relançamento do ticket) ou reabra a safra e feche de novo."; non-owner: "Cargas recusadas e saldo negativo do estoque da companhia depois do fechamento não entram aqui. Registre-os à mão: um ajuste de estoque e, depois, o relançamento do ticket." (AC-10, #145 N34; owner wording decided 2026-12-18, non-owner variant proposed; the second way is slice 2 and is written for an owner only), shown when the company is a cerealista | none |

The balances (owners) of a closing are kept "as before the sobra", and the sobra apart (the decision): the owners table never includes it, and the sentence under it says so: "Saldos de antes da sobra. A sobra fica à parte." The group "Da casa" is the one the sócios defined **at the closing**, not today's; the line under the owners therefore does not offer "Mudar os sócios".

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the closing; asks again while a sobra is `Requested` (above) | `GET /harvest-closings/{id}` (`finance_harvest_closing_get`) → `id`, `status`, `harvest_id`, `harvest_name`, `harvest_starts_on`, `harvest_ends_on`, `closed_at`, `closed_by_name`, `reopened_at`, `reopened_by_name`, `reopen_reason`, `partial`, `total_result`, `products` (each with `product_name`, the figures from `bought` to `uncovered`, `carried_surplus_quantity`, `carried_surplus_value`, the sobra's fields, `negative_choice` (`surplus`, `cover` or `null`) and `negative_remaining` (grams; only for a `cover` line of a closing in force)), `owners` (each with `product_id`, `owner_id`, `owner_name`, `quantity`, `group`), `tickets` (each with `ticket_id`, `product_id`, `quantity`, `ticket_scale_code`, `second_weighing_at`, `customer_name`); quantities in grams, money in cents. Owner or `finance_report:read` |
| Atualizar (after the wait ran out) | reads the closing again | the same call |
| Ver a posição de hoje | goes to the position of the same harvest | none |
| Ver o ajuste, Ver o ticket, Registrar ajuste | navigate | none |
| Reabrir safra (slice 2, owner) | the dialog of "Reopening": on 200 it closes, the toast says "Safra reaberta.", and the page shows the reopened state; the position, the harvest's other pages, and the list of closings are asked again | `POST /harvest-closings/{id}/reopen` with `{ reason }` (`finance_harvest_closing_reopen`; owner only) |
| Lançar entrada (the dialog of a `cover` line) | posts an increase adjustment of the company's stock in the closed harvest and product, capped at what is left to cover, and reads the closing again; the stored closing, its result and its sobra do not change | `POST /movements` with `{ kind: "adjustment", direction: "increase", reason, covers_closing_id: <closing id>, lines: [{ product_id, harvest_id, owner_id: null, quantity }] }` (`inventory_movement_create`; ADR 0052 A7, S2c: the field is built after S2b; until then the button is absent). 201 → the movement; 422 `negative_cover_exceeds`, `negative_cover_settled`, `negative_cover_not_chosen`, `invalid`. Owner or `movement:create` |
| Fechar safra de novo (slice 2) | goes to the closing form of the same harvest | none |
| The history (slice 2) | reads every closing of the harvest to draw "Fechamentos desta safra" | `GET /harvest-closings?harvest_id=&per_page=100` (`finance_harvest_closing_list`, `finance_report:read`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; skeleton of the notice, the total, and one product block |
| Loaded | as in the layout |
| Waiting for the stock | the badge `Aguardando o estoque`, the live read, the settled state, and, after 2 minutes, the line and "Atualizar" |
| Sobra rejected | the `Alert` and the buttons above; the closing is complete otherwise |
| Reopened (slice 2) | the badge `Reaberto`, the warning notice with who, when, and why, "Fechar safra de novo" (or the link to the closing in force), and the history; the figures are the kept ones |
| A negative covered with an entry: falta cobrir | the block with the badge `Falta cobrir` and "Lançar entrada" (owner or `movement:create`) |
| A negative covered with an entry: coberto | the badge `Coberto` and the line "O saldo negativo já foi coberto com entradas. Não há mais entrada a lançar por este fechamento."; no button |
| Entry in progress | the dialog's "Lançando…" with both buttons disabled; the page behind stays as it was |
| Entry refused | the errors N50 listed under "A negative covered with an entry" |
| Entry posted | the dialog closes, the toast "Entrada lançada. Falta cobrir {x} sc." (or "Entrada lançada. O saldo negativo foi coberto."), the block read again |
| Reopening in progress (slice 2) | the dialog's "Reabrindo…" with both buttons disabled; the page behind stays as it was |
| Reopening refused (slice 2) | the errors listed under "Reopening": a field message under the reason, or an `Alert` in the dialog with "Atualizar" |
| One closing only | no history section |
| Not found (another company's, or an id that does not exist) | `Not found` state (6.7): title "Fechamento não encontrado", text "Confira o endereço ou volte para a posição da safra.", button "Voltar para a posição" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open (a ticket, a movement) | plain text instead of the link |
| A partner that was removed | "Parceiro removido" in `text-muted-foreground` where `owner_name` is `null` |
| Network failure while waiting | the old state stays; the line "Não foi possível atualizar. Confira a internet e tente de novo." with "Atualizar"; no toast |
| Success | none: the page reads (the toast "Safra fechada." belongs to the form) |

## Responsive

360 px as above. The wait never changes the layout under the finger: the status block keeps its place and only its badge and text change.

## Accessibility

- `h1` "Fechamento da safra Soja 2025/26"; "Resultado total" and each product are `h2`; the sobra block is an `h3`; `<title>` "Fechamento da safra Soja 2025/26 · {APP_NAME}".
- Real tables with hidden captions; the sobra's equation ("356,65 sc (21.399 kg) × R$ 120,00 / sc = R$ 42.798,00") is one line of text; the status is a word with an icon, never color alone; the badge `Parcial` carries its explanation in `title` and, as text, in the "Parcial explanation" line, because a `title` alone does not reach everyone.
- The wait follows 6.13: hidden polite statuses when a status settles, `aria-busy` while reading again, no focus moved.
- A link's name says where it goes ("Ver o ticket 1201", "Ver o ajuste no estoque").
- Reopening (slice 2): the dialog has a title and a description, focus starts in the reason, the error under the reason is tied by `aria-describedby`, and the counter is `aria-hidden`; the disabled menu item keeps its reason as visible text ("Espere o estoque responder."); after "Safra reaberta." a hidden polite status says "Fechamento reaberto. Você pode fechar a safra de novo."; the badge `Reaberto` is a word with an icon; the history is a real table with `aria-current="page"` on the page's own row.

- The negative's block is an `h3` "Saldo negativo de {produto}"; the badge is a word with an icon; the live line is plain text read after the history line; after the entry a hidden polite status says the toast's text. The "Lançar entrada" dialog has a title and a description, focus starts in "Quantidade", the cap and the error are tied by `aria-describedby`, the counter is `aria-hidden`, and the button is 44 px on a phone.

## Acceptance criteria covered

From `docs/product/features/company-negative-grain-balance.md` (#145, S2):

| AC | Where |
|---|---|
| AC-19 ("Sobra técnica" recorded: the negative's part of the sobra) | N33 (revised) in the `Recorded` block |
| AC-20 ("Cobrir com entrada": the stored line, nothing in the sobra or the result) | the block "Saldo negativo de {produto}", N47 |
| AC-23 (the missing entry posted into the closed harvest, capped; no reopening; the stored line unchanged) | the live line N48, "Lançar entrada", its dialog and errors N49, N50; ADR 0052 A7 |
| AC-17, AC-18, AC-21, AC-21a, AC-22 | `harvest-closing-form.md` |

From `docs/product/features/harvest-close.md`:

| AC | Where |
|---|---|
| AC-2, AC-3 (what the closing keeps: balances, bought, sold, gain, result, coverage, sobra, "Resultado total", "Fechada em… por…") | the content table and the figures in `kept` mode |
| AC-4 (the adjustment and the reposted tickets) | the status `Lançada no estoque`, "Ver o ajuste", the loads and the sentence under them |
| AC-9 (the stock refuses the sobra: "Não lançada no estoque" with the cause; the tickets stay refused; the owner records it by hand) | the rejected block and "Registrar ajuste" |
| AC-10 (a load refused after the closing is not in it) | the last line of the page |
| AC-11 (a later sale does not change the closing; the position shows today and "Safra fechada em…") | the notice of this page and the closed-harvest `Alert` of `harvest-position.md` |
| AC-15 (the mark "Parcial") | the badge and its explanation |
| AC-17 (reading needs `finance_report:read`; 404 for another company's) | `ForbiddenState`, the not-found state |
| AC-1, AC-5 to AC-8, AC-12 to AC-14, AC-16, AC-18, AC-19 | `harvest-closing-form.md`, or no interface |

Slice 2 (reopening) has no acceptance criteria in `harvest-close.md` yet; the design follows the user's decision (the owner reopens; the sobra and its sales stay; only the figures are redone; the history is kept; a reason is given) and the module's docs. `product-owner` writes the criteria; this section is the screen side.

## Open points

- **#145 (2026-12-19).** The entry's unit is kg (as the movement form), with the sacas shown under the field; the closing screens show sacas first. If the user wants the field in sacas, the cap is checked in grams all the same. The dialog is a design choice (fewer steps than leaving the page for the movement form); the Architect's text only says the form is "prefilled".
- On a **reopened** closing the page offers no live figure and no button, because the API sends `negative_remaining` only for the closing in force (ADR 0052 A8). After a reopening the harvest is open and the entry goes in as any other.
- The entry's reversal is refused while the harvest is closed (a manual reversal); the page does not offer it.

- **Reopening** (slice 2) follows the user's decision and the module's docs, which now settle what the design had to propose before: the route and the fields (`status`, `reopened_*`), the limits of the reason (3 to 500), the two refusals, one closing in force per harvest, the loads of a `Rejected` sobra proposed again, and the new closing's "Resultado total" including the earlier sobra as "Sobra já lançada". Nothing about reopening is assumed any more; the generated `schema.ts` confirms the names.
- The confirmation of the closing form has two texts, one for slice 1 (a closing cannot be undone) and one for slice 2 (it can be reopened); both are written in `harvest-closing-form.md`. The module's docs already contain the reopening, so `frontend-dev` ships the second text if the two slices go out together.
- **The tickets' situation** is not on the page: a column would need one read per ticket. If the closing's response carried each ticket's stock situation, the loads table would show it with the badges of 6.9 and the sentence under it could be dropped.
- **A page that lists the company's closings** (every harvest) is not designed; the position reaches the closing of a harvest, and, from slice 2, the history section reaches the others of the same harvest.
- The export of the closing (`fechamentos_de_safra.csv`) and the print of the closing (PDF) are out of scope.
