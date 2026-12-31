# Ticket: o que a balança fez (exclusão, alterações, transporte)

**Route:** `/balanca/tickets/{id}` (new parts of the page of `ticket.md`) and `/balanca/tickets` (marks and filters of `tickets.md`) · **Layout:** App · **Users:** the office clerk (reads what the scale did and decides), the owner or manager (checks who changed what and when), the scale operator (phone: why is my ticket marked, who is the driver) · **Permission to open:** owner or `ticket:read`; the actions need `ticket:update` (reason, keep, reverse, confirm a pair), as `ticket.md` · **Company kind:** grain merchant only

Rules: `docs/product/features/scale-app.md` (AC-60 to AC-65, AC-72, AC-78, AC-79, AC-83, AC-84, AC-85 to AC-88), `docs/product/features/ticket-correction.md` (AC-21, AC-23, AC-25 to AC-30), `docs/adr/0008-ticket-removed-at-scale.md` (Delta 1 §2, §6; §R4, §R6, §R7, §R10). Patterns: `design-system.md` 3.5, 6.5, 6.9, 6.13, 6.27, 7.4, 7.10, 8. This file **extends** `ticket.md` and `tickets.md`; it does not repeat them. The decisions behind the buttons are in `scale-review.md`; the reason in `scale-removal-reason.md`.

## Purpose

The ticket page already says where the ticket stands in the stock. It now also says **what the scale did to it**: it was deleted, it was changed, it was redone as another ticket, the driver and the plates were filled in. Four parts:

1. **The scale block**: a second status block, above the stock block, only for a ticket "Excluído na balança" (or one that came back).
2. **The redo link**: "Substitui o ticket…" and "Substituído pelo ticket…".
3. **The history**: every change, field by field, with before, after, date, time, and origin (6.27). It replaces the section "Correções" of `ticket.md`.
4. **The block "Transporte"**: the driver, the plates, the carrier.

## Layout

Desktop, a ticket deleted at the scale and waiting for review (only what is new or moved; the rest is `ticket.md`):

```
+------------------------------------------------------------------------------+
| Tickets / Ticket 48213                                                       |
|                                                                              |
| Ticket 48213 [Entrada] [No estoque] [Excluído na balança · para revisar]     |
|                                                  [ Corrigir ] [..]           |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (!) Excluído na balança                                                  | |
| |     Este ticket foi excluído na balança em 03/12/2026 10:47, por Operador Teste,  | |
| |     mas já tem lançamentos ligados a ele. Nada foi estornado.            | |
| |     Por que está aqui: [NF-e 1234] [Venda com contrato]                  | |
| |     Motivo da exclusão: [Motivo pendente]  Informar motivo               | |
| |     [ Estornar do estoque ] [ Manter no sistema ] [ Corrigir ticket ]    | |
| |     Ver na fila: Balança: para revisar                                   | |
| +--------------------------------------------------------------------------+ |
| (Replace) Possível substituto: ticket 48214 (+120 kg). [ Confirmar ] [ Não é este ] |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (v) No estoque   (the block of ticket.md)                                | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| O ticket        ... (without the plates)                                     |
| Transporte                                                                   |
|   Motorista           Motorista Exemplo código na balança 41   [Sem vínculo]  |
|   Placa do cavalo     ABC1D23                                                |
|   Placas da carreta   DEF2G34, HIJ3K45                                       |
|   Transportadora      Transportes Alfa                                       |
| Pesos / Descontos / Produto e participantes   (as ticket.md)                 |
|                                                                              |
| Histórico (4)                                                                |
|  (Scale) Alterado na balança em 03/12/2026 14:20 ...                    |
+------------------------------------------------------------------------------+
```

Order on the page: header, **scale block**, **redo notice** (when there is a pair), the stock block of `ticket.md`, "O ticket", **"Transporte"**, "Pesos", "Descontos", "Produto e participantes", **"Histórico"**. The scale block goes first because it changes what the stock block means: while the ticket waits for the decision, the stock block keeps telling the stock's truth ("No estoque") and the scale block says the scale disagrees.

