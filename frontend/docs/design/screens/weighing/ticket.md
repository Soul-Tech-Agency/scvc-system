# Um ticket

**Route:** `/balanca/tickets/{id}` · **Layout:** App · **Users:** the scale operator (phone: is my ticket in the stock?), the office clerk (links, relaunches, corrects), the owner or manager (checks a weighing and who corrected it) · **Permission to open:** owner or `ticket:read`; the actions need `ticket:update` (correct, relaunch, undo the launch, mark as avulsa), `ticket:delete` (remove), `participant_alias:update` or `product_alias:update` (link) · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/docs/tickets.md` (Ticket, TicketProduct, Participant, Discount, Ticket usecases: get / repost / revert / remove), `backend/crates/weighing/docs/corrections.md` (TicketCorrection, Correcting a ticket), `backend/crates/weighing/docs/stock.md` (Stock, Alerts), `backend/crates/weighing/docs/linking.md` (Linking), `backend/crates/inventory/docs/tickets-and-purchases.md` (Tickets), `backend/crates/inventory/docs/products-and-harvests.md` (Harvests). Routes: the module's `utoipa` annotations (`backend/crates/weighing/src/infra/http/ticket.rs`) and its Routes and Errors sections. Features: `docs/product/features/ticket-correction.md`, `docs/product/features/third-party-weighing.md`, `docs/product/features/stock-final-weight.md` (the weight the stock uses). Patterns: `design-system.md` 3.5 (Detail), 6.4, 6.5, 6.7, 6.9, 6.13, 7.2, 7.4, 7.10 (a name the scale left blank), 8, 9.

## Purpose

Show one ticket completely and say, in one block at the top, where it stands in the stock and what to do next. The data of the weighing is what the scale sent; the page does not edit it (the way to change it is `ticket-correction.md`). What the page does is the work around the stock:

- **Aguardando vínculo:** say what is missing and link it without leaving the page.
- **No estoque:** show the movement and offer to undo the launch.
- **Recusado pelo estoque or Lançamento desfeito:** say why, and relaunch.
- **Corrigido:** show every correction, who made it (a person, or the scale: "Corrigido pela balança"), and why.

The page never leaves the person guessing: when the stock is answering, it says so and updates itself (6.13).

## What the scale did to the ticket (extension, 2026-12-03)

Four things are added to this page and specified in `ticket-scale-status.md`; where they touch what is written below, that file wins:

- the **scale block** above the status block ("Excluído na balança", its states, the reason, the decisions), and the badges of the header (`patterns-badges.md`, "Scale status of a ticket"); while the ticket is excluded or in review, "Relançar no estoque" and "Desfazer lançamento" are not offered and "Corrigir" follows the rules there;
- the **redo notice** ("Substitui o ticket…", "Substituído pelo ticket…");
- the **"Transporte"** block, which takes over the plates from "O ticket" (the rows "Placa do cavalo" and "Placas da carreta" below move there);
- the **"Histórico"** (`patterns-history.md`, 6.27), which replaces the section "Correções" below: the corrections now show before and after per field, with the scale's own changes and events in the same list. The link "Ver correções" of the header scrolls to it.

## "Não lançar" (#150)

The mark, the waiting "Conferir duplicado", and their actions are in `ticket-do-not-post.md`, which wins over the status block below.

## A manual ticket (extension, #132 S1)

A ticket typed by a person (number `M-{n}`, mark "Manual") is this page without the scale: no scale block, no "Vincular", no "Aguardando vínculo", no "Marcar como avulsa", and with the section "Lançamento manual" (who, when, the reason, the document number). Everything that differs is in `ticket-manual.md`, section 2, which wins over the text below for a manual ticket. How one is created: `ticket-manual-form.md`.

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

    [*] --> Skipped: avulsa, sem produto ou peso final 0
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
| |     O estoque registrou a entrada de 17.460 kg de Milho para João da     | |
| |     Silva.                                                               | |
| |     Peso lançado: 17.460 kg (peso final)                                 | |
| |     Safra: Milho 2025/26 (escolhida)                                     | |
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
|   Nota               Nota 4821 · João da Silva · R$ 30.000,00                |
|                                                                              |
| Pesos                                                                        |
| +--------------------------------------------------------------------------+ |
| | Pesagem            Quilos         Sacas                                  | |
| | Peso bruto        32.500 kg     541,67 sc                                | |
| | Tara              14.500 kg     241,67 sc                                | |
| | Peso líquido      18.000 kg     300,00 sc                                | |
| | Descontos           −540 kg      −9,00 sc                                | |
| | Peso final        17.460 kg     291,00 sc    [Peso do estoque]           | |
| +--------------------------------------------------------------------------+ |
| O estoque usa o peso final: o líquido menos os descontos.                    |
|                                                                              |
| Descontos                                                                    |
| +--------------------------------------------------------------------------+ |
| | Desconto     Medido   Percentual   Peso descontado                       | |
| | Umidade       18,5      3%            −540 kg                            | |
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

`max-w-3xl`; the tables may use the full width. The line under the title ("Corrigido em…") is the `PageHeader` description and appears only on a corrected ticket, with the latest correction. "Sacas" shows only when the ticket's product is linked to a grain product, which the ticket says itself: `product.product_category` is `grain` (Q69). With no linked product, or a linked product that is not grain, there is no "Sacas" column; the member's `product:read` does not matter, because the page makes no second read. The status block is an `Alert` whose variant follows the situation (6.9): `success` for No estoque, `warning` for Aguardando vínculo, `destructive` for Recusado pelo estoque, `info` for the two waiting ones, and the default (neutral) for Fora do estoque and Lançamento desfeito.

Phone (360 px): the title is two lines (code, then the badges); "Corrigir" and the menu go under it, side by side at 44 px; the status block comes first and is the largest thing on the page (text `text-base`, buttons full width); the `dl` pairs stack; the tables become blocks, one per row: the weights table keeps three lines per weight ("Peso líquido", "18.000 kg", "300,00 sc"), the participants become "Produtor" as a heading with "Na balança" and "No sistema" below and the button full width, the corrections one block each.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the status block, with `AlertTitle` as an `h2`), `Badge` (6.9), `LabeledValue` (`dl`), `Table`, `Quantity` (`base="kg"`), `DateTime`, `Button`, `DropdownMenu`, `Dialog` (relaunch, link, avulsa), `ConfirmDialog` (`simple`: undo the launch, remove), `HarvestSelect`, `Skeleton`, `Empty`, `RequirePermission`, and the dialogs of `link-alias-dialog.md` and `third-party-dialog.md`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Tickets / Ticket {código}"; below 640 px a single link "Tickets" |
| Title | "Ticket {código}" |
| Badges | direction (Entrada or Saída), the situation, and the marks "Corrigido" and "Avulsa" that apply (6.9) |
| Description | on a corrected ticket: "Corrigido em {data hora} por {nome}. Ver correções" (the link scrolls to "Correções"); the data are the last of `corrections[]` (`corrected_at`, `user_name`); "Ex-membro" when `user_id` is set and `user_name` is `null`, which is a user who is no longer a member; when `user_id` is `null` the last correction is the scale's resend and the line is "Corrigido pela balança em {data hora}. Ver correções" |
| Button "Corrigir" | `outline`; owner or `ticket:update`; goes to `/balanca/tickets/{id}/corrigir` |
| Menu "Mais ações" (`MoreHorizontal`) | "Marcar como avulsa" / "Desmarcar pesagem avulsa" (owner or `ticket:update`; disabled with the second line "Desfaça o lançamento antes." while the ticket is in the stock); "Registrar compra" (owner or `purchase:create`; only on the entry of a partner's grain: absent on an exit, on the company's own stock, on a pesagem avulsa and on a product not linked to grain; goes to `/comercial/compras/nova?ticket={id}`, `screens/finance/purchase-form.md`; in every situation other than No estoque it is disabled, with the second line "Disponível quando o ticket estiver no estoque."; with a note tied to the ticket, see "The purchase of a tied note" below); "Registrar frete" (owner or `freight:create`; goes to `/financeiro/fretes/novo?ticket={id}`, `screens/finance/freight-form.md`); "Ver fretes do ticket" (owner or `freight:read`; goes to `/financeiro/fretes?ticket={id}`); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Remover" (owner or `ticket:delete`, `text-destructive`; disabled with "Desfaça o lançamento antes." while the ticket is in the stock) |

The stock actions (link, relaunch, undo the launch) are not in the header: they live in the status block, next to the words that explain them.

**The purchase of a tied note** (#176, AC-7). When a note is tied to the ticket and the person has `invoice:read`, "Registrar compra" follows the note's purchase:

| The note | The menu |
|---|---|
| has no purchase, or its purchase was canceled | "Registrar compra" goes to `/comercial/compras/nova?nota={note}`: the note's price with this ticket's weight. When the note can't open one (it made a bill, its month is closed), that page says why |
| has a purchase | "Ver a compra" in its place, to `/comercial/compras/{id}`, in every situation of the ticket |
| has a purchase of supplies (#184), or one that this person can't see | "Registrar compra" is disabled, with the second line "A nota deste ticket já tem uma compra." (*proposed*) |
| is still being read | disabled, with "Carregando a nota deste ticket…" (*proposed*), so that nobody opens a second purchase of the same load |
| can't be read, or its server doesn't tell its `purchase` | as with no note |

What counts as having a purchase is the rule of the note's page (`livePurchaseOf`, `features/fiscal/lib/note-purchase.ts`), given to the ticket by `ticket-route-view.tsx`. There is no switch: it starts by itself when `GET /invoices/{id}` brings `purchase`, as on the note's page.

## The status block

One block, always first. Its title is the situation's word (as in 6.9), with the hidden prefix "Situação no estoque: ". Below it a sentence and, when there is something to do, buttons. At most one button on the whole page is `default` (primary); the others are `outline`.

| Situation | Sentence | Buttons |
|---|---|---|
| Fora do estoque | by cause, in this order: a pesagem avulsa: "É uma pesagem avulsa: o caminhão é de terceiros. Não mexe no estoque e não gera cobrança." · no product: "O ticket não tem produto, então não há o que lançar. Se o produto foi esquecido, corrija o ticket." · final weight 0 (a net weight of 0, or discounts equal to the net weight): "O peso final é 0 kg, então não há o que lançar. Se os pesos ou os descontos estão errados, corrija o ticket." | none (the header has "Corrigir") |
| Aguardando vínculo | "O ticket entra no estoque quando o produto e o produtor estiverem vinculados ao cadastro do sistema." followed by the list "Falta:" with one item per missing link (below), then "Depois do vínculo, o ticket entra no estoque em cerca de 1 minuto." and "Enquanto isso, o ticket aparece no sininho do sistema, para quem pode ver os tickets." | one button per missing link (below) |
| Aguardando o estoque | "O estoque está registrando {a entrada\|a saída} de {17.460 kg}. Costuma levar poucos segundos." where the weight is the one of "The weight the stock uses" below; plus the waiting behavior of 6.13 | none |
| No estoque | "O estoque registrou {a entrada\|a saída} de {17.460 kg} de {produto} {para\|de} {dono}." where the weight is the one of "The weight the stock uses" below, the product is the linked stock product (`product.product_name`), and the owner is the linked partner (`partner_name` of the producer) or "o estoque da companhia" (`own_stock`); when a linked name is `null` (the product or partner was removed) the sentence uses the name as it came on the ticket; then the pair "Peso lançado: {17.460 kg} (peso final)" or, for a ticket sent before the rule, the line of "The weight the stock uses"; then, when the load had impurity, "Resíduo gerado: {600 kg} de {resíduo}" (`residue`), with the `TextLink` "Ver o movimento do resíduo" for `movement:read` (`residue.movement_id`), "Resíduo não lançado: defina o produto do resíduo de {produto} na página “Resíduo da limpeza”, em Estoque." (`residue_skipped` `no_residue_product`) or "Resíduo não lançado: o produto do resíduo de {produto} foi removido ou não é medido em quilos. Escolha outro na página “Resíduo da limpeza”, em Estoque." (`residue_product_unavailable`), these two followed, for the owner or `product:read`, by the `TextLink` "Abrir Resíduo da limpeza" (`/estoque/residuo-da-limpeza`, `screens/inventory/residue-settings.md`); then the pairs "Safra: {nome} (escolhida)" (`harvest_name`) when the ticket has `harvest_id`, "Safra: não encontrada (escolhida)" when it has the id and no name (the harvest was removed), otherwise the one the stock picked, "Safra: {nome} (escolhida pelo estoque)" or "Safra: sem safra (escolhida pelo estoque)": from `posted_harvest_id` or `posted_without_harvest`, else from the ticket's own movements (an exit, or an older ticket; `movement:read`). Only "Safra: escolhida pelo estoque" while it isn't known: loading, not read, or no permission. (A product that isn't grain never has a harvest, so it has no "Safra"; a load posted in one, `posted_harvest_id`, keeps the line after its code is linked to such a product.) An exit that left more than one harvest has, in place of "Safra", "O estoque dividiu a saída assim:" (#99) and one line per movement, in the order the stock took them: "Safra Milho 2025: 6.000 kg (100,00 sc)" or "Sem safra: …" with its "Ver o movimento"; "Movimento" then has only the second link; "Movimento": links "Ver o movimento" (`/estoque/movimentos/{stock_movement_id}`, with `movement:read`) and "Ver todos os movimentos deste ticket" (`/estoque/movimentos?origem=ticket&origem_id={id}`; a ticket can be launched, undone, and launched again) | "Desfazer lançamento" (`outline`; owner or `ticket:update`) |
| Recusado pelo estoque | "O estoque não registrou este ticket." + the cause and what to do (table below); with `old_ticket_in_review`, the notice of the held ticket in place of the cause (`scale-review.md`, "Mês fechado") | by cause: "Relançar no estoque" (`default`), and "Vincular…" buttons (when the fix is a link, the link button is `default` and the relaunch is `outline`) |
| Desfazendo no estoque | "O estoque está desfazendo o lançamento. Costuma levar poucos segundos." plus 6.13 | none |
| Lançamento desfeito | "O ticket não conta mais no estoque. Corrija o que for preciso e relance o ticket." | "Relançar no estoque" (`default`) |

A ticket that is **No estoque** with `stock_negative_balance` also shows the alert "O saldo do produtor ficou negativo" or "O estoque da companhia ficou negativo" (with or without the quantity, by `stock_balance:read`), what covers it, "Registrar transferência" and "Ver saldo": `inventory/negative-balance.md`, section 1.

A ticket that is **No estoque** and has a `stock_rejection` is one whose last reversal the stock refused (it went back to `posted`). The block then adds an `Alert` (destructive) inside it: "Não foi possível desfazer o lançamento." + the cause for a reversal (table below). With `stock_rejection_title_id` and `title:read`, one more line: "Conta: {nome da conta}", a link to the bill (contas a pagar or a receber); while it loads, or when it can't be read, the line is left out. An **entry** refused with `insufficient_stock` has one more button in the `Alert`, "Ver o que acontece se desfizer" (owner or `ticket:update`), which opens `undo-used-entry.md`; not while the ticket waits for a decision about the scale.

**`stock_rejection` is read in two situations only.** The API keeps the last refusal until the next relaunch clears it, so the code can still be there when it no longer explains anything: after a refused reversal, a new "Desfazer lançamento" makes the ticket Desfazendo no estoque and then Lançamento desfeito with the old code still on it. The page uses `stock_rejection` only for Recusado pelo estoque (the cause of the refusal) and for No estoque (the cause of a refused reversal). In Aguardando o estoque, Desfazendo no estoque, Lançamento desfeito, Aguardando vínculo, and Fora do estoque it is ignored, and the correction page does the same (`ticket-correction.md`).

**Missing links** (derived from the ticket; shown only for what is missing; each button opens `link-alias-dialog.md` for that code and needs `product_alias:update` or `participant_alias:update`; without it, the item has no button and the block adds "Peça a quem cuida dos códigos da balança para vincular."):

| Missing | Item | Button |
|---|---|---|
| the product code has no linked product (`product.product_id` is `null`) | "Vincular o produto “{nome}” (código {código})", or "Vincular o produto do código {código}" when the scale sent no name | "Vincular produto" |
| the producer's code has no linked partner and is not the company's own stock (`partner_id` is `null` and `own_stock` is false) | "Vincular o produtor “{nome}” (código {código})", or "Vincular o produtor do código {código}" when the scale sent no name | "Vincular produtor" |
| the ticket has no producer | "O ticket não tem produtor. Corrija o ticket e escolha o produtor, ou remova o ticket." | "Corrigir ticket" (goes to the correction) |

When there are two missing links, the first button is `default` and the second `outline`. After a successful link from this page, the block updates the list and, while the ticket is still `Aguardando vínculo` but its links are complete, the page asks for it again every 5 seconds for up to 90 seconds (6.13) and says when it moves.

**Causes of a refusal** (`stock_rejection` while Recusado pelo estoque):

| Code | Text | Extra buttons |
|---|---|---|
| `insufficient_stock` when the producer is the company's own stock (`own_stock`), grain | "O estoque recusou este ticket pela regra antiga, quando o estoque da companhia não podia ficar negativo. Se o grão saiu mesmo, relance o ticket: ele entra no estoque e, se faltar grão, o estoque da companhia fica negativo com um aviso em Estoque." | none besides "Relançar no estoque" (EST-10) |
| the same, a product that isn't grain | "O estoque da companhia não tem essa quantidade. Depois de lançada a entrada que faltou, relance o ticket." | none besides "Relançar no estoque" (#72) |
| `insufficient_stock` for a partner | "O estoque recusou este ticket pela regra antiga, quando o saldo do parceiro não podia ficar negativo. Relance o ticket: ele entra no estoque e, se faltar saldo, o saldo fica negativo com um aviso em Estoque." | none besides "Relançar no estoque" |
| `product_not_found` | "O produto vinculado não existe mais no estoque. Vincule o código da balança a outro produto e relance o ticket." | "Trocar o produto vinculado" (link dialog) |
| `product_unit_not_kilogram` | "O produto vinculado não é medido em quilos, e a balança pesa em quilos. Vincule o código a um produto em quilos e relance o ticket." | "Trocar o produto vinculado" |
| `owner_not_found` | "O produtor vinculado não existe mais no sistema. Vincule o código do produtor a outro parceiro e relance o ticket." | "Trocar o produtor vinculado" |
| `harvest_not_found` | "A safra escolhida para o ticket não existe mais. Relance o ticket e escolha outra safra." | none |
| `invalid` | "O estoque não aceitou a quantidade deste ticket. Confira os pesos e os descontos, corrija o ticket e relance." | "Corrigir ticket" (goes to the correction) |
| `application_required` (a Fazenda's own defensivo or fertilizante leaving with no buyer) | "Defensivo e fertilizante da companhia só saem por aplicação no talhão. Registre a aplicação na lavoura. Se for venda ou devolução ao fornecedor, o ticket precisa ter o comprador." | none |
| `ticket_note_has_purchase` (an entry whose note has a purchase of supplies in force) | "O ticket não entrou porque a nota dele já tinha uma compra de insumos, que dá entrada no estoque. Para ele entrar, desligue a nota (na página da nota, “Mais ações” e “Desligar do ticket”) e depois relance." Without `invoice:read` and `invoice:update`, which untying needs: "O ticket não entrou porque a nota dele já tinha uma compra de insumos, que dá entrada no estoque. Para ele entrar, peça a quem pode editar notas para desligar a nota do ticket e depois relance." | "Abrir a nota {número}" (`default`, to `/fiscal/notas/{id}`), for who can untie it and when the page's own reading of the note found it. "Relançar no estoque" stays as `outline`: once the note is untied, or the purchase undone, it is the only way in. It is `default` when the page knows that no note is tied. The API's 422 of the same code stays in the repost dialog |
| any other (the API keeps the code as it comes) | "O estoque recusou este ticket. Tente relançar; se recusar de novo, avise quem cuida do sistema." and, in `text-muted-foreground`, "Código: {código}" | none |

**Causes when the stock refuses to undo** (`stock_rejection` while No estoque):

| Code | Text |
|---|---|
| `insufficient_stock` | "O estoque já não tem a quantidade deste ticket. Por exemplo, o grão já foi vendido. Registre o que falta no estoque e tente de novo." Without `stock_entry_exit:create` (which `movement:create` includes): "… Peça a quem lança no estoque a entrada que faltou; depois tente de novo." |
| `period_closed` | "O mês {mm/aaaa} está fechado. Um dono precisa reabrir o mês. Depois, tente de novo."; once `closed_month` is null (reopened), "O mês deste lançamento estava fechado no financeiro. Se já foi reaberto, tente de novo." |
| `sale_invoiced` | "A venda deste ticket tem nota fiscal autorizada ou em processamento. Cancele a nota antes de desfazer o lançamento." (FIS-P6) |
| `title_has_settlements` | "A conta da venda ou da retirada deste ticket tem baixa. Estorne a baixa na conta e desfaça o lançamento de novo." |
| `product_not_found` | "O produto deste ticket não existe mais no estoque." |
| `movement_not_found` | "O estoque não achou o movimento deste ticket. Avise quem cuida do sistema." |
| `invalid` | "O estoque não conseguiu desfazer este lançamento. Avise quem cuida do sistema." |
| any other | "O estoque recusou desfazer o lançamento." and "Código: {código}" |

## The weight the stock uses

Since the feature "Stock by the final weight" (`docs/product/features/stock-final-weight.md`) the stock takes the ticket's **final weight**, the net weight minus the scale's discounts (the sheet's "líquido total"), exact to the gram, in both directions; an exit has no discounts ("na saída não existe desconto"), so it takes its net weight. A ticket posted before the rule keeps its movement at the net weight until it is reverted and reposted, and a ticket carries `stock_weight_kg`, the weight it sent (`null` for one sent before). The page therefore never guesses: one rule, used by the block, the weights table, and the dialogs.

| Situation of the ticket | The weight the stock uses (or will use) |
|---|---|
| `stock_weight_kg` is set | `stock_weight_kg` (it is the final weight of the last sending) |
| `stock_weight_kg` is `null` and the situation is Aguardando o estoque, No estoque, or Desfazendo no estoque | `net_weight_kg`: the ticket was sent before the rule, at the net weight ("sent before") |
| any other situation (Fora do estoque, Aguardando vínculo, Recusado, Lançamento desfeito) | `final_weight_kg`: what it will post when it goes to the stock |

**How the weights are written.** Gross, tare, and net are whole kilograms (integers). A discount's `weight_kg`, `discount_weight_kg`, `final_weight_kg`, and `stock_weight_kg` are **decimal strings with up to 3 places** (`"857.5"`, `"33442.5"`, `"857"`), because a discount is a percentage of the net weight: 2,5% of 34.300 kg is 857,5 kg, and the final weight 33.442,5 kg, exactly the sheet's. So:

- the page writes them from the string, never through a float: the point becomes a comma, the thousands get a point, and trailing zeros are not added ("33.442,5 kg", "857,5 kg", "857 kg", "728,875 kg"), as 7.2 writes `kg` (up to 3 decimals without trailing zeros);
- the sacas beside them are `kg ÷ 60` with 2 decimals, worked out in grams with integer math and rounded half up for display only ("33.442,5 kg" is "557,38 sc"); the weights table can therefore show a sacas line that is a cent of a saca apart from the sum of the lines above it, and the note under it says so ("Sacas arredondadas na tela.") when a weight has a fraction;
- comparing two weights (the stock weight and the net weight, the final weight and 0) is done on the grams, not on the formatted text;
- a weight is never rounded to a whole kilogram anywhere on the page, in a sentence, a dialog, or a toast ("O estoque registrou a entrada de 33.442,5 kg").

(Shared change: `Quantity` and `QuantityInput` with `base="kg"` take a decimal string of up to 3 places for these weights; gross, tare, and net keep whole kilograms.)

- **A ticket sent before shows "Lançado pelo peso líquido (regra anterior)."** (AC-14) in the status block of No estoque, beside "Peso lançado: {18.000 kg}", and as the note under the weights table. When the ticket has discounts (the final weight is below the net), the block adds one sentence: "Para o estoque usar o peso final ({17.460 kg}), desfaça o lançamento e relance o ticket." with the existing button "Desfazer lançamento". With no discounts the two weights are the same and the sentence is left out; the line "Lançado pelo peso líquido (regra anterior)." is still shown, so the page never contradicts the list.
- **A ticket sent after the rule** shows "Peso lançado: {17.460 kg} (peso final)".
- The ticket is never reposted by the page by itself: undoing and relaunching are the person's choice (a batch repost is out of scope of the feature).

## Content below the block

### O ticket

| Label | Content | API field |
|---|---|---|
| Balança | the scale's name | `scale_name` |
| Código do ticket | the code the producer gets | `scale_code` |
| ID na balança | the scale's own id for the ticket | `external_id` |
| Sentido | Entrada or Saída | `direction` |
| 1ª pesagem | `DateTime` | `first_weighing_at` |
| 2ª pesagem | `DateTime` | `second_weighing_at` |
| Placa do cavalo | the plate | `tractor_plate` |
| Placas da carreta | the plates, separated by commas, in the order they came | `trailer_plates` |
| Pesagem avulsa | "Sim" or "Não" | `third_party` |
| Nota | the received note tied to this ticket (#176, AC-6): the link "Nota {número} · {emitente} · {total}" to `/fiscal/notas/{id}`. Only on an entry ticket, from the scale or typed by hand, and for the owner or `invoice:read`; without it nothing is asked. With no note, the owner or `invoice:update` has the button "Ligar a uma nota" after the text | `GET /invoices?ticket_id={id}&per_page=1` |
| Nota, on an exit ticket | each note of its sale (AC-11), imported or issued here, one per line: the link "Nota {número} · {comprador} · {total}" to `/fiscal/notas/{id}`, with the badges of the note's page ("Cancelada", "Homologação"...) when it was issued here. An imported note comes without the buyer's name, so the sale's is used. When the sale was canceled or undone, a note that still counts (imported, being sent, or authorized) stays, ending in "· venda desfeita"; a canceled or refused one leaves. Grain that left two harvests has two sales, and the notes of both. For the owner, or `sale:read` and `invoice:read`; without both nothing is asked | `GET /sales?ticket_id={id}`, then `GET /invoices?operation=sale&operation_id={sale}` of each one |

The line "Nota" loads after the page: a skeleton in its place, then the note or "Nenhuma nota ligada a este ticket."; a failed read says "Não foi possível carregar a nota deste ticket.", with "Tentar de novo", and never that there is none. A ticket has one note at most, so an answer that counts more than one (`meta.total`) comes from a server older than the tie, which ignores `ticket_id` and lists every note: the line isn't shown. On an exit the line is there only when the sale has a note, with no skeleton before it; a failed read says "Não foi possível carregar a nota da venda deste ticket.", with "Tentar de novo".

An empty value is "—" with the hidden text "não informado". Plates are personal data: they are on this page and in the audit, never in a toast, an `aria-live` message, or this page's address (the tickets list keeps whatever the person typed in its search, as every list does, Q72). The API sends them already normalized: uppercase letters and digits, no hyphen or space.

### Pesos

A table of five rows, right-aligned, `tabular-nums`, `text-base`:

| Row | Quilos | Sacas |
|---|---|---|
| Peso bruto | `gross_weight_kg` | kg ÷ 60 |
| Tara | `tare_weight_kg` | kg ÷ 60 |
| Peso líquido (bold) | `net_weight_kg` | kg ÷ 60 |
| Descontos | the sum of the discounts, `discount_weight_kg` (a decimal string, "How the weights are written"), with "−" (U+2212); "0 kg" when none | kg ÷ 60 |
| Peso final (bold) | `final_weight_kg` (a decimal string: "33.442,5 kg") | kg ÷ 60 |

The "Sacas" column exists only when the ticket's product is linked to a grain product (`product.product_category` is `grain`, as the layout note says, Q69), and its header has the `abbr`/`title` "saca de 60 kg".

**The weight the stock uses is marked.** The row whose weight the stock uses or will use (the table of "The weight the stock uses") carries an `outline` `Badge` with the icon `Warehouse` and the words "Peso do estoque" beside its label: "Peso final" for every ticket sent after the rule and for one not sent yet, "Peso líquido" for a ticket sent before the rule and still in the stock. A ticket that never goes to the stock (a pesagem avulsa, no product, a final weight of 0) has no badge. Under the table, in `text-sm`: "O estoque usa o peso final: o líquido menos os descontos." and, on a ticket sent before the rule, a second line "Lançado pelo peso líquido (regra anterior)." The badge is a word with an icon, never color alone.

### Descontos

**A single discount** (2026-12-29, texts proposed). Above the section, a `warning` alert "Este ticket tem só um tipo de desconto. Confira se não faltou outro." with "Está certo" (`ticket:update`), which opens a dialog that asks for the reason. After it, the alert is neutral: "Desconto único conferido por {nome} em {data}. Motivo: {motivo}". While it waits, the badge "Um só desconto" (`warning`, `TriangleAlert`) sits beside the situation here and in the list, and the bell counts it, with the toast and the sound of the others (`app-shell.md` 3.3, row 6b). Only when the API sends `single_discount`. With no discount above 0 kg (2026-12-30, corn and soybean) the texts are "Este ticket não tem nenhum desconto. Confira se não faltou.", "Falta de desconto conferida por {nome}…", the dialog "O ticket {código} não tem desconto mesmo?" and the badge "Sem desconto".

**A very heavy gross weight** (#117, texts proposed). Above "Pesos", a `warning` alert "O peso bruto é de 60.000 kg ou mais. Confira com o papel da balança." (above 100.000 kg: "O peso bruto passa de 100.000 kg. ...") with "O peso está certo" (`ticket:update`). It opens a `ConfirmDialog` "O peso bruto de {62.000 kg} do ticket {código} está certo?": "O ticket e o estoque continuam como estão. Se o peso estiver errado, cancele e corrija o ticket." When the weight changed meanwhile, the dialog shows the error and the new weight. After it, the toast "Peso do ticket {código} conferido.", and the alert is neutral, with the focus: "Peso conferido por {nome} em {data}." While it waits, the badge "Peso para conferir" (`warning`) shows here and in the list. Correcting a scale ticket to 60.000 kg or more asks "Confirmar o peso bruto de {peso}?" as on a manual ticket; above 100.000 kg it is refused (`ticket-correction.md`).

Shown only when the ticket has discounts. One row per discount:

| Column | Content | API field |
|---|---|---|
| Desconto | the name as it came, or "Código 1" when the scale sent none (7.10) | `discounts[].name`, `discounts[].external_id` |
| Medido | the analysis result, up to 3 decimals, comma; "—" when none. The API sends it as a decimal string without trailing zeros (`"18"`, `"18.5"`), and the page only swaps the point for a comma, never through a float. The unit is not shown because the scale does not say it (Q27) | `measured_value` (string or `null`) |
| Percentual | `discount_percentage` the same way, with `%` ("3%", "3,125%"); "—" when none | `discount_percentage` (string or `null`) |
| Peso descontado | `Quantity` in kg with "−", from the decimal string with up to 3 places ("−857,5 kg") | `weight_kg` (a decimal string) |

The discounts change the final weight, and the final weight is what the stock receives, so they are corrected like the weights: only while the ticket is out of the stock. For a ticket in the stock (Aguardando o estoque, No estoque, Desfazendo no estoque) a line under the table says "Os descontos mudam o peso que o estoque recebe. Para corrigi-los, desfaça o lançamento antes." (plain text; the button is in the status block).

### Produto e participantes

A table with one row for the product and one for each participant the ticket has, in this order: Produto, Produtor, Cliente, Transportadora, Motorista, Cerealista (a role the ticket does not have is not listed, except "Produtor", which is always listed: if missing it says "Sem produtor").

| Column | Content | API field |
|---|---|---|
| Papel | the role in words | `partner_type` |
| Na balança | the name exactly as it came on this ticket, and "cód. {código}" in `text-muted-foreground`; when the scale sent no name, "Código {código}" alone (7.10) | `name`, `external_id` |
| No sistema | the product: the linked stock product's name (`product_name`) as a link to `/estoque/produtos/{product_id}` (with `product:read`), else plain text. A participant: the linked partner's name (`partner_name`) as a link to `/parceiros/{partner_id}` (with `partner:read`); "Estoque da companhia" for a producer with `own_stock`; otherwise the badge "Sem vínculo" (`warning` with `Link2Off` for the product and the producer, whose missing link keeps the ticket out of the stock; `outline` neutral for the other roles, which the stock does not need). A link whose name came `null` with the id set (the partner or product was removed) reads "Parceiro removido" or "Produto removido" in `text-muted-foreground`, with the button "Trocar vínculo" | `product_id`, `product_name`; `partner_id`, `partner_name`, `own_stock` |
| (Ações) | "Vincular" (`outline`, `sm`) on an unlinked row, "Trocar vínculo" (`ghost`, `sm`) on a linked one; both open the dialog of `link-alias-dialog.md` with the row's `alias_id`, and need the alias `:update` permission | `alias_id` |

The names on the ticket never change when a code is linked or re-linked (`weighing` Linking, rule 5); only a correction changes what a ticket says. The button of a row is named "Vincular: {papel}" or "Trocar vínculo: {papel}" ("Vincular: Motorista"), so the visible word starts the name.

### Correções

Shown only when the ticket has corrections (otherwise the section is absent). Oldest first, as the API sends them.

| Column | Content | API field |
|---|---|---|
| Quando | `DateTime` | `corrected_at` |
| Quem | the person's name; "Ex-membro" when `user_id` is set and `user_name` is `null` (a user who is no longer a member); "Balança" with the `Scale` icon when `user_id` is `null` (the scale's resend changed the ticket) | `user_id`, `user_name` |
| O que mudou | the fields in words, separated by commas (registry below) | `fields` |
| Motivo | the reason as typed; for the scale's resend, the API's fixed reason "Corrigido pela balança" | `reason` |

A correction by hand that the scale later overwrote stays in the list, in time order, followed by the scale's entry; nothing is merged or hidden. Under it: "Os valores de antes e depois ficam no registro de alterações." and the link "Ver o histórico deste ticket" (owner or `change_record:read`; to `/auditoria/alteracoes?entidade=ticket&registro={id}`).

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
| gerou. O valor da venda é estornado na conta a receber, que  |
| continua no histórico; a conta da retirada também continua,  |
| como Estornada. Se uma baixa da conta impedir, o sistema     |
| avisa e não desfaz o lançamento: estorne a baixa antes. Ao   |
| relançar o ticket, o financeiro cria a venda ou a retirada   |
| de novo. Uma venda nova começa sem o preço que você tinha    |
| digitado. Se a comissão do corretor já foi paga, o pagamento |
| continua registrado e o sistema não desconta sozinho: se a   |
| carga voltar ao contrato, a comissão pode ser lançada        |
| inteira. Acerte a diferença com o corretor.                  |
|                                                              |
| Se o grão já saiu do estoque, o estoque pode recusar.        |
|                                                              |
| Lançamentos ligados:                                         |
| (NF-e 1234) (Venda com contrato · R$ 1.000,00, baixado R$ 0) |
|                                                              |
| Motivo                                                       |
| [                                                          ] |
|                                                              |
|                [ Cancelar ] [ Eu concordo, desfazer ]        |
+--------------------------------------------------------------+
```

