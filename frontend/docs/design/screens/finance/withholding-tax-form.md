# Cadastrar ou editar imposto retido

**Routes:** `/financeiro/impostos-retidos/impostos/novo` (register) and `/financeiro/impostos-retidos/impostos/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the owner, and members with the permission · **Permission to open:** `withholding_tax:create` (new), `withholding_tax:read` (view), `withholding_tax:update` (edit), `withholding_tax:delete` (remove); choosing the payee needs `partner:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/withholdings.md` (WithholdingTax, The due date, Changing the setting, The owners are told, Usecases, Errors), `docs/product/features/purchase-tax-withholding.md` (AC-1, AC-4, AC-11, AC-17), `docs/product/features/funrural-due-date.md` (AC-12, AC-18 to AC-23, DD-2, DD-5, DD-7, DD-9, DD-11). Patterns: `design-system.md` 6.3, 6.5, 6.12, 6.20 (a page: the count is below 6), 7.3, 8, 9.

## Purpose

Register a tax the company withholds from the producers, with the six things the module needs: its name, its percentage, whether new purchases start with it withheld, who it is paid to, the day of the month it falls due, and what to do when that day has no bank service (the **due date adjustment**, `due_day_adjustment`). Nothing else.

It is a **one-page form**: a new tax has 5 questions by the count of 6.20, because the adjustment is the **companion of the due day** ("a field with its companion counts 1 together") and sits right under it, preselected. So it has no steps. On edit there is one more, "Ativo". (If the adjustment were counted alone the form would have 6 and become two steps, "O imposto" and "Pagamento"; Q-F2.)

## Layout

```
+------------------------------------------------------------------+
| Impostos cadastrados / Novo imposto                              |
|                                                                  |
| Novo imposto                                                     |
|                                                                  |
| Nome                                                             |
| [ Funrural__________________________________ ]                   |
| Percentual                                                       |
| [ 1,63 ] %                                                       |
| Nas compras novas, este imposto começa                           |
| (•) Retido     ( ) Não retido                                    |
| Retido: a compra já começa com o imposto descontado. Você pode   |
| tirá-lo em cada compra e em cada produtor.                       |
| Pagar a                                                          |
| [ Receita Federal                                          v ]   |
| Quem recebe o que a companhia retém. Cadastre-o como parceiro    |
| se ainda não existir.                                            |
| Dia do vencimento                                                |
| [ 20 ]                                                           |
| Dia do mês seguinte em que a companhia paga o imposto. Se o mês  |
| não tiver esse dia, vence no último.                             |
| Se o vencimento cair em dia sem expediente                       |
| (•) Antecipar para o dia útil anterior                           |
|     Fim de semana, feriado nacional, Carnaval e Corpus Christi:  |
|     vence no dia útil antes. Ex.: dia 20 num domingo vence na    |
|     sexta, dia 18.                                               |
| ( ) Manter o dia, mesmo sem expediente                           |
|     O vencimento fica no dia, ainda que o banco esteja fechado.  |
|                                                                  |
|                        [ Cancelar ] [ Cadastrar imposto ]        |
+------------------------------------------------------------------+
```

`max-w-2xl`. In edit mode the title is the tax's name, "Remover imposto" is an `outline` destructive button in the `PageHeader` actions (owner or `withholding_tax:delete`), a checkbox "Ativo" is added after the due day, and an `Alert` (info) opens the form: "Mudar o percentual ou o favorecido vale para as compras novas e para os meses que ainda não existem. Mudar o dia ou o ajuste do vencimento também refaz a data dos meses já criados (veja abaixo). As compras que já retiveram este imposto guardam o que foi retido." The button is "Salvar".

**When the due day or the adjustment is changed (edit only)**, an `Alert` (warning, `role="status"`) appears right under the adjustment, as soon as either differs from the saved value, and goes away if the person puts it back:

```
| (!) Ao salvar, os meses deste imposto que nunca tiveram baixa  |
|     passam a vencer pela nova regra, mesmo os que você mudou   |
|     a data à mão. Os meses que já tiveram baixa (mesmo         |
|     estornada) e os divididos em parcelas ficam como estão.    |
|     Os donos vão receber um aviso desta mudança.               |
```

Saving then asks for a confirmation (`ConfirmDialog`, `simple`): title "Refazer os vencimentos dos meses?"; text "Os meses de {imposto} que nunca tiveram baixa passam a vencer pela nova regra, mesmo os que você mudou a data à mão. Os meses que já tiveram baixa, mesmo estornada, e os divididos em parcelas ficam como estão."; buttons "Voltar" and "Salvar e refazer". The dialog opens only when `due_day` or `due_day_adjustment` is in the changes to send (a name, rate, or "Ativo" change saves straight). Q-F1 asks whether the dialog is wanted on top of the `Alert`.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, `PercentInput` (7.3), `FieldSet` with `RadioGroup` (two options, twice: the default and the adjustment, both through `RadioField`), `PartnerCombobox`, `Input` (the day), `Checkbox` ("Ativo"), `Alert`, `FormActions`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `LabeledValue` (read-only mode).

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | `Input`, text, max 200 characters, `autocomplete="off"`; placeholder "Ex.: Funrural" | none | yes | empty; autofocus (new) | "Informe o nome do imposto." · "Use no máximo 200 caracteres." · from the API (409 `withholding_tax_name_in_use`, no `field`) under the field: "Já existe um imposto com este nome nesta companhia." | `name` |
| Percentual | `PercentInput` (7.3): decimal comma, up to 2 places, suffix "%", `inputMode="decimal"` | decimal | yes | empty | "Informe o percentual." · "Informe um percentual maior que 0 e até 100, com até 2 casas decimais." (the API's own message for 0, above 100, and more than 2 places, shown under the field) | `rate` (a decimal string with a dot, `"1.63"`) |
| Por que o percentual mudou? | the same `WithholdingReasonField` of `purchase-withholding-form.md`, right under Percentual, shown only when editing and while the percentage differs from the saved one (user, 2026-12-29) | text | while shown | empty | "Diga por que o percentual mudou." · "Escreva o motivo com pelo menos 10 caracteres." | `rate_reason` |
| Nas compras novas, este imposto começa | `RadioGroup`: "Retido" (`true`; "A compra já começa com o imposto descontado. Você pode tirá-lo em cada compra e em cada produtor.") and "Não retido" (`false`; "A compra começa sem o imposto. Você pode incluí-lo em cada compra e em cada produtor.") | none | yes | **none chosen** (new): the default decides the money of every later purchase, so the person chooses it; the current value (edit) | "Escolha como as compras novas começam." | `withheld_by_default` |
| Pagar a | `PartnerCombobox` (every partner, Q31) | none | yes | empty | "Escolha a quem o imposto é pago." | `payee_id` |
| Dia do vencimento | `Input`, text, `inputMode="numeric"`, whole number, `max-w-32`; letters are dropped as the person types | digits | yes | empty | "Informe um dia de 1 a 31." (empty, 0, above 31) | `due_day` |
| Se o vencimento cair em dia sem expediente | `RadioGroup` in a `FieldSet` (legend as written): "Antecipar para o dia útil anterior" (`previous_business_day`; "Fim de semana, feriado nacional, Carnaval e Corpus Christi: vence no dia útil antes. Ex.: dia 20 num domingo vence na sexta, dia 18.") and "Manter o dia, mesmo sem expediente" (`none`; "O vencimento fica no dia, ainda que o banco esteja fechado.") | none | yes | **"Antecipar para o dia útil anterior"** preselected (new), because the module's default is `previous_business_day`; the current value (edit) | "Escolha como ajustar o vencimento em dia sem expediente." (the API's message for `due_day_adjustment`, shown under the group; it cannot happen in the form, one option is always chosen) | `due_day_adjustment` (`previous_business_day`, `none`) |
| Ativo (edit only) | `Checkbox` "Ativo"; helper "Desmarque para parar de reter este imposto nas compras novas. As compras que já o retiveram continuam como estão." | — | no | checked | — | `active` |
| Por que o imposto deixa de ser retido? | the same `WithholdingReasonField`, under Ativo, shown only when editing and while "Ativo" is unchecked or "Retido" changed to "Não retido" against the saved tax (user, 2026-12-29, FIS-P5) | text | while shown | empty | "Diga por que o imposto deixa de ser retido." · "Escreva o motivo com pelo menos 10 caracteres." | `withholding_reason` |

- **The payee** is a partner, usually the Receita Federal registered as one; the helper says so. Without `partner:read` the field is replaced by "Você não tem permissão para ver os parceiros." and the submit stays disabled with an `Alert` (info), as 6.12 says; in edit the name shows as text (`payee_name`) and the payee is not sent unless the member can choose again.
- **Due day:** the conta of each month falls due on this day of the **next** month after the competência (the month of the nota fiscal); a month without it uses its last day (31 in April is 30/04). The helper under the field says it. Whether it moves when that day has no bank service is the adjustment below it.
- **The adjustment** uses the banking calendar of the module (Monday to Friday, national holidays, Carnaval, Corpus Christi; no state or city holidays, no 31/12: DD-10). The option texts name the days and give one example, and do not promise more. A due date never lands in the competence month itself (DD-6): this is not said on the form, because it only matters for day 1 to 3.
- **What a change reaches (DD-2, DD-5, DD-9, DD-11):** a change of the due day or the adjustment also redoes the dates of the months of this tax that never had a baixa, even a date the clerk moved by hand. It keeps the months that ever had a baixa (a reversed one counts) and the months divided into parcelas. A change of the payee reaches new months only. The `Alert` and the dialog above say it; the edit notice at the top says it in one sentence.
- **Who is told (DD-7):** a change of the day, the adjustment, or the payee sends the owners an e-mail and a WhatsApp. The screen says "Os donos vão receber um aviso desta mudança." and never that it arrived.
- **The percentage and the other values of a tax that already exists** may change at any time. The `Alert` of the edit mode says what the change reaches.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the tax | `GET /withholding-taxes/{id}` (`finance_withholding_tax_get`); 404 `not_found` also for a removed tax |
| Cadastrar imposto (submit; Enter) | on 201: toast "Imposto cadastrado.", back to `/financeiro/impostos-retidos/impostos` | `POST /withholding-taxes` `{ name, rate, withheld_by_default, payee_id, due_day, due_day_adjustment }` (`finance_withholding_tax_register`) → 201 with the tax. `active` is not sent: a new tax is active. `due_day_adjustment` is optional in the API; the form always sends the chosen value |
| Salvar (edit) | sends only the fields that changed (`due_day_adjustment` too); toast "Alterações salvas."; with the due day or the adjustment among them, the confirmation above comes first and the toast counts the months from the answer's `meta` (`months_recalculated` N, `months_kept` K): "Alterações salvas. Vencimentos refeitos em N meses." ("em 1 mês" for one), or "Alterações salvas. Nenhum vencimento precisou ser refeito." when N is 0; when K is above 0 it adds "K meses pagos ou parcelados mantiveram a data." ("1 mês pago ou parcelado manteve a data." for one). Example: "Alterações salvas. Vencimentos refeitos em 2 meses. 1 mês pago ou parcelado manteve a data." (the recalculation is in the same transaction as the update, so the toast is true when it shows); back to the list. A save that changes nothing sends nothing and still shows the toast | `PATCH /withholding-taxes/{id}` (`finance_withholding_tax_update`); an unknown field is a 400 `bad_request` |
| Remover imposto (edit) | the `simple` confirmation of `withholding-taxes.md`, with its field "Motivo" and the same `withholding_tax_in_use` handling; success: toast "Imposto removido." and back to the list | `DELETE /withholding-taxes/{id}` (`finance_withholding_tax_remove`) |
| Cancelar | back to the list; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the fields |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`rate`, `due_day`, `due_day_adjustment`, `name`); a field not in the form goes to an `Alert` at the top |
| Confirmation open (edit, due day or adjustment changed) | the `ConfirmDialog` above; "Salvar e refazer" shows "Salvando…" and both buttons are disabled; on an error the dialog closes and the error shows as in the rows above |
| Due day or adjustment changed, not yet saved (edit) | the warning `Alert` under the adjustment; it is not an error and does not block the save |
| Read-only, adjustment | "Se o vencimento cair em dia sem expediente: Antecipa para o dia útil anterior" or "Mantém o dia, mesmo sem expediente" |
| 409 `withholding_tax_name_in_use` (register and update; no `field`) | under "Nome", with the focus on it: "Já existe um imposto com este nome nesta companhia." |
| 409 `conflict` | `Alert` destructive at the top with the API's message and "Atualizar", which reads the tax again |
| Not found (edit) | the not-found state (6.7), "Voltar para impostos" |
| Read-only (edit without `withholding_tax:update`) | the fields as `LabeledValue`s (the rate as "1,63%", "Nas compras novas: Retido", the payee, "Vence no dia 20 do mês seguinte", the adjustment as "Antecipa para o dia útil anterior" or "Mantém o dia, mesmo sem expediente", the situation), `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and only "Voltar" |
| A picker without permission | "Você não tem permissão para ver os parceiros."; the submit stays disabled with an `Alert` (info) |
| No permission | `ForbiddenState` |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; the two options of "Nas compras novas" and the two of the adjustment are 44 px rows with their sentence under the label, wrapping (no truncation); the warning `Alert` and the confirmation (a bottom `Sheet`-style `ConfirmDialog` as 6.4 does on a phone, with "Salvar e refazer" first and full width) fit without scrolling the buttons out; `PercentInput` and the day are `max-w-32` and `inputMode="decimal"` and `numeric`; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side.

