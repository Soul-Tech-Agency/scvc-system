# Nota do produtor e impostos de uma compra

**Route:** `/comercial/compras/{id}/impostos` · **Layout:** App · **Users:** the grain buyer and the financial clerk (a producer who contributes on payroll was registered with the Funrural, or the other way around), the owner · **Permission to open:** owner or `purchase:update`; reading the purchase needs `purchase:read`; the list of taxes needs `withholding_tax:read`; the parcelas of a conta with several need `title:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/withholdings.md` (Withholding on a purchase, Changing them, Undoing, Errors), `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Purchase, purchase update), `backend/crates/finance/docs/stock-and-pricing.md` (Registering a purchase, Titles), `docs/product/features/purchase-tax-withholding.md` (AC-5, AC-8, AC-9, AC-12, AC-23). Patterns: `design-system.md` 6.3, 6.14 (parcelas), 7.1, 7.3, 8, 9.

## Purpose

Fix which taxes a purchase withholds, after it was registered: turn the Funrural off for a producer who pays it on payroll, or add a tax that was forgotten. It is the only way to change them: a purchase's price is never edited, but its taxes can change while its conta a pagar has no baixa.

What the page makes clear, because it moves money:

- The producer's conta is the **net value** (the purchase minus the taxes), so changing the taxes changes what he is paid.
- With **one parcela**, it keeps its due date and takes the new value. With **several**, the person gives the new parcelas, and they must add up to the new net.
- Each month's conta to the government grows or shrinks by the difference, and a month already paid with this withholding cannot be lowered (`withholding_month_settled`): the clerk settles that with the accountant first.
- A **Sem preço** purchase can have its taxes chosen before it is priced: the amounts are worked out when the price is defined (AC-9).

It is an edit page (6.20): one page, no steps, no draft.

The title, the button and the messages name both things, the note and the taxes, because "Informar se há nota" and "Mudar os impostos retidos" open this same page.

The page also says **whether the purchase has a producer's note** (user, 2026-12-29, FIS-P1), under the same rules as the taxes: while the producer was not paid. A purchase registered before the question existed opens with nothing chosen, and stays without an answer when only its taxes change.

## Layout

A priced purchase whose conta has two parcelas (gross R$ 30.000,00, the Funrural at 1,63% turned off):

```
+------------------------------------------------------------------+
| Compras de grão / Compra de Soja / Nota do produtor e impostos   |
|                                                                  |
| Nota do produtor e impostos da compra de Soja                    |
| Pedro · 10/03/2026                                               |
|                                                                  |
|   Valor da compra         R$ 30.000,00                           |
|   Retido hoje             Funrural · 1,63% · R$ 489,00           |
|   A pagar ao produtor     R$ 29.511,00                           |
|                                                                  |
| A compra tem nota do produtor?                                   |
| (•) Sim, tem nota                                                |
| ( ) Sim, a nota ainda vai chegar                                 |
| ( ) Não tem nota                                                 |
|                                                                  |
| Impostos retidos nesta compra                                    |
| [ ] Funrural · 1,63%                                             |
|     Padrão do produtor: retido na nota.                          |
| [ ] Imposto B · 0,20%                                            |
|                                                                  |
|   Valor retido            R$ 0,00                                |
|   A pagar ao produtor     R$ 30.000,00                           |
|                                                                  |
| Parcelas                                                         |
| A conta a pagar a Pedro tem 2 parcelas. Com estes impostos ela   |
| passa a ser de R$ 30.000,00: ajuste as parcelas para fechar.     |
| ...InstallmentsField (6.14), expected total R$ 30.000,00...      |
| (!) Faltam R$ 489,00 para fechar o valor.                        |
|                                                                  |
| O imposto do mês, que a companhia paga ao governo, sobe ou desce |
| junto com esta mudança.                                          |
|                                                                  |
|                              [ Cancelar ] [ Salvar ]             |
+------------------------------------------------------------------+
```

`max-w-3xl`. The first `dl` is what the purchase has now; the second `dl` is what it will have, worked out on the screen as the backend does (each tax is `gross × rate ÷ 10.000`, rounded half up to the cent, on its own; the net is the gross minus the amounts). The block "Parcelas" appears only when the purchase is priced and its conta has more than one parcela; with one, a single line replaces it: "A parcela de R$ 29.511,00, que vence em 10/03/2026, passa a ser de R$ 30.000,00 e mantém o vencimento." A purchase that is **Sem preço** has no conta and no amounts: the two `dl`s show "Sem preço ainda" and the line "O valor retido é calculado quando o preço for definido." replaces the second one.

Phone (360 px): the `dl`s stack; the checkboxes are 44 px rows; each parcela is a block (6.14); `FormActions` is the sticky bottom bar.

## Components

`PageHeader` with `Breadcrumb`, `LabeledValue` (`dl`), `RadioField`, `FieldSet` with a group of `Checkbox` (`WithholdingTaxesField`, below), `InstallmentsField` (6.14), `Alert`, `Money`, `FormActions`, `ConfirmDialog` (`simple`, leaving a dirty form), `Skeleton`, `Spinner`.

## The field of taxes (`WithholdingTaxesField`)

Local to `features/finance`; the purchase form (`purchase-form.md`) uses the same one. A `FieldSet` whose legend is "Impostos retidos nesta compra", with one `Checkbox` per **active** tax (`GET /withholding-taxes?per_page=100`, needs `withholding_tax:read`; the page keeps the active ones, and, among the inactive, only those the purchase already has):

- Each label is "{nome} · {percentual}%" and, under it in `text-muted-foreground`, where the starting choice came from: "Padrão do produtor: retido na nota." / "Padrão do produtor: na folha, não retido." / "Padrão do imposto: retido." / "Padrão do imposto: não retido." (a producer's own setting beats the tax's). The line is only information; the person can still check or uncheck.
- The starting selection in this page is **what the purchase has now** (its withholdings that are not canceled), not the producer's defaults.
- Opened by "Reter o imposto" (`?nota=sim`) while the purchase offers the tax of a note that arrived late (`late_note.case` is `offer`), the page starts with "Sim, tem nota" and the producer's defaults, as if chosen by hand (`missing-notes.md`, section 3).
- An **inactive** tax that the purchase already withholds is a checkbox too, **checked**, listed after the active ones, with the line "Inativo: não é retido em compras novas. Esta compra já o retém e pode continuar com ele." The API keeps an inactive tax that the purchase already has when its taxes change (Q114, decided), so the clerk who only adds a tax loses nothing. The person can uncheck it; once saved without it, it is gone from the purchase and is not offered again, because an inactive tax that the purchase does **not** have is never listed and the API refuses to name one (`withholding_tax_inactive`).
- **The sum of the rates** of the checked taxes must stay below 100%: at 100% or more the field's error is "Os impostos retidos somam 100% ou mais do valor da compra." (the API's message), and the button stays enabled so the message can be read after submitting.
- Without `withholding_tax:read` the field is replaced by "Você não tem permissão para ver os impostos." and the page changes nothing. With the permission and no active tax, the line "Nenhum imposto ativo para escolher." takes the field's place and only the note can change.

## Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| A compra tem nota do produtor? | `RadioField`: "Sim, tem nota", "Sim, a nota ainda vai chegar", and "Não tem nota"; the first says nothing of where the note is, because an older purchase saved both as `with_note` | no | what the purchase has; nothing chosen for an old one | from the API: `invalid` on `producer_note` | `producer_note` (`with_note`, `note_to_come`, `without_note`), sent only when it changed |
| Confirmar que não haverá retenção de Funrural | the button of `purchase-form.md`, with its text; only with "Não tem nota" | yes, when shown | pressed when the purchase was saved without a note | "Confirme que não haverá retenção de Funrural." | none |
| Impostos retidos nesta compra | `WithholdingTaxesField`; hidden with "Não tem nota", which sends an empty list. From "Não tem nota" to "Sim, tem nota" it starts with the producer's defaults | no (none is a valid choice) | the taxes the purchase withholds now, active or not | "Os impostos retidos somam 100% ou mais do valor da compra." · from the API: `withholding_tax_inactive` ("O imposto {nome} está inativo e não é retido em novas compras.": a tax deactivated or removed while the page was open, and that the purchase did not have) | `withholding_tax_ids` (the whole list; empty when none) |
| Por que esta compra fica sem o imposto? | `WithholdingReasonField`: one line, no limit shown, right under the taxes, with "Pelo menos 10 caracteres. Os donos da companhia recebem um aviso com este motivo." Shown only while a tax the purchase has (or, from "Não tem nota" to an answer with a note, one the producer would have withheld) is unchecked; never with "Não tem nota", which is its own reason (user, 2026-12-29) | while shown | empty | "Diga por que esta compra fica sem o imposto." · "Escreva o motivo com pelo menos 10 caracteres." | `withholding_reason` (sent only while shown) |
| Parcelas (only a priced purchase whose conta has more than one) | `InstallmentsField` (6.14), expected total = the new net value; **not** in automatic mode: it starts with the conta's own parcelas (due date and value of each) and the sum line says what is missing | yes, adding up to the new net | the conta's parcelas | the messages of 6.14 · "A soma das parcelas deve ser igual a R$ 30.000,00." · from the API: `installments_total_mismatch` ("O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos).") | `installments[]` (`due_on`, `amount`) |

The request always names the whole list of taxes and, only when the conta has several parcelas, the new parcelas; with one parcela the API keeps its due date and takes the new value, so none is sent.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the purchase, the taxes, and, for a conta with several parcelas, the conta | `GET /purchases/{id}` (`finance_purchase_get`); `GET /withholding-taxes?per_page=100` (the page keeps the active ones and the inactive ones the purchase already has); `GET /titles/{title_id}` (only when `title_installments_count` is above 1) |
| Salvar (submit; Enter) | on 200: toast "Nota e impostos da compra atualizados.", back to the purchase's page, where the values, the conta, and the new status are read again; focus goes to the page heading | `PATCH /purchases/{id}` `{ producer_note?, withholding_tax_ids, installments? }` (`finance_purchase_update`); the purchase is `Pending`, or `Priced` with a conta that has no baixa |
| Cancelar | back to the purchase; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |

A save that changes nothing sends nothing and still shows the toast and goes back, as the other edit pages do.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; skeletons for the `dl`s and the checkboxes |
| Submitting | "Salvando…" on the button; the form disabled |
| The conta has a baixa | `Alert` warning at the top: "A conta a pagar desta compra já tem baixa, então a nota e os impostos não podem mudar. Estorne as baixas da conta para mudá-los." and the link "Ver a conta a pagar"; the fields are `LabeledValue`s and the only button is "Voltar" (the API refuses with `title_has_settlements`) |
| The purchase is Cancelada or Desfeita | `Alert` info: "Esta compra não aceita mais a mudança da nota e dos impostos.", and the only button is "Voltar" |
| 422 `title_has_settlements` (a baixa appeared meanwhile) | the same `Alert` warning, and the page reads the purchase again |
| 422 `withholding_month_settled` | `Alert` destructive at the top with the API's message ("O {imposto} de {mm/aaaa} já foi pago ao governo com esta retenção. Acerte com o contador antes de mudar os impostos desta compra."); nothing is saved and what was typed stays |
| 422 `withholding_tax_inactive` | under the group: the API's message; the taxes are read again |
| 422 `installments_total_mismatch` | under the sum line: the API's message |
| 422 `invalid` on `withholding_tax_ids` | under the group: the API's message ("Os impostos retidos somam 100% ou mais do valor da compra.") |
| 404 `not_found` (the purchase, or a tax) | the not-found state (6.7), "Voltar para compras"; a removed tax: `Alert` with the API's message and the taxes are read again |
| 409 `conflict` (the purchase or its conta changed at the same time) | `Alert` destructive with the API's message and "Atualizar", which reads the page again; what was typed is lost, and the `Alert` adds "Ao atualizar, o que você digitou se perde." |
| A conta with several parcelas and no `title:read` | `Alert` info: "Esta conta tem {n} parcelas e você não pode vê-las, então não dá para mudar a nota e os impostos por aqui. Peça a quem pode ver as contas." and the only button is "Voltar" |
| No permission | `ForbiddenState` |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toast above |

## Responsive

360 px as above. The checkboxes' helper lines wrap under each label; the sum line sits above the sticky bar, not hidden behind it (`scroll-margin`).

## Accessibility

- The group is a `fieldset` with its legend; each helper line is tied to its checkbox by `aria-describedby`. The two `dl`s are plain text; "Valor retido" and "A pagar ao produtor" (the new ones) update politely, at most once per second ("Valor retido R$ 0,00. A pagar ao produtor R$ 30.000,00.").
- The sum line of the parcelas is `role="status"` (6.14). The `Alert` of a baixa is `role="status"`; the refusal of the month is `role="alert"`.
- Focus after a failed submit goes to the first invalid control or to the `Alert`.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-5 (two taxes withhold each on the gross: R$ 450,00 and R$ 60,00, payable R$ 29.490,00) | the second `dl`, worked out as the backend does |
| AC-8 (rates together at 100% or more are refused) | the field's error and the API's message |
| AC-9 (a purchase registered unpriced with the Funrural computes it when priced) | the Sem preço case: the taxes are chosen now, the amounts later |
| AC-12 (turning the Funrural off on a priced purchase without a baixa recomputes the amounts; one parcela keeps its due date; several need new ones adding up to the new net; with a baixa, `title_has_settlements`) | the whole page: the parcelas block, the single-parcela line, and the locked state |
| AC-23 (once the month is paid, lowering it is refused: `withholding_month_settled`) | the `Alert` destructive and its sentence |

## Open points

- A purchase that withholds a tax deactivated later keeps it when its taxes change: decided (Q114), and the backend is implementing it. Until that ships, the API still refuses an inactive tax in the list, and the page shows the 422 `withholding_tax_inactive` under the group (the row of the states table).
- The sentence "O imposto do mês… sobe ou desce junto" has no amount: the purchase's response does not carry the month's conta. The list `withholdings.md` has the conta of each month.
