# Motivo da exclusão

**Route:** none. A dialog (`ScaleRemovalReasonDialog`) opened from the review screen (`scale-review.md`), from the ticket (`ticket-scale-status.md`), and from the tickets list; and a group of fields (`ScaleRemovalReasonFields`) that the review decisions "Estornar do estoque" and "Manter no sistema" carry inside their own dialogs · **Layout:** dialog · **Users:** the office clerk and the owner (set it and fix it later), the scale operator and anyone with `ticket:read` (read it) · **Permission:** read with owner or `ticket:read`; set and change with owner or `ticket:update`; an integration key never sets it · **Company kind:** grain merchant only

Rules: `docs/product/features/scale-app.md` (AC-85 to AC-90; SA-39 (a) and SA-40 (b) decided), `docs/adr/0008-ticket-removed-at-scale.md` (§R6, §R10: the list of reasons, the route, the pairing). Patterns: `design-system.md` 6.3, 6.4, 6.5, 6.9, 6.12, 8, 9.

## Purpose

Every ticket deleted at the scale says why. The reason is a fact about the deletion, separate from what the system did with the stock: it never reverses, keeps, or reviews anything by itself. It is asked at the moment the person decides (reverse or keep), and it can be filled in or fixed later by anyone who can correct tickets, one ticket after the other, because the old deletions of tickets the system holds start with "Motivo pendente" (Q-R2 (a): a delete of a ticket the system never received has no ticket and no reason; in production today the system holds one).

A ticket whose reason is missing shows **Motivo pendente** everywhere it appears and counts in the shell's warning (`scale-review-banner.md`).

## The reasons

| Order | Label (pt-BR, as the user decided) | API value (`reason`) | Extra |
|---|---|---|---|
| 1 | Pesagem duplicada | `duplicate` | |
| 2 | Produtor errado | `wrong_producer` | |
| 3 | Produto errado | `wrong_product` | |
| 4 | Peso errado (refeito em outro ticket) | `wrong_weight_redone` | optional "Novo ticket" |
| 5 | Caminhão desistiu ou cancelou | `truck_cancelled` | |
| 6 | Teste | `test` | |
| 7 | Outro | `other` | required text, 10 to 500 characters |
| (system only) | Refeito no ticket {código} | `redone` | set by the automatic pairing when a strong match links the new ticket and the reason is still empty; it appears as the current value, never as a choice; "pelo sistema" is its author |

The seven choices are a `Select` (up to 7 options, 5.1; typing the first letters picks an option, which is the keyboard path of the clerk filling many). When the current value is `redone`, the `Select` shows it as a disabled first option, already selected, so it reads as the current value and cannot be chosen again; picking any other option replaces it (a person may change it).

## Layout

The dialog (opened to set or change the reason alone):

```
+----------------------------------------------------------------+
| Motivo da exclusão                                             |
| Ticket 48213 · excluído na balança em 03/12/2026 10:47         |
| por Operador Teste.                                          |
|                                                                |
| Motivo                                                         |
| [ Peso errado (refeito em outro ticket)                    v ] |
|                                                                |
| Novo ticket (opcional)                                         |
| [ 48214 · 14/10/2026 09:30 · Fulano Exemplo · 17.580 kg  v ]    |
| Sugerido pelo sistema. Os dois tickets ficam ligados.          |
|                                                                |
|        [ Cancelar ] [ Salvar e próximo ] [ Salvar motivo ]     |
+----------------------------------------------------------------+
```

With "Outro":

```
| Motivo                                                         |
| [ Outro                                                    v ] |
| Explique o motivo                                              |
| [ O caminhão voltou para pesar de novo e o operador          ] |
| [ apagou o primeiro ticket.                                  ] |
| 52/500                                                         |
```

Phone (360 px): the dialog is full width at the bottom, with rounded top corners; the fields at 44 px; the footer stacks with the main button on top ("Salvar motivo"), "Salvar e próximo" under it only when it exists, "Cancelar" last. The picker of the new ticket opens as a bottom `Sheet` (6.12).

The same fields, as part of "Estornar do estoque" or "Manter no sistema" (`scale-review.md`), appear under the sentence of consequences, with the label "Motivo da exclusão" and no extra footer button.

## Components

