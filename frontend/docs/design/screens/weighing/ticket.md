# Um ticket

**Route:** `/balanca/tickets/{id}` · **Layout:** App · **Users:** the scale operator (phone: is my ticket in the stock?), the office clerk (links, relaunches, corrects), the owner or manager (checks a weighing and who corrected it) · **Permission to open:** owner or `ticket:read`; the actions need `ticket:update` (correct, relaunch, undo the launch, mark as avulsa), `ticket:delete` (remove), `participant_alias:update` or `product_alias:update` (link) · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/CLAUDE.md` (Ticket, TicketProduct, Participant, Discount, TicketCorrection, Stock, Correcting a ticket, Alerts, Ticket usecases: get / repost / revert / remove, Linking), `backend/crates/inventory/CLAUDE.md` (Tickets, Harvests). Features: `docs/product/features/ticket-correction.md`, `docs/product/features/third-party-weighing.md`. Patterns: `design-system.md` 3.5 (Detail), 6.4, 6.5, 6.7, 6.9, 6.13, 7.2, 7.4, 8, 9.

## Purpose

Show one ticket completely and say, in one block at the top, where it stands in the stock and what to do next. The data of the weighing is what the scale sent; the page does not edit it (the way to change it is `ticket-correction.md`). What the page does is the work around the stock:

- **Aguardando vínculo:** say what is missing and link it without leaving the page.
- **No estoque:** show the movement and offer to undo the launch.
- **Recusado pelo estoque or Lançamento desfeito:** say why, and relaunch.
- **Corrigido:** show every correction, who made it, and why.

The page never leaves the person guessing: when the stock is answering, it says so and updates itself (6.13).

## How a ticket moves through the stock

The situation changes by the scale's arrival, by the person's actions, and by the stock's answers. This is what the page has to cover (names in code, then the words on screen):

```mermaid
stateDiagram-v2
    direction LR
    state "Fora do estoque (skipped)" as Skipped
    state "Aguardando vínculo (awaiting_links)" as Awaiting
    state "Aguardando o estoque (requested)" as Requested
    state "No estoque (posted)" as Posted
    state "Recusado pelo estoque (rejected)" as Rejected
    state "Desfazendo no estoque (reversal_requested)" as Reversing
    state "Lançamento desfeito (reverted)" as Reverted

    [*] --> Skipped: avulsa, sem produto ou líquido 0
    [*] --> Awaiting: falta vínculo
    [*] --> Requested: vínculos completos
    Awaiting --> Requested: vínculo feito (até 1 min) ou ticket corrigido
    Requested --> Posted: o estoque lançou
    Requested --> Rejected: o estoque recusou
    Posted --> Reversing: Desfazer lançamento
    Reversing --> Reverted: o estoque desfez
    Reversing --> Posted: o estoque recusou desfazer
    Rejected --> Requested: Relançar no estoque
    Reverted --> Requested: Relançar no estoque
    Rejected --> Skipped: marcar como avulsa
    Reverted --> Skipped: marcar como avulsa
    Skipped --> Requested: desmarcar avulsa, com vínculos
