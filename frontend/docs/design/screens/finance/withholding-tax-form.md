# Cadastrar ou editar imposto retido

**Routes:** `/financeiro/impostos-retidos/impostos/novo` (register) and `/financeiro/impostos-retidos/impostos/{id}` (edit; also the read-only view) · **Layout:** App · **Users:** the owner, and members with the permission · **Permission to open:** `withholding_tax:create` (new), `withholding_tax:read` (view), `withholding_tax:update` (edit), `withholding_tax:delete` (remove); choosing the payee needs `partner:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/withholdings.md` (WithholdingTax, Usecases, Errors), `docs/product/features/purchase-tax-withholding.md` (AC-1, AC-4, AC-11, AC-17). Patterns: `design-system.md` 6.3, 6.5, 6.12, 6.20 (a page: the count is below 6), 7.3, 8, 9.

## Purpose

Register a tax the company withholds from the producers, with the five things the module needs: its name, its percentage, whether new purchases start with it withheld, who it is paid to, and the day of the month it falls due. Nothing else.

It is a **one-page form**: a new tax has 5 questions (the count of 6.20), so it has no steps. On edit there is one more, "Ativo".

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
|                                                                  |
|                        [ Cancelar ] [ Cadastrar imposto ]        |
+------------------------------------------------------------------+
```

`max-w-2xl`. In edit mode the title is the tax's name, "Remover imposto" is an `outline` destructive button in the `PageHeader` actions (owner or `withholding_tax:delete`), a checkbox "Ativo" is added after the due day, and an `Alert` (info) opens the form: "Mudar o percentual, o favorecido ou o dia vale para as compras novas e para os meses que ainda não existem. As compras que já retiveram este imposto guardam o que foi retido." The button is "Salvar".

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, `PercentInput` (7.3), `FieldSet` with `RadioGroup` (two options), `PartnerCombobox`, `Input` (the day), `Checkbox` ("Ativo"), `Alert`, `FormActions`, `ConfirmDialog` (`simple`), `Skeleton`, `Spinner`, `LabeledValue` (read-only mode).

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | `Input`, text, max 200 characters, `autocomplete="off"`; placeholder "Ex.: Funrural" | none | yes | empty; autofocus (new) | "Informe o nome do imposto." · "Use no máximo 200 caracteres." · from the API (409 `withholding_tax_name_in_use`, no `field`) under the field: "Já existe um imposto com este nome nesta companhia." | `name` |
| Percentual | `PercentInput` (7.3): decimal comma, up to 2 places, suffix "%", `inputMode="decimal"` | decimal | yes | empty | "Informe o percentual." · "Informe um percentual maior que 0 e até 100, com até 2 casas decimais." (the API's own message for 0, above 100, and more than 2 places, shown under the field) | `rate` (a decimal string with a dot, `"1.63"`) |
| Nas compras novas, este imposto começa | `RadioGroup`: "Retido" (`true`; "A compra já começa com o imposto descontado. Você pode tirá-lo em cada compra e em cada produtor.") and "Não retido" (`false`; "A compra começa sem o imposto. Você pode incluí-lo em cada compra e em cada produtor.") | none | yes | **none chosen** (new): the default decides the money of every later purchase, so the person chooses it; the current value (edit) | "Escolha como as compras novas começam." | `withheld_by_default` |
| Pagar a | `PartnerCombobox` (every partner, Q31) | none | yes | empty | "Escolha a quem o imposto é pago." | `payee_id` |
| Dia do vencimento | `Input`, text, `inputMode="numeric"`, whole number, `max-w-32`; letters are dropped as the person types | digits | yes | empty | "Informe um dia de 1 a 31." (empty, 0, above 31) | `due_day` |
| Ativo (edit only) | `Checkbox` "Ativo"; helper "Desmarque para parar de reter este imposto nas compras novas. As compras que já o retiveram continuam como estão." | — | no | checked | — | `active` |

- **The payee** is a partner, usually the Receita Federal registered as one; the helper says so. Without `partner:read` the field is replaced by "Você não tem permissão para ver os parceiros." and the submit stays disabled with an `Alert` (info), as 6.12 says; in edit the name shows as text (`payee_name`) and the payee is not sent unless the member can choose again.
- **Due day:** the conta of each month falls due on this day of the **next** month; a month without it uses its last day (31 in April is 30/04), and it is never moved to a business day. The helper under the field says it.
- **The percentage and the other values of a tax that already exists** may change at any time. The `Alert` of the edit mode says what the change reaches.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page (edit) | loads the tax | `GET /withholding-taxes/{id}` (`finance_withholding_tax_get`); 404 `not_found` also for a removed tax |
| Cadastrar imposto (submit; Enter) | on 201: toast "Imposto cadastrado.", back to `/financeiro/impostos-retidos/impostos` | `POST /withholding-taxes` `{ name, rate, withheld_by_default, payee_id, due_day }` (`finance_withholding_tax_register`) → 201 with the tax. `active` is not sent: a new tax is active |
| Salvar (edit) | sends only the fields that changed; toast "Alterações salvas."; back to the list. A save that changes nothing sends nothing and still shows the toast | `PATCH /withholding-taxes/{id}` (`finance_withholding_tax_update`); an unknown field is a 400 `bad_request` |
| Remover imposto (edit) | the `simple` confirmation of `withholding-taxes.md`, with the same `withholding_tax_in_use` handling; success: toast "Imposto removido." and back to the list | `DELETE /withholding-taxes/{id}` (`finance_withholding_tax_remove`) |
| Cancelar | back to the list; with unsaved changes, asks "Descartar as alterações?" (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks for the fields |
| Submitting | "Cadastrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field` (`rate`, `due_day`, `name`); a field not in the form goes to an `Alert` at the top |
| 409 `withholding_tax_name_in_use` (register and update; no `field`) | under "Nome", with the focus on it: "Já existe um imposto com este nome nesta companhia." |
| 409 `conflict` | `Alert` destructive at the top with the API's message and "Atualizar", which reads the tax again |
| Not found (edit) | the not-found state (6.7), "Voltar para impostos" |
| Read-only (edit without `withholding_tax:update`) | the fields as `LabeledValue`s (the rate as "1,63%", "Nas compras novas: Retido", the payee, "Vence no dia 20 do mês seguinte", the situation), `Alert` info "Você pode ver estes dados, mas não pode alterá-los.", and only "Voltar" |
| A picker without permission | "Você não tem permissão para ver os parceiros."; the submit stays disabled with an `Alert` (info) |
| No permission | `ForbiddenState` |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; the two options of "Nas compras novas" are 44 px rows; `PercentInput` and the day are `max-w-32` and `inputMode="decimal"` and `numeric`; `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side.

## Accessibility

- Every field has a visible label; the choice of the default is a `fieldset` with a legend and real radios, each option's sentence tied by `aria-describedby`. The percent sign and the word "do mês seguinte" are in the field's helper, which is tied by `aria-describedby`.
- After a failed submit, focus goes to the first invalid field. The `Alert` of the edit mode is read before the fields.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (register Funrural at 1,63%, retido por padrão, active, with the Receita Federal and day 20; a rate of 0, above 100, or with more than 2 places is `invalid` on `rate`; a day outside 1 to 31 is `invalid` on `due_day`; a repeated name is 409) | the fields and the states table |
| AC-4 (changing the rate does not change a purchase already registered) | the `Alert` of the edit mode |
| AC-11 (an inactive tax is not withheld; a tax some purchase withheld is deactivated, not removed) | "Ativo" and the removal in `withholding-taxes.md` |
| AC-17 (permissions) | the page opens by the permission of its mode; read-only without `:update` |

## Open points

- A new tax has no default for "Nas compras novas" on purpose: it decides what every later purchase pays the producer, so the owner chooses it. If the product owner prefers "Retido" preselected, it is a one-line change.
- The API takes and answers the rate as a decimal string (`"1.63"`); the screen builds it from the typed comma and never uses a float.