Phone (360 px): the scale block is the first and largest thing; its buttons are full width at 44 px, stacked, the stock-changing one on top; the chips wrap; the redo notice is a block of its own with its two buttons full width. "Transporte" is a `dl` of stacked pairs. "Histórico" is the phone form of 6.27 (name, "Antes:" and "Depois:" on separate lines).

## Components

As `ticket.md`, plus: `Alert` (the scale block and the redo notice, `AlertTitle` as `h2` only for the block), `Badge` (chips, "Motivo pendente"), `ChangeHistory` (6.27), `LabeledValue`, `DateTime`, `Quantity`, `Button`, `Dialog` and `ConfirmDialog` of `scale-review.md` (the decisions, reused as they are), `ScaleRemovalReasonDialog` of `scale-removal-reason.md`.

## 1. The badges (header and list)

New badges and marks (6.9, `patterns-badges.md`, "Scale status of a ticket"). They sit beside the stock situation and never replace it:

| State (`scale_removal.status`) | Badge | Variant, icon |
|---|---|---|
| `open` | Excluído na balança · aguardando | `info`, `Hourglass` |
| `reverting` | Excluído na balança · estornando | `info`, `Hourglass` |
| `in_review` | Excluído na balança · para revisar | `warning`, `TriangleAlert` |
| `excluded`, `outcome` `reversed_by_system` | Excluído na balança · estoque estornado | `outline` neutral, `Trash2` |
| `excluded`, `outcome` `not_in_stock` | Excluído na balança · sem estoque a estornar | `outline` neutral, `Trash2` |
| `excluded`, `outcome` `already_reversed` | Excluído na balança · já estava desfeito no sistema | `outline` neutral, `Trash2` |
| `excluded`, `outcome` `reversed_in_review` | Excluído na balança · estornado na revisão | `outline` neutral, `Trash2` |
| `kept` | Mantido no sistema | `secondary`, `Pin` |
| `returned` | (no badge: the ticket exists at the scale again; the history says it) | none |
| a change waiting (`scale_change.status` = `in_review`) | Alteração para revisar | `warning`, `FileDiff` |
| no reason | Motivo pendente | `warning`, `CircleHelp` |

In the header, the long form is shown ("Excluído na balança · para revisar"). In the list and on a phone, below 640 px, the badge is "Excluído na balança" and the second part moves to the line under it in `text-xs` ("para revisar"), so the badge never wraps in the middle of a word.

## 2. The scale block

An `Alert` above the stock block (6.7 `variant` by state). Its title (`h2`) is "Excluído na balança" ("Mantido no sistema" when `kept`, "Voltou na balança" when `returned`) with the hidden prefix "Situação na balança: ". Then the sentence, the reason lines, the buttons. The sentences are the user's texts (AC-61, AC-65, AC-72); `{data hora}` is `DateTime`; "por {usuário}" is added after the first date when the scale told who deleted it (AC-88).