```

(`Relançar` can also end in `Awaiting` or `Skipped`, when the ticket was corrected meanwhile; the page shows whatever the answer says.)

## Layout

Desktop (a ticket in the stock, corrected once):

```
+------------------------------------------------------------------------------+
| Tickets / Ticket 48213                                                       |
|                                                                              |
| Ticket 48213  [Entrada] [No estoque] [Corrigido]          [ Corrigir ] [..]  |
| Corrigido em 14/10/2026 14:40 por Ana Souza. Ver correções                   |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (v) No estoque                                                           | |
| |     O estoque registrou a entrada de 18.000 kg de Soja para João da      | |
| |     Silva.                                                               | |
| |     Safra: Soja 2025/26 (escolhida)                                      | |
| |     Ver o movimento · Ver todos os movimentos deste ticket               | |
| |     [ Desfazer lançamento ]                                              | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| O ticket                                                                     |
|   Balança            Balança da matriz                                       |
|   Código do ticket   48213                                                   |
|   ID na balança      9981234                                                 |
|   Sentido            Entrada                                                 |
|   1ª pesagem         14/10/2026 08:41                                        |
|   2ª pesagem         14/10/2026 09:12                                        |
|   Placa do cavalo    ABC1D23                                                 |
|   Placas da carreta  DEF2G34, HIJ3K45                                        |
|   Pesagem avulsa     Não                                                     |
|                                                                              |
| Pesos                                                                        |
| +--------------------------------------------------------------------------+ |
| | Pesagem            Quilos         Sacas                                  | |
| | Peso bruto        32.500 kg     541,67 sc                                | |
| | Tara              14.500 kg     241,67 sc                                | |
| | Peso líquido      18.000 kg     300,00 sc                                | |
| | Descontos           −540 kg      −9,00 sc                                | |
| | Peso final        17.460 kg     291,00 sc                                | |
| +--------------------------------------------------------------------------+ |
| O estoque usa o peso líquido. Os descontos não mudam o estoque.              |
|                                                                              |
| Descontos                                                                    |
| +--------------------------------------------------------------------------+ |
| | Desconto     Medido   Percentual   Peso descontado                       | |
| | Umidade       18,5      3,000%        −540 kg                            | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Produto e participantes                                                      |
| +--------------------------------------------------------------------------+ |
| | Papel      Na balança              No sistema                            | |
| | Produto    MILHO EM GRAO (cód. 3)  Milho                                 | |
| | Produtor   João da Silva (cód. 15) João da Silva          [Vinculado]    | |
| | Cliente    —                       —                                     | |
| | Motorista  Pedro (cód. 41)         [Sem vínculo]          [ Vincular ]   | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Correções                                                                    |
| +--------------------------------------------------------------------------+ |
| | Quando             Quem          O que mudou           Motivo            | |
| | 14/10/2026 14:40   Ana Souza     Placa do cavalo       Placa digitada errada | |
| +--------------------------------------------------------------------------+ |
| Os valores de antes e depois ficam no registro de alterações.                |
| Ver o histórico deste ticket                                                 |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the tables may use the full width. The line under the title ("Corrigido em…") is the `PageHeader` description and appears only on a corrected ticket, with the latest correction. "Sacas" shows only when the ticket's product is linked to a grain product. The status block is an `Alert` whose variant follows the situation (6.9): `success` for No estoque, `warning` for Aguardando vínculo, `destructive` for Recusado pelo estoque, `info` for the two waiting ones, and the default (neutral) for Fora do estoque and Lançamento desfeito.

Phone (360 px): the title is two lines (code, then the badges); "Corrigir" and the menu go under it, side by side at 44 px; the status block comes first and is the largest thing on the page (text `text-base`, buttons full width); the `dl` pairs stack; the tables become blocks, one per row: the weights table keeps three lines per weight ("Peso líquido", "18.000 kg", "300,00 sc"), the participants become "Produtor" as a heading with "Na balança" and "No sistema" below and the button full width, the corrections one block each.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the status block, with `AlertTitle` as an `h2`), `Badge` (6.9), `LabeledValue` (`dl`), `Table`, `Quantity` (`base="kg"`), `DateTime`, `Button`, `DropdownMenu`, `Dialog` (relaunch, link, avulsa), `ConfirmDialog` (`simple`: undo the launch, remove), `HarvestSelect`, `Skeleton`, `Empty`, `RequirePermission`, and the dialogs of `link-alias-dialog.md` and `third-party-dialog.md`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Tickets / Ticket {código}"; below 640 px a single link "Tickets" |
| Title | "Ticket {código}" |
| Badges | direction (Entrada or Saída), the situation, and the marks "Corrigido" and "Avulsa" that apply (6.9) |
| Description | on a corrected ticket: "Corrigido em {data hora} por {nome}. Ver correções" (the link scrolls to "Correções"); "Ex-membro" when the person is gone |
| Button "Corrigir" | `outline`; owner or `ticket:update`; goes to `/balanca/tickets/{id}/corrigir` |
| Menu "Mais ações" (`MoreHorizontal`) | "Marcar como avulsa" / "Desmarcar pesagem avulsa" (owner or `ticket:update`; disabled with the second line "Desfaça o lançamento antes." while the ticket is in the stock); "Registrar frete" (owner or `freight:create`; goes to `/financeiro/fretes/novo?ticket={id}`, `screens/finance/freight-form.md`); "Ver fretes do ticket" (owner or `freight:read`; goes to `/financeiro/fretes?ticket={id}`); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Remover" (owner or `ticket:delete`, `text-destructive`; disabled with "Desfaça o lançamento antes." while the ticket is in the stock) |

The stock actions (link, relaunch, undo the launch) are not in the header: they live in the status block, next to the words that explain them.

