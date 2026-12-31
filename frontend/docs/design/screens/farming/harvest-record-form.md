# Registrar ou editar colheita

**Routes:** `/lavoura/colheitas/nova` (register; optional `?plantio={id}` or `?safra={id}`; `plantio` wins when both come) and `/lavoura/colheitas/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the office clerk or the farm manager typing the loads from the cerealista's tickets, many in a row during the harvest; the owner · **Permission to open:** owner or `field_harvest:create` (new), `field_harvest:read` (view), `field_harvest:update` (edit); removing needs `field_harvest:delete`; the pickers need `harvest:read`, `field:read`, and `partner:read` · **Company kind:** farm only

Rules: `backend/crates/farming/docs/harvest-records.md` (HarvestRecord, Usecases, Routes, Errors), `backend/crates/farming/docs/costs-and-yield.md` (the figures). Feature: `docs/product/features/fields.md` (F9, F10, F12; slice 4: AC-24, AC-26, AC-27). Contract: `POST /harvest-records`, `GET /harvest-records/{id}`, `PATCH /harvest-records/{id}` (`farming_harvest_record_register`, `_get`, `_update`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.3, 6.12, 6.20 (steps), 7.2, 7.5, 8, 9.

## Purpose

Type one load of a talhão's harvest from the cerealista's ticket: which talhão, which day, where it went, the ticket's code, and the two weights. A total for a whole talhão is just one record. The record does not touch the stock.

During the harvest the same person types many tickets in a row, for the same talhão, the same day, and the same destination. So the form is built for that: the first step holds what repeats, the second holds what changes with each ticket, and "Registrar e adicionar outra carga" keeps the first and returns to the second.

**The two weights are the ticket's**: the *peso líquido* (before the discounts) and the *peso final* (after the moisture and impurity discounts). The productivity and the cost per saca use the peso final; the peso líquido is kept beside it.

## Layout: the steps

The new record has 8 questions (safra, talhão, data, destino, código do ticket, peso líquido, peso final, and the notes), so it is a step form (6.20) with **two steps and no review**: the second step already shows what the form works out (the discount and the sacas), and a form with two data steps has no `Conferir`.

| # | Step | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | De onde e para onde | Safra · Talhão · Data da colheita · Destino (opcional) | always | `planting_id`, `harvested_on`, `destination_id` |
| 2 | A carga | Código do ticket (opcional) · Escolher ticket da cerealista · Peso líquido · Peso final · Observações (opcional) | always | `ticket_code`, `ticket`, `net_grams`, `final_grams`, `notes` |

- **`formId`** `colheita`, **`draftVersion`** 1. No field is `sensitive`.
- **`?safra={id}`** (from "Registrar colheita" on the list, `harvest-records.md`) only chooses the initial safra; the talhão stays empty, so `hasPreset` is false and the form opens on step 1. `?plantio` wins: when both are present, the plantio's safra is used and `safra` is ignored. A `safra` that is `todas`, unknown, or not readable falls back to the default (the safra in progress), without an error. After registering, the person goes back to the list (`/lavoura/colheitas`), which opens on its default view.
- **`hasPreset`** is true when the URL has `plantio` (the plantio's page, `planting.md`, "Registrar colheita"). The preset answers the safra and the talhão; the date is today and the destination is optional, so step 1 is valid and the form **opens on step 2, "A carga"**.
- **"Registrar e adicionar outra carga"** (`another`): registers, shows the toast "Colheita registrada.", **keeps step 1** (safra, talhão, data, destino), clears step 2, and reopens on step 2 with focus on "Código do ticket". The `announcement` is "Colheita registrada. Formulário limpo para a próxima carga." For a different talhão or day, the person goes back to step 1 with `Voltar`; nothing else is lost.
- **Edit page:** one page with the two sections, `mode="page"` (6.20): "De onde e para onde" (the safra and the talhão as `LabeledValue`s with the line "O talhão e a safra não podem ser trocados. Para isso, remova a colheita e registre outra." (who can't do both steps, `field_harvest:delete` and `field_harvest:create` with `harvest:read` and `field:read`, reads "Para isso, peça a quem pode remover a colheita e registrar outra."), then "Data da colheita" and "Destino" as fields) and "A carga". "Remover colheita" is in the `PageHeader` (owner or `field_harvest:delete`).

Step 2, desktop:

```
+------------------------------------------------------------------+
| Colheitas / Registrar colheita                                   |
|                                                                  |
| Registrar colheita                                               |
|                                                                  |
| Etapa 2 de 2                                      [ X Cancelar ] |
| A carga                                                          |
| Talhão A · Soja 2025/26 · 02/04/2026 · Cerealista Boa Safra      |
|                                                                  |
| Código do ticket (opcional)                                      |
| [ 48213 ]                                                        |
| O número que está no ticket da cerealista. Um ticket que ela     |
| digitou à mão tem número próprio, que começa com M, diferente    |
| do papel.                                                        |
| Peso líquido                       Peso final                    |
| [ 18.000 ] [ kg v ]                [ 17.460 ] [ kg v ]           |
| Antes dos descontos.               Depois dos descontos. É por   |
|                                    ele que contamos as sacas.    |
| Descontos: 540 kg · Peso final: 291,00 sc                        |
| Observações (opcional)                                           |
| [____________________________________________]                  |
|                                                                  |
| [ Voltar ]    [ Registrar e adicionar outra carga ] [ Registrar colheita ] |
+------------------------------------------------------------------+
```

The context line at the top of step 2 repeats the answers of step 1 as text ("Talhão A · Soja 2025/26 · 02/04/2026 · Cerealista Boa Safra"), so the person types the weights knowing for what.

Phone (360 px): one column; the two weights stacked, each with its unit, 44 px; the sticky bar has "Voltar" and "Registrar colheita"; "Registrar e adicionar outra carga" is an `outline` button, full width, as the last element of the content above the bar (6.20). The numeric fields use `inputMode="decimal"`.

## Components

`StepForm` (6.20), `PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `PlantingPicker` (the safra and the talhão, as in `application-form.md`), `DateInput`, `PartnerCombobox` (the cerealistas first), `Input`, `QuantityInput`, `Textarea`, `Button`, `ConfirmDialog` (`simple`), `LabeledValue`, `Alert`, `Spinner`, `Skeleton`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Safra | `HarvestSelect` (any crop) | yes | the safra in progress that started last, else the latest; the plantio's safra with `?plantio=`; the safra of `?safra=` (a safra id) when there is no `plantio` | "Escolha a safra." | (filters the talhões; not sent) |
| Talhão | `PlantingCombobox` of the chosen safra (`application-form.md`); changing the safra clears it | yes | empty; the plantio with `?plantio=` | "Escolha o talhão." · from the API: `field_removed` | `planting_id` |
| Data da colheita | `DateInput` | yes | today | "Informe a data da colheita." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." | `harvested_on` |
| Destino (opcional) | `PartnerCombobox` with the cerealistas first (`typeFirst="grain_merchant"`, 6.12, texts in `system/patterns-pickers.md`): where the grain went; placeholder "Escolha o parceiro", clear option "Sem destino" | no | empty | none | `destination_id` |
| Código do ticket (opcional) | `Input`, text, max 200 characters, `autocomplete="off"`, `inputMode="text"`; helper "O número que está no ticket da cerealista. Um ticket que ela digitou à mão tem número próprio, que começa com M, diferente do papel." | no | empty | "Use no máximo 200 caracteres." | `ticket_code` |
| Peso líquido | `QuantityInput` with the unit `Select` "kg" (default) or "sc"; up to 3 decimals in kg, 2 in sc (7.2); helper "Antes dos descontos." | yes | empty | "Informe o peso." · "O peso deve ser maior que zero." · "Use até 3 casas decimais." (2 for sc) · "Quantidade grande demais. Confira o número." | `net_grams` (grams) |
| Peso final | `QuantityInput` as above; helper "Depois dos descontos. É por ele que contamos as sacas." | yes | empty | "Informe o peso." · "O peso deve ser maior que zero." · "O peso final não pode passar do peso líquido." (also the API's message) | `final_grams` (grams) |
| Observações (opcional) | `Textarea`, 2 rows, no limit shown (10.000 at most) | no | empty | "Use no máximo 10.000 caracteres." | `notes` |

- **"Escolher ticket da cerealista"** (`outline` button under "Código do ticket", in both forms) opens the dialog of "The ticket dialog" below. With a ticket chosen, the text "Ticket da cerealista: {cerealista} · ticket {código} · {data} · líquido {peso} · final {peso}" and the button "Tirar a ligação com o ticket", which keeps the date, the code, and the weights and puts focus on "Código do ticket". "Adicionar outra carga" clears it.
- **The conversion is exact:** kg × 1.000 = g; sc × 60.000 = g (2 decimals keep it whole).
- **The line under the weights** is text: "Descontos: 540 kg · Peso final: 291,00 sc" (peso líquido minus peso final, and the final weight in sacas). It appears once both weights are valid and updates politely, at most once per second. It makes a swapped or mistyped weight visible before saving (the final higher than the net shows the refusal instead). With the final above the net the line is replaced by the error of "Peso final".
- The unit choice ("kg" or "sc") of each weight is kept for "adicionar outra carga" (the clerk who types in sacas keeps typing in sacas).
- Before sending, the notes follow the cleaning rule of `application-form.md` (line breaks become one space).
- A talhão whose plantio is in a safra whose period does not contain the date is **not** refused: the module has no such rule.

## The ticket dialog

`Dialog` "Escolher ticket da cerealista", with the text "São os tickets de entrada da fazenda na cerealista vinculada. Escolher um preenche a data, o código e o peso que falta dele. Nada é salvo antes de você confirmar." Two `DateInput`s, "Pesado de" and "até" (the last 30 days), and one section per linked cerealista, with one button per ticket: "Ticket {código} · {data} · {produto}", "Líquido {peso} · Final {peso}", and, per other colheita that took of it, "Já usado: líquido {peso} · final {peso} · colheita de {data} · {talhão} · {safra}" ("Já está em outra colheita" for who has no `field_harvest:read`). Choosing one closes the dialog, returns focus to the button, and a polite status says "Ticket escolhido. A data, o código e os pesos foram preenchidos." The weights may be changed after: one ticket may be split between talhões.

The weights filled are what the other colheitas left of the ticket (the colheita being edited doesn't count). An `Alert` warning under the linked ticket, with the same "Já usado" lines, says which case it is; the polite status repeats its first sentence:

| Case | Weights | Text |
|---|---|---|
| Part is used | what is left | "Parte deste ticket já está em outra colheita. Preenchemos só o peso que falta." |
| Nothing is left | empty | "Todo o peso deste ticket já está em outra colheita. Confira antes de digitar o peso." |
| Used, and the person has no `field_harvest:read` | empty | "Este ticket já está em outra colheita. Digite só o peso desta carga." |

| State | Text |
|---|---|
| No linked cerealista | "Nenhuma cerealista está vinculada a esta fazenda." |
| No `ticket:read` in the cerealista | "Você não tem permissão para ver os tickets desta cerealista. Peça ao dono da cerealista, ou preencha a colheita à mão." |
| The farm's partner removed there | "O cadastro da fazenda nesta cerealista foi removido." |
| The farm's partner has another document there (`document_mismatch`) | "O cadastro da fazenda nesta cerealista está com outro documento." |
| No ticket in the period | "Nenhum ticket neste período." |
| More than 100 | "Mostramos só os 100 mais novos. Diminua o período para ver os outros." |
| The end before the start | "A data final não pode ser antes da inicial." |
| Failed | the error `Alert` with "Tentar de novo" |

In the saved colheita (edit and read-only), an `Alert` warning when the ticket is different now: "A cerealista corrigiu este ticket depois. Nada mudou nesta colheita. Para usar os dados novos, escolha o ticket de novo." or "Este ticket não está mais entre os da fazenda na cerealista. Nada mudou nesta colheita." Contract: `GET /harvest-records/grain-merchant-tickets?weighed_from=&weighed_to=` (`farming_grain_merchant_ticket_list`); `ticket: { grain_merchant_id, id }` in the `POST` and the `PATCH`, `null` to unlink.

## Actions

| Action | What it does | Call |
|---|---|---|
| Continuar | checks step 1 and goes to step 2 | none |
| Registrar colheita (submit; Enter, not in the notes) | on 201: toast "Colheita registrada.", back to `/lavoura/colheitas` (or to the plantio's page when the form came from `?plantio=`) | `POST /harvest-records` `{ planting_id, harvested_on, net_grams, final_grams, destination_id?, ticket_code?, notes? }` (`farming_harvest_record_register`) → 201 with the record |
| Registrar e adicionar outra carga | registers, shows the toast, keeps step 1, clears step 2, and reopens on step 2 | `POST /harvest-records` |
| Salvar (edit) | sends only what the person changed since the page opened, so a change someone else saved meanwhile stays; a ticket chosen now always goes, with its date, code and weights, even with the same data as the linked one, so it never mixes with one that someone else chose meanwhile; toast "Alterações salvas."; back to the list | `PATCH /harvest-records/{id}` (`farming_harvest_record_update`); `planting_id` cannot change (400 `bad_request`) |
| Remover colheita (edit, `field_harvest:delete`) | the confirmation of `harvest-records.md`; toast "Colheita removida." and back to the list | `DELETE /harvest-records/{id}` (`farming_harvest_record_remove`) |
| Cancelar | `ConfirmDialog` "Descartar as alterações?" when the form is dirty (6.20 / 6.3); a new one without `field_harvest:read` who didn't come from a plantio goes to `/`, and the list in the breadcrumb is not a link | none |

**Confirmations** (`ConfirmDialog`, `default`; "Voltar" returns to the form with everything typed and saves nothing; once per load, also with "Registrar e adicionar outra carga"):

| When | Title | Text | Confirm |
|---|---|---|---|
| the peso líquido, new or changed, is 60.000 kg or more (asked before sending, or on 422 `weight_confirmation_required`) | "Confirmar o peso líquido de {peso} kg?" | "São {sacas} sc. O peso é de 60.000 kg ou mais. Confira se você não digitou um número a mais. O limite é 100.000 kg." | "Confirmar e registrar" / "Confirmar e salvar" (edit); sends `weight_confirmed: true` |
| 422 `ticket_code_confirmation_required` | "Este ticket já está em outra colheita" | the API's message, with the other one's date, talhão, and weight | the same buttons; sends `ticket_code_confirmed: true` |

After a lost answer, the same form sent again keeps its confirmations and doesn't ask twice; a changed form asks again. In edit, a peso líquido above 100 t saved before the limit is accepted while it isn't changed.

**Errors and where they go** (the `apiErrors` map of 6.20):

| Answer | Where it shows |
|---|---|
| 422 `invalid` with `field` `planting_id`, `harvested_on`, `destination_id` | step 1, under that field ("A data não pode ser no futuro." under "Data da colheita") |
| 422 `invalid` with `field` `net_grams`, `final_grams`, `ticket_code`, `notes` | step 2, under that field ("Informe o peso."; "O peso final não pode passar do peso líquido." under "Peso final") |
| 422 `field_removed` | step 1, under "Talhão": the API's message, "Este talhão foi removido." |
| 404 `not_found` with no `field` (the plantio or the destination was removed) | `"none"`: an `Alert` destructive **above the step form** (over the step indicator, so it shows on whichever step the person is on: the plantio and the destination are chosen in step 1, the 404 arrives when step 2 submits) with the API's message and "Atualizar listas"; it stays until the lists are refreshed or the form is left. In edit, the same `Alert` sits above the page sections, and a 409 `conflict` uses it too, with "Atualizar" |
| 403 `forbidden` | `"alert"`: destructive `Alert` at the top of step 2 |
| 409 `conflict` | toast; in edit, `Alert` with "Atualizar" |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; everything typed stays |

## States and texts

| State | What the user sees |
|---|---|
| Opening | step 1, or step 2 with a plantio in the URL |
| The plantio of `?plantio=` loading, or not read | as in `application-form.md`, "States and texts": what was typed is never erased; only the safra and the talhão are filled |
| Loading (edit) | the real title area, then skeleton blocks |
| A picker without permission | "Você não tem permissão para ver as safras." / "…os talhões." / "…os parceiros." (the destination is optional: the field is simply replaced by the text) |
| No talhão in the safra | "Nenhum talhão nesta safra." with the button "Adicionar plantio" (owner or `field:create`) |
| Submitting | "Registrando…" or "Salvando…" on the button; the step disabled |
| Not found (edit) | the not-found state (6.7), "Voltar para colheitas" |
| Read-only (edit without `field_harvest:update`) | `LabeledValue`s, `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", only "Voltar" (and "Remover colheita" for a member with `field_harvest:delete`) |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top of the last step, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the last step, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver colheitas", in another tab (only with `field_harvest:read`), and the button "Registrar outro"; what was typed stays |
| Restored draft | the notice of 6.20 |
| No permission | `ForbiddenState` |
| Not available (grain merchant) | `NotAvailableState` |
| Success | the toasts above; a member without `field_harvest:read` who didn't come from a plantio goes to `/`, which opens the first page he can read |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/harvest-records`. It is stored apart from the draft of the steps; both stay after a lost answer, also when the member leaves the form before it comes.
- "Registrar outro" after "Registrar e adicionar outra carga" clears the form for another, opened on the first step with a required question empty; otherwise it goes to the colheitas, or to the plantio it was opened from.
- Only registering takes a key; saving a change of a colheita keeps its answers.
- A repeated one after "Registrar e adicionar outra carga" says "Este registro já tinha sido salvo. Nada foi duplicado. Formulário limpo para a próxima carga."
- After a lost answer or an earlier record the colheitas, the costs of the plantios and the comparison are read again.

## Responsive

As described under Layout. 360 px: one column, 44 px fields, the sticky bar; the pickers open as bottom sheets (6.12).

## Accessibility

- Every field has a visible label and its helper tied by `aria-describedby`; the unit `Select`s have the hidden labels "Unidade do peso líquido" and "Unidade do peso final".
- The line "Descontos… Peso final…" is polite live text. The step change announces "Etapa 2 de 2: A carga" (6.20).
- After "Registrar e adicionar outra carga" focus lands on "Código do ticket" and a polite status says "Colheita registrada. Formulário limpo para a próxima carga. Etapa 2 de 2."
- The context line of step 2 is text before the first field, so a screen reader reads it with the step's `h2`.
- After a lost answer or an earlier record, focus goes to the `Alert`, and "Ver colheitas" says that it opens in another tab.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-24** (loads typed with date, the cerealista's ticket code, peso líquido and peso final, and the destination; the sum of 871.200 kg of peso final shows 14.520,00 sacas on the plantio), **AC-26** (a peso final above the peso líquido, a weight of zero or below, a date in the future: the messages under the fields), **AC-27** (step 1 has, under its title, the line "Aqui é só o registro: a colheita não muda o estoque."), **AC-29** (`field_harvest:create`, `:update`, `:delete`).

## Open points

- Whether the destination should be required once the farm sells only to a few cerealistas is left as the module has it: optional.
- The unit kept between "adicionar outra carga" is the screen's choice, not a rule.