`Dialog` (title, `DialogDescription`, content, footer), `FieldGroup`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `Select`, `Textarea`, `TicketCombobox` (local to `features/weighing`: a `Popover` + `Command` like the pickers of 6.12, below), `Button`, `Alert`, `Spinner`, `Skeleton`, `DateTime`, `RequirePermission`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Motivo | `Select`, placeholder "Escolha o motivo" | none | yes | the current reason, or empty | "Informe o motivo da exclusão para continuar." | `reason` |
| Novo ticket (opcional) | `TicketCombobox`; shown only when "Peso errado (refeito em outro ticket)" is chosen | none | no | the confirmed or suggested pair, if any | the API's message for `scale_redo_in_use`: "Este ticket já está ligado a outro ticket excluído na balança." | `redo_ticket_id` |
| Explique o motivo | `Textarea`, 3 rows, `maxLength` 500, counter "{n}/500"; shown only when "Outro" is chosen | none | yes, 10 to 500 characters after trimming | the current note, if any | "Descreva o motivo com pelo menos 10 caracteres." (AC-86) · "Use no máximo 500 caracteres." | `note` |

- **`TicketCombobox`** searches the scale's tickets by code, as `GET /tickets?scale_id={id}&search={texto}&scale_redo_target=true&per_page=10` (`weighing_ticket_list`; the filter makes the API leave out tickets that cannot be the new one, ADR 0008 §R18), debounced 300 ms, minimum 1 character; options in this order: the pair suggested by the system (`scale_redos[]` with `status` `suggested`; with the hidden-and-visible word "Sugerido"), the other candidates of the pairing (`scale_redo_candidates[]`; "Possível"), then the search results. Each option: the code in `font-medium`, then "{data hora} · {produtor} · {peso final} kg" in `text-muted-foreground`. A ticket that is itself "Excluído na balança", the ticket being edited, and a ticket of another scale are not offered (the screen filters the search results; the API refuses them too). Empty search: "Nenhum ticket encontrado nesta balança." Error: the shared option "Não foi possível carregar. Tentar de novo." (6.12). A first option "Sem novo ticket" clears the field. Without `ticket:read` the field cannot appear (the dialog needs it anyway).
- **Texts of the "Novo ticket (opcional)" picker** (Maestro-approved 2026-12-13, as built): trigger placeholder "Escolha o novo ticket"; search field label "Buscar ticket pelo código"; sheet title (small screens) "Novo ticket"; polite announcement when the field appears "Campo Novo ticket, opcional".
- **A pair already there.** When a pair exists (`confirmed` by the system or a person), the field shows it chosen. Below the fields, in `text-sm text-muted-foreground`: "Ligado ao ticket {código}." and the `ghost` `sm` button "Desfazer ligação" (`POST /scale-redos/{redo_id}/reject`, ADR 0008 §R11; 422 `scale_redo_not_open`, "Esta ligação já foi desfeita.", as an `Alert` with "Atualizar"; toast "Ligação desfeita."). Changing the reason away from "Peso errado" keeps the pair (ADR §R6): the line stays and says so.
- **Choosing another new ticket** replaces the pair: the person's choice wins over the automatic one (ADR §R6). No extra confirmation; the field's description says "Os dois tickets ficam ligados."
- **The author line.** Under "Motivo", when there is a current reason: "Definido por {nome} em {data hora}" ("pelo sistema" when the pairing set it; "por um ex-membro" when the name is `null`), `text-sm text-muted-foreground`.
- **The scale user.** In the description: "Excluído na balança por {usuário da balança} em {data hora}" when `removed_by_scale_user` came; otherwise only "excluído na balança em {data hora}". This name is personal data: it appears on the page, never in a toast or a live region.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open | shows the current values; no call (the ticket is already loaded by the screen that opens it) | none |
| Salvar motivo (Enter, except inside the "Outro" text, where Enter is a line break) | saves; pending "Salvando…", both buttons disabled; success closes the dialog and shows the toast "Motivo salvo." (first time) or "Motivo alterado." (a change); the screen that opened it updates the line, the badge, and the summary of the warning | `PUT /tickets/{id}/scale-removal/reason` `{ reason, note?, redo_ticket_id? }` (ADR §R6; `note` only with `other`; `redo_ticket_id` only with `wrong_weight_redone` and when chosen; the body is `weighing_ticket_scale_removal_reason_set` once built) → 200 with the ticket |
| Salvar e próximo | only when the dialog was opened from the "Sem motivo" view or from a ticket whose list has more tickets without a reason: saves as above, then opens the same dialog for the next ticket of that view, with focus on "Motivo"; the last one closes the dialog and the status says "Todos os motivos preenchidos." | the same call, then the next ticket from the list already loaded |
| Cancelar, Esc | closes; with a changed field asks nothing (the values are easy to type again) | none |
| Desfazer ligação | as above | `POST /scale-redos/{redo_id}/reject` |