## The status block

One block, always first. Its title is the situation's word (as in 6.9), with the hidden prefix "Situação no estoque: ". Below it a sentence and, when there is something to do, buttons. At most one button on the whole page is `default` (primary); the others are `outline`.

| Situation | Sentence | Buttons |
|---|---|---|
| Fora do estoque | by cause, in this order: a pesagem avulsa: "É uma pesagem avulsa: o caminhão é de terceiros. Não mexe no estoque e não gera cobrança." · no product: "O ticket não tem produto, então não há o que lançar. Se o produto foi esquecido, corrija o ticket." · net weight 0: "O peso líquido é 0 kg, então não há o que lançar. Se o peso está errado, corrija o ticket." | none (the header has "Corrigir") |
| Aguardando vínculo | "O ticket entra no estoque quando o produto e o produtor estiverem vinculados ao cadastro do sistema." followed by the list "Falta:" with one item per missing link (below), then "Depois do vínculo, o ticket entra no estoque em cerca de 1 minuto." and "Tickets sem vínculo há mais de 24 horas geram um aviso por WhatsApp para o responsável da balança, {nome}." When the response has `alerted_at`: "Último aviso: {data hora}." | one button per missing link (below) |
| Aguardando o estoque | "O estoque está registrando {a entrada\|a saída} de {18.000 kg}. Costuma levar poucos segundos." plus the waiting behavior of 6.13 | none |
| No estoque | "O estoque registrou {a entrada\|a saída} de {18.000 kg} de {produto} {para\|de} {dono}." where the product is the linked stock product, and the owner is the linked partner or "o estoque da companhia"; then the pairs "Safra: {nome} (escolhida)" when the ticket has one, otherwise "Safra: escolhida pelo estoque"; "Movimento": links "Ver o movimento" (`/estoque/movimentos/{stock_movement_id}`, with `movement:read`) and "Ver todos os movimentos deste ticket" (`/estoque/movimentos?origem=ticket&origem_id={id}`; a ticket can be launched, undone, and launched again) | "Desfazer lançamento" (`outline`; owner or `ticket:update`) |
| Recusado pelo estoque | "O estoque não registrou este ticket." + the cause and what to do (table below) | by cause: "Relançar no estoque" (`default`), and "Vincular…" buttons (when the fix is a link, the link button is `default` and the relaunch is `outline`) |
| Desfazendo no estoque | "O estoque está desfazendo o lançamento. Costuma levar poucos segundos." plus 6.13 | none |
| Lançamento desfeito | "O ticket não conta mais no estoque. Corrija o que for preciso e relance o ticket." | "Relançar no estoque" (`default`) |

A ticket that is **No estoque** and has a `stock_rejection` is one whose last reversal the stock refused (it went back to `posted`). The block then adds an `Alert` (destructive) inside it: "Não foi possível desfazer o lançamento." + the cause for a reversal (table below).

**Missing links** (derived from the ticket; shown only for what is missing; each button opens `link-alias-dialog.md` for that code and needs `product_alias:update` or `participant_alias:update`; without it, the item has no button and the block adds "Peça a quem cuida dos códigos da balança para vincular."):

| Missing | Item | Button |
|---|---|---|
| the product code has no linked product | "Vincular o produto «{nome}» (código {código})" | "Vincular produto" |
| the producer's code has no linked partner and is not the company's own stock | "Vincular o produtor «{nome}» (código {código})" | "Vincular produtor" |
| the ticket has no producer | "O ticket não tem produtor. Corrija o ticket e escolha o produtor, ou remova o ticket." | "Corrigir ticket" (goes to the correction) |

When there are two missing links, the first button is `default` and the second `outline`. After a successful link from this page, the block updates the list and, while the ticket is still `Aguardando vínculo` but its links are complete, the page asks for it again every 5 seconds for up to 90 seconds (6.13) and says when it moves.

**Causes of a refusal** (`stock_rejection` while Recusado pelo estoque):