- The sentence is "a entrada" or "a saída" by the direction, and the weight in it is the one the ticket put in the stock ("The weight the stock uses": `stock_weight_kg`, or the net weight for a ticket sent before the rule). For a ticket sent before the rule that has discounts, the dialog adds a line after the first paragraph: "Ao relançar, o ticket entra pelo peso final ({17.460 kg}), não pelo líquido de antes." **The financial paragraph depends on the direction** (settled with the finance screens; `crates/finance/docs/stock-and-pricing.md`, steps 5 and 6, and AC-15 of the correction feature). For an **outbound** ticket it is the paragraph above: finance made a sale (from the company's stock) or a withdrawal (from a producer's balance) from that exit, and cancels it. For an **inbound** ticket finance does nothing with an entry, so the paragraph is replaced by "A entrada não gera cobrança, então o financeiro não muda." The wireframe shows an outbound ticket. "Desfeita" and the sale's wait for a price are the words of `screens/finance/sale.md` and `withdrawal.md`.
- **An entry whose grain was already used** (user, EST-12): for an inbound ticket the dialog also reads `GET /movements/{stock_movement_id}/reversal-preview`, and the reason and the confirm wait for it, with "Calculando o que vai acontecer…" (`role="status"`) in the place of the reason. When the answer says `used`, "Se o grão já saiu do estoque…", the linked records, the reason and the confirm give way to "Parte deste grão já foi usada." and the button "Ver o que acontece se desfizer", which opens `undo-used-entry.md`. Not used, or an answer that fails: the dialog below, unchanged. An outbound ticket asks for no preview.
- **What is linked** (user, 2026-12-29): read when the dialog opens (`GET /tickets/{id}/links`), as the chips of the review ("Lançamentos ligados:"); with nothing, "Nada está ligado a este ticket." (*proposed*). The received note tied to an entry ticket comes among them (an `nfe` without `detail`; one issued here always has it), and under the chips the dialog says "A nota continua ligada ao ticket." (*proposed*). While it loads, or when it fails ("Não foi possível ver o que está ligado a este ticket." and "Tentar de novo", *proposed*), the confirm is disabled.
- **A bill settled by the advance of its contract** (#152; `title_advance_cents`, which comes only when something was deducted): the chip separates it from the money, "R$ 1.500,00, abatido R$ 1.000,00, baixado R$ 500,00", without "baixado" when no money came. When deductions are all that settled the bills (each bill counts once), an info `Alert` under the chips says "R$ 1.500,00 voltam para o adiantamento do contrato." With money paid, or for who can't undo it, there is no such line. The same in every window that shows what is linked before undoing.
- **Who can't undo a ticket tied to a nota, a contract or a bill** (#173; user, 2026-12-29): the links come with `undo_refused`, the server's text or `null`; the screen never works out the rule. With the text, the dialog shows what is linked and the text in an `Alert` `warning`: no paragraphs, no "Motivo", no confirm, only "Fechar" (`refused` of `ConfirmDialog`), also for an entry whose grain was already used. A 403 on the confirm reads the links again, so the dialog turns into that when the bill arrived with it open: the focus goes to "Fechar" and a screen reader hears the text (`role="alert"`), in every one of these windows. While the server doesn't send the field, nothing changes. The same holds in "Não lançar" (`ticket-do-not-post.md`), in the reviews (`scale-review.md`) and in `undo-used-entry.md`.
- **Motivo** is required: "Escreva por que o lançamento está sendo desfeito." (*proposed*); a refusal of the API on `reason` shows under the field.
- The confirm is `destructive`: "Eu concordo, desfazer" (*proposed*) with anything linked, "Desfazer lançamento" with nothing; pending "Desfazendo…", both buttons disabled. The dialog does not close until the API answers.
- **Success** (the API answers with the ticket in `Desfazendo no estoque`): the dialog closes; toast "Desfazendo o lançamento no estoque."; the page waits as in 6.13. When the stock answers, the situation becomes Lançamento desfeito (the block says what to do) or goes back to No estoque with the refusal.
- **Error:** `ticket_not_posted` (422; the API's message, "Só um ticket lançado no estoque pode ter o lançamento desfeito.") as an `Alert` (destructive) inside the dialog with the button "Atualizar" (asks the ticket again), and the confirm is disabled; 409 `conflict` (the ticket changed at the same time) the same way, with the API's message; any other error as in section 9.
- **Call:** `POST /tickets/{id}/revert` (`weighing_ticket_revert`) with `{ reason }` → 200 with the ticket in `reversal_requested`.

### Relançar no estoque (`Dialog`, because it has a field)

```
+--------------------------------------------------------------+
| Relançar o ticket 48213 no estoque?                          |
| O ticket volta para o estoque com os dados de agora.         |
|                                                              |
| (i) O estoque recusou este ticket antes: o saldo do parceiro |
|     não podia ficar negativo (regra antiga).                 |
|                                                              |
| Vai para o estoque: saída de 18.000 kg (peso final).         |
|                                                              |
| Safra (opcional)                                             |
| [ Deixar o estoque escolher                              v ] |
| Sem escolher: na entrada, o estoque usa a safra do período   |
| do ticket; na saída, usa primeiro o grão sem safra e depois  |
| a safra mais antiga, dividindo a carga quando uma não basta. |
|                                                              |
|                  [ Cancelar ] [ Relançar no estoque ]        |
+--------------------------------------------------------------+
```

- **Who and when:** owner or `ticket:update`; the ticket is Recusado pelo estoque or Lançamento desfeito (`ticket_not_repostable` otherwise). While it may redo a ticket deleted at the scale and not reviewed, the API refuses with `old_ticket_in_review` and the dialog shows its message, which names the old ticket.
- **The info line** appears only for a refused ticket and says, in a short sentence in the past tense, what the stock said on that day ("o estoque da companhia não podia ficar negativo (regra antiga)."): it may not hold any more. For a ticket whose launch was undone it is absent.
- **The weight line** ("Vai para o estoque: {a entrada\|a saída} de {17.460 kg} (peso final).", plain text under the info line) is always shown: it is the ticket's `final_weight_kg`, which a relaunch posts as every new posting does, so the person sees the weight before confirming. A ticket whose old movement was at the net weight and has discounts gets the weight of today's rule here, which is why the line exists. When the load takes the company's own grain, the line goes on: "O estoque da companhia pode ficar negativo, e a carga vira venda." (EST-10; not "uma venda": a load split over harvests makes one sale for each).
- **Safra (opcional):** `HarvestSelect` (6.12) over the harvests of the ticket's product crop (`GET /harvests?crop=`), shown only when the ticket's linked product is grain (`product.product_category` is `grain`, Q69) and the member has `harvest:read`; the crop is `product.product_subcategory`. A harvest chosen by hand always wins. Left to the stock, an exit takes the grain sem safra first, then the oldest harvest, split over them when one is not enough (user, 2026-12-29; ADR 0055). Options, in this order: "Deixar o estoque escolher" (sends `harvest_id: null`; the default, unless the ticket already has a harvest chosen and that harvest still exists, which is then the default; a ticket whose `harvest_id` is set with a `harvest_name` of `null` has a harvest that was removed, so its default is "Deixar o estoque escolher"), then the harvests newest first, the first of them marked "Mais recente". For an exit, with `stock_balance:read` each option also shows the producer's balance in it ("Disponível: 12.500 kg"), so the person can pick the harvest that has enough; a harvest with less than the ticket's final weight is shown, not blocked (the stock decides). Without `harvest:read`, or for a product that is not grain, the field is absent and the dialog sends `{}`, which keeps the harvest the ticket has (`product:read` is not needed). The note under an option joins its marks with a dot ("Mais recente · Disponível: 12.500 kg"). The second line of an option also shows the safra's type when it has one ("01/01/2026 a 31/08/2026 · 2ª safra"), as `HarvestSelect` does (6.12).
- **When the ticket's date is contained by more than one safra of the crop** (milho verão and safrinha, safras of different types), an inbound ticket goes to the one that started last (a rule the user confirmed, Q139, 14.1), and a help text sits under the picker, naming the crop: "Esta data cai em mais de uma safra de milho. O sistema escolheu a que começou por último; troque se for outra." It is shown only when more than one safra of the crop contains the date.
- **Approval:** on a manual ticket, "Com outra safra, o ticket volta a esperar a aprovação de um responsável." shows under the field while the choice to be sent is not the one the ticket has. So it is there from the start when the chosen harvest was removed (none is sent). It needs an approval already given, or `MANUAL_APPROVAL_OFFERED` on for a ticket typed before the rule; a ticket that already waits doesn't show it, because its page says so.
- **Motivo da troca de safra** (#99, AC-6, Q-H5): on an exit, a required text field under "Safra" while the chosen harvest isn't the one the ticket has ("Escreva o motivo (pelo menos 3 letras).", up to 10.000 characters; announced as 6.3 says, "Campo do motivo mostrado"), sent as `reason`. An entry, the harvest the ticket already has and "Deixar o estoque escolher" don't ask it. It is offered with `HARVEST_REASON_OFFERED` (`lib/harvest-reason.ts`), on. On or off, when the API refuses with `invalid` on `reason`, the field shows for that harvest with the API's message and the focus.
- **Buttons:** "Cancelar" and "Relançar no estoque" (`default`); pending "Relançando…", both disabled.
- **Success** (the API answers with the new situation): the dialog closes and the toast depends on it: Aguardando o estoque: "Ticket enviado ao estoque." · Aguardando vínculo: "O ticket está aguardando vínculo." · Fora do estoque: "Este ticket não entra no estoque." The page then shows the new block and waits as in 6.13 when needed.
- **Errors:** an unknown harvest is a 404 `not_found` with no `field` (the same answer as a ticket that is gone). When the request carried a harvest id, the page shows it under "Safra": "Safra não encontrada.", with the line "Escolha outra safra.", fetches the harvests again, and reads the ticket again: if the ticket itself is gone, its page shows the not-found state (6.7). When the request carried `null` or `{}`, a 404 can only be the ticket, and the dialog closes into the not-found state. `ticket_not_repostable` (422; the API's message, "Só um ticket recusado pelo estoque ou com o lançamento desfeito pode ser relançado.") as an `Alert` inside the dialog with "Atualizar"; 409 `conflict` the same way; the rest as in section 9.
- **Call:** `POST /tickets/{id}/repost` (`weighing_ticket_repost`) with `{ harvest_id }`: a harvest id, or `null` to let the stock choose; a body without the field (`{}`) keeps the harvest the ticket has. The dialog always sends the field when it shows "Safra", so what is on screen is what is sent, and `reason` only while it asks for it. → 200 with the ticket in its new situation, its `stock_rejection` cleared.

### Remover (`ConfirmDialog`, `simple`)

- Title "Remover o ticket {código}?"; text "Ele sai da lista de tickets e nunca entra no estoque. A balança não consegue enviá-lo de novo. Esta ação não pode ser desfeita."; on one waiting beside a typed ticket, also "Remova só se for a mesma carga do ticket digitado: depois, as próximas viagens deste caminhão no mesmo dia entram no estoque sem esperar."; field "Motivo" (required: "Informe o motivo."); buttons "Cancelar" and "Remover".
- On the page of a ticket whose line "Nota" shows a note, also "A nota {número} de {emitente} continua ligada a este ticket. Para ligá-la a outro, troque o ticket na página da nota." (*proposed*): the tie stays, and the note's page shows the ticket marked "Removido", with "Trocar ticket" and "Desligar do ticket" in its menu. It comes from what the line already read; the list reads no note, so its dialog has the sentence only right after that ticket's page was open.
- Success: toast "Ticket removido." and the page goes to `/balanca/tickets`.
- Error: `ticket_in_stock` (422) as an `Alert` inside the dialog with the API's message, which already says what to do: "Desfaça o lançamento do ticket no estoque antes de removê-lo."; 409 `conflict` the same way, with the API's message.
- Call: `DELETE /tickets/{id}` with `{ reason }` (`weighing_ticket_remove`) → 200 with the ticket. The scale's `external_id` stays taken, which is why the confirmation says the scale cannot send it again. A ticket is never deleted for good; the removed ones are in the list's "Removidos" filter.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the ticket with its product (and the linked product's category, sub-item, and unit), participants, discounts, corrections (oldest first), and stock state | `GET /tickets/{id}` (`weighing_ticket_get`) |
| Corrigir | goes to the correction | none |
| Marcar / Desmarcar pesagem avulsa | opens `third-party-dialog.md` | `PATCH /tickets/{id}` (`weighing_ticket_update`) |
| Vincular, Trocar vínculo | opens `link-alias-dialog.md` | `PATCH /participant-aliases/{alias_id}` (`weighing_participant_alias_update`) or `PATCH /product-aliases/{alias_id}` (`weighing_product_alias_update`) |
| Desfazer lançamento | the confirmation above | `POST /tickets/{id}/revert` (`weighing_ticket_revert`) |
| Ver o que acontece se desfizer (an entry already used) | goes to `undo-used-entry.md` | none |
| Relançar no estoque | the dialog above | `POST /tickets/{id}/repost` (`weighing_ticket_repost`) |
| Remover | the confirmation above | `DELETE /tickets/{id}` (`weighing_ticket_remove`) |
| Registrar compra (menu "Mais ações", owner or `purchase:create`) | goes to `/comercial/compras/nova?ticket={id}`: the form opens filled by this ticket, and nothing is saved before its own button (`screens/finance/purchase-form.md`). With a tied note: "The purchase of a tied note" | none; `GET /invoices/{note}` when a note is tied |
| Registrar frete (menu "Mais ações", owner or `freight:create`) | goes to `/financeiro/fretes/novo?ticket={id}`: the form opens with this ticket chosen and, on saving, comes back to the ticket (`screens/finance/freight-form.md`) | none |
| Ver fretes do ticket (menu "Mais ações", owner or `freight:read`) | goes to `/financeiro/fretes?ticket={id}`: the list opens with the chip "Só deste ticket: {código}" and without a period (`screens/finance/freights.md`) | none |
| Ligar a uma nota (line "Nota" of an entry ticket without one, owner or `invoice:update`) | opens the window that lists the notes received (`screens/fiscal/invoice.md`). When the server accepts, the window closes itself, the line shows the note, and the focus goes to its link. Changing or untying the note is on the note's page | `PUT /invoices/{id}/ticket` |
| The harvest the stock picked | reads its name, or the ticket's movements that weren't undone | `GET /harvests/{id}` or `GET /movements?origin=ticket&origin_id={id}` |
| Ver o movimento; Ver todos os movimentos | navigate | none |
| Ver histórico; Ver correções | navigate (the second scrolls) | none |
| Atualizar (after the wait ran out) | asks the ticket again | `GET /tickets/{id}` |

## What the response carries

`GET /tickets/{id}` (and each item of the list) is the same `TicketData`, with the names the page needs as flat fields (Q24). A name is `null` when the partner, product, or harvest is no longer found, or the user is no longer a member.

| Part | Fields |
|---|---|
| Ticket | `id`, `scale_id`, `scale_name`, `scale_responsible_user_id`, `scale_responsible_name`, `external_id`, `scale_code`, `direction` (`inbound`, `outbound`), `tare_weight_kg`, `gross_weight_kg`, `net_weight_kg` (whole kilograms, computed by the API), `discount_weight_kg` and `final_weight_kg` (**decimal strings** of up to 3 places, without trailing zeros: `"857.5"`, `"33442.5"`; computed by the API), `first_weighing_at`, `second_weighing_at`, `tractor_plate` (or `null`), `trailer_plates` (the normalized plates, in order), `third_party`, `corrected`, `stock_status`, `stock_movement_id`, `stock_rejection`, `stock_weight_kg` (a decimal string of up to 3 places: the kilograms the last sending took to the stock, its final weight; `null` for a ticket sent before the final-weight rule and for one never sent), `harvest_id`, `harvest_name`, `alerted_at`, `created_at`, `deleted_at` |
| Product | `product` is `null` or `{ name, alias_id, external_id, product_id, product_name, product_category, product_subcategory, product_unit }`; `name` is `null` when the scale sent the code without a name; the last four are `null` when the code has no linked product or the product is gone (Q69) |
| Each participant | `participants[]` of `{ partner_type, name, alias_id, external_id, partner_id, partner_name, own_stock }` (at most one per role) |
| Each discount | `discounts[]` of `{ name, alias_id, external_id, measured_value, discount_percentage, weight_kg }`; the three decimals are strings without trailing zeros (`weight_kg` always present, with up to 3 places; the other two or `null`) |
| Each correction | `corrections[]` of `{ corrected_at, user_id, user_name, reason, fields }`, oldest first |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then the skeleton of the status block (a tall bar), of two `dl`s, and of the tables |
| Loaded | as in the layout |
| Waiting for the stock | the block with the transitional badge, the live refetch of 6.13, then the settled state; after 2 minutes: "O estoque ainda não respondeu. Isso pode levar alguns minutos." and "Atualizar" |
| Not found (removed or another company's) | `Not found` state (6.7): "Registro não encontrado", button "Voltar para tickets", link "Ver tickets removidos" (the list with "Só removidos", every period) |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| A name the member may not open (partner, product) | plain text instead of the link |
| Success | the toasts above and the new state of the page |

## Responsive

360 px as above. The status block's buttons are full width and 44 px high, stacked, the primary on top. Dialogs are full width at the bottom, with rounded top corners and stacked footers (6.4). The menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` "Ticket 48213" (`<title>` "Ticket 48213 · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`; the tables are real tables with hidden `caption`s ("Pesos do ticket", "Descontos do ticket", "Produto e participantes do ticket", "Correções do ticket") and `th scope`.
- The situation is a word with an icon in the block and in the header badge; the block's variant color is a second signal, never the only one. When the situation changes after a wait, a polite status says "Situação do ticket: No estoque." (6.13); a refusal appears as an `Alert` with `role="alert"` only when the person just caused it (the dialog's action), otherwise `role="status"`.
- Weights have their unit in the same text ("−540 kg"); the sign of a discount is written.
- Disabled menu items keep their reason as visible text. The dialogs return focus to the button that opened them, or to the status block's heading when that button is gone (for example "Desfazer lançamento" after it was used).
- The "Falta:" list is a real list; each button's name says which code ("Vincular produto MILHO EM GRAO", or "Vincular produto código 3" when the scale sent no name).

## Acceptance criteria covered

From `docs/product/features/ticket-correction.md`:

| AC | Where |
|---|---|
| AC-3 (`get` returns the corrections, the screen shows "Corrigido") | the badge, the line under the title, and "Correções" |
| AC-21 of `docs/product/features/stock-final-weight.md` (a scale resend adds "Corrigido pela balança", with the fields and no user; the ticket shows "Corrigido") | the badge "Corrigido" (the same as a manual one), the line under the title "Corrigido pela balança em…", and the row of "Correções" with "Balança" |
| AC-5 (a `Reverted` ticket can be reposted after a correction, with the new weight) | the block "Lançamento desfeito" with "Relançar no estoque" |
| AC-13 (a removed ticket is 404) | the not-found state |
| AC-14 (the audit holds the whole ticket before and after) | "Ver o histórico deste ticket" |
| AC-15 (finance follows revert and repost) | the financial paragraph of the undo confirmation, by direction (settled with the finance screens) |

From `docs/product/features/note-on-ticket.md`:

| AC | Where |
|---|---|
| AC-1 and AC-4, the ticket's half (who sees "Registrar compra", where, and when it is off) | the menu "Mais ações" |
| AC-6, the ticket's half (the note tied to an entry ticket, with the link to it, and the button that ties one) | the line "Nota" of "O ticket" |
| AC-7, the ticket's half (the purchase opened from the tied note, or "Ver a compra") | the menu "Mais ações", "The purchase of a tied note" |
| AC-11 (the notes of an exit ticket's sale) | the same line, on an exit |

From `docs/product/features/third-party-weighing.md`:

| AC | Where |
|---|---|
| AC-1, AC-6 (an avulsa ticket is `Skipped`, with no alert) | the block "Fora do estoque": "É uma pesagem avulsa…", and no 24-hour sentence |

From `docs/product/features/stock-final-weight.md`:

| AC | Where |
|---|---|
| AC-1 (the stock takes the final weight, exact to the gram: 33.442,5 kg; the ticket answers `discount_weight_kg`, `final_weight_kg`, and `stock_weight_kg` as decimal strings) | "The weight the stock uses", "How the weights are written", the pair "Peso lançado", and the badge "Peso do estoque" on the weights table |
| AC-2 (a discount kept exactly, up to 3 places) | the weights and the discounts are written with their decimals; the fields that take them are in `ticket-correction.md` |
| AC-4 (a ticket posted before keeps the net weight; reverted and reposted, it takes the final one) | "Lançado pelo peso líquido (regra anterior).", the hint with "Desfazer lançamento", the line in the undo dialog, and the weight line of the relaunch dialog |
| AC-6 (a posted ticket's discounts are corrected only after the launch is undone, with decimals) | `ticket-correction.md` |
| AC-7 (a ticket whose discounts equal its net weight is `Skipped`, "Fora do estoque") | the cause "O peso final é 0 kg…" of the block "Fora do estoque" |
| AC-8 (an exit takes its net weight: exits have no discounts) | the same weight rule, in both directions; the discounts table is absent on an exit without discounts |
| AC-10 (the freight per ton keeps the net weight) | no change here; `screens/finance/freight-form.md` keeps "Peso líquido do ticket" |
| AC-14 (the note "O estoque usa o peso final: o líquido menos os descontos."; weights with a fraction show it; "Lançado pelo peso líquido (regra anterior).") | the note under the weights table, "How the weights are written", and the block of No estoque; the tickets list marks "Final" (`tickets.md`) |

No feature spec for the rest (#6). Derived from `weighing`: a ticket's links are complete when the product alias has a product and the `Producer` alias has a partner or is the company's own stock; linking does not touch tickets, and `RequestTicketStockUseCase` moves the waiting ones within a minute; `revert` only for a `Posted` ticket and `repost` only for a `Rejected` or `Reverted` one; `remove` is blocked while the ticket is `Requested`, `Posted`, or `ReversalRequested`; the stock uses the final weight (the net weight minus the discounts) since "Stock by the final weight", and the net weight before it.

**Contrato de sócio (#75):** an outbound ticket **No estoque** whose withdrawal is linkable or linked (`partner_contract_linkable`, `partner_contract` from `GET /withdrawals?ticket_id=`) gets, inside the status block, the line about his withdrawal and "Ligar a contrato de sócio" (`screens/finance/partner-contract-link.md`). It sits under the negative-balance alert when there is one.

## Open points

- Still open, in `design-system.md` 14.2: the harvest default of the relaunch (Q29), the unit of the measured value (Q27), and the plate typed in a list's search (Q72). The sacas and the crop of the linked product (Q69) were answered: they come with the ticket (14.1).
- Nothing here is assumed any more: the routes, the bodies of `revert`, `repost`, and the alias update, and the codes are the module's own (Q24, Q33, and Q69 are in 14.1). The module is in `backend/openapi.json`.
- The paragraph about `finance` in the undo confirmation is settled with the finance screens (#9): see the confirmation above. The sale and withdrawal pages link to the ticket, and the ticket does not link back; the lists of sales and withdrawals take `ticket_id` now (Q36), so the link is possible and is proposed in Q95.
- The menu items "Registrar frete" and "Ver fretes do ticket" were added with the finance screens (`screens/finance/freights.md`, `freight-form.md`); a farm has no tickets and no such items.
- A ticket posted with a wrong producer or product is fixed by linking the right code, undoing the launch, and relaunching: the page offers each step where it applies, but there is no single button for the chain (the feature puts that out of scope).
- **The scale's 409 `ticket_in_stock` on a resend** ("Desfaça o lançamento do ticket no estoque antes de reenviá-lo.", AC-17) is the answer of the import API to the scale, not of a screen: no screen of the system shows import errors, so nothing is designed for it. The ticket page already offers "Desfazer lançamento" for a ticket in stock; no new button.

## Printing (B10b)

"Imprimir" in the header (and the browser's print) prints one A4 sheet instead of the screen: company, "Ticket {code}", direction, both weighing times, plates, Produtor, Cliente, Motorista, Transportadora (only when the ticket has one: the registered name, else the name the scale sent, else its code), Produto, gross, tare, net, each discount, final weight in kg and, for grain, in sacas. A manual, corrected or removed-at-the-scale ticket says so in a boxed line at the top; a ticket deleted at the scale and kept says "Ticket excluído na balança, mantido no sistema"; a returned one says nothing. Discounts carry the minus sign and have their total; the driver of a scale ticket is the name the scale sent; the "regra anterior" notice is printed when the page shows it. The sheet's `@page` (A4, 12 mm) is on the page only while this ticket prints, so what is printed next keeps its own margins (`system/patterns-print.md`).
