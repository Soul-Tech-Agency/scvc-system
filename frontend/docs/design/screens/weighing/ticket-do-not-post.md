# "Não lançar" (#150, slice 5)

**Routes:** `/balanca/tickets/{id}`, `/balanca/tickets` · **Layout:** App · **Phone-first** (6.22): used beside the scale · **Users:** who controls the stock · **Company kinds:** as the tickets
**Permission:** reading the mark needs `ticket:read`; every action needs owner or `ticket:update`, a user only. Without it, no button is drawn.

Spec: `docs/product/features/ticket-do-not-post.md`. Rules: `backend/crates/weighing/docs/stock.md` ("Não lançar"). This file extends `ticket.md` and `tickets.md` and wins where they differ. Words: "saída digitada" = the hand-typed "Saída" or manual ticket that already took the grain out.

## 1. Where the action appears

A scale ticket, outbound, of the company's own stock, product linked, not avulsa, not removed, not already marked.

| Ticket | In the status block |
|---|---|
| Aguardando vínculo, Recusado, Lançamento desfeito | the block of `ticket.md` plus "Não lançar" (`outline`) |
| Conferir duplicado (section 4) | "Não lançar" (primary) and "Lançar mesmo assim" (`outline`) |
| No estoque | "Não lançar" (`outline`), beside "Desfazer lançamento": two steps (section 3) |
| Aguardando or Desfazendo no estoque | none, until the stock answers |

The same item "Não lançar" goes in the list's row menu, under the same conditions, except "No estoque" (ticket page only).

## 2. Dialog "Não lançar"

`Dialog`; below 640 px a bottom `Sheet`, full height, content scrolls, footer fixed. Opening it saves nothing.

```
+----------------------------------------+
| Não lançar o ticket 1234?              |
| Ticket: 30.000 kg de Soja, 27/12 09:12 |
|                                        |
| Em qual saída esta carga já saiu?      |
| ( ) 27/12/2026 · Ana                   |
|     Saída digitada · 30.000 kg         |
|     Ver (abre em outra aba)            |
| ( ) 26/12/2026 · Ana                   |
|     Ticket manual M-12 · 60.000 kg     |
|     Sobram 30.000 kg (ticket 1201)     |
|                                        |
| Motivo                                 |
| [                                    ] |
|                                        |
| (!) O ticket tem 500 kg a mais que a   |
|     saída digitada. O estoque fica com |
|     o que foi digitado.                |
| [ ] Entendi e quero continuar          |
|----------------------------------------|
| Este ticket não vai tirar grão do      |
| estoque. Dá para desfazer depois.      |
| [ Não lançar ]                         |
| [ Cancelar ]                           |
+----------------------------------------+
```

Components: `Dialog`/`Sheet`, `FieldSet` with `RadioGroup` (bordered options), `Textarea`, `Alert`, `Checkbox`, `Button`, `Skeleton`, `Empty`.

| Field | Type | Required | Default | Message | API |
|---|---|---|---|---|---|
| Em qual saída esta carga já saiu? | `RadioGroup` | yes | none, also with a single option | "Escolha a saída já lançada desta carga." | `covered_by`, `covered_by_id` |
| Motivo | `Textarea`, at least 3, no counter: the limit is never shown until it is reached | yes | empty | "Escreva o motivo (pelo menos 3 letras)." · "Use no máximo 10.000 caracteres." | `reason` |
| Entendi e quero continuar | `Checkbox` | only with a difference | unchecked; unchecks when the option or the difference changes | "Marque para continuar." | `confirmed_difference_kg`: exactly the `difference_kg` the API gave, unrounded, with its sign; not sent without a difference |