| Code | Text | Extra buttons |
|---|---|---|
| `insufficient_stock` | "O produtor não tem essa quantidade no estoque. Se ele vai comprar a diferença, registre a venda para ele e relance o ticket." | link "Registrar a venda" (to `/estoque/movimentos/novo?tipo=transfer&produto={id}`, with `movement:create`) |
| `product_not_found` | "O produto vinculado não existe mais no estoque. Vincule o código da balança a outro produto e relance o ticket." | "Trocar o produto vinculado" (link dialog) |
| `product_unit_not_kilogram` | "O produto vinculado não é medido em quilos, e a balança pesa em quilos. Vincule o código a um produto em quilos e relance o ticket." | "Trocar o produto vinculado" |
| `owner_not_found` | "O produtor vinculado não existe mais no sistema. Vincule o código do produtor a outro parceiro e relance o ticket." | "Trocar o produtor vinculado" |
| `harvest_not_found` | "A safra escolhida para o ticket não existe mais. Relance o ticket e escolha outra safra." | none |
| any other | "O estoque recusou este ticket. Tente relançar; se recusar de novo, avise quem cuida do sistema." and, in `text-muted-foreground`, "Código: {código}" | none |

**Causes when the stock refuses to undo** (`stock_rejection` while No estoque):

| Code | Text |
|---|---|
| `insufficient_stock` | "O estoque já não tem a quantidade deste ticket. Por exemplo, o grão já foi vendido. Registre o que falta no estoque e tente de novo." |
| `product_not_found` | "O produto deste ticket não existe mais no estoque." |
| `movement_not_found` | "O estoque não achou o movimento deste ticket. Avise quem cuida do sistema." |
| any other | "O estoque recusou desfazer o lançamento." and "Código: {código}" |

## Content below the block

### O ticket

| Label | Content | API field |
|---|---|---|
| Balança | the scale's name | `scale.name` |
| Código do ticket | the code the producer gets | `scale_code` |
| ID na balança | the scale's own id for the ticket | `external_id` |
| Sentido | Entrada or Saída | `direction` |
| 1ª pesagem | `DateTime` | `first_weighing_at` |
| 2ª pesagem | `DateTime` | `second_weighing_at` |
| Placa do cavalo | the plate | `tractor_plate` |
| Placas da carreta | the plates, separated by commas, in the order they came | `trailer_plates` |
| Pesagem avulsa | "Sim" or "Não" | `third_party` |

An empty value is "—" with the hidden text "não informado". Plates are personal data: they are on this page and in the audit, never in a toast, an `aria-live` message, or a URL.

### Pesos

A table of five rows, right-aligned, `tabular-nums`, `text-base`:

| Row | Quilos | Sacas |
|---|---|---|
| Peso bruto | `gross_weight_kg` | kg ÷ 60 |
| Tara | `tare_weight_kg` | kg ÷ 60 |
| Peso líquido (bold) | `net_weight_kg` | kg ÷ 60 |
| Descontos | the sum of the discounts, with "−" (U+2212); "0 kg" when none | kg ÷ 60 |
| Peso final (bold) | `final_weight_kg` | kg ÷ 60 |

The "Sacas" column exists only when the ticket's product is linked to a grain product, and its header has the `abbr`/`title` "saca de 60 kg". Under the table: "O estoque usa o peso líquido. Os descontos não mudam o estoque."

### Descontos

Shown only when the ticket has discounts. One row per discount:

| Column | Content | API field |
|---|---|---|
| Desconto | the name as it came | `discounts[].name` |
| Medido | the analysis result as a number, up to 3 decimals, comma; "—" when none. The unit is not shown because the scale does not say it (Q27) | `measured_value` |
| Percentual | `discount_percentage` as "3,000%" with up to 3 decimals; "—" when none | `discount_percentage` |
| Peso descontado | `Quantity` in kg with "−" | `weight_kg` |

### Produto e participantes

A table with one row for the product and one for each participant the ticket has, in this order: Produto, Produtor, Cliente, Transportadora, Motorista, Cerealista (a role the ticket does not have is not listed, except "Produtor", which is always listed: if missing it says "Sem produtor").

| Column | Content | API field |
|---|---|---|
| Papel | the role in words | `partner_type` |
| Na balança | the name exactly as it came on this ticket, and "cód. {código}" in `text-muted-foreground` | `name`, the alias's code |
| No sistema | the product: the linked stock product's name as a link to `/estoque/produtos/{id}` (with `product:read`), else plain text. A participant: the linked partner's name as a link to `/parceiros/{id}` (with `partner:read`); "Estoque da companhia" for a producer linked to the company's own stock; otherwise the badge "Sem vínculo" (`warning` with `Link2Off` for the product and the producer, whose missing link keeps the ticket out of the stock; `outline` neutral for the other roles, which the stock does not need) | the alias's link |
| (Ações) | "Vincular" (`outline`, `sm`) on an unlinked row, "Trocar vínculo" (`ghost`, `sm`) on a linked one; both open the dialog of `link-alias-dialog.md`, and need the alias `:update` permission | — |

