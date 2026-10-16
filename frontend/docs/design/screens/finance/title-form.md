# Registrar ou editar conta

**Routes:** `/financeiro/contas-a-pagar/nova`, `/financeiro/contas-a-receber/nova` (register) and `/financeiro/contas-a-pagar/{id}/editar`, `/financeiro/contas-a-receber/{id}/editar` (edit) · **Layout:** App · **Users:** the financial clerk (bills that come without an operation: energy, salaries, taxes, a sale outside the system), the owner · **Permission to open:** owner or `title:create` (new), `title:update` (edit) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/titles-and-settlements.md` (Title, Installment, Title usecases: register, update, Routes), `backend/crates/finance/docs/categories-and-report.md` (Category). Contract: `src/infra/http/title.rs`. Patterns: `design-system.md` 6.3, 6.14 (parcelas), 6.12 (finance pickers), 7.1, 7.5, 8, 9.

## Purpose

Register a conta a pagar or a receber that no purchase, sale, or freight generated, with the few things the clerk has in hand: what it is, who it is with, what for, how much, and when it falls due. Or fix one: the description, the category, and, while it has no baixa, the parcelas.

The kind (a pagar or a receber) is the route, not a field. The category list follows it: despesas for a pagar, receitas for a receber.

## Layout

```
+------------------------------------------------------------------+
| Contas a pagar / Nova conta a pagar                              |
|                                                                  |
| Nova conta a pagar                                               |
|                                                                  |
| Descrição                                                        |
| [____________________________________________]                   |
| Exemplo: Conta de energia de outubro.                            |
| Pagar a                          Categoria                       |
| [ Escolha o parceiro        v ]  [ Energia                  v ]  |
| Valor total                                                      |
| [ R$ 1.840,00 ]                                                  |
|                                                                  |
| Parcelas                                                         |
| Dividir em [ 1 ] parcelas, a cada [ 30 ] dias, a partir de [__]  |
| +------------------------------------------------------------+   |
| | Nº  Vencimento        Valor                                |   |
| | 1   [ 02/11/2026 ]    [ R$ 1.840,00 ]                      |   |
| +------------------------------------------------------------+   |
| [ + Adicionar parcela ]                                          |
| (v) Soma das parcelas: R$ 1.840,00 de R$ 1.840,00                |
|                                                                  |
|     [ Cancelar ] [ Registrar e cadastrar outra ] [ Registrar conta a pagar ] |
+------------------------------------------------------------------+
```

`max-w-3xl`. "Pagar a" and "Receber de" share a row with "Categoria" from 768 px. In edit mode the title is the conta's description, the breadcrumb is "Contas a pagar / {descrição} / Editar", and the third button does not exist.

## Components

`PageHeader` with `Breadcrumb`, `FieldGroup`, `Field`, `Input`, `PartnerCombobox`, `CategorySelect`, `MoneyInput`, `InstallmentsField` (6.14), `Alert`, `FormActions`, `LabeledValue` (the locked parts), `Skeleton`, `Spinner`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Descrição | `Input`, text, max 200 characters (the API's limit; no control characters) | yes | empty; autofocus (new) | "Informe a descrição." | `description` |
| Pagar a (a receber: Receber de) | `PartnerCombobox` (every partner, as in Q31) | yes | the URL's `parceiro`, else empty | "Escolha o parceiro." | `partner_id` |
| Categoria | `CategorySelect` of the kind | yes | empty | "Escolha a categoria." · from the API: `category_kind_mismatch` | `category_id` |
| Valor total | `MoneyInput` | yes | empty | "Informe o valor total." · "Informe um valor maior que zero." | none: the API receives only the parcelas, whose sum is this value |
| Parcelas | `InstallmentsField` (6.14), expected total = "Valor total" | at least one | one parcela with the total, due today | the messages of 6.14 | `installments[]` (`due_on`, `amount`) |

The total is a helper of the form: the module has no "total" field, only parcelas. While the parcelas are in automatic mode (6.14) typing the total updates the single parcela; after a division or an edit, a total that no longer matches shows the sum line's message.

**Edit mode:**

- **Locked:** the kind (the route) and the partner. They are shown as `LabeledValue`s ("Pagar a: CPFL"); the module's update changes only the description, the category, and the parcelas.
- **A conta with a baixa:** the "Valor total" and the parcelas are shown read-only (a plain table) with an `Alert` (info): "Esta conta já tem baixa, então as parcelas não podem mudar. Para mudá-las, estorne as baixas na página da conta." and a link "Ver a conta". Only the description and the category are editable.
- **A generated conta** (from a purchase, a sale, a fixação, a withdrawal, a freight, or a purchase of supplies): an `Alert` (info) at the top: "Esta conta vem de {uma compra}. O valor total é o da operação e não muda. Você pode mudar a descrição, a categoria e a divisão em parcelas." The "Valor total" is read-only and fixed to the current total; the parcelas stay editable (while there is no baixa), with the sum line holding them to that total.
- A manual conta without baixa edits everything above, the total included.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar conta a pagar, Registrar conta a receber (submit; Enter) | on 201: toast "Conta a pagar registrada." ("Conta a receber registrada."), goes to the conta's page | `POST /titles` with `kind` (`payable` or `receivable`, from the route), `partner_id`, `description`, `category_id`, `installments` (a list of `{ due_on: yyyy-MM-dd, amount: cents }`) (`finance_title_register`) |
| Registrar e cadastrar outra (new only) | registers, shows the toast, clears the description, the total, and the parcelas, keeps the category, and puts the focus on "Descrição" | `POST /titles` |
| Salvar (edit) | sends only what changed (the parcelas as a whole when any changed); toast "Alterações salvas."; back to the conta | `PATCH /titles/{id}` with the conta's `version` (optional in the API; the screen sends it) and only `description`, `category_id`, or `installments`; any other field is a 400 `bad_request` (`finance_title_update`) |
| Cancelar | back to the list (new) or to the conta (edit); with unsaved changes, asks "Descartar as alterações?" | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks |
| Submitting | "Registrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field`; a field not in the form goes to an `Alert` at the top (the form has more than 8 fields only with many parcelas, so the top summary of 6.3 applies from 8 rows on) |
| 422 `category_kind_mismatch` | under "Categoria": the API's message and the line "Escolha uma categoria de despesa." (receita for a receber); the list is fetched again |
| 422 `title_total_fixed`, `title_has_settlements` | `Alert` destructive at the top with the API's message and a link "Ver a conta" (they should not happen, since the form locks those cases; they cover a page that was out of date) |
| 409 `conflict` (the conta changed since `version`, or the category was removed at the same time) | `Alert` destructive with "Atualizar", which reloads the conta and the categories; the typed changes are lost, and the alert says so by adding to the API's message the sentence "Ao atualizar, o que você digitou se perde." |
| Not found (edit) | the not-found state (6.7), "Voltar para contas a pagar" |
| Read-only (edit without `title:update`) | the fields as `LabeledValue`s, no buttons except "Voltar", and `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| No permission | `ForbiddenState` |
| A picker without permission | "Você não tem permissão para ver os parceiros." (or "as categorias"); a required one keeps the button disabled with an `Alert` info at the top |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above |

## Responsive

360 px: one column, every field full width at 44 px; the parcelas are blocks (6.14); `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; "Registrar e cadastrar outra" moves to an `outline` button under the title. The partner picker opens as a bottom sheet (6.12).

## Accessibility

- Every field has a visible label; the example under "Descrição" is tied by `aria-describedby`.
- The sum line of the parcelas is announced politely, at most once per second; the row buttons name their parcela.
- After "Registrar e cadastrar outra" focus lands on "Descrição" and a polite status says "Conta a pagar registrada. Formulário limpo."

## Acceptance criteria covered

None (no feature spec). Derived: a manual conta has a partner of the company, a category of the matching kind, and at least one parcela with an amount above zero; a generated conta keeps its total; the parcelas change only while none has a baixa; the update changes only the description, the category, and the parcelas.

## Open points

- The limit of 200 characters in "Descrição" is the API's (names, descriptions, notes are trimmed and refused past 200 or with a control character: `invalid` on the field). The limit of 60 parcelas is the screen's, not the API's.
- The partner of a conta cannot be changed: `PATCH /titles/{id}` takes only `version`, `description`, `category_id`, and `installments`, and any other field is a 400. The form keeps it locked.
