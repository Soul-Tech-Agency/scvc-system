# Dono e destino da carga (#127, S1)

**Where:** changes to five existing screens: `participant-aliases.md` (the mark "Não é depositante"), `ticket.md` (the wait "Dono a confirmar" and the lines "Destino" and "Transportadora"), `ticket-correction.md` (a warning at the producer), `tickets.md` (the list and its strip), and, for the destination, `finance/withdrawals.md`, `finance/withdrawal.md`, `inventory/movements.md` and `movement.md` · **Users:** the office clerk (marks the codes, corrects the producer), the scale operator (reads the ticket on a phone: sees at once why a load does not enter the stock), the owner (reads where the grain went) · **Permission:** the mark needs owner or `participant_alias:update`; the correction needs `ticket:update`; reading, the same as each screen · **Company kind:** grain merchant only · **Status:** proposed; the texts marked (proposed) wait for the user

Feature: `docs/product/features/inventory-reality.md` S1, AC-1 to AC-5, decisions Q-1 and Q-2 (a). Rules: `backend/crates/weighing/docs/stock.md` (Stock: owner and destination), `linking.md` (`ParticipantAlias`, `not_depositor`), `corrections.md`. Patterns: `design-system.md` 6.4, 6.9, 6.13, 6.16, 7.10, 8, 9.

## Purpose

Two different people sit on the scale for one outbound load: the **depositor**, whose grain it is (the `Producer` participant: his balance goes down), and the **destination** (the buyer, the `Customer`) and the **carrier**, who only take it. Today the scale's `Producer` is sometimes the carrier, so the depositor's balance never goes down and the carrier gets negative stock (finding F6: Porto Cereais soy under Modo Agrologística).

The screens do three things:

1. Let the clerk mark a scale code as **"Não é depositante"** (a carrier or a buyer): the system will never take it as the owner of a load.
2. When an outbound ticket arrives with such a code as its producer, **hold it** and say so plainly: "Dono a confirmar". The person corrects the producer to the depositor and the ticket goes to the stock by itself.
3. Show, wherever a depositor's withdrawal or movement appears, **where the grain went** (Destino) and **who carried it** (Transportadora).

```mermaid
flowchart LR
    A[Código marcado: Não é depositante] --> B[Ticket de saída chega com esse código como produtor]
    B --> C[Aguardando vínculo, motivo: Dono a confirmar]
    C --> D[Pessoa corrige o produtor para o depositante]
    D --> E[Ticket entra no estoque: sai do saldo do depositante]
    E --> F[Retirada e movimento mostram Destino e Transportadora]
    C -.o código está marcado por engano.-> G[Desmarcar em Participantes da balança]
    G --> C
```

An **inbound** ticket is never held by the mark (AC-3): a carrier who also delivers his own grain enters normally.

## 1. The mark "Não é depositante" (`participant-aliases.md`)

The mark is on the code of the scale, as "É umidade" is on the discount code. It is offered **only on a code whose role is Produtor** (`partner_type = producer`): only a producer code can become the owner of a load. The other roles never show it (a customer code is already not an owner).

**In the list:**

- In the "Papel" cell, after the role badge, the badge **Não é depositante** (`outline` neutral, `UserRoundX`) when marked. On a phone it ends the first line (name, role, mark).
- In the row menu "Ações de {nome} (código {código})", for a producer code and a member with `participant_alias:update`: the item **"Marcar como não depositante"**, or **"Desmarcar não depositante"** when it is marked. Disabled with the second line "Este código está ligado ao estoque da companhia." when the code is linked to the company's own stock (`own_stock`): the own stock is the depositor by definition (Q-S1). Not shown to others.
- New filter in "Mais filtros" (and in the phone sheet): **"Marca: Todas"** (Todas; "Não é depositante"), URL `marca=nao-depositante`, API `not_depositor=true` (proposed). Chip "Marca: Não é depositante". It lets the clerk review every code he marked.
- The line under the filters (always shown) gains a sentence: "Código de transportadora ou comprador que a balança cadastrou como produtor? Marque “Não é depositante”: os tickets de saída dele esperam a correção do dono em vez de entrar no estoque." (proposed)

**Marcar (`ConfirmDialog`, `simple`, not destructive):**

```
+----------------------------------------------------------+
| Marcar “Modo Agrologística” como não depositante?        |
| Este código é de uma transportadora ou de um comprador,  |
| nunca o dono do grão.                                    |
|                                                          |
| Quando um ticket de saída chegar com ele como produtor,  |
| o ticket espera em “Dono a confirmar” até alguém         |
| corrigir o produtor para o depositante. Os tickets de    |
| entrada não mudam. Os tickets que já estão no estoque    |
| também não.                                              |
|                                                          |
|                   [ Cancelar ] [ Marcar ]                |
+----------------------------------------------------------+
```