The names on the ticket never change when a code is linked or re-linked (`weighing` Linking, rule 5); only a correction changes what a ticket says.

### Correções

Shown only when the ticket has corrections (otherwise the section is absent). Oldest first, as the API sends them.

| Column | Content | API field |
|---|---|---|
| Quando | `DateTime` | `corrected_at` |
| Quem | the person's name; "Ex-membro" when gone | `user.name` (Q24) |
| O que mudou | the fields in words, separated by commas (registry below) | `fields` |
| Motivo | the reason as typed | `reason` |

Under it: "Os valores de antes e depois ficam no registro de alterações." and the link "Ver o histórico deste ticket" (owner or `change_record:read`; to `/auditoria/alteracoes?entidade=ticket&registro={id}`).

**Field names in words** (`features/weighing/lib/ticket-fields.ts`; a code not in the registry is shown as it came, in `text-muted-foreground`; the audit registry uses the same words, see `change-record.md`):

| `fields` value | Word |
|---|---|
| `scale_code` | Código do ticket |
| `direction` | Sentido |
| `tare_weight_kg` | Tara |
| `gross_weight_kg` | Peso bruto |
| `first_weighing_at` | 1ª pesagem |
| `second_weighing_at` | 2ª pesagem |
| `tractor_plate` | Placa do cavalo |
| `trailer_plates` | Placas da carreta |
| `product` | Produto |
| `participants.producer` | Produtor |
| `participants.customer` | Cliente |
| `participants.carrier` | Transportadora |
| `participants.driver` | Motorista |
| `participants.grain_merchant` | Cerealista |
| `discounts` | Descontos |
| `third_party` | Pesagem avulsa |

## The three dialogs of this page

All three are also opened from the tickets list (`tickets.md`), and the correction page opens the first (`ticket-correction.md`).

### Desfazer lançamento (`ConfirmDialog`, `simple`)

```
+--------------------------------------------------------------+
| Desfazer o lançamento do ticket 48213?                       |
| O estoque desfaz a saída de 18.000 kg e o movimento          |
| continua no histórico. O ticket fica aqui, pronto para ser   |
| corrigido e relançado.                                       |
|                                                              |
| O financeiro cancela a venda ou a retirada que essa saída    |
| gerou e remove a conta dela. Se a conta já tem baixa, ela é  |
| mantida e a venda ou a retirada fica como «Desfeita»: estorne|
| a baixa antes. Ao relançar o ticket, o financeiro cria a     |
| venda ou a retirada de novo. Uma venda nova começa sem o     |
| preço que você tinha digitado.                               |
|                                                              |
| Se o grão já saiu do estoque, o estoque pode recusar.        |
|                                                              |
|                  [ Cancelar ] [ Desfazer lançamento ]        |
+--------------------------------------------------------------+
```

- The sentence is "a entrada" or "a saída" by the direction. **The financial paragraph depends on the direction** (settled with the finance screens; `crates/finance/docs/stock-and-pricing.md`, steps 5 and 6, and AC-15 of the correction feature). For an **outbound** ticket it is the paragraph above: finance made a sale (from the company's stock) or a withdrawal (from a producer's balance) from that exit, and cancels it. For an **inbound** ticket finance does nothing with an entry, so the paragraph is replaced by "A entrada não gera cobrança, então o financeiro não muda." The wireframe shows an outbound ticket. "Desfeita" and the sale's wait for a price are the words of `screens/finance/sale.md` and `withdrawal.md`.
- The confirm is `destructive`: "Desfazer lançamento"; pending "Desfazendo…", both buttons disabled. The dialog does not close until the API answers.
- **Success** (the API answers with the ticket in `Desfazendo no estoque`): the dialog closes; toast "Desfazendo o lançamento no estoque."; the page waits as in 6.13. When the stock answers, the situation becomes Lançamento desfeito (the block says what to do) or goes back to No estoque with the refusal.
- **Error:** `ticket_not_posted` ("O ticket não está no estoque.") as an `Alert` (destructive) inside the dialog with the button "Atualizar" (asks the ticket again), and the confirm is disabled; any other error as in section 9.
- **Call:** `POST /tickets/{id}/revert` (weighing, revert ticket).