## States and texts

| State | What the user sees |
|---|---|
| Opening | the title and the description at once; the fields are filled from the ticket already loaded, so there is no skeleton; the "Novo ticket" picker loads on focus |
| Loading the candidates | the field shows a `Skeleton` line with the hidden text "Carregando…" |
| Saving | "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field named in `field` (`reason`, `note`), with focus on it |
| 422 `scale_removal_reason_required` | not possible in this dialog; in the decision dialogs the field shows the one text "Informe o motivo da exclusão para continuar." under "Motivo" |
| 409 `scale_redo_in_use` | under "Novo ticket", the API's message, with focus on the field |
| 404 `not_found` with the new ticket's id | `Alert` `destructive` inside the dialog with the API's message and "Atualizar" (reads the candidates again) |
| 409 `conflict` | `Alert` `destructive` inside the dialog with the API's message and "Atualizar" |
| 403 | toast with the API's message; the dialog closes |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| No permission to set (`ticket:update` missing) | the dialog is never offered; the reason reads in the page as `LabeledValue` |
| Success | the toasts above |

### How a reason reads on the pages

| Case | Text |
|---|---|
| set | "Motivo da exclusão: {motivo}" · "por {nome}, {data hora}" |
| `other` | "Motivo da exclusão: Outro" and the note below, wrapping, never truncated |
| `redone` | "Motivo da exclusão: Refeito no ticket {código}" with the code as a link · "pelo sistema, {data hora}" |
| `wrong_weight_redone` with a pair | the label and, in the same line, "Novo ticket: {código}" as a link |
| missing | the badge **Motivo pendente** (`warning`, `CircleHelp`) and the `outline` `sm` button "Informar motivo" |
| returned (the ticket came back at the scale) | the reason stays as history, with "(histórico)"; no "Motivo pendente" |

## Responsive

360 px as in Layout. The dialog never scrolls horizontally; the note's `Textarea` is full width; the counter sits under it, right-aligned.

## Accessibility

- Every field has a visible label tied by `htmlFor`; the description of "Novo ticket" is tied with `aria-describedby`; the counter is `aria-live="off"` and its text is "52 de 500 caracteres" for a screen reader.
- On validation errors focus goes to the first invalid field; the error is text with the `CircleAlert` icon, not only red.
- The fields that appear after a choice ("Novo ticket", "Explique o motivo") are announced politely ("Campo Explique o motivo, obrigatório") and take no focus by themselves; focus moves to "Explique o motivo" only when the person chose "Outro" with the keyboard, so typing can go on.
- "Sugerido" and "Possível" are words, not colors. A `Select` option disabled for `redone` keeps its text visible.

## Acceptance criteria covered

From `docs/product/features/scale-app.md`:

| AC | Where |
|---|---|
| AC-85 ("Motivo pendente" everywhere; the filter; the warning; the review decisions need it) | the badge, the "Sem motivo" view, the decision dialogs of `scale-review.md` |
| AC-86 (the fixed list and "Outro" with a text; "Motivo da exclusão: {motivo}" with who and when) | the table of reasons and the reading texts |
| AC-87 (the new ticket, the suggested pair first, same scale, not excluded) | `TicketCombobox` |
| AC-88 ("Excluído na balança por {usuário da balança}") | the description of the dialog |
| AC-89 (the old deletions of tickets the system holds enter with "Motivo pendente") | "Sem motivo" and "Salvar e próximo" |
| AC-90 (set and change, audited before and after) | the same call; the history of `ticket-scale-status.md` shows each change |
| AC-78 ("Refeito no ticket {código}" by the automatic pairing) | `redone` |

## Open points

- **Decided:** SA-40 (b), "Outro" needs at least 10 characters; SA-39 (a), anyone with `ticket:update` sets and changes the reason at any time, every version in the history.
- **"Salvar e próximo"** makes filling several reasons in a row fast (approved with the proposed texts, 2026-12-03); it can be dropped without changing anything else.
- **Errors of the new ticket** (ADR 0008 §R18): 422 `scale_redo_ticket_excluded` ("Este ticket também foi excluído na balança e não pode ser o novo ticket.") shows under "Novo ticket", like `scale_redo_in_use`.