| State | Variant | Sentence | Buttons (all `outline`; no primary) |
|---|---|---|---|
| `open` | `info` | "Este ticket foi excluído na balança em {data hora}. O sistema está conferindo o que fazer com ele." plus 6.13's waiting behavior (the page asks again every 5 s for 90 s) | none |
| `reverting` | `info` | "Este ticket foi excluído na balança em {data hora}. O estoque está estornando o lançamento. Costuma levar poucos segundos." plus 6.13 | none |
| `in_review`, with linked items | `warning` | "Este ticket foi excluído na balança em {data hora}, mas já tem lançamentos ligados a ele. Nada foi estornado. Revise em Balança: para revisar." and "Por que está aqui:" with the chips | the decisions below |
| `in_review`, no linked items | `warning` | "Este ticket foi excluído na balança em {data hora}. Nada foi estornado." then one line per reason of the table in `scale-review.md` ("Limite diário de estornos automáticos atingido.", "O sistema não estorna sozinho: uma pessoa precisa decidir.", "Grão já consumido: vendido, comprado ou retirado." with the guide of that row for who decides, ...) | the decisions below |
| `in_review` after `linked_after_reversal` | `warning` | "Este ticket foi excluído na balança em {data hora}. O estoque já foi estornado, mas um lançamento ligado apareceu depois. Revise em Balança: para revisar." | "Confirmar exclusão", "Manter no sistema" |
| `excluded`, `reversed_by_system` | neutral | "Este ticket foi excluído na balança em {data hora}. O sistema estornou o estoque em {data hora}." (`reversed_at`) | "Manter no sistema" |
| `excluded`, `not_in_stock` | neutral | "Este ticket foi excluído na balança em {data hora}. Ele não estava no estoque; nada foi estornado." | "Manter no sistema" |
| `excluded`, `already_reversed` | neutral | "Este ticket foi excluído na balança em {data hora}. Já estava desfeito no sistema; nada foi estornado." | "Manter no sistema" |
| `excluded`, `reversed_in_review` | neutral | "Este ticket foi excluído na balança em {data hora}. {nome} estornou o estoque na revisão, em {data hora}." (`resolved_by`, `resolved_at`) | "Manter no sistema" |
| `kept` | neutral | "Este ticket foi excluído na balança em {data hora}, mas {nome} o manteve no sistema em {data hora}." | none |
| `returned`, `outcome` `returned_reposted` | `success` | "Este ticket voltou na balança em {data hora}. O sistema o relançou no estoque." (the history line: "Voltou na balança em {data e hora}; relançado no estoque automaticamente.") | none |
| `returned`, `outcome` `returned` (nothing reposted; stock `reverted`) | `info` | "Voltou na balança em {data hora}. Relance no estoque se estiver certo." | none here: the stock block has "Relançar no estoque" |

The decisions (in review; since 2026-12-29 the buttons are "Aceitar" and "Manter como está", see `scale-review.md`): "Estornar do estoque" (label "Confirmar exclusão" when the ticket is not in the stock), "Manter no sistema" (from `in_review`; "Manter no sistema" also from `excluded`), and "Corrigir ticket" (decided F1 (b), 2026-12-03: one flow, it first runs "Manter no sistema" with its required reason, or "Manter versão do sistema" for a change, then opens `/balanca/tickets/{id}/corrigir`; the dialog is in `scale-review.md`, "Corrigir ticket"; offered from `in_review` and `excluded`). No decision button appears while the state is `open` or `reverting`. They open the same dialogs as `scale-review.md`, with the reason fields inside. They need `ticket:update`; without it the block only reads, and the line "Peça a quem corrige tickets para decidir." replaces them.

**The reason line** (inside the block, all states except `returned`): "Motivo da exclusão: {motivo}" with "por {nome}, {data hora}" and the `ghost` `sm` button "Alterar", or the badge "Motivo pendente" with the `outline` `sm` button "Informar motivo"; texts in `scale-removal-reason.md`.

**What the page does while the ticket is "Excluído na balança"** (ADR §2, AC-63): the stock block keeps its sentence but its buttons "Relançar no estoque" and "Desfazer lançamento" are not offered (the ticket's decision goes through the scale block, with its reason; the API refuses the relaunch with 422 `ticket_removed_at_scale`). In their place, a line in `text-muted-foreground`: "Decida a exclusão acima antes de mexer no estoque." In the header the menu item "Marcar como avulsa" and the button "Corrigir" are disabled with the second line "Use «Manter no sistema» antes de alterar o ticket." (the API's message) while the state is `open`, `reverting`, `in_review` or `excluded` (F1 (b): the way to correct is "Corrigir ticket" in the scale block, which keeps the ticket first). "Remover" keeps its own rule: disabled while the ticket is in the stock ("Desfaça o lançamento antes."); removing is the soft remove that keeps the history, and the dialog of `ticket.md` adds one sentence for this ticket: "O histórico e a auditoria ficam guardados."

## 3. The redo link

The pair of AC-78. Since 2026-12-29 (user, BAL-41) the system makes no pair and no suggestion; the "suggested" rows below are only for the ones it had made and nobody answered yet. One `Alert` (`info`, icon `Replace`, no title) under the scale block (or under the header when the ticket has no scale block, the new ticket), full width, `text-sm`:

