# Registrar ou editar conta

**Routes:** `/financeiro/contas-a-pagar/nova`, `/financeiro/contas-a-receber/nova` (register) and `/financeiro/contas-a-pagar/{id}/editar`, `/financeiro/contas-a-receber/{id}/editar` (edit) · **Layout:** App · **Users:** the financial clerk (bills that come without an operation: energy, salaries, taxes, a sale outside the system), the owner · **Permission to open:** owner or `title:create` (new), `title:update` (edit) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/titles-and-settlements.md` (Title, Installment, Title usecases: register, update, Routes), `backend/crates/finance/docs/categories-and-report.md` (Category). Contract: `src/infra/http/title.rs`. Patterns: `design-system.md` 6.3, 6.14 (parcelas), 6.12 (finance pickers), 7.1, 7.5, 8, 9. The expense of a purchase request (slice 2 of `docs/product/features/purchase-requests-and-quotes.md`): `screens/procurement/expense-from-request.md`.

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
| Descrição | `Input`, text, no limit shown (10.000 at most); no control characters | yes | empty; autofocus (new) | "Informe a descrição." · "Use no máximo 10.000 caracteres." | `description` |
| Pagar a (a receber: Receber de) | `PartnerCombobox` (every partner, as in Q31) | yes | the URL's `parceiro`, else empty | "Escolha o parceiro." | `partner_id` |
| Categoria | `CategorySelect` of the kind; for an inter-company conta (#78) a `LabeledValue` with "A categoria do acerto entre companhias não muda." (`intercompany-payment.md` section 3) | yes | empty | "Escolha a categoria." · from the API: `category_kind_mismatch`, `title_category_fixed` | `category_id` |
| Valor total | `MoneyInput` | yes | empty | "Informe o valor total." · "Informe um valor maior que zero." | none: the API receives only the parcelas, whose sum is this value |
| Parcelas | `InstallmentsField` (6.14), expected total = "Valor total" | at least one | one parcela with the total, due today | the messages of 6.14 | `installments[]` (`due_on`, `amount`) |
| Safra, Talhão (opcional) | `PlantingPicker` (6.12): a `HarvestSelect` "Safra" (default the safra in progress; its clear option "Limpar safra"; changing or clearing it clears the talhão, with the polite status of 6.12) then the talhão combobox (clear option "Limpar talhão"); helper "Escolha o talhão se esta despesa é só dele (pulverização aérea, colheita terceirizada). Ela entra no custo do talhão, paga ou não, menos os descontos. Juros e multas não entram.", and in its place, while no safra is chosen (the talhão is off), "Escolha a safra primeiro."; manual conta a pagar only, a farm company, and a member with `field:read` | no | the safra in progress, no talhão (new); the current plantio (edit, any time, settled or not) | from the API: 404 `not_found` (a plantio removed meanwhile, `screens/farming/planting.md`) | `planting_id` (`null` clears) |
| Máquina (opcional) | `Select`: "Não informar" and the active machines by name (`GET /machines?active=true`), under the talhão and with its conditions (a manual conta a pagar, a farm, `field:read`); hidden while the farm has no active machine and the conta has none. Helper "Escolha a máquina se esta despesa é dela (combustível, peça, conserto). Só para consulta: o custo do talhão não muda." The machine the conta already has stays in the list after it is turned off | no | "Não informar" (new); the current one (edit, any time, settled or not: it changes no figure) | from the API: "Esta máquina está desativada. Escolha outra."; 404 `not_found` | `machine_id` (`null` clears) |

**Expense that may count twice** (2026-12-29; `components/double-count-warning.tsx`). With a talhão chosen, an `Alert` (`warning`, `role="status"`) under it when `GET /input-purchases/alike` finds something: "Esta despesa pode contar duas vezes no custo do talhão", then "Nos últimos 120 dias há {n} compras de insumo do mesmo fornecedor ou da mesma categoria. Se for o mesmo gasto, ele já entra no custo quando o produto é aplicado. Você pode registrar mesmo assim." ("há 1 compra de insumo"), and the list "{data} · {fornecedor} · {categoria} · {valor}", up to 10, then "e mais {n}". Without `input_purchase:read` there is no list and no number (the server does not tell how many): "Nos últimos 120 dias há compra de insumo do mesmo fornecedor ou da mesma categoria. …". It never blocks, and when the read fails nothing is shown.

The total is a helper of the form: the module has no "total" field, only parcelas. While the parcelas are in automatic mode (6.14) typing the total updates the single parcela; after a division or an edit, a total that no longer matches shows the sum line's message.

**Edit mode:**

- **Locked:** the kind (the route) and the partner. They are shown as `LabeledValue`s ("Pagar a: CPFL"); the module's update changes only the description, the category, and the parcelas.
- **A conta with a baixa:** the "Valor total" and the parcelas are shown read-only (a plain table) with an `Alert` (info): "Esta conta já tem baixa, então as parcelas não podem mudar. Para mudá-las, estorne as baixas na página da conta." and a link "Ver a conta". Only the description and the category are editable.
- **A broker's conta** (`origin` `brokerage`): the total and the parcelas are read-only, with an `Alert` (info): "A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato." and the link "Ver o contrato", under the same rule as on the conta's page (`title.md`).
- **A generated conta** (from a purchase, a sale, a fixação, a withdrawal, a freight, or a purchase of supplies): an `Alert` (info) at the top: "Esta conta vem de {uma compra}. O valor total é o da operação e não muda. Você pode mudar a descrição, a categoria e a divisão em parcelas.", with the link "Ver {a compra}" to who can open the operation (as on the conta's page). The "Valor total" is read-only and fixed to the current total; the parcelas stay editable (while there is no baixa), with the sum line holding them to that total.
- A manual conta without baixa edits everything above, the total included.
- **A conta that is the expense of a purchase request** (`purchase_request_number` is not `null`): an `Alert` (info) at the top, "Esta conta é a despesa do pedido 012/2026. Se você mudar o valor total, o pedido passa a mostrar o novo valor." (with a baixa, when the total can't change, only the first sentence), and, for a member with `purchase_request:read`, the link "Ver o pedido" (`/comercial/compras/pedidos/{purchase_request_id}`). The request is not editable here: the API's `PATCH` does not take `purchase_request_id` (a 400 `bad_request`), and the form never sends it.

## From a purchase request (procurement, slice 2)

The route `/financeiro/contas-a-pagar/nova?pedido={id}` registers the expense of a bought purchase request as a plain payable (nothing enters the stock). Either kind of expense is valid for any request; the payable is the one **suggested** when the request names no stock product, and when it names one the form opens with an info `Alert` that says when the input purchase fits and a button to it (`expense-from-request.md`, "Entry points"). A conta a receber never takes `pedido`, and the parameter is ignored there. What the form reads, checks, fills, shows, and does afterwards is specified once in `screens/procurement/expense-from-request.md`. This form keeps all of its own rules and changes only this:

- **Filled from the request:** "Descrição" = "Pedido 012/2026: 10 sacos Cimento CP-II 50 kg" (editable; the suggestion has at most 200 characters); "Valor total" = the value bought, the chosen quote's total or the value typed without a quote (editable); the single parcela, and the generator's "A partir de", due on the purchase date. "Pagar a" and "Categoria" stay empty and required.
- **"Pagar a"** is the `PartnerCombobox` with `typeFirst="supplier"` and `initialSearch` set to the store's name, and the line under it "Na compra, a loja foi “Loja B”. Procure o fornecedor com esse nome ou cadastre um novo."
- **The notice** "Despesa do pedido 012/2026" (an `Alert` info) is under the page header on every step.
- **The body** of `POST /titles` carries `purchase_request_id`, besides the fields above.
- **Not offered:** "Registrar e cadastrar outra". `Cancelar` goes to the request.
- **Errors:** 422 `purchase_request_changed` as in `screens/procurement/expense-from-request.md`; 422 `purchase_request_not_bought` and `purchase_request_has_expense` show as an `Alert` destructive at the top of the last step with the API's message and the button "Ver o pedido"; 422 `invalid` on `purchase_request_id` cannot happen from this form (a pagar only).
- **After 201:** the usual toast "Conta a pagar registrada.", then the request's page with `despesa=lancada` (not the conta's page).
- **In steps (6.20):** `formId` `conta-a-pagar:pedido:{id}`; the form opens on the first step with a required question empty ("A conta").

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar conta a pagar, Registrar conta a receber (submit; Enter) | on 201: toast "Conta a pagar registrada." ("Conta a receber registrada."), goes to the conta's page | `POST /titles` with `kind` (`payable` or `receivable`, from the route), `partner_id`, `description`, `category_id`, `installments` (a list of `{ due_on: yyyy-MM-dd, amount: cents }`) (`finance_title_register`) |
| Registrar e cadastrar outra (new only) | registers, shows the toast, clears the description, the total, and the parcelas, keeps the category, and puts the focus on "Descrição" | `POST /titles` |
| Salvar (edit) | sends only what changed (the parcelas as a whole when any changed); toast "Alterações salvas."; back to the conta | `PATCH /titles/{id}` with the conta's `version` (optional in the API; the screen sends it) and only `description`, `category_id`, or `installments`; any other field is a 400 `bad_request` (`finance_title_update`) |
| Cancelar | back to the list (new) or to the conta (edit); with unsaved changes, asks "Descartar as alterações?"; a new one without `title:read` goes to `/`, and the list in the breadcrumb is not a link | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading (edit) | the real title area, then skeleton blocks |
| Submitting | "Registrando…" or "Salvando…" on the button; the form disabled |
| 422 `invalid` | the API's message under the field in `field`; a field not in the form goes to an `Alert` at the top (the form has more than 8 fields only with many parcelas, so the top summary of 6.3 applies from 8 rows on) |
| 422 `category_kind_mismatch` | under "Categoria": the API's message and the line "Escolha uma categoria de despesa." (receita for a receber); the list is fetched again |
| 422 `title_total_fixed`, `title_has_settlements` | `Alert` destructive at the top with the API's message and a link "Ver a conta" (they should not happen, since the form locks those cases; they cover a page that was out of date) |
| 409 `conflict` (the conta changed since `version`, or the category was removed at the same time) | `Alert` destructive with "Atualizar", which reloads the conta and the categories; the typed changes are lost, and the alert says so by adding to the API's message the sentence "Ao atualizar, o que você digitou se perde." |
| 409 `possible_duplicate_title` (new; a live conta of the same kind, partner, total and first due date) | a warning, never a stop: `ConfirmDialog` (`default`) "Esta conta parece repetida": "Já existe conta do mesmo parceiro, com o mesmo valor e o mesmo vencimento:", one line per conta of `duplicates`, "{descrição}: R$ 1.840,00, vencimento em 10/10/2026" ("Uma conta que você não pode ver" when the API hides the description), "Se for outra conta, salve assim mesmo."; buttons "Voltar" (nothing saved, what was typed stays, focus on "Descrição") and "Salvar assim mesmo" ("Salvando…"), which sends the same body with `confirm_duplicate: true`. `components/shared/repeated-bill.tsx`, on the dialog of `negative-balance-confirm.tsx` |
| Not found (edit) | the not-found state (6.7), "Voltar para contas a pagar" |
| Read-only (edit without `title:update`) | the fields as `LabeledValue`s, no buttons except "Voltar", and `Alert` info "Você pode ver estes dados, mas não pode alterá-los." |
| No permission | `ForbiddenState` |
| A picker without permission | "Você não tem permissão para ver os parceiros." (or "as categorias"); a required one keeps the button disabled with an `Alert` info at the top |
| Lost answer (new: no response, a timeout, a 5xx) | `Alert` destructive at the top, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (new: 200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| 422 `idempotency_key_reused`, `idempotency_record_removed` (new) | `Alert` destructive at the top, focused, with the API's message ("O registro anterior já foi salvo. Confira na lista antes de registrar outro." or "Este registro já tinha sido salvo e depois foi removido. Para registrar outra vez, toque em Registrar outro."); under it, the link "Ver contas a pagar" ("Ver contas a receber"), in another tab (only with `title:read`), and the button "Registrar outro"; what was typed stays |
| Network failure (edit) | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the toasts above; a member without `title:read` goes to `/`, which opens the first page he can read |

## Sending again

Registering sends the header `Idempotency-Key`, so the same conta sent again is saved once (`backend/crates/shared_kernel/docs/register-retries.md`). The shared pieces are `useRegisterKey(path, form)` in `src/lib/api/register-key.ts`, `useRegisterOutcome` in `src/lib/use-register-outcome.ts` (the toasts, and what happens when the form was left), and `EarlierRecordActions` in `src/components/shared/`.

- **Kept:** the key is stored in `sessionStorage` before the request goes, under `chave_envio:{company}:{user}:{path}:{form}`, with the path of the request (`/titles`) and the kind of the form (`payable` or `receivable`), so a pagar and a receber never share a pending key. If the storage is refused or full, it stays in memory. Only the key and the time of its first request are stored, never what was typed.
- **Cleared with the drafts** on "Sair", and when another tab signs out or another person signs in there; a request still going then leaves no key behind. The end of the session (401) keeps it, so the same member signs in again and still registers once. A change of company keeps it too: it belongs to the company that was left.
- **After a lost answer** the same key goes again, also when the member edits the fields, reloads the page, or leaves and comes back. A refusal of that new attempt (session, permission, validation) keeps it too, since it doesn't say what happened to the first one.
- **A 200 in any other case** (the form was reloaded or opened again with a pending key, also when it lost another answer; or the first request of a new key was already saved) doesn't clear the form or leave it: "Este registro já tinha sido salvo. Nada foi duplicado." is in the `Alert`, with "Ver contas a pagar" ("Ver contas a receber") and "Registrar outro". The key is kept until "Registrar outro". The baixa and the lançamento follow the same rule.
- **Renewed** by a 201, by a 200 in the form that lost the answer of the key's first request, by a refusal of a first attempt, and by "Registrar outro", which sends the form at once with a new key and keeps the choice of "Registrar e cadastrar outra".
- **Two requests with the same key** (the member left while the first was going, came back and sent again): the key is renewed only when both are answered, so a lost one always keeps it. After "Registrar outro", an older request still going changes nothing in the new key.
- **The form was left** (the menu, Back, another company) before the answer: a refusal or a lost answer is told in an error toast, with the same text (except the ones the app shell handles: the end of the session and the choice of the company), and a success in its usual toast. After "Sair" nothing is told. The member stays on the screen where they are.
- **Two tabs** have a key each. A request goes to the company on the screen; when another tab changes the company, the form starts clean in the new one, and a success that arrives before the screen changes takes the member to the list instead of the conta's page.
- **An old attempt:** the API forgets a key after 7 days, so the time of the first request is stored with the key, and past 6 days (or without a known time) the pending key isn't sent. The `Alert` says "O registro anterior pode ter sido salvo. Confira na lista antes de registrar outro.", with the same link and "Registrar outro", and the lists are read again. This holds for every register that sends the key.
- **Removed since** (`idempotency_record_removed`) also covers, in the other registers, a record canceled, rejected or reversed.
- Without a connection the request fails at once, and is never sent later by itself.
- **Known limits:**
  - The key belongs to the tab: closing it, or reloading it when the storage is refused or full, loses the pending key, and the conta sent again is registered as a new one.
  - While a key is pending, a second conta identical to the first on purpose is taken as the first sent again ("Este registro já tinha sido salvo. Nada foi duplicado."). In the form that lost the first answer, sending it once more registers it; in a form opened again, "Registrar outro" registers it.

## Responsive

360 px: one column, every field full width at 44 px; the parcelas are blocks (6.14); `FormActions` is a sticky bottom bar with "Cancelar" and the primary button side by side; "Registrar e cadastrar outra" moves to an `outline` button under the title. The partner picker opens as a bottom sheet (6.12).

## Accessibility

- Every field has a visible label; the example under "Descrição" is tied by `aria-describedby`.
- The sum line of the parcelas is announced politely, at most once per second; the row buttons name their parcela.
- After a lost answer or an earlier record found, focus lands on the `Alert`; the next stops are "Ver contas a pagar" and "Registrar outro", when they are shown.
- After "Registrar e cadastrar outra" focus lands on "Descrição" and a polite status says "Conta a pagar registrada. Formulário limpo."

## Acceptance criteria covered

None (no feature spec). Derived: a manual conta has a partner of the company, a category of the matching kind, and at least one parcela with an amount above zero; a generated conta keeps its total; the parcelas change only while none has a baixa; the update changes only the description, the category, and the parcelas.

## Open points

- "Descrição" has no limit on the screen until 10.000 characters are passed, the API's ceiling (trimmed; a control character is `invalid` on the field). The limit of 60 parcelas is the screen's, not the API's.
- The partner of a conta cannot be changed: `PATCH /titles/{id}` takes only `version`, `description`, `category_id`, and `installments`, and any other field is a 400. The form keeps it locked.