## Accessibility

- Every field has a visible label; the choice of the default is a `fieldset` with a legend and real radios, each option's sentence tied by `aria-describedby`. The percent sign and the word "do mês seguinte" are in the field's helper, which is tied by `aria-describedby`.
- The adjustment is a `fieldset` with the legend "Se o vencimento cair em dia sem expediente" and real radios, each sentence tied by `aria-describedby`; arrow keys move between the two. The warning `Alert` is `role="status"` (polite), tied to the group by `aria-describedby` too, so a reader hears it when the choice changes; it never takes focus. The confirmation moves focus to "Voltar" (the safe button) and returns it to "Salvar" on close. The warning is a word with the `AlertTriangle` icon, not color alone.
- After a failed submit, focus goes to the first invalid field. The `Alert` of the edit mode is read before the fields.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (register Funrural at 1,63%, retido por padrão, active, with the Receita Federal and day 20; a rate of 0, above 100, or with more than 2 places is `invalid` on `rate`; a day outside 1 to 31 is `invalid` on `due_day`; a repeated name is 409) | the fields and the states table |
| AC-4 (changing the rate does not change a purchase already registered) | the `Alert` of the edit mode |
| AC-11 (an inactive tax is not withheld; a tax some purchase withheld is deactivated, not removed) | "Ativo" and the removal in `withholding-taxes.md` |
| AC-17 (permissions) | the page opens by the permission of its mode; read-only without `:update` |
| funrural-due-date AC-12 (the form shows, next to the due day, "Se o vencimento cair em dia sem expediente" with "Antecipar para o dia útil anterior" by default and "Manter o dia, mesmo sem expediente") | the field "Se o vencimento cair em dia sem expediente". The feature spec writes the label "Dia de vencimento"; the screen keeps the existing "Dia do vencimento" |
| funrural-due-date AC-18 to AC-22 (a change recalculates the never-settled months, overwriting hand-moved dates, keeping the months that ever had a baixa and the split ones) | the warning `Alert` and the confirmation, which say it; the recalculation itself is the API's |
| funrural-due-date AC-11 (the owners are told of an adjustment change) | the sentence "Os donos vão receber um aviso desta mudança." |

## Open points

- A new tax has no default for "Nas compras novas" on purpose: it decides what every later purchase pays the producer, so the owner chooses it. If the product owner prefers "Retido" preselected, it is a one-line change.
- **Q-F1** The confirmation dialog on a due day or adjustment change: it is one more step for a clerk, but it overwrites dates moved by hand and is not undone by the screen (the audit keeps the old dates). Recommended: keep it. Option: only the warning `Alert`.
- **Q-F2** The adjustment counts with the due day as one question (6.20), so the form stays one page. Option: count it alone (6 questions) and split the new form into two steps, "O imposto" and "Pagamento". Recommended: one page.
- **Q-F4** DD-11 (a split month is kept) is "built as (a), until answered". The texts say "ficam como estão"; if the user chooses (b) or (c), the three texts change.
- The API takes and answers the rate as a decimal string (`"1.63"`); the screen builds it from the typed comma and never uses a float.
