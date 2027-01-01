# Balança: para revisar

**Route:** `/balanca/revisao` (the tab and filters in the address: `?aba=exclusoes|alteracoes|mes-fechado`, `balanca={id}`, `mostrar=revisar|sem-motivo`, `busca`, `pagina`) · **Layout:** App · **Users:** the office clerk (decides each ticket), the owner or manager (follows what the scale deleted or changed and decides what the system did not), the scale operator (reads; phone) · **Permission to open:** owner or `ticket:read`; the decisions and the reason need `ticket:update` · **Company kind:** grain merchant only (a farm gets the "not available" state, 6.7) · **Sidebar:** Balança > "Para revisar" (`navigation.md`)

Rules: `docs/product/features/scale-app.md` (AC-58 to AC-90, decisions of 2026-12-03), `docs/product/features/ticket-correction.md` (AC-16 to AC-30), `docs/adr/0008-ticket-removed-at-scale.md` (Delta 1 §2 to §4, §8; Revisions 1 to 3; §R10). Module: `backend/crates/weighing/docs/` (stock, tickets, corrections). Patterns: `design-system.md` 3.3 (the bell that leads here), 6.1, 6.5, 6.6, 6.7, 6.9, 6.22 (the phone rules this screen follows where they fit), 6.26, 6.27, 7.2, 7.4, 8, 9. Related specs: `scale-removal-reason.md` (the reason, used here), `scale-review-banner.md` (the warning that leads here), `ticket-scale-status.md` (the same status on the ticket).

## No automatic reversal (user, 2026-12-29)

Wins over anything below that says the system reverses, reposts or pairs alone: nothing is done without a person.

- **Links:** every deletion and change shows what the ticket is linked to (NF-e, "Venda …", "Retirada", "Compra", "Frete", contracts, closings, titles). Under the reason "Tem lançamentos ligados:" when there is one, else under "Lançamentos ligados:". "Retirada com título da taxa" only when there is a title.
- **Already reversed** (`reversed_at` set, ticket still out of the stock): "Este ticket já está fora do estoque. Para mantê-lo no estoque, é preciso lançar de novo." The change dialogs say it too, and "Aceitar" says the ticket is posted again.
- **Came back:** a deletion still in review whose last `returned` or `detected` event is `returned` says "Depois de excluído, o ticket voltou à balança."
- **One pair of buttons (user, 2026-12-29):** both tabs have "Aceitar" (before: "Estornar do estoque", "Confirmar exclusão", "Aplicar alteração") and "Manter como está" (before: "Manter no sistema", "Manter versão do sistema"), both `outline`; a deletion already `excluded` keeps "Manter no sistema". A change asks for "Motivo" (required, "Informe o motivo.") in its three dialogs, sent as `{ reason }`.
- **Links not read** (`links_checked_at` null, in review): "Os lançamentos ligados a este ticket ainda não foram conferidos.", on the item and in the dialogs.
- **Still processing:** a change `open` for more than 10 minutes is listed and counted in "Alterações" with the badge "Alteração em processamento" (`info`), "O sistema ainda está processando esta alteração. Você poderá decidir quando ele terminar." and why, when known (stock not answered, deletion pending or done). No decision and no "Corrigir ticket".
- **Remade ticket (BAL-41):** the system neither pairs nor suggests. A person informs the reason "Peso errado (refeito em outro ticket)" and looks the new ticket up by its code; saving pairs them. A suggestion from before keeps "Confirmar", which opens that same dialog with the ticket chosen, and "Não é este".

## Purpose

One queue for everything the scale did that the system did not settle by itself, with the reason it waits and the decision at hand. Two kinds of item, two tabs:

