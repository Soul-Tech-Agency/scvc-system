# Ticket manual: lista, ticket e correção

**Routes:** `/balanca/tickets` (list), `/balanca/tickets/{id}` (ticket), `/balanca/tickets/{id}/corrigir` (correction) · **Layout:** App · **Users:** the office clerk (types and corrects), the owner (audits typed weights), the scale operator (sees the "Manual" mark and knows the ticket has no scale) · **Company kind:** grain merchant only

This file holds **what a manual ticket changes** in three existing screens, so those files stay readable: the list `tickets.md`, the ticket `ticket.md`, and the correction `ticket-correction.md`. Where this file and one of them differ **for a manual ticket**, this file wins; for a scale ticket nothing changes (AC-24: every existing ticket reads as origin "Balança"). Creating one is `ticket-manual-form.md`.

Rules: `backend/crates/weighing/docs/tickets.md` (Manual ticket), `docs/product/features/manual-ticket.md` (#132, slice S1: AC-5, AC-7, AC-11, AC-14 to AC-18, AC-24). Patterns: `design-system.md` 6.1, 6.2, 6.4, 6.5, 6.6, 6.9, 6.12, 6.26, 7.2, 7.4, 8, 9, 10.

Field names of the API follow ADR 0049 (proposed): `origin` (`scale` or `manual`) and `manual` (`number`, `reason`, `reason_text`, `source_document`, `created_by_name`, `via_assistant`; `null` on a scale ticket) on every ticket answer, with `created_at` of the ticket; for a manual ticket `scale_id` and `scale_name` are `null`. The frontend reads the generated `schema.ts`, and this file is corrected to it.

**Where the reason's text is read.** The text of "Outro" (`manual.reason_text`) is shown **only on the ticket's page** ("Lançamento manual"). The list never shows the reason or its text, not even in a tooltip, and no toast or live message repeats it.

## The mark "Manual"

An `outline` `Badge` with the icon `PenLine` and the word "Manual" (to be added to `patterns-badges.md`, 6.9, next to "Corrigido" and "Avulsa"). It says one thing: this ticket was typed, not sent by a scale. Its `title` is "Ticket lançado manualmente, sem balança." The word is the signal, never color alone. A scale ticket has no mark and keeps its scale's name where it is today.

## 1. The list (`tickets.md`)

### Header and entry

The page had no primary action ("a ticket is never created here"); it now has one for who may create a manual ticket.

| Part | Content |
|---|---|
| Button "Novo ticket manual" | `default`, icon `Plus`; at the right of the title (full width, 44 px, under the description on phones); shown only to the owner or a member with "Criar ticket manual" (`RequirePermission`); goes to `/balanca/tickets/novo`. It is the page's one primary button |
| Description | unchanged ("Cada pesagem que a balança termina chega aqui sozinha…") plus, for a member who may create: "Para a carga que a balança não registrou, use Novo ticket manual." |

### The row

| Part | Manual ticket |
|---|---|
| Ticket column, line 1 | the number "M-12" as the link to `/balanca/tickets/{id}` (the scale ticket's `scale_code` goes in the same place) |
| Line 2 | the direction badge |
| Line 3 | the mark "Manual" **in place of the scale's name**, always shown (even with one scale), and, when the ticket has one, "Doc. 8841" (from `manual.source_document`) in `text-muted-foreground` beside it, cut with an ellipsis at 20 characters and its `title` the whole text (the number is searchable, so a search that finds it shows why) |
| Produto, Produtor, Cliente | the registry's names; never "Código 3" or "Sem produtor" in the scale's sense (a producer is required; "Estoque da companhia" for the company's own stock) |
| Situação cell | the same badges. A manual ticket is never "Aguardando vínculo" (AC-2) and never "Avulsa" (AC-11); "Corrigido" shows as usual |
| Scale marks | none of "Excluído na balança", "Alteração para revisar", "Substitui…" (AC-18) |

On a phone the mark goes with the badges at the bottom ("[No estoque] [Manual] [Corrigido]") and "Doc. 8841" follows the plate line ("15/12/2026 09:12 · ABC1D23 · Doc. 8841"). The accessible reading of the row is "M-12, Entrada, No estoque, Manual".

```
| Ticket        Quando            Produto   Produtor        Placa    Líquido   Final     Situação       |
| M-12          15/12/2026 09:12  Soja      João da Silva   ABC1D23  18.000 kg 18.000 kg [No estoque]   |
| [Entrada]                                                                                              |
| [Manual] Doc. 8841                                                                                     |
| 48213         14/12/2026 09:12  Milho     Magno           DEF2G34  27.400 kg 27.400 kg [No estoque]   |
| [Saída]                                                                                                |
| Balança da matriz                                                                                      |
```

### Search and filters

| Control | Change | URL | API |
|---|---|---|---|
| Busca | the placeholder becomes "Buscar por código, placa, nome ou documento"; the search also finds the manual number ("M-12", and "12") and the "Nº do documento de origem" (AC-5, AC-16) | `busca` | `search` |
| **Origem** (new) | `Select`, "Origem: Todas", options "Todas", "Balança" (`scale`), "Manual" (`manual`); default Todas. It is **one of "Mais filtros"** (6.26), beside "Balança"; the three main filters (Período, Situação, Sentido) do not change. Counts in "Filtros (n)" and makes a chip "Origem: Manual" with an `X` | `origem` | `origin` |
| Balança | with "Origem: Manual" it is **disabled** with the helper "Tickets manuais não têm balança." and its value is cleared (a scale filter never returns a manual ticket, so the combination would only give an empty list). It stays as today for "Todas" and "Balança" | `balanca` | `scale_id` |
| Na balança | the filter of `ticket-scale-status.md` is disabled the same way with "Origem: Manual" | | |
| Every other filter | `Sentido`, `Produto`, `Parceiro`, `Situação`, `Correção`, `Período` work on manual tickets as they are (AC-16). "Pesagem avulsa: Só avulsas" never returns a manual ticket | | |

"Limpar filtros" clears Origem too. The list opens on "Últimos 7 dias": a retroactive manual ticket is found by the number in the search together with "Todo o período", and the form takes the person to the ticket itself after saving.

No mark "Possível duplicado" on both tickets (S4, replaced by the user on 2026-12-29): the later of a typed and a weighed ticket of the same load waits for a person, "Conferir duplicado" (`ticket-do-not-post.md`).

### Row menu

| Item | For a manual ticket |
|---|---|
| Ver ticket, Corrigir, Relançar no estoque, Desfazer lançamento, Ver movimento, Ver histórico, Remover | the same conditions as today |
| Marcar como avulsa / Desmarcar pesagem avulsa | **not shown** (AC-11) |

### States added to the list

| State | What the user sees |
|---|---|
| Empty, "Origem: Manual" with the default period | `Empty`, icon `PenLine`, title "Nenhum ticket manual neste período", text "Os tickets que você digitar à mão aparecem aqui. Escolha um período maior para ver mais.", buttons "Novo ticket manual" (who may create) and "Mudar o período" |
| Empty, a company with no scale | the existing `Empty` ("Nenhum ticket ainda") with a second button "Novo ticket manual" for who may create it, and the text "Cadastre a balança e ligue a automação a ela, ou digite um ticket manual." A company with no scale can have manual tickets (AC-21) |
| After a manual ticket is registered | none on the list: the person is taken to the ticket |

## 2. The ticket (`ticket.md`)

A manual ticket is the same page with the scale taken out and the typing put in.

### Header

| Part | Manual ticket |
|---|---|
| Breadcrumb and title | "Tickets / Ticket M-12", "Ticket M-12" (`<title>` "Ticket M-12 · {APP_NAME}") |
| Badges | direction, situation, **"Manual"**, and "Corrigido" when it applies; never "Avulsa" or the scale marks |
| Description | line 1, always: "Lançado manualmente por {nome} em {data hora}." ("Ex-membro" when `user_name` is `null` for a user who is no longer a member); line 2, only on a corrected ticket: "Corrigido em {data hora} por {nome}. Ver correções" (as today; a manual ticket is never "Corrigido pela balança") |
| Menu "Mais ações" | no "Marcar como avulsa"; the rest as today |

### Blocks that do not appear (AC-18)

The scale block, the redo notice, "Excluído na balança" and its decisions, the badges of `ticket-scale-status.md`, the row "Balança", "ID na balança" and "Pesagem avulsa" of "O ticket", the "Na balança" column and every "Vincular" or "Trocar vínculo" button of "Produto e participantes", and the "Aguardando vínculo" block with its "Falta:" list and the bell sentence (AC-2).

### The status block

The same table as `ticket.md`, with these changes:

| Situation | For a manual ticket |
|---|---|
| Fora do estoque | only the cause "peso final 0": "O peso final é 0 kg, então não há o que lançar. Se os pesos estão errados, corrija o ticket." (no avulsa, no missing product) |
| Aguardando vínculo | never |
| Recusado pelo estoque, `product_not_found` | "O produto do ticket não existe mais no estoque. Corrija o ticket, escolha outro produto e relance." Button "Corrigir ticket" (`default`) beside "Relançar no estoque" |
| `product_unit_not_kilogram` | "O produto do ticket não é medido em quilos. Corrija o ticket, escolha um produto em quilos e relance." "Corrigir ticket" |
| `application_required` | "Defensivo e fertilizante da companhia só saem por aplicação no talhão. Se for venda ou devolução ao fornecedor, corrija o ticket e informe o comprador; se foi usado na lavoura, registre a aplicação." "Corrigir ticket" |
| `owner_not_found` | "O produtor do ticket não existe mais no sistema. Corrija o ticket, escolha outro produtor e relance." "Corrigir ticket" |
| the others (`insufficient_stock`, `harvest_not_found`, `invalid`, any other) | as today; where today's text says "Vincule o código…", the manual wording is the one above |
| Esperando aprovação | "Este ticket foi digitado à mão. Ele só entra no estoque depois que um responsável aprovar." Buttons "Aprovar" (`default`) and "Recusar ticket" (`outline`) for the owner and `manual_ticket:manage`; for the others, "Peça ao dono ou a quem tem a permissão “Aprovar ticket manual”." No "Relançar no estoque" |
| Recusado na aprovação | "Um responsável recusou este ticket. Ele não entra no estoque.", "Recusado por" (name and time), "Motivo", "Quando alguém corrigir o ticket, ele volta a esperar aprovação."; "Aprovar" for who may |
| Lançamento desfeito | as today. When it changed after the approval, one more line: "O ticket mudou e precisa de aprovação. Falta relançar: só depois disso um responsável pode aprovar." |
| No estoque, Aguardando o estoque, Desfazendo | as today |

### New section "Lançamento manual" (AC-17)

Right under the status block, before "O ticket". A `dl` of `LabeledValue`:

| Label | Content | API field |
|---|---|---|
| Lançado por | the person's name; "Ex-membro" when the user is no longer a member | `manual.created_by_name` |
| Lançado em | `DateTime` | `created_at` |
| Motivo | the reason's words ("Balança fora do ar", "Pesado em outra balança", "Ticket antigo em papel") or, for "Outro", "Outro: {texto}"; "Não informado" when nobody gave one (the API keeps `other` with that text; BAL-43) | `manual.reason`, `manual.reason_text` |
| Nº do documento de origem | the text, or "—" with the hidden text "não informado" | `manual.source_document` |
| Aprovado por | the name and the time, only on an approved ticket | `manual.approval` |

The reason's text and the plates are personal fields: they are on this page only, never in a toast or a live message.

### "O ticket", "Pesos", "Descontos", "Produto e participantes"

| Part | Manual ticket |
|---|---|
| O ticket | "Número" (M-12), "Sentido", "1ª pesagem", "2ª pesagem" (when the 1ª was left empty it shows the same time as the 2ª, as the API stores it) and "Nota", as in `ticket.md`; the plates are in "Transporte" as in `ticket-scale-status.md` |
| Pesos | as today (bruto, tara, líquido, descontos "0 kg", final, the badge "Peso do estoque"). The "Sacas" column follows the product's category |
| Descontos | as today, with the five fixed kinds; "Medido" is always empty |
| Produto e participantes | columns "Papel" and "No sistema" only: the product's and the partner's names as links (`/estoque/produtos/{id}`, `/parceiros/{id}`, with the read permissions), "Estoque da companhia" for the producer's own stock, "Parceiro removido" / "Produto removido" in `text-muted-foreground` when the record is gone; no "Sem vínculo" and no action column. The hidden `caption` stays "Produto e participantes do ticket" |

### Dialogs

| Dialog | Manual ticket |
|---|---|
| Aprovar | `ConfirmDialog` "Aprovar o ticket manual M-12?": what the stock records, and the product, producer, customer, date, plates, weights, discounts and, only for grain, harvest to check against the paper. On an exit, who has `stock_balance:read` also sees "Saldo hoje" (of the harvest chosen for the ticket, or of sem safra; when the stock chooses, what it takes from: sem safra and the harvests that began by the day of the weighing, as "Saldo hoje, safras começadas até a pesagem", or, without `harvest:read`, "Saldo hoje, todas as safras") and "Depois desta saída", with "(negativo)" below zero, or, for a product of the company that isn't grain, which the stock refuses, "Falta saldo: o estoque vai recusar até a entrada ser lançada.": they are read as the window opens ("Carregando…"; "Não foi possível ler o saldo agora." when it fails) and never hold "Aprovar". `POST /manual-tickets/{id}/approve`. Toast "Ticket M-12 aprovado e enviado ao estoque." or, when it stops elsewhere, "Ticket M-12 aprovado. Situação do ticket: Conferir duplicado." |
| Recusar ticket | `ConfirmDialog` "Recusar o ticket manual M-12?" with "Motivo da recusa", required. `POST /manual-tickets/{id}/refuse`. Toast "Ticket M-12 recusado." |
| Both, answered 409 `conflict`, 422 `manual_ticket_not_waiting` or 404 | the message in the dialog, only "Fechar", and the page reads the ticket again. After deciding, focus goes to the situation's heading |
| Aprovar, answered 422 `manual_ticket_harvest_closed` or `ticket_note_has_purchase` | the API's message stays in the dialog, with the buttons |
| Desfazer lançamento | as today |
| Relançar no estoque | as today (the safra picker, the weight line, the approval line of `ticket.md`) |
| Remover | text "Ele sai da lista de tickets e nunca entra no estoque. O número M-12 não será usado de novo. Esta ação não pode ser desfeita." (the sentence about the scale not sending it again is a scale ticket's); the rest as today |
| Marcar como avulsa | not offered |

### States

As in `ticket.md`; the not-found state is the same ("Registro não encontrado"). A manual ticket never waits for a link, so the page never polls for one; it still waits for the stock (6.13).

## 3. The correction (`ticket-correction.md`)

A manual ticket is corrected with the same page, the same reason, the same "Corrigido" mark, and the same locking by the stock (AC-14). It changes where the scale's codes were, and in the limits.

### Fields that change

| Field | Manual ticket |
|---|---|
| Código do ticket | **not a field**: "Número M-12" as a `LabeledValue` with the helper "O número é do sistema e não muda." |
| Nº do documento de origem (opcional) | `Input`, at most 60 characters, free in every situation (it does not move the stock); API `source_document` (ADR 0049 D12) |
| Motivo do lançamento manual | never corrected (ADR 0049 D12): shown as a `LabeledValue` under the heading "Ticket" ("Lançado em {data}: Pesado em outra balança"; for "Outro" only the words "Outro", the text stays on the ticket's page; without a reason, "Não informado"), so the person sees why the ticket exists while changing it |
| Placa do cavalo | free always. A ticket that has one keeps one (BAL-43): the label has no " (opcional)", the plate changes, and left empty the API's "Informe a placa do cavalo." shows under the field. An old ticket typed without a plate keeps " (opcional)" and is corrected as it is |
| Sentido, Peso bruto, Tara, 1ª e 2ª pesagem, Placas da carreta | as today, locked the same way while the ticket is in the stock; the trailer plates are **at most 5** (the "Adicionar placa da carreta" button is disabled at 5, with "No máximo 5 placas da carreta.") |
| Produto | `ProductCombobox` (kilograms only, as in the form), **required** (not clearable); moves the stock, so locked while it is in the stock. The messages: "Escolha o produto." · "O ticket só aceita produto medido em quilos." |
| Produtor | `PartnerCombobox` with "Estoque da companhia" first; required; locked in the stock |
| Cliente | `PartnerCombobox`, clearable; locked in the stock |
| Transportadora, Motorista, Cerealista | `PartnerCombobox`, clearable; free always |
| Descontos | the five percentages of `ticket-manual-form.md`, under the weights, on an Entrada only; locked with the weights while the ticket is in the stock, as one value ("Umidade 4%, Impureza 1%"). Changing a weight shows the new kilograms at once. A ticket changed to Saída loses its discounts, and the summary says so |
| Pesagem avulsa | **absent** (AC-11) |

The pickers never say "código", "Sem vínculo", or "Vincular": they pick records (6.12), and the placeholders are "Escolha o produto", "Escolha o produtor", "Escolha o cliente", "Escolha a transportadora", "Escolha o motorista", "Escolha a cerealista". Without `product:read` or `partner:read` the picker is replaced by the current value and "Você não tem permissão para ver os produtos." (or "os parceiros."), as 6.12 says. The names in the summary of "O que vai mudar" are the registry's: "Produtor: de João da Silva para Magno." (no "código"). The field registry of `ticket.md` gains `source_document` = "Nº do documento de origem".

### Limits and the date

| Rule | Behavior |
|---|---|
| Gross weight above 100.000 kg | error under Peso bruto: "O peso bruto não pode passar de 100.000 kg."; the save does not go |
| Gross weight from 60.000 kg inclusive, **when the weight is one of the fields the person changed** | on "Salvar correção" (or "Salvar e relançar") the same `ConfirmDialog` as the form: title "Confirmar o peso bruto de 62.300 kg?", text "O peso bruto é de 60.000 kg ou mais. Confira se você não digitou um número a mais. O limite é 100.000 kg.", buttons "Voltar" and "Confirmar e salvar"; the request carries `weight_confirmed: true`. A correction that leaves the gross weight alone (a plate, a driver) never asks and never sends it (ADR 0049 D7.3). If the API answers 422 `weight_confirmation_required` anyway, the dialog opens |
| A weighing after now | "A data da pesagem não pode ser depois de agora." under the field (same rule as creating; the ADR states it for creating, so this is Q-M6) |
| Closed safra | not designed for corrections until the user answers Q-A1 (ADR 0049; I recommend yes, with the same text and a button "Mudar a data" in the page's `Alert`) |
| Duplicate warning | not on a correction: the spec puts it on creating only |

### What stays as it is

The notice by situation, the unlocking after "Desfazer lançamento", the summary and its live count, "Salvar e relançar", the 422/404/409 rows (with "Algum cadastro deixou de existir: o produto ou um parceiro. Escolha de novo." in place of the one about codes), "Atualizar o ticket", read-only mode, and the accessibility notes. The body of `PATCH /tickets/{id}` carries, for a manual ticket, `product_id`, `partners` (each role a partner id or `null`), `own_stock`, `source_document`, and `weight_confirmed` in place of alias ids; `scale_code` and `third_party` are refused by the API, so the page never sends them (ADR 0049 D12).

## Acceptance criteria covered

From `docs/product/features/manual-ticket.md`:

| AC | Where |
|---|---|
| AC-5 (number, document number, searchable) | the row, the search, "Número" and "Nº do documento de origem" in the ticket |
| AC-7 (the reason, seen later) | "Lançamento manual" in the ticket |
| AC-11 (no avulsa) | no menu item, no mark, no checkbox in the correction |
| AC-14 (corrections like a scale ticket's, by registry records; the weight limits) | section 3 |
| AC-15 (revert, repost, remove, purge: the same) | the status block and the dialogs, with the manual wording of the remove |
| AC-16 (mark "Manual", filter by origin, search, the other filters) | section 1 |
| AC-17 (who, when, the reason, the document number) | the description line and "Lançamento manual" |
| AC-18 (outside every scale flow) | "Blocks that do not appear", the disabled "Balança" filter |
| AC-24 (existing tickets read as "Balança") | a scale ticket has no mark and is unchanged; "Origem: Balança" finds all of them |

Not a screen: AC-19 (other modules read it as a ticket), AC-20 (audit), AC-21 (export), AC-22, AC-23.

## Open points

- Q-A1 (ADR 0049): whether the closed-safra refusal also holds on a correction and on a person's repost. Q-M6: whether the no-future-date rule holds on a correction.
- The API names of this file are the ADR's (proposed) and wait for the built contract.
- Slice S3 (the attachment: a block "Foto ou PDF do ticket" in "Lançamento manual" and an optional field in "Mais dados" of the form) adds to these places and is not designed.