- Title: "Marcar “{nome}” como não depositante?" ("Marcar o código 15 como não depositante?" without a name). Confirm "Marcar" (`default`; pending "Marcando…"). Success toast **"Código marcado como não depositante."**; the badge appears.
- **Desmarcar:** a `ConfirmDialog` `simple`, title "Desmarcar “{nome}”?", body "Os próximos tickets de saída com este código como produtor voltam a entrar no estoque em nome dele.", confirm "Desmarcar". Toast "Marca removida." **When tickets are waiting** the API refuses (409 `not_depositor_has_waiting_tickets`, `error.waiting_count`) and nothing changes: the dialog stays open with an `Alert` `warning` **"{n} tickets de saída esperam a correção do dono. Corrija o produtor de cada um e depois desmarque."**; singular (n = 1): **"1 ticket de saída espera a correção do dono. Corrija o produtor dele e depois desmarque."** (the user's rule 5 requires the singular; its wording is proposed), a link button **"Ver tickets"** (to `/balanca/tickets?situacao=awaiting_links&motivo=dono&periodo=todos`, `ticket:read`) and the confirm becomes disabled. The "release the waiting tickets" confirmation (`release_waiting_tickets`) is **not designed and the screen never sends it**: the API does not accept it yet (pending R2-Q3 (a)); with the user's "sim" the same alert gains a checkbox "Os {n} tickets entram no estoque em nome deste código" ("O ticket entra no estoque em nome deste código" when n = 1) and the confirm sends the flag. An assistant never unmarks (the API refuses), nothing to draw.
- Call (ADR 0046 D5.1, R2.2): `PATCH /participant-aliases/{id}` with `{ not_depositor: true|false }` (`weighing_participant_alias_update`). Errors shown as the API's message in an `Alert` inside the dialog: 422 `not_depositor_not_producer` ("Só um código de produtor pode ser marcado como não depositante.") and 422 `not_depositor_own_stock` ("Este código está ligado ao estoque da companhia, que é o dono do grão."; the same code refuses linking a marked code to the own stock in `link-alias-dialog.md`); 409 `not_depositor_has_waiting_tickets` as above; 409 `conflict` with "Atualizar"; any other error a toast. Marking again what is already marked changes nothing.
- The `LinkAliasDialog` is not changed; but when it links a code **marked** to "Estoque da companhia" the API refuses and the field shows the API's message (Q-S1).

## 2. The ticket page (`ticket.md`): "Dono a confirmar"

The ticket's situation stays **Aguardando vínculo** (the API keeps `awaiting_links`; no new status). The block adds the **reason** as a badge beside the title and its own item in "Falta:".

```
+----------------------------------------------------------------------------+
| Situação no estoque: Aguardando vínculo   [Dono a confirmar]               |
| O ticket de saída não entra no estoque porque o produtor dele não é o dono |
| do grão.                                                                   |
|                                                                            |
| Falta:                                                                     |
|  - O produtor desta carga (Modo Agrologística) está marcado como           |
|    transportadora ou comprador, não como dono do grão. Corrija o produtor  |
|    do ticket para o depositante.                                           |
|                                                                            |
| [ Corrigir produtor ]                                                      |
| Se o código foi marcado por engano, desmarque em Participantes da balança. |
+----------------------------------------------------------------------------+
```

| Part | Content |
|---|---|
| Badge | **Dono a confirmar** (`warning`, `UserRoundSearch`) beside the situation's title; it is the reason `owner_to_confirm` (name proposed) of `awaiting_links`. In the tickets list it is a second badge under the situation (section 3) |
| Sentence | "O ticket de saída não entra no estoque porque o produtor dele não é o dono do grão." (proposed; replaces the usual "O ticket entra no estoque quando o produto e o produtor estiverem vinculados…" for this reason). The WhatsApp sentence about 24 hours is **not** shown for this reason until the module says it applies (Q-S3) |
| "Falta:" item | the feature's text, with the name: **"O produtor desta carga ({nome}) está marcado como transportadora ou comprador, não como dono do grão. Corrija o produtor do ticket para o depositante."** (AC-3). `{nome}` is the name as it came on the ticket, "Código 15" when the scale sent none (7.10) |
| Button | **"Corrigir produtor"** (`default`; owner or `ticket:update`): goes to `/balanca/tickets/{id}/corrigir` with the Produtor field focused (`?foco=produtor`, proposed; without it the page opens as today). Without the permission: no button and the line "Peça a quem corrige tickets para escolher o dono do grão." |
| Link | "Se o código foi marcado por engano, desmarque em Participantes da balança." with the link "Participantes da balança" (to `/balanca/codigos/participantes?busca={código}&vinculado=todos`, with `participant_alias:read`); plain text without it |
| After the correction | the usual wait of 6.13 (the page asks again every 5 s up to 90 s) and the toast "Ticket enviado ao estoque." (`ticket.md`); nothing new |

**In "Produto e participantes"** the producer row's "No sistema" cell gains the badge **Não é depositante** (`outline` neutral, `UserRoundX`) beside the partner's name, so the reason is visible where the person looks.

**Several things missing at once** (the product code is also unlinked): "Falta:" lists both, in this order: the product link, then the owner. The first button is `default`, the others `outline`, in the same order ("Vincular produto", then "Corrigir produtor"), as `ticket.md` does for two missing links. At most one `default` button on the page.

### The destination and the carrier, on a posted outbound ticket (AC-1, AC-5)

In the block **No estoque**, after "Peso lançado", two pairs (a `dl`) for a ticket with `direction = outbound`:

| Label | Content | API field |
|---|---|---|
| Destino | the name of the `Customer` participant's linked partner (a link to `/parceiros/{id}` with `partner:read`), the name as it came when the code is not linked (with the badge "Sem vínculo" `outline`), "—" when the ticket has no customer | `participants[]` (role `customer`: `partner_name`, `name`) |
| Transportadora | the same for the `Carrier` participant, "—" when none | `participants[]` (role `carrier`) |

The sentence of the block for an exit does not change ("O estoque registrou a saída de {kg} de {produto} de {dono}."), where `{dono}` is the depositor. An inbound ticket has no "Destino". These two lines are plain data; the ticket's table "Produto e participantes" already lists them and stays.

## 3. The tickets list (`tickets.md`)

- **Badge:** in the "Situação" cell, a ticket waiting for its owner shows **Aguardando vínculo** and, under it (a phone: beside it), **Dono a confirmar** (`warning`, `UserRoundSearch`).
- **The strip** "Tickets que precisam de você" gets a second line for this reason, and the first line counts only the link reason so nothing is counted twice (AC-3 is a different job from linking):

| Line | Shown when | Text | Buttons |
|---|---|---|---|
| Awaiting links (changed) | the count of `awaiting_links` **without** `owner_to_confirm` is above 0 | as today | as today |
| Dono a confirmar (new) | the count is above 0 and the list is not already filtered to it | "{n} tickets de saída esperam a confirmação do dono do grão." ("1 ticket de saída espera a confirmação do dono do grão.") (proposed) | "Ver tickets" (sets `situacao=awaiting_links&motivo=dono&periodo=todos`); "Ver códigos marcados" (to `/balanca/codigos/participantes?marca=nao-depositante`, with `participant_alias:read`) |

- **Filter:** "Situação: Aguardando vínculo" gains a sub-filter **"Motivo"** (appears only while the situation is Aguardando vínculo): Todos; "Falta vínculo"; "Dono a confirmar". URL `motivo` (`vinculo`, `dono`), API `awaiting_reason` = `owner_to_confirm` or `missing_link` (ADR D5.2; the count line above is `stock_status=awaiting_links&awaiting_reason=owner_to_confirm&per_page=1`, and the "Awaiting links" line uses `missing_link`, so no ticket is counted twice). Each ticket answers `awaiting_reasons: [missing_product | missing_producer | owner_to_confirm]`. This is the **review list** of S1: the clerk works down it, ticket by ticket, with "Corrigir produtor".
- The empty state of the filtered view: "Nenhum ticket espera a confirmação do dono. Todo ticket de saída chegou com um depositante." (a good result, said as such).

## 4. The correction page (`ticket-correction.md`)

When the person picks, in **Produtor**, a code that is marked "Não é depositante" (the picker shows the badge on each option, "Não é depositante", from `participant-aliases`), the field shows a warning line in `text-warning` with `TriangleAlert`, **not blocking**: "{nome} está marcado como transportadora ou comprador. Escolha o dono do grão." (proposed). The save is allowed (the API leaves the ticket waiting again, AC-3); the page shows no error. Only for a ticket of direction Saída.

The AC-6 behavior of that page (the right producer of an `AwaitingLinks` ticket sends it to the stock) is the way out; nothing else changes.

## 5. Destination in the withdrawals and movements (AC-5)

**`finance/withdrawals.md`:** a new column **Destino** (left; the carrier under it in `text-muted-foreground`: "Transportadora: {nome}") from 1024 px, after "Produto · Safra". Below 1024 px and on a phone the same two lines go under the date in the first cell: "Destino: Granosul" and "Transportadora: Modo Agrologística". A withdrawal with no buyer: "Destino: —" (the spec's text) and no carrier line. A manual exit has "Destino: —". API (ADR D5.4): `destination_name`, `carrier_name` on the withdrawal (`null` reads "—"; the withdrawal pages use these names, not `counterparty_name`). The `Alert` strip and the filters do not change.

**`finance/withdrawal.md`, "A retirada":** two rows after "Origem": **Destino** and **Transportadora**, as in section 2 (links with `partner:read`); "—" when none.

**`inventory/movement.md`, "O movimento":** the row **Comprador** is renamed **Destino** for a movement whose origin is **Ticket** (the grain of a depositor going to a buyer is not always a purchase of the company's); it stays **Comprador** for a manual exit with a buyer. A new row **Transportadora** (only when the ticket had one). API: `counterparty_name`; `carrier_name` (proposed). `movements.md` does not change (the "Dono" column already shows the depositor).

## States and texts

| State | What the user sees |
|---|---|
| Marking in progress | the dialog's confirm shows `Spinner` and the gerund, both buttons disabled |
| A code marked, no ticket affected | only the badge and the toast |
| A held ticket | as in section 2; the list badge and the strip line |
| Corrected | the ticket moves on by itself (6.13); the line leaves the strip |
| No `participant_alias:update` | the menu item is absent; the badge is still read |
| No `ticket:update` | no "Corrigir produtor"; the line "Peça a quem corrige tickets para escolher o dono do grão." |
| Not available (farm) | `NotAvailableState`, as the module's pages |
| Error | each dialog's errors as above; the ticket page's own states (`ticket.md`) |

## Responsive

360 px: the badge "Dono a confirmar" goes under the title of the block; "Corrigir produtor" is full width, 44 px; the pairs "Destino" and "Transportadora" stack. The marks and the new filter follow the lists' phone rules (the filter inside the "Filtros" sheet). In the withdrawals list the destination goes under the date.

## Accessibility

- A reason is a word in a badge with an icon, never color alone; the status title keeps the hidden prefix "Situação no estoque: ", and the badge has the hidden text "Motivo: " before it.
- The list badge "Não é depositante" has its text; the menu item names the code ("Marcar o código 15, Modo Agrologística, como não depositante").
- The warning at the producer picker is linked to the field with `aria-describedby`, `role="status"` (polite).
- Both `ConfirmDialog`s return focus to the menu button of the row; when the row leaves a filtered list, to the page heading.
- The `dl` of "Destino" and "Transportadora" is real data pairs; "—" has the hidden text "não informado".

## Acceptance criteria covered

AC-1 (the ticket and the withdrawal show Destino and Transportadora; the screens never say the buyer or the carrier is the owner), AC-3 (the mark, the wait, the exact text), AC-4 (nothing new: the clerk uses "Desfazer lançamento", "Corrigir" and "Relançar" as today), AC-5 (Destino in the withdrawals list and the movement's detail, "Destino: —"). AC-2 is the existing behavior (an `own_stock` producer with a buyer): the ticket shows "Destino: {comprador}" and nothing else changes.

## Questions

- **Q-S1 (answered, ADR D5.1).** A code linked to the company's own stock cannot be marked (422 `not_depositor_own_stock`); the menu item is disabled with the reason.
- **Q-S2 / R2-Q3 (pending).** Unmarking with tickets waiting: today the screen only tells the person to correct each ticket (409 with the count). The user's answer (a) adds a confirmation checkbox that releases them into the stock in the code's name; (b) blocks the unmark while any waits (what the screen already does). **Recommended by the ADR: (a).**
- **Q-S3 / R2-Q4b (pending).** The 24-hour WhatsApp alert for "Dono a confirmar": until the user answers, the ticket page does not show the alert sentence for this reason.
- **Q-S4 (answered).** The names are the fragment's: `not_depositor`, `awaiting_reasons`, `awaiting_reason`, `owner_to_confirm`, `missing_link`, `destination_name`, `carrier_name`; `schema.ts` is final.
- **Q-S5.** The marks apply to codes of role Produtor only. A scale that registers its carrier under the role Transportadora needs no mark (that code is never the `Producer`). Confirm.