**An option** (`GET /tickets/{id}/covering-exits`, in the API's order):

- First line: date of `occurred_at` · `partner_name` (else "Sem comprador"; "Parceiro removido" when only `partner_id` comes).
- Second: "Saída digitada" (`movement`) or "Ticket manual {code}" · `quantity_kg`.
- When `covers` is not empty: "Sobram {free_kg} kg (ticket {códigos})".
- With `moved_from_ticket_id` (listed first): "Cobre o ticket {código}, excluído na balança. Se escolher, a saída passa para este ticket." Its id goes as `moved_from_ticket_id`.
- Without the permission to read the exit, buyer and quantities come null: only the date and the kind show.
- `has_more`: below the options, "Aparecem só as saídas mais próximas da data do ticket." Nothing beyond them can be chosen in this version.
- "Ver" opens the movement or the manual ticket in another tab; only with the permission to read it.

**Difference** (`difference_kg` of the chosen option, not zero). Numbers as 7.2.

| Case | Text |
|---|---|
| positive | "O ticket tem {d} kg a mais que a saída digitada. O estoque fica com o que foi digitado." |
| negative, `covers` empty | "O ticket tem {d} kg a menos que a saída digitada. O estoque fica com o que foi digitado." |
| negative, `covers` not empty | "O ticket tem {d} kg a menos que o que sobra da saída. O estoque fica com o que foi digitado." |

**Save:** `POST /tickets/{id}/do-not-post`; pending "Salvando…", everything disabled. Success: toast "Ticket marcado: não lançar.", dialog closes, ticket and list refetched, focus on the status block's title.

**Keyboard:** focus starts on the first option (on "Cancelar" when there is none). Esc and the X close without saving; Esc never confirms. Enter saves only when "Não lançar" itself has focus.

| State | What shows |
|---|---|
| Loading | three `Skeleton` options; "Não lançar" disabled |
| Empty | "Não há saída lançada à mão para esta carga. Lance o ticket no estoque." Only "Fechar" |
| Empty with `has_more` (the nearest ones are used up) | "As saídas lançadas à mão mais próximas desta carga já cobrem outros tickets. Lance o ticket no estoque ou confira a saída nos movimentos.", with "Ver os movimentos" (another tab). Only "Fechar"; never says that there is no exit |
| Error loading | "Não foi possível carregar as saídas." with "Tentar de novo" |
| 403 | "Você não tem permissão para marcar este ticket." Only "Fechar" |
| 422 `invalid` | under "Motivo" when `field` is `reason`; otherwise the API's message in an `Alert` |
| 409 `conflict` | "Este ticket mudou enquanto você olhava. Atualize e confira de novo." with "Atualizar"; the reason stays typed; the save is disabled until then |
| `covering_exit_used`, `covering_exit_required`, `exit_not_movable` | the API's message in an `Alert`; the options are read again |
| `covering_exit_difference` (weights changed meanwhile) | options read again, the new difference shown, checkbox unchecked, the reason stays typed. With `difference_kg` null (no permission), the difference comes in `error.details` (path `confirmed_difference_kg`): the first save goes without it, saves nothing, and brings the same alert and checkbox. When the weights became the same, the API's message in an `Alert` |
| `ticket_in_stock`, `ticket_not_markable`, 404 | the API's message, with "Atualizar" |

## 3. A ticket already in the stock

Two steps, nothing marked until the stock undoes the posting.

1. Dialog "Desfazer o lançamento para não lançar?", with "Primeiro o estoque desfaz este ticket. Depois você escolhe a saída digitada." and, under "Saídas que podem cobrir esta carga", the exits of section 2, only to read. Then the finance and refusal paragraphs, what is linked, "Motivo" and the confirm of "Desfazer o lançamento" in `ticket.md`. For who can't undo a ticket tied to a nota, a contract or a bill, only the title, what is linked, the server's text and "Fechar", as there. Initial focus on "Cancelar"; button `destructive` "Desfazer lançamento". With no exit, only "Fechar" and no undo: "Não há saída lançada à mão para esta carga. O ticket continua no estoque."; with `has_more`, "As saídas lançadas à mão mais próximas desta carga já cobrem outros tickets. O ticket continua no estoque. Se precisar, confira a saída nos movimentos."
2. The page waits (6.13). When the ticket is `reverted`, the dialog of section 2 opens. If the person left, or the wait ran out, the block offers "Não lançar" as for any undone ticket. If the stock refuses, the ticket stays "No estoque" with the refusal of `ticket.md`.

## 4. The waiting ticket ("Conferir duplicado")

`stock_status = rejected` with `stock_rejection = possible_duplicate`. It is never shown as "Recusado". Badge `warning`, `Copy`, **"Conferir duplicado"**.

```
| (!) Conferir duplicado                                   |
| Possível duplicado do ticket 1234, marcado “Não lançar”. |
| Confira antes de lançar.                                 |
| Ver ticket 1234                                          |
| [ Não lançar ]                                           |
| [ Lançar mesmo assim ]                                   |
```

- One sentence per item of `possible_duplicates`; with `removed_at_scale`, "…marcado “Não lançar” e excluído na balança."
- **Lançar mesmo assim** opens the dialog "Relançar no estoque" of `ticket.md` (with "Safra"), titled "Lançar o ticket 1240 mesmo assim?". Above the footer, always visible: "O grão desta carga já saiu pela venda digitada. Se for a mesma carga, ele sai duas vezes. Lance só se for outra carga." Button `destructive` "Lançar mesmo assim"; initial focus on "Cancelar". Call `POST /tickets/{id}/repost` with `post_anyway: true`. 409 and 403 as in that dialog.
- An item with `do_not_post` false on an unmarked ticket (typed by hand and weighed, user 2026-12-29): "Possível duplicado do ticket M-1, do mesmo caminhão e dia, já no estoque. Confira antes de lançar." Its "Lançar mesmo assim" says "O outro ticket deste caminhão já está no estoque. Se for a mesma carga, ela conta duas vezes. Lance só se for outra carga."
- The bell has "Conferir duplicado" (category Tickets) with the count, leading to the list filtered by that situation.
- `possible_duplicates` empty: "Possível duplicado de outro ticket. Confira antes de lançar."
- A plain "Relançar no estoque" that the API answers with `possible_duplicate` becomes this same dialog, with the API's message.
- "Relançar no estoque" (plain) is not offered for this ticket, anywhere.
- **Already posted or on its way** (not waiting, `possible_duplicates` not empty): a `warning` `Alert` inside the status block. Unmarked: "Possível duplicado do ticket {código}, marcado “Não lançar”. Se for a mesma carga, desfaça o lançamento." Marked: "O ticket {código}, da mesma carga, está indo ou já foi ao estoque. Se for a mesma carga, desfaça o lançamento dele." Each with the link to the ticket.

## 5. The marked ticket

`do_not_post` not null. Replaces "Fora do estoque". Badge `outline`, `Ban`, **"Não lançado"**.

```
| (Ø) Não lançado                                          |
| Carga já lançada à mão.                                  |
| Ver a saída digitada                                     |
| Marcado por      Ana Souza, 27/12/2026 10:40             |
| Motivo           Venda digitada antes da balança voltar  |
| Diferença        500 kg a mais que o digitado            |
| [ Desfazer o não lançar ]                                |
```

- Link: `movement` → "Ver a saída digitada" (`/estoque/movimentos/{covered_by_id}`); `manual_ticket` → "Ver o ticket manual" (`/balanca/tickets/{covered_by_id}`). Plain text without the read permission.
- "Saída": date, buyer, kind and quantity of `do_not_post.exit`. Null without permission: the line is not drawn. Only the reads of the ticket send it, so after any answer the ticket is read again; the screen never says "sem saída".
- "Ainda sobra na saída": `exit_free_kg`, when not null.
- "Marcado por": `user_name` ("Ex-membro" when null), `marked_at`.
- "Diferença": `difference_kg`, only for a heavier ticket; absent when null; it follows a resend with other weights.
- No "Relançar", no "Desfazer lançamento", no avulsa item. "Remover" adds to its confirmation: "A saída digitada continua e fica livre para outro ticket."
- History (`ChangeHistory`) labels: "Marcado “Não lançar”", "“Não lançar” desfeito", "Saída passou para outro ticket", "Esperando conferência de duplicado".

### Dialog "Desfazer o não lançar"

`Dialog` (bottom `Sheet` on phones), one field "Motivo" (as above). Above the footer:

- normally: "O ticket vai tirar o grão do estoque. Se a saída digitada continuar, o grão sai duas vezes." with "Ver a saída digitada" (another tab);
- deleted at the scale: "O ticket foi excluído na balança e não vai ao estoque. A saída digitada fica livre para outro ticket."

The warning follows the ticket while the dialog is open. If it changes (the ticket came back to the scale, or was deleted there), the checkbox "Entendi e quero continuar" appears below it, unticked, and the undo needs it. While the ticket is being read again, the button is disabled. The undo reads the ticket again before sending: if the read fails, the error shows in an `Alert` and nothing is sent; if the warning changed, the new one shows and nothing is sent. Closing the dialog during that read sends nothing.

Buttons "Cancelar" (initial focus stays on "Motivo") and `destructive` "Desfazer o não lançar"; pending "Desfazendo…". `POST /tickets/{id}/do-not-post/undo` `{ reason }`. Toast by the answer: "Ticket enviado ao estoque." · "O ticket está aguardando vínculo." · "Marca desfeita." (other cases, also "Conferir duplicado"). 409, 403, 404 as in section 2; `ticket_not_marked`: the API's message and "Atualizar". `old_ticket_in_review` (the ticket may redo one deleted at the scale and not reviewed): the API's message, which names the ticket to review first; the mark stays.

## 6. List

- Badges "Não lançado" and "Conferir duplicado" replace the situation badge.
- Filter "Situação" gains "Conferir duplicado" (URL `conferir_duplicado`, `possible_duplicate=true`) and "Não lançado" (URL `nao_lancado`, `do_not_post=true`). "Recusado pelo estoque" sends `stock_status=rejected&possible_duplicate=false`; "Fora do estoque" sends `stock_status=skipped&do_not_post=false`.
- The rejected count, now in the bell (`scale-review-banner.md`), leaves out the possible duplicates. Attention strip: one line, "{n} tickets podem ser duplicados. Confira antes de lançar." ("1 ticket pode ser duplicado. …"), "Ver tickets".
- Empty with "Não lançado": "Nenhum ticket marcado “Não lançar”."

## 7. The exit's refusal to be reversed (AC-10)

On the movement page (estorno of a "Saída") and on the manual ticket (desfazer, corrigir, remover), 422 `exit_covers_ticket` shows inside the open dialog or form as an `Alert` (`destructive`, `role="alert"`) with the API's message, "Esta saída cobre o ticket 1234. Desfaça o “Não lançar” do ticket antes.", and the link "Ver o ticket {scale_code}" (`/balanca/tickets/{ticket_id}`, both from `error.details`; only with `ticket:read`). The confirm button stays disabled.

## Accessibility and states

Badges are word plus icon. Options are real radios in a `fieldset`; each one's name has date, buyer, kind, and quantity. The difference and the consequences are text tied to the save button by `aria-describedby`; the difference is announced politely when an option is chosen. Targets 44 px on phones; no horizontal scroll at 360 px. Dialogs return focus to their trigger, or to the block's title. Page loading, error, not found, and no permission are those of `ticket.md`.

## Acceptance criteria

AC-1 header · AC-2 sections 1, 3 · AC-3, AC-4, AC-5, AC-6 section 2 · AC-7, AC-8 sections 5, 6 · AC-11 section 5 · AC-17, AC-18, AC-20, AC-21 section 4 · AC-19 section 2 (move).

## Limits of the API

1. Buttons can't be disabled up front: movements and manual tickets don't say they cover a ticket. The refusal names it.
2. A movement has no number: two equal exits of the same day and buyer look the same.
3. Only the 50 nearest exits of each kind, with no search (`has_more`).