- **Exclusões:** a ticket the operator deleted at the scale and that the system could not reverse alone (something is linked, the grain was consumed, the scale's automatic reversal is off or at its daily cap, or the notice is an old one). The person decides: reverse it from the stock, keep it in the system, or correct it.
- **Alterações:** a ticket already in the stock that the scale changed in a way the system will not redo alone (producer, product, customer, direction, a weight or discount with something linked). The person applies the scale's version or keeps the system's.

A third view, inside Exclusões, lists **every deleted-at-the-scale ticket without a reason** (including those the system already reversed alone and the old ones: the deleted tickets the system holds, Q-R2 (a); in production today that is one ticket), so the team fills the reasons in.

The screen never decides by itself and never shows a button that cannot work: a decision is one click, one reason, one confirmation.

```mermaid
flowchart LR
    A[Item na fila] --> B{Aba}
    B -->|Exclusões| C{Decisão}
    C -->|Aceitar| D[Dialog com motivo] --> E[Estoque estorna; sai da fila]
    C -->|Manter como está| F[Dialog com motivo] --> G[Fica no sistema; sai da fila]
    C -->|Corrigir ticket| H[Página de correção]
    B -->|Alterações| I{Decisão}
    I -->|Aceitar| J[Confirmação com motivo] --> K[Sistema estorna, aplica e relança]
    I -->|Manter como está| L[Confirmação com motivo] --> M[Versão da balança descartada]
    E -. o estoque recusa .-> A
```

## Layout

Desktop (the item is a bordered block, not a table row: each one carries a reason to read and a decision to make, and a table with 8 columns would hide them; the list stays dense: 3 lines of facts, one of reasons, one of actions):

```
+------------------------------------------------------------------------------------------+
| Balança: para revisar                                                                    |
| Tickets que a balança excluiu ou alterou e que esperam a sua decisão.                    |
|                                                                                          |
| [ Exclusões (3) ] [ Alterações (1) ]                                                     |
| [ (lupa) Buscar por código, produtor ou produto ] [ Balança: Todas v ]                   |
| Mostrar: [ Para revisar (3) ] [ Sem motivo (2) ]                                         |
|                                                                                          |
| +--------------------------------------------------------------------------------------+ |
| | 48213 [Entrada]  Balança da matriz                 [(!) Excluído na balança · para revisar] |
| | Soja · Fulano Exemplo · Safra Soja 2025/26                                           | |
| | Pesagem 14/10/2026 09:12          Peso final 17.460 kg (291,00 sc)                   | |
| | Excluído na balança em 03/12/2026 10:47 por Operador Teste · detectado em 03/12/2026 10:50    | |
| |                                                                                      | |
| | Por que está aqui                                                                    | |
| | Tem lançamentos ligados:  [NF-e 1234]  [Venda com contrato]  [Frete]                  | |
| | Motivo da exclusão: [Motivo pendente]  Informar motivo                               | |
| | Possível substituto: ticket 48214 (+120 kg). [Confirmar] [Não é este]                | |
| |                                               [ Aceitar ] [ Manter como está ] [ ... ] | |
| +--------------------------------------------------------------------------------------+ |
| | (next item)                                                                          | |
| +--------------------------------------------------------------------------------------+ |
| 1-20 de 3                                                                                |
+------------------------------------------------------------------------------------------+
```

The "Alterações" tab, same frame, item:

```
| +--------------------------------------------------------------------------------------+ |
| | 48210 [Saída]  Balança da matriz                       [(!) Alteração para revisar]  | |
| | Milho · Beltrano Exemplo · Safra Milho 2025/26 · No estoque                                     | |
| | Alterado na balança em 03/12/2026 14:20 · detectado em 03/12/2026 14:25              | |
| |                                                                                      | |
| | O que mudou                                                                          | |
| |   Produtor            Beltrano Exemplo  ->  Ciclano Exemplo                               | |
| |   Peso bruto          34.300 kg   ->  34.180 kg                                      | |
| | Por que está aqui                                                                    | |
| | Troca de produtor.  Tem lançamentos ligados:  [Venda com título]                      | |
| |                                           [ Aceitar ] [ Manter como está ] [ ... ]     | |
| +--------------------------------------------------------------------------------------+ |
```

Phone (360 px): one column, the same items, the facts stacked; the two decision buttons full width at 44 px, stacked (the one that changes the stock on top, `outline`; the other under it); "Mais ações" (`outline`, 44 px, icon `MoreHorizontal` and the word) under them. The tabs share the width (two items at 44 px), counts inside the label. The filters: the search inline, "Balança" and "Mostrar" in the "Filtros" sheet of 6.26 when the company has two scales or more; with one scale there is no "Balança" filter, and "Mostrar" is a `ToggleGroup` below the search (two 44 px buttons). The items read top to bottom as the desktop block, with "Por que está aqui" always before the buttons.

### The "Mês fechado" tab (user, 2026-12-26)

"Mês fechado ({n})" lists, oldest weighing first, the tickets the stock refused because their month is closed (`scale_review=month_closed`, count `months_closed`). They ask for no decision: "Este ticket é de {mm/aaaa}, que está fechado. Nada foi lançado no estoque nem na venda. Quando o mês for reaberto, ele entra sozinho.", then "Reabra o mês para lançar." for an owner and "Só um dono pode reabrir o mês." for anyone else. A ticket that may be the redo of one deleted at the scale and not reviewed (`old_ticket_in_review`) says instead "Este ticket pode ser o refeito do ticket {código}, excluído na balança. Enquanto ninguém decidir o {código} em “Exclusões”, este não entra no estoque.", with "O mês {mm/aaaa} também está fechado." while it is, and the link "Abrir Exclusões". The same notice shows on the ticket's page. Once the month no longer holds it and until the ticket enters: "Este ticket entra no estoque em instantes. Se ele pode ser o refeito de um ticket excluído na balança, entra depois que o antigo for revisado."

In "Alterações", a correction held by a closed month reads "A balança corrigiu o peso deste ticket de {antes} para {depois}, mas o mês {mm/aaaa} está fechado. Nada mudou no estoque nem na venda." (net weights; "A balança corrigiu este ticket, mas…" when the weight is the same), with "Reabra o mês para aplicar a correção." or "Um dono precisa reabrir o mês para aplicar a correção."; "Aceitar" is not offered while the month is closed. After it: "Já dá para aplicar a correção."

The undo dialogs warn first: "O mês {mm/aaaa} está fechado. O estorno leva a data do lançamento, então um dono precisa reabrir o mês antes." (*proposed*; user, 2026-12-29: an undo takes the original day). The stock refuses it while the month is closed, and the ticket stays in the stock with "O mês {mm/aaaa} está fechado. Um dono precisa reabrir o mês. Depois, tente de novo."

## Components

`PageHeader`, `Tabs` (the two panels share the page; one URL parameter, `aba`; arrow keys move between tabs), `FilterBar` (`SearchInput`, `Select` "Balança"; 6.26), `ToggleGroup` (type single, "Mostrar"), `ReviewItem` (local to `features/weighing`: the bordered block, a `section` with the ticket code as its heading), `StatusBadge`, `Badge` (link chips, outline), `LabeledValue`, `Quantity`, `DateTime`, `Button`, `DropdownMenu`, `Dialog` (the decisions of a deletion, with its reason), `ConfirmDialog` (the decisions of a change, with "Motivo"), `ScaleRemovalReasonFields` and the `ScaleRemovalReasonDialog` of `scale-removal-reason.md`, `Alert`, `Empty`, `Skeleton`, `Pagination`, `RequirePermission`.

## The item

### Header (both tabs)

| Part | Content | API field |
|---|---|---|
| Code | `scale_code` as a link to `/balanca/tickets/{id}` (44 px target on phones), the direction badge (6.9), the scale's name in `text-muted-foreground` only when the company has two scales or more | `scale_code`, `direction`, `scale_name` |
| Badge (right; under the code on phones) | by tab and state, 6.9: Exclusões "Excluído na balança · para revisar" (`warning`, `TriangleAlert`); Alterações "Alteração para revisar" (`warning`, `FileDiff`); in the "Sem motivo" view the state of the ticket instead ("Excluído na balança", "Excluído na balança · estoque estornado", "Mantido no sistema", ...) | `scale_removal.status`, `scale_removal.outcome` |
| Context line | product, producer (and customer on an exit, "Cliente: {nome}"), the safra, as the ticket says; "Código 3" in `text-muted-foreground` when the scale sent no name (7.10) | `product`, `participants[]`, `harvest_name` |
| Facts line | "Pesagem {data hora}" (2nd weighing) and "Peso final {kg} ({sc} sc)" (sacas only for a grain product, 7.2, `tabular-nums`, the final weight written from its decimal string as `ticket.md` says) | `second_weighing_at`, `final_weight_kg`, `product.product_category` |
| Detection line (Exclusões) | "Excluído na balança em {data hora}" + " por {usuário da balança}" when the scale knows who (AC-88) + " · detectado em {data hora}"; when the scale had no time for it: "Detectado em {data hora}" alone. The origin ("Aplicativo da balança" or "Conferência com a balança") goes in the `title` and in the hidden text of the line | `scale_removal.removed_at_scale_at`, `.removed_by_scale_user`, `.detected_at`, `.origin` |
| Detection line (Alterações) | "Alterado na balança em {data hora} · detectado em {data hora}" | `scale_change.changed_at_scale_at`, `.detected_at` |

### "Por que está aqui"

The reasons the system stopped (`reasons[]`) as one sentence per reason, in `text-sm`, each with the icon `Info`; then the linked items as outline `Badge` chips, each a link to its record when the member may open it and plain text when not. The chip names the kind and the number; no name of a person ever.

| Reason (API code, ADR 0008 §R17) | Sentence | Chip or note |
|---|---|---|
| `linked` | "Tem lançamentos ligados:" | the chips below |
| `backlog` | "Exclusão antiga: espera a decisão de uma pessoa." | none |
| `auto_off` | "O sistema não estorna sozinho: uma pessoa precisa decidir." (user, 2026-12-29; the link "Ligar em Balanças" is gone with the switch) | none |
| `daily_cap` | "Limite diário de estornos automáticos atingido." (old tickets only) | none |
| `month_closed` | Exclusões: "O mês deste ticket estava fechado, então o sistema não desfez nada sozinho." Alterações: the notice of "Mês fechado", below | none |
| `insufficient_stock` | "Grão já consumido: vendido, comprado ou retirado." | in Exclusões, for who decides: "Use “Manter como está” e depois “Desfazer lançamento” neste ticket: o sistema mostra o que vai acontecer antes de desfazer." (`undo-used-entry.md`) |
| `stock_rejected` | with `sale_invoiced`: "A venda deste ticket tem nota fiscal autorizada ou em processamento. Cancele a nota antes de desfazer o lançamento." (FIS-P6); with `title_has_settlements`: "A conta da venda ou da retirada tem baixa. Estorne a baixa antes de estornar o ticket."; with any other: "O estoque recusou o estorno: {código}." | none |
| `linked_after_reversal` | "Lançamento ligado depois do estorno. O estoque já foi estornado." | the chips |
| `producer_change` | "Troca de produtor." | none |
| `product_change` | "Troca de produto." | none |
| `customer_change` | "Troca de cliente." | none |
| `direction_change` | "Troca de sentido (entrada ou saída)." | none |
| `third_party_change` | "O tipo da pesagem mudou (avulsa ↔ com produtor)." | none |
| `harvest_change` | "Troca de safra." | none |
| `date_other_harvest` | "A nova data cai em outra safra." | none |
| `harvest_unknown` | "A safra do lançamento não está registrada." | none |
| `fee_charged` (not in §R17 yet; added when the fee table #98 is built, ticket-correction AC-30; shown as it comes until then) | "Taxa de secagem e limpeza já cobrada." | chip "Título da taxa" when it has a record |
| any other code | "Motivo: {código}" in `text-muted-foreground` | none |

The codes above are the API's `scale_removal.reasons[]` and `scale_change.reasons[]` (ADR 0008 §R17); for `stock_rejected` the inventory's code comes in `stock_rejection`. The sentences are the design's. An unknown code is shown as it came, so a code added later never breaks the screen.

**Linked items** (chips; AC-65; `links[]` of `{ kind, reference, record_id, detail }`, ADR 0008 §R14; the chip opens `record_id` when the member has the record's own `:read`; the item list is a snapshot taken when the episode went to review, the ticket's page reads it live):

| Chip (`kind`) | Text | Opens |
|---|---|---|
| `nfe` | "NF-e {detail.number}" | `/fiscal/notas/{record_id}` |
| `sale` | "Venda com contrato" when `detail.contract_id`, "Venda com fixação" when `detail.fixation_ids` is not empty, "Venda com título" when `detail.title_id` (one chip per fact found) | `/comercial/vendas/{record_id}` |
| `withdrawal` | "Retirada com título da taxa" | `/comercial/retiradas/{record_id}` |
| `freight` | "Frete" | `/financeiro/fretes/{record_id}` |
| `service_contract` | "Contrato de serviço {reference}" | `/comercial/contratos/servico/{record_id}` |
| `harvest_closing` | "Fechamento da safra {reference}" | `/comercial/fechamentos-de-safra/{record_id}` |
| `title` | "Título {reference}" (no record to open) | plain text |
| `closed_harvest` | "Safra {reference} fechada" | plain text |
| (`insufficient_stock` reason) | "Grão já consumido" | plain text |

A chip that opens a record opens it in the same tab; the browser's Back brings the person back to the queue with its tab and filters (they are in the address).

### The reason of the deletion (Exclusões only)

One line: "Motivo da exclusão: {motivo}" with "por {nome}, {data}" in `text-muted-foreground` and a `ghost` `sm` button "Alterar"; or the badge "Motivo pendente" (`warning`, `CircleHelp`) and the `outline` `sm` button "Informar motivo". Both open `scale-removal-reason.md`. A reason the system set shows "Refeito no ticket {código}" and "pelo sistema". Without `ticket:update` the buttons are absent and the line only reads.

### The redo (Exclusões only; AC-78, AC-79, ADR §R4)

| Pair | Shown as | Actions |
|---|---|---|
| none | nothing | none |

The pairs come from `scale_redos[]` (0 to 2 elements; the item uses the one with `role: "old"`; `status`, `other_ticket_id`, `other_scale_code`, `difference_kg`, `paired_at`, `confirmed_by`), ADR 0008 §R15. A `rejected` pair is not shown.

| Pair | Shown as | Actions |
|---|---|---|
| confirmed (by a person, or by the system while it paired) | "Substituído pelo ticket {código} em {data hora}. Diferença no peso final: {diferença}." with the code as a link ("Refeito no ticket {código}" is only the label of the reason, `scale-removal-reason.md`); below, in `text-muted-foreground`, "Os vínculos do ticket {antigo} não passam sozinhos para o novo ticket. Refaça-os no registro de cada um." when the old ticket has linked items | none |
| suggested (only from before 2026-12-29) | "Possível substituto: ticket {código} ({diferença})." | "Confirmar" (`outline`, `sm`; opens the reason dialog with the pair chosen: choosing the reason and confirming is one step, ADR §R6) and "Não é este" (`ghost`, `sm`; rejects the pair with `POST /scale-redos/{redo_id}/reject`, no dialog, toast "Pronto. O ticket {código} não será ligado a este.") |

The difference is "{+120 kg}" or "{−340 kg}": the new ticket's final weight minus the old one's, with the sign (U+2212 for minus), in kg, and "sem diferença de peso" when equal; when the safra differs, "e safra diferente". It is computed from the two decimal strings in grams.

### What changed (Alterações only)

A list of lines, one per changed field: field name, before, after, as in 6.27 (the arrow, "antes" and "depois", the stacked phone form). The values come from `scale_change.changes[]` (`{ field, before, after }`). The field words are the registry of `ticket.md` ("Peso bruto", "Tara", "Produtor", "Produto", "Cliente", "Descontos", "Sentido", "2ª pesagem"); a discount line is "Umidade: 18% (1.020,5 kg) → 16,5% (935,2 kg)". A producer or a product is shown by name. A field the system already applied (driver, carrier, plates) is not in the list: the ticket's history has it.

### Actions

| Where | Button | Visible when |
|---|---|---|
| Exclusões | "Aceitar" (`outline`) | `ticket:update`; the item is `in_review` (no decision while `open` or `reverting`: the system is still working) |
| Exclusões | "Manter como está" (`outline`; "Manter no sistema" when `excluded`) | `ticket:update`; the item is `in_review` or `excluded` (so also in the "Sem motivo" view) |
| Exclusões, menu "Mais ações" | "Corrigir ticket" (decided F1 (b): one flow, the ticket is kept and then corrected; see "Corrigir ticket" below), "Informar motivo" or "Alterar motivo", "Ver ticket" | "Corrigir ticket" with `ticket:update` and the item `in_review` or `excluded`; the others always (the reason with `ticket:update`) |
| Alterações | "Aceitar" (`outline`) | `ticket:update`; not while the month is closed |
| Alterações | "Manter como está" (`outline`) | `ticket:update` |
| Alterações, menu | "Corrigir ticket" (decided F1 (b): the ticket is kept, then corrected), "Ver ticket" | "Corrigir ticket" with `ticket:update`; "Ver ticket" always |

No button is `default`: the page has no primary action, because the right decision is the person's, and a green button would suggest one. The pair "Aceitar" and "Manter como está" is never visually ranked. Without `ticket:update` the buttons are absent, and a line under the title says "Você pode ver estes tickets, mas não pode decidir. Peça a quem corrige tickets." (`Alert` `info`).

## Dialogs

All dialogs stay open on an error (6.5), pending shows `Spinner` and the verb in the gerund, both buttons disabled; closing with Esc while pending is blocked. On phones the footer stacks and the confirm is on top (6.4).

### Aceitar a exclusão (`Dialog`, because it has a field)

```
+----------------------------------------------------------------+
| Aceitar a exclusão e desfazer o lançamento do ticket 48213?    |
| Excluído na balança em 03/12/2026 10:47.                       |
|                                                                |
| O estoque estorna a entrada de 17.460 kg de Soja de Fulano     |
| Exemplo e o movimento continua no histórico.                   |
| O financeiro cancela a venda ou a retirada que este ticket     |
| gerou. Se uma baixa da conta impedir, o sistema avisa e não    |
| desfaz o lançamento: estorne a baixa antes.                    |
|                                                                |
| (!) A NF-e 1234 continua emitida. Cancele ou emita a nota de   |
|     devolução no módulo fiscal.   Abrir a NF-e                 |
|                                                                |
| Motivo da exclusão                                             |
| [ Escolha o motivo                                         v ] |
|                                                                |
|                                  [ Cancelar ] [ Aceitar ]      |
+----------------------------------------------------------------+
```

- The title is "Aceitar a exclusão e desfazer o lançamento do ticket {código}?", in the words of the ticket's own "Desfazer lançamento" ("Confirmar a exclusão do ticket {código}?" when the ticket is not in the stock: anything but `posted`, `requested`, `reversal_requested`, or a stock already reversed).
- Body: the first sentence by direction ("a entrada" or "a saída", the weight the stock holds, as `ticket.md` writes it); then the financial paragraph, taken from the confirmation of "Desfazer lançamento" in `ticket.md`: for an exit "O financeiro cancela a venda ou a retirada que este ticket gerou. Se uma baixa da conta impedir, o sistema avisa e não desfaz o lançamento: estorne a baixa antes." (AC-66); for an entry, which finance does not charge, the sentence says only what the reversal does ("O estoque estorna a entrada; o financeiro não cria nem cancela cobrança por ela.") and, **when linked items exist**, names what stays: "{O frete e o contrato de serviço} continuam; ajuste-os no registro de cada um." (the names come from the chips: freight, service contract, harvest closing, closed safra, fee title). Accepting from the review runs without the link check, so an entry may keep these; the dialog never implies that nothing is linked. For a ticket not in the stock the body is "Este ticket não está no estoque, então nada será estornado. Ele fica marcado como excluído na balança."
- **NF-e warning** (when a link of kind `nfe` exists): an `Alert` `warning` inside the dialog, "A NF-e {número} continua emitida. Cancele ou emita a nota de devolução no módulo fiscal." and the link "Abrir a NF-e" (to `/fiscal/notas/{id}`, with `invoice:read`). The reversal never touches the note; the alert says what to do next, in the business's words. Only a note issued here: a received one comes without `detail`.
- **The received note tied to an entry** (#176) isn't among the links kept with the review, so the dialog reads `GET /tickets/{id}/links` when it opens and says "A nota {número} continua ligada ao ticket." (*proposed*), or "A nota continua ligada ao ticket." for who can't see notes (the API leaves the number out). Accepting never unties it. While it loads, or when it fails, the dialog is the same without the sentence.
- **Who can't undo a ticket tied to a nota, a contract or a bill** (#173): the same read brings `undo_refused`, as in `ticket.md`. With the text, the dialog shows what is linked now, the text in an `Alert` `warning` and "Você ainda pode usar “Manter como está”.": no reason, no confirm, only "Fechar". While it loads, or when it fails, the dialog is the normal one, and the server refuses. A 403 on the confirm reads the links again: with the text, the dialog turns into that; without it, the toast and the dialog closed, as before. "Manter como está" and "Corrigir ticket" are never refused by this.
- **The reason:** `ScaleRemovalReasonFields` (`scale-removal-reason.md`). With a reason already set, the dialog shows "Motivo da exclusão: {motivo}" and the `ghost` button "Alterar", which opens the fields. Without one the fields are open and have focus.
- **Confirm** ("Aceitar", `destructive`: it undoes a posting; pending "Desfazendo…"). Without a valid reason the dialog does not send: the field shows "Informe o motivo da exclusão para continuar." and takes focus.
- **Call:** `POST /tickets/{id}/scale-removal/revert` with `{ reason, note?, redo_ticket_id? }` (ADR 0008 §R11; the reason fields are optional in the body, but the API refuses without one already set or sent). → 200 with the ticket: a `posted` ticket becomes `reverting`; a ticket not in the stock or already reversed becomes `excluded` at once, with `outcome` `not_in_stock` or `already_reversed`.
- **Success:** the dialog closes; toast "Estorno pedido. O estoque está estornando o ticket {código}." (when the ticket was not in the stock: "Ticket {código} marcado como excluído na balança."). The item leaves the queue. If the stock refuses later (the grain was consumed), the item returns to the queue with the reason "Grão já consumido: vendido, comprado ou retirado." and the warning count rises.
- **Errors:** 422 `scale_removal_reason_required` (the screen shows the one text "Informe o motivo da exclusão para continuar.", whatever the API's message) under "Motivo da exclusão"; 422 `scale_removal_not_in_review` ("Este ticket não está em revisão de exclusão.") and 409 `conflict` (someone decided at the same time): `Alert` `destructive` inside the dialog with the API's message and the button "Atualizar", which closes the dialog and reads the queue again; 409 `scale_redo_in_use` and 422 `scale_redo_ticket_excluded`: under "Novo ticket" (`scale-removal-reason.md`). Any other error is a toast over the open dialog.

### Manter como está, a deletion (`Dialog`)

Title "Manter o ticket 48213 no sistema?". Body: "O ticket continua como está e sai desta lista." and, when the stock was already reversed, "O lançamento no estoque já foi desfeito: o ticket fica como “Lançamento desfeito” e alguém precisa relançá-lo no estoque." (the person reposts; `ticket.md`'s "Relançar no estoque"). Then the reason (same rule as above). Confirm "Manter como está" ("Manter no sistema" when `excluded`; `default`; pending "Mantendo…"). Call: `POST /tickets/{id}/scale-removal/keep` with `{ reason, note?, redo_ticket_id? }` (ADR 0008 §R11: allowed from `in_review` and `excluded`, with the same optional reason body as `revert`; an `excluded` ticket goes back to `reverted` and the person reposts it). Success: toast "Ticket {código} mantido no sistema." Errors as above.

### Aceitar a alteração (`ConfirmDialog`, with "Motivo")

Title "Aceitar a alteração da balança no ticket 48210?". Body, in this order:

1. "O estoque do ticket será estornado e a versão da balança será aplicada: {Produtor: Beltrano Exemplo → Ciclano Exemplo; Peso bruto: 34.300 kg → 34.180 kg}." (the same lines as the item, in a compact list).
2. "O sistema aplica a versão da balança e relança o ticket no estoque." (ADR 0008 §R11: the server reposts; nobody has to wait for the balança.)
3. The financial paragraph of the undo confirmation (`ticket.md`) for an exit; for an entry, as in "Aceitar a exclusão" above (what stays linked is named, never "nada muda").
4. The NF-e warning `Alert` when a `nfe` link exists, as above.
5. The received note that stays tied, read when the dialog opens, as above. On a ticket in the stock, a second sentence follows: "Se ela já tiver uma compra de insumos, o ticket sai do estoque e não volta: a compra é que dá entrada na mercadoria." It is conditional because the read says that there is a note, not whether it has a purchase. When the read fails, on an entry in the stock: "Se este ticket tiver uma nota com compra de insumos, ele sai do estoque e não volta: a compra é que dá entrada na mercadoria." While it loads, nothing. The same read says who can't undo a linked ticket: the dialog is then the refused one above.

Confirm "Aceitar" (`destructive`; pending "Aceitando…"). Call: `POST /tickets/{id}/scale-change/apply` with `{ reason }` (ADR 0008 §R11: the server applies the stored `changes[]`, reverts if the ticket is `posted`, applies the after-values as "Corrigido pela balança" and reposts with the pinned safra; it does not depend on the app's retry). The success toast is "Alteração aceita no ticket {código}. O estoque está sendo refeito." The item leaves the queue. Errors: 422 `scale_change_not_in_review` ("Este ticket não tem alteração da balança para revisar."), 409 `conflict`: `Alert` with "Atualizar". 422 `ticket_note_has_purchase` (a ticket out of the stock whose note has a purchase of supplies): the API's message in the dialog, without "Atualizar".

### Manter como está, a change (`ConfirmDialog`, with "Motivo")

Title "Manter o ticket 48210 como está?". Body: "O ticket continua como está. A versão da balança deixa de ser enviada. Se a balança mudar o ticket de novo, ele volta para esta lista." Confirm "Manter como está" (`default`; pending "Mantendo…"). Call: `POST /tickets/{id}/scale-change/decline` with `{ reason }` (ADR 0008 §R11, `declined`). Success: toast "Ticket {código} mantido como está." Errors as above.

### Corrigir ticket (decided 2026-12-03, F1 (b): one flow)

"Corrigir ticket" never skips the decision. It opens the keep dialog of the item with a different confirm, and on success goes on to the correction:

- **Exclusões / a ticket excluded or in review:** the dialog "Manter como está" of a deletion (above) with the title "Manter o ticket {código} no sistema e corrigi-lo?", the body "Para corrigir um ticket excluído na balança, ele primeiro fica no sistema. Informe o motivo da exclusão; depois você corrige o ticket." (plus the sentence about “Lançamento desfeito” when the stock was already reversed), the same reason fields (required), and the confirm "Manter e corrigir" (`default`; pending "Mantendo…").
- **Alterações:** the dialog "Manter como está" of a change (above) with the title "Manter a versão do sistema do ticket {código} e corrigi-lo?", the body "Para corrigir o ticket, a versão da balança deixa de ser enviada. Se a balança mudar o ticket de novo, ele volta para a lista de revisão.", "Motivo", and the confirm "Manter e corrigir".
- **Calls:** `POST /tickets/{id}/scale-removal/keep` or `POST /tickets/{id}/scale-change/decline`, both with the reason, then, on 200, the page goes to `/balanca/tickets/{id}/corrigir` without a second click and a toast says "Ticket {código} mantido no sistema. Corrija o que for preciso." If the keep succeeds and the correction page cannot open, the decision stays recorded (the ticket left the queue) and the person finds the ticket in the list.
- **Errors** as the dialogs above; on an error the dialog stays open and nothing is kept.
- The same flow is the button "Corrigir ticket" of the scale block on the ticket page (`ticket-scale-status.md`).

## Filters and list

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Aba | "Exclusões" / "Alterações" with the count, "Exclusões (3)" | the two | `aba` (`exclusoes` default, `alteracoes`) | `scale_review=removal` / `change` (oldest detection first, by the API) |
| Busca | `SearchInput`, hidden label "Buscar tickets para revisar", placeholder "Buscar por código, produtor ou produto" | free text, 300 ms | `busca` | `search` |
| Balança | "Balança: Todas" | the company's scales; shown only with `scale:read` and two scales or more | `balanca` | `scale_id` |
| Mostrar (Exclusões) | "Para revisar ({n})" and "Sem motivo ({n})" | default "Para revisar" | `mostrar` (`revisar`, `sem-motivo`) | `scale_review=removal` / `reason_pending` |

The order is the API's: the oldest detection first (the queue is worked from the oldest). The page asks for 20 per page; the counts of the tabs and of "Mostrar" come from `GET /scale-reviews/summary` (`removals`, `changes`, `reasons_pending`), which is asked again after every decision and every 30 seconds while the page is open and visible. The "Sem motivo" view lists tickets in any state, so its items show the state badge and, when the ticket is not in review, no stock decision (only "Informar motivo" and "Ver ticket"); a ticket in review there keeps its two decisions.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | reads the summary and the tab's list | `GET /scale-reviews/summary`; `GET /tickets?scale_review=removal\|change\|reason_pending&scale_id=&search=&page=&per_page=20` (`weighing_ticket_list`), each item with `scale_removal` (with `links[]` and `reasons[]`), `scale_change` (with `changes[]`), `scale_redos[]` (ADR 0008 §R13 to §R16) |
| Aceitar a exclusão | the dialog above | `POST /tickets/{id}/scale-removal/revert` |
| Manter como está, a deletion | the dialog above | `POST /tickets/{id}/scale-removal/keep` |
| Informar ou alterar o motivo | `scale-removal-reason.md` | `PUT /tickets/{id}/scale-removal/reason` |
| Confirmar, Não é este (a suggested pair) | links or rejects the pair | `PUT /tickets/{id}/scale-removal/reason` with `redo_ticket_id` (confirm); `POST /scale-redos/{redo_id}/reject` (ADR 0008 §R11, audit `scale_redo_rejected`) |
| Corrigir ticket | goes to the correction | none |
| Aceitar a alteração | the confirmation above | `POST /tickets/{id}/scale-change/apply` |
| Manter como está, a change | the confirmation above | `POST /tickets/{id}/scale-change/decline` |

After any success: the item leaves the list (or updates in place in "Sem motivo"), the summary and the shell's warning are fetched again, a polite status says the result and what is left ("Ticket 48213 mantido no sistema. Restam 2 exclusões para revisar."), and focus goes to the next item's heading, else to the tab, else to the page heading.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, tabs (counts appear when the summary arrives; until then no number), the filter bar; 3 skeleton items (3 on a phone) |
| Loading, again | items at `opacity-60`, `aria-busy` |
| Empty, Exclusões | `Empty`, icon `CheckCircle2`, title "Nenhuma exclusão da balança para revisar.", text "Quando a balança excluir um ticket que já está no estoque, ele aparece aqui para uma pessoa decidir." No button |
| Empty, Alterações | the same shape: "Nenhuma alteração da balança para revisar.", "Quando a balança alterar um ticket que já está no estoque, ele aparece aqui para uma pessoa decidir." |
| Empty, Sem motivo | "Nenhum ticket sem motivo.", "Todo ticket excluído na balança já tem o motivo da exclusão." |
| Empty, filtered | `Empty`, `SearchX`, "Nada encontrado", "Nenhum ticket corresponde à busca ou à balança escolhida.", "Limpar filtros" |
| Error | `Alert` `destructive` with the API's message and "Tentar de novo" (6.6) |
| Error in the summary | the tabs have no counts; the list works |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Read-only (no `ticket:update`) | the `Alert` `info` above, no decision buttons, links and the reading stay. The page is reachable by the sidebar entry and its counter (`ticket:read`), not by the notices in the bell, which only users who can correct tickets see |
| The stock is answering (a decision was just made) | the item is gone from the list; no spinner on the page |
| Success | the toasts of each dialog and the polite status |

## Responsive

360 px as in Layout. From 768 px the item has two columns (facts on the left, "Por que está aqui" and the reason on the right) and the buttons sit at the bottom right in a row; below 768 px one column. The "Filtros" sheet appears below 768 px. Dialogs are full width at the bottom, with rounded top corners and stacked footers. No horizontal scroll at 360 px: a chip wraps to the next line, a long product name wraps.

## Accessibility

- `h1` "Balança: para revisar" (`<title>` "Balança: para revisar · {APP_NAME}"); each item is a `section` named by its heading, "Ticket 48213"; "Por que está aqui" and "O que mudou" are `h3`s.
- The tabs are the `Tabs` of shadcn (roles `tablist`, `tab`, `tabpanel`; arrow keys; the selected tab has `aria-selected`); each tab's name includes its count ("Exclusões, 3 para revisar").
- The state is a badge with an icon and a word; the warning color is never the only signal. A chip is text; "Motivo pendente" is a word.
- Buttons are named by the verb and the ticket: "Aceitar: ticket 48213", "Manter como está: ticket 48213" (the visible word starts the name). Every dialog returns focus to the button that opened it, or to the next item when that item is gone.
- The count of the summary refreshing in the background is not announced (no live region), so the person is not interrupted; the result of a decision is announced politely.
- Dialogs: the `Dialog` focus goes to the reason field when it is open, else to "Cancelar"; the error `Alert` of a decision uses `role="alert"` because the person just caused it.
- Targets are 44 px on phones; the `ToggleGroup` items are buttons with `aria-pressed`.

## Acceptance criteria covered

From `docs/product/features/scale-app.md`:

| AC | Where |
|---|---|
| AC-61 (the statuses of the scale) | the badge of the item and 6.9 (`patterns-badges.md`) |
| AC-64, AC-65 (the reasons and the linked items) | "Por que está aqui", the chips |
| AC-66 (the screen, the columns, the three actions, the reason before the confirmation, the finance and NF-e warnings) | the item, the actions, the dialogs |
| AC-67 (the warning leads to the tab; the empty texts) | `scale-review-banner.md`; the empty states |
| AC-68 (visible with `ticket:read`; actions with `ticket:update`) | Permissions, the read-only state |
| AC-76, AC-77, AC-75 (backlog, daily cap, automatic off: the reasons) | the reason sentences |
| AC-78, AC-79 (the redo pair, the links that do not move) | "The redo" |
| AC-85 to AC-90 (the reason, "Motivo pendente", the third view) | the reason line, "Sem motivo" |

From `docs/product/features/ticket-correction.md`:

| AC | Where |
|---|---|
| AC-18, AC-19, AC-26 (changes in review: the lines before and after, the reasons, the actions) | the Alterações tab |
| AC-28 (the history of every change) | `ticket-scale-status.md` |

## Open points

- **API contract:** aligned with ADR 0008 Revision 4 (§R11 to §R18; branch `agent/arch-scale`, not yet on `main`): the routes, `scale_removal`, `scale_change.changes[]`, `links[]` with `detail`, `scale_redos[]`, the error codes, and the list filters. The frontend builds on it with MSW; the generated `schema.ts` is the final word.
- **F1 decided by the user (2026-12-03): option (b).** "Corrigir ticket" on a ticket in review first keeps the ticket, with the required reason, then opens the correction, as one flow (section "Corrigir ticket").
- **Texts approved by the user (2026-12-03; the buttons' names are of 2026-12-29):** the backlog text, the reason sentences (with `third_party_change` now "O tipo da pesagem mudou (avulsa ↔ com produtor)."), the NF-e link, the toasts and dialog bodies.
- **"Já estava desfeito no sistema"** (`outcome` `already_reversed`: the ticket was reverted, by a person or the assistant, before it was deleted at the scale; approved wording). Where the item or the confirmation of a deletion in review has `stock_status` `reverted`, the title is "Confirmar a exclusão do ticket {código}?" and the dialog says "O estoque deste ticket já estava desfeito. Ele fica marcado como excluído na balança."