### Relançar no estoque (`Dialog`, because it has a field)

```
+--------------------------------------------------------------+
| Relançar o ticket 48213 no estoque?                          |
| O ticket volta para o estoque com os dados de agora.         |
|                                                              |
| (i) O estoque recusou este ticket antes: o produtor não tem  |
|     essa quantidade no estoque.                              |
|                                                              |
| Safra (opcional)                                             |
| [ Deixar o estoque escolher                              v ] |
| Sem escolher, o estoque usa a safra do período do ticket     |
| (entrada) ou a mais recente com saldo (saída).               |
|                                                              |
|                  [ Cancelar ] [ Relançar no estoque ]        |
+--------------------------------------------------------------+
```

- **Who and when:** owner or `ticket:update`; the ticket is Recusado pelo estoque or Lançamento desfeito (`ticket_not_repostable` otherwise).
- **The info line** appears only for a refused ticket and repeats the cause in words (the table above). For a ticket whose launch was undone it is absent.
- **Safra (opcional):** `HarvestSelect` (6.12) over the harvests of the ticket's product crop (`GET /harvests?crop=`), shown only when the ticket's linked product is grain and the member has `harvest:read`. Options, in this order: "Deixar o estoque escolher" (sends no harvest; the default, unless the ticket already has one chosen, which is then the default), then the harvests newest first, the first of them marked "Mais recente". For an exit, with `stock_balance:read` each option also shows the producer's balance in it ("Disponível: 12.500 kg"), so the person can pick the harvest that has enough; a harvest with less than the ticket's net weight is shown, not blocked (the stock decides). Without `harvest:read`, or for a product that is not grain, the field is absent and the ticket keeps the harvest it has.
- **Buttons:** "Cancelar" and "Relançar no estoque" (`default`); pending "Relançando…", both disabled.
- **Success** (the API answers with the new situation): the dialog closes and the toast depends on it: Aguardando o estoque: "Ticket enviado ao estoque." · Aguardando vínculo: "O ticket está aguardando vínculo." · Fora do estoque: "Este ticket não entra no estoque." The page then shows the new block and waits as in 6.13 when needed.
- **Errors:** `harvest_not_found` (404) under "Safra", the API's message with the line "Escolha outra safra.", and the list is fetched again; `ticket_not_repostable` as an `Alert` inside the dialog with "Atualizar"; the rest as in section 9.
- **Call:** `POST /tickets/{id}/repost` with `{ harvest_id }` (a harvest id, or `null` to let the stock choose; always sent, so the ticket's choice is never changed by accident; the body is assumed, Q33).

### Remover (`ConfirmDialog`, `simple`)

- Title "Remover o ticket {código}?"; text "Ele sai da lista de tickets e nunca entra no estoque. A balança não consegue enviá-lo de novo. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover".
- Success: toast "Ticket removido." and the page goes to `/balanca/tickets`.
- Error: `ticket_in_stock` as an `Alert` inside the dialog: the API's message with the line "Desfaça o lançamento do ticket antes de removê-lo."
- Call: `DELETE /tickets/{id}` (weighing, remove ticket). Purging has no screen (Q11).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the ticket with its product, participants, discounts, corrections, and stock state | `GET /tickets/{id}` (weighing, ticket get) |
| Corrigir | goes to the correction | none |
| Marcar / Desmarcar pesagem avulsa | opens `third-party-dialog.md` | `PATCH /tickets/{id}` |
| Vincular, Trocar vínculo | opens `link-alias-dialog.md` | `PATCH /participant-aliases/{id}` or `PATCH /product-aliases/{id}` |
| Desfazer lançamento | the confirmation above | `POST /tickets/{id}/revert` |
| Relançar no estoque | the dialog above | `POST /tickets/{id}/repost` |
| Remover | the confirmation above | `DELETE /tickets/{id}` |
| Ver o movimento; Ver todos os movimentos | navigate | none |
| Ver histórico; Ver correções | navigate (the second scrolls) | none |
| Atualizar (after the wait ran out) | asks the ticket again | `GET /tickets/{id}` |

## What the response must carry

The page needs names and links the ticket row does not hold. Designed with the recommended option of Q24 (the response embeds them); until the API does, the screen would need one request per name.

| Part | Needed |
|---|---|
| Ticket | `scale: { id, name }`; `harvest: { id, name }` or null; `stock_movement_id`; `stock_rejection`; `alerted_at`; `corrected`; `corrections[]` with `user: { id, name }` or null |
| Product | `name`, `alias_id`, the alias's `code`, and `linked_product: { id, name, category, subcategory, unit }` or null |
| Each participant | `partner_type`, `name`, `alias_id`, the alias's `code`, `own_stock`, and `linked_partner: { id, name }` or null |
| Scale | `responsible: { id, name }` (for the 24-hour sentence) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then the skeleton of the status block (a tall bar), of two `dl`s, and of the tables |
| Loaded | as in the layout |
| Waiting for the stock | the block with the transitional badge, the live refetch of 6.13, then the settled state; after 2 minutes: "O estoque ainda não respondeu. Isso pode levar alguns minutos." and "Atualizar" |
| Not found (removed or another company's) | `Not found` state (6.7): "Registro não encontrado", button "Voltar para tickets" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| A name the member may not open (partner, product) | plain text instead of the link |
| Success | the toasts above and the new state of the page |

## Responsive

360 px as above. The status block's buttons are full width and 44 px high, stacked, the primary on top. Dialogs are full width with 16 px margins and stacked footers (6.4). The menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` "Ticket 48213" (`<title>` "Ticket 48213 · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`; the tables are real tables with hidden `caption`s ("Pesos do ticket", "Descontos do ticket", "Produto e participantes do ticket", "Correções do ticket") and `th scope`.
- The situation is a word with an icon in the block and in the header badge; the block's variant color is a second signal, never the only one. When the situation changes after a wait, a polite status says "Situação do ticket: No estoque." (6.13); a refusal appears as an `Alert` with `role="alert"` only when the person just caused it (the dialog's action), otherwise `role="status"`.
- Weights have their unit in the same text ("−540 kg"); the sign of a discount is written.
- Disabled menu items keep their reason as visible text. The dialogs return focus to the button that opened them, or to the status block's heading when that button is gone (for example "Desfazer lançamento" after it was used).
- The "Falta:" list is a real list; each button's name says which code ("Vincular produto MILHO EM GRAO").

## Acceptance criteria covered

From `docs/product/features/ticket-correction.md`:

| AC | Where |
|---|---|
| AC-3 (`get` returns the corrections, the screen shows "Corrigido") | the badge, the line under the title, and "Correções" |
| AC-5 (a `Reverted` ticket can be reposted after a correction, with the new weight) | the block "Lançamento desfeito" with "Relançar no estoque" |
| AC-13 (a removed ticket is 404) | the not-found state |
| AC-14 (the audit holds the whole ticket before and after) | "Ver o histórico deste ticket" |
| AC-15 (finance follows revert and repost) | the financial paragraph of the undo confirmation, by direction (settled with the finance screens) |

From `docs/product/features/third-party-weighing.md`:

| AC | Where |
|---|---|
| AC-1, AC-6 (an avulsa ticket is `Skipped`, with no alert) | the block "Fora do estoque": "É uma pesagem avulsa…", and no 24-hour sentence |

No feature spec for the rest (#6). Derived from `weighing`: a ticket's links are complete when the product alias has a product and the `Producer` alias has a partner or is the company's own stock; linking does not touch tickets, and `RequestTicketStockUseCase` moves the waiting ones within a minute; `revert` only for a `Posted` ticket and `repost` only for a `Rejected` or `Reverted` one; `remove` is blocked while the ticket is `Requested`, `Posted`, or `ReversalRequested`; the stock uses the net weight.

## Open points

- The embedded names and links (Q24), the harvest default of the relaunch (Q29), and the unit of the measured value (Q27) are in `design-system.md`, 14.2.
- The bodies of `repost` and of the alias update are assumed (Q33); confirm in `openapi.json`.
- The paragraph about `finance` in the undo confirmation is settled with the finance screens (#9): see the confirmation above. A link from a ticket to its sale or withdrawal needs the `ticket_id` filter on those lists (Q36); until then the sale and withdrawal pages link to the ticket, and the ticket does not link back.
- The menu items "Registrar frete" and "Ver fretes do ticket" were added with the finance screens (`screens/finance/freights.md`, `freight-form.md`); a farm has no tickets and no such items.
- A ticket posted with a wrong producer or product is fixed by linking the right code, undoing the launch, and relaunching: the page offers each step where it applies, but there is no single button for the chain (the feature puts that out of scope).