| Ticket | Pair | Text | Actions |
|---|---|---|---|
| the new one | confirmed | "Substitui o ticket {código} (excluído na balança em {data hora}). Diferença no peso final: {+120 kg}." with the code a link to the old ticket | none |
| the new one | suggested | "Possível substituto: este ticket pode ser a nova pesagem do ticket {código}, excluído na balança. Confirmar?" | "Confirmar" (`outline`, `sm`; opens the reason dialog of the old ticket with the pair chosen), "Não é este" (`ghost`, `sm`) |
| the old one | confirmed | "Substituído pelo ticket {código} em {data hora}. Diferença no peso final: {+120 kg}." with the code a link | none |
| the old one | suggested | "Possível substituto: ticket {código} ({+120 kg}). Confirmar?" | the same two buttons |

The pairs come from `scale_redos[]`: 0 to 2 elements, because a ticket can be the new one of a pair and the old one of another (the page draws one notice per pair, the `new` one first); each has `role` (`old` or `new`), `status`, `other_ticket_id`, `other_scale_code`, `difference_kg` (a decimal string, written with the sign), `paired_at`, `confirmed_by` ("pelo sistema" or the user's name). A `rejected` pair is not drawn (only the history says it). "Não é este" and "Desfazer ligação" call `POST /scale-redos/{redo_id}/reject`. The difference is the API's `difference_kg`; the screen only formats it, as in `scale-review.md`. When the old ticket still has linked items (a sale, a contract, a note, a freight), the notice adds, in `text-muted-foreground`: "Os vínculos do ticket {código antigo} não passam sozinhos para o novo ticket. Refaça-os no registro de cada um." (AC-79). Confirming or rejecting writes to the history (`scale_redo_confirmed`, `scale_redo_rejected`).

## 4. The history ("Histórico")

Replaces the table "Correções" of `ticket.md`: the header line of the page ("Corrigido em {data hora} por {nome}. Ver correções") keeps its text, and the link now scrolls to "Histórico". The section is `ChangeHistory` (6.27), newest first, built from three sources merged by time: `corrections[]` (a person's corrections and the scale's resends), `scale_removals[].events[]` (each `{ at, kind, actor, ... }`; `kind` is `detected`, `to_review`, `reversal_requested`, `reversed`, `excluded`, `kept`, `returned`, `reposted`, `reason_set` or `reason_changed`, with `before_reason` and `before_note` on a reason event; `actor.kind` is `user`, `system` or `integration`, ADR 0008 §R13) and the redo pairs (`scale_redos[]`). The origin of a change entry comes from `corrections[].source`: `user` ("Corrigido por {nome}"), `scale` ("Alterado na balança"), `scale_transport` ("Transporte completado pela balança") or `scale_redo` ("Corrigido pela balança: estoque estornado e relançado automaticamente"). The origin of a detection comes from `scale_removal.origin` (`app_report`: "pelo aplicativo da balança"; `reconciliation`: "pela conferência com a balança"). Shown only when there is at least one entry.

**Change entries** (`corrections[]`, which gain `changes: [{ field, before, after }]`, ADR §R7):

| Case | Header line | Reason line | Fields | Outcome line |
|---|---|---|---|---|
| a person corrects | "Corrigido por {nome} em {data hora}" | "Motivo: {motivo digitado}" | one line per field, before → after | none |
| the scale changed it and the system applied it alone (nothing linked) | "Alterado na balança em {data hora}" | "Motivo: Corrigido pela balança" | before → after | "Estoque estornado e relançado automaticamente." |
| the scale changed it and a person decided in the review | "Alterado na balança em {data hora}" | "Motivo: Corrigido pela balança" (only for an applied one) | before → after | "Enviado para revisão: {motivo}." then, when decided, "Aceito por {nome} em {data hora}. Motivo: {motivo}" or "Mantido como estava por {nome} em {data hora}. Motivo: {motivo}" |
| driver, carrier, or plate only | "Alterado na balança em {data hora}" | none | "Motorista: Motorista Exemplo → Outro Motorista Exemplo", "Placa do cavalo: ABC1D23 → ABC1D24" | none (no stock effect) |
| the fill-in of the past tickets (AC-82) | "Transporte completado pela balança em {data hora}" | none | the fields filled: "Motorista: vazio → Motorista Exemplo" | none; it is **not** a correction and carries no "Corrigido" mark |
| a version with transport and a field that waits for review | one entry for the transport fields (applied at once), one for the rest with its own outcome | | | |
| a correction saved before the values were kept (`changes` is `null`) | as 6.27 says: the field names and the line pointing to the audit | | | |

Field names are the registry of `ticket.md` ("Peso bruto", "Tara", "Produto", "Produtor", "Cliente", "Motorista", "Transportadora", "Placa do cavalo", "Placas da carreta", "Descontos", ...). A discount line is "{nome do desconto}: {medido}% ({peso} kg) → {medido}% ({peso} kg)". When the fee table (#98) is built, a line "Taxa de secagem e limpeza: R$ {antes}/sc → R$ {depois}/sc." is added for a moisture or impurity change (ticket-correction AC-29); until then it does not exist.

The icon of every entry that comes from the scale ("Alterado na balança", "Transporte completado pela balança") is `Scale`; a person's correction is `PencilLine` (6.27).

**Event entries** (`scale_removals[]`; origin in the sentence):

| Event | Text | Icon |
|---|---|---|
| detected | "Excluído na balança em {data hora}" + " por {usuário da balança}" when known + ". Detectado em {data hora} pelo aplicativo da balança." or "...pela conferência com a balança." | `Trash2` |
| reversed automatically | "Estorno automático em {data hora}: ticket excluído na balança em {data hora}." | `Undo2` |
| reversed in the review | "Estoque estornado na revisão por {nome} em {data hora}." | `Undo2` |
| sent to review | "Enviado para revisão em {data hora}: {motivo}."; for `month_closed`, while the month is closed, "O mês {mm/aaaa} está fechado. Um dono precisa reabrir o mês.", and after it "Mês fechado no financeiro." | `TriangleAlert` |
| kept | "Mantido no sistema por {nome} em {data hora}." | `Pin` |
| returned | "Voltou na balança em {data hora}; relançado no estoque automaticamente." or "Voltou na balança em {data hora}. Relance no estoque se estiver certo." | `RotateCcw` |
| reason set | "Motivo da exclusão definido por {nome}: {motivo}." (a change: "Motivo da exclusão alterado por {nome}: de {antes} para {depois}.") | `MessageSquareText` |
| reason set by the system | "Motivo da exclusão definido pelo sistema: Refeito no ticket {código}." | `Replace` |
| pair linked | "Ligado ao ticket {código}: substitui este ticket." (old) or "Substitui o ticket {código}." (new), followed by the suffix "Pelo sistema." or "Por {nome}." (Maestro-approved 2026-12-13) | `Replace` |
| pair rejected | "Ligação com o ticket {código} desfeita por {nome}." (by a person); "Ligação com o ticket {código} desfeita pelo sistema." (rejected by the system, e.g., when a person pairs the ticket by hand to another); "Ligação com o ticket {código} desfeita por um ex-membro." (the user is no longer a member) (Maestro-approved 2026-12-13) | `Replace` |

"Ex-membro" and "um ex-membro" follow `ticket.md` where a name is `null`. The audit link under the section stays: "Ver o histórico deste ticket" (`change_record:read`).

## 5. The block "Transporte"

Between "O ticket" and "Pesos". A `dl` of `LabeledValue`s, `max-w-3xl`:

| Label | Content | API field |
|---|---|---|
| Motorista | the name as it came, then "código na balança {código}" in `text-sm text-muted-foreground`; when the code is linked to a partner and the member has `partner:read`, the name is a link to `/parceiros/{partner_id}`; with no name "Código {código}" (7.10); missing: "Não informado pela balança" | `participants[]` with `partner_type` `driver`: `name`, `external_id`, `partner_id` |
| Placa do cavalo | the plate | `tractor_plate` |
| Placas da carreta | the plates, in order, separated by commas | `trailer_plates` |
| Transportadora | the name as it came and "código na balança {código}"; linked partner as the driver; **the row is shown only when the ticket has a carrier** | `participants[]` with `partner_type` `carrier` |

A missing value is the text "Não informado pela balança" (not "—"): the person must know the scale did not send it, not that the screen failed. Under the block, when the last fill-in exists: "Completado pela balança em {data hora}." in `text-sm text-muted-foreground` (from the history entry "Transporte completado pela balança").

The two plates leave the table "O ticket" of `ticket.md` (they are here now), so nothing is said twice. The driver and the carrier are **not repeated** in "Produto e participantes": their two rows leave that table, and "Transporte" is where they are read. The link action moves with them: next to a driver or carrier with no linked partner, "Transporte" shows the neutral `outline` badge "Sem vínculo" and the `outline` `sm` button "Vincular: Motorista" (or "Vincular: Transportadora"; "Trocar vínculo: ..." when linked), which opens `link-alias-dialog.md` as the table did; never a missing-link warning, because it holds nothing back (AC-80).

Personal data (AC-84): the driver's name and the plates are shown on this page and in the audit, never in a toast, a live message, or the page's address; the page makes no request that carries them in its URL. The API sends the plates already normalized (`ticket.md`).

## 6. In the tickets list (`tickets.md`)

- **Marks in "Situação"**, beside the situation badge, wrapping: the scale badge of section 1 (short form: "Excluído na balança", "Mantido no sistema", "Alteração para revisar"), "Motivo pendente", and the redo mark: "Substitui {código}" or "Substituído por {código}" (`outline` neutral, `Replace`; the code is part of the word, no tooltip).
- **Filter "Na balança"** (in "Mais filtros", first, with its chip "Na balança: {opção}" when active; the bar keeps Período, Situação and Sentido as its main filters, on one line; user decision of 2026-12-15): "Na balança: Todos", "Excluídos na balança", "Para revisar", "Mantidos no sistema", "Motivo pendente"; URL `balanca_status` (`excluidos`, `revisar`, `mantidos`, `sem-motivo`); API `removed_at_scale=true`, `scale_review=removal`, `scale_kept=true`, `scale_review=reason_pending` (ADR 0008 §R16; the list keeps its usual order unless a `scale_review` filter is on). A ticket "Excluído na balança" stays in the list (it is not removed), with the badge.
- **Driver:** the cell "Placa" shows the driver's name under the plate (`text-muted-foreground`, `text-sm`, truncated at one line with the full name in `title` and in the ticket page), instead of the extra hidden-by-default column of the proposal (AC-83), because the system has no column chooser; from 1024 px. The search already finds a driver's name and a plate (`tickets.md`).
- **Row menu:** the item "Informar motivo da exclusão" (or "Alterar motivo") for a ticket "Excluído na balança", owner or `ticket:update`; opens the dialog of `scale-removal-reason.md`. "Relançar no estoque" and "Desfazer lançamento" are not offered for a ticket in the states `open`, `reverting`, `in_review`, `excluded`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | as `ticket.md`; the response gains `scale_removal` (the current episode or `null`), `scale_removals[]` (all, oldest first, each with `events[]`), `scale_change`, `scale_redos[]`, `corrections[].changes` and `.source`; the links are `scale_removal.links[]`, read live here (ADR 0008 §R13 to §R15) | `GET /tickets/{id}` (`weighing_ticket_get`) |
| Estornar do estoque, Confirmar exclusão, Manter no sistema, Informar ou alterar o motivo, Confirmar, Não é este | the dialogs of `scale-review.md` and `scale-removal-reason.md` | as there |
| Corrigir ticket | goes to the correction | none |
| Mostrar mais antigas | shows 10 more entries of the history | none |
| Open a chip | goes to the linked record | none |

After a decision the page reads the ticket again, waits as 6.13 says while the state is `reverting`, and announces politely the new situation: "Situação na balança: Excluído na balança · estoque estornado."

## States and texts

| State | What the user sees |
|---|---|
| Loading | as `ticket.md`; the scale block, the notice and the history have skeletons only when the first response says the ticket has them (they are part of the same response, so there is no second wait) |
| No scale block | a ticket not deleted at the scale shows nothing new except "Transporte" and "Histórico" |
| Waiting for the stock after a decision | the scale block says "O estoque está estornando o lançamento." (6.13), after 2 minutes: "O estoque ainda não respondeu. Isso pode levar alguns minutos." and "Atualizar" |
| The stock refused the reversal | the block returns to `in_review` with "Grão já consumido: vendido, comprado ou retirado." (or "O estoque recusou o estorno: {motivo}."), and the decision buttons again |
| Error, not found, no permission, farm | as `ticket.md` |
| Success | the toasts of the dialogs and the new block |

## Responsive

360 px as above. The scale block and the redo notice are full width; the buttons stack at 44 px; the chips and the reason line wrap; the history uses the phone form of 6.27 (the arrow is not drawn, "Antes:" and "Depois:" are two lines). Tables of `ticket.md` keep their phone form; "Transporte" is a `dl` of stacked pairs.

## Accessibility

- The scale block's title is an `h2` with the hidden prefix; the block is a `role="status"` region while the state is `open` or `reverting` (it updates by itself), and a plain `Alert` otherwise. The decisions are real buttons named with the ticket ("Manter no sistema: ticket 48213").
- The state is a word with an icon in the badge and in the block; the variant's color is a second signal. "Motivo pendente" is a word.
- The history is an `ol` with a hidden caption; each field line reads "{campo}: de {antes} para {depois}" (6.27). "vazio" is text.
- The plates, the driver, and every other personal value are text, never inside an `aria-live` region. After a dialog closes, focus returns to the button that opened it, or to the scale block's heading when that button is gone.
- "Transporte" is a `dl` under an `h2`; "Não informado pela balança" is text, read in full.

## Acceptance criteria covered

From `docs/product/features/scale-app.md`:

| AC | Where |
|---|---|
| AC-60, AC-61 (the status and its texts) | sections 1 and 2 |
| AC-62, AC-63 (the automatic reversal and "sem estoque a estornar"; the stock jobs skip it; the message of the refusal) | the scale block; the stock block without its buttons |
| AC-65 (the text with linked items) | the `in_review` row of section 2 |
| AC-72 (the ticket came back) | the `returned` rows; the history events |
| AC-78, AC-79 (the redo) | section 3 |
| AC-83 (the block "Transporte"; "Não informado pela balança"; the driver under the plate, approved) | sections 5 and 6 |
| AC-84 (personal data) | section 5, accessibility |
| AC-85 to AC-88 (the reason, who deleted) | the reason line; the detected event |

From `docs/product/features/ticket-correction.md`:

| AC | Where |
|---|---|
| AC-21, AC-23 ("Motorista alterado pela balança: {antes} → {depois}"; transport applied at once) | the history, change entries |
| AC-25, AC-28 (every change in the history with before, after, date, time, origin, outcome) | the history, 6.27 |
| AC-29 (the fee line) | the history, once #98 exists |

## Open points

- **API fields:** aligned with ADR 0008 Revision 4 (§R11 to §R18). `removed_by_scale_user`, `reason_note` and the names in `reason_set_by`, `resolved_by` and `confirmed_by` are personal data: never in a toast or a live region.
- **F1 decided by the user (2026-12-03): (b).** "Corrigir ticket" first keeps the ticket (with its reason) and then opens the correction, in one flow (`scale-review.md`).
- **Approved by the user (2026-12-03):** every text of this file marked as a proposal before, "Já estava desfeito no sistema", the driver under the plate, and the "Substitui {código}" marks.
- **Hidden stock buttons.** Hiding "Relançar no estoque" and "Desfazer lançamento" while the ticket is excluded or in review is the design's way to keep the reason in the path; if the user wants "Desfazer lançamento" kept as a shortcut, it would reverse without asking for the reason, which AC-66 forbids for the review.
