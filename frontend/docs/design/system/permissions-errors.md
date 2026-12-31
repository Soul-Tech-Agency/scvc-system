# Permissions in the interface and errors from the API (sections 8 and 9)

## 8. Permissions in the interface

The member's role and permissions in the active company (see Q1 in section 14 about their source) decide what the interface offers. The API stays the authority: the interface only avoids offering what would fail.

- `useCan('partner:create')` is true for an owner and for a member holding the permission.
- **Hide, don't disable,** what the member can never do in this company: the "Novo parceiro" button without `partner:create`, the row's "Remover" without `partner:delete`, a menu item without its `:read`.
- **Disable with a reason** what depends on a state: a checkbox of the matrix the editor does not hold (tooltip + helper text), the confirm button until the typed text matches.
- **A permission that includes another** (decided by the user, 2026-11-30, Q163): `camera:watch` includes `camera:read`. The server derives it at the check and never stores it; the interface does the same, so `useCan('camera:read')` is true for a member holding `camera:watch` (the menu entry, the grid, the camera's page), and the matrix shows the included cell checked and locked (6.10, Cameras).
- **Owner-only actions** (removing the company, making someone an owner, asking for the company to be erased and cancelling that request, the fiscal profile and its certificate) are hidden from everyone who is not an owner.
- A page the member may not open shows `ForbiddenState`. A 403 from the API on a page's first query does the same; a 403 on an action shows the API's message in a toast ("Você não tem permissão para esta ação.") and the interface refreshes the member's permissions.
- Members without `:read` of a list never see its menu item, even though the API would answer 403.
- **A step the member can't take is asked of who can**, in the same sentence: "Estorne a baixa antes." reads "Peça a quem pode estornar a baixa antes." for who lacks `settlement:delete` or `title:read` (`useSettlementAdvice`, in `features/finance`), and what only an owner undoes reads "Peça a um dono para…". The screen specs write the sentence of who can take the step.

---

## 9. Errors from the API

The client turns `{ error: { code, message, field } }` into an `ApiError` (`status`, `code`, `message`, `field`). The `message` is already in pt-BR.

**The rule** is the one in `frontend/CLAUDE.md` (Forms), and it wins over any row below that seems to say otherwise:

1. A **422 `invalid`** goes to its field: `setError(field, { message })`, and the field takes focus. If the form has no such field, the message goes to the form's `Alert` (or the dialog's).
2. **Any other error shows the API's `message` in a toast.** That is the default for every code a screen spec does not name.
3. A **screen spec may route a specific `code`** to a field, to the form's or dialog's `Alert`, or to a state of the page, as the party specs do with `email_in_use` or `last_owner`. When it does, it names the code. The spec never leaves a business-rule code to an unnamed "Alert by default"; a code the spec does not name is a toast, and a dialog that was open stays open.
4. A confirmation dialog (6.5) stays open on an error. The codes its spec names show as an `Alert` inside it; any other error is a toast over it.

| Status / code | What the interface does |
|---|---|
| network failure (no response) | toast, or inline `Alert` on screens that must keep the message: "Sem conexão com o servidor. Confira a internet e tente de novo." |
| 400 `company_required` | opens `CompanyPickerDialog`; after choosing, the failed requests run again |
| 400 `bad_request` | toast with the API's message; it is a defect, not a user error |
| 401 `unauthenticated` | clear the cache; go to `/entrar?retorno={relative path}&motivo=sessao`. Never on `/entrar`, `/cadastro`, `/confirmar` |
| 403 `forbidden` | `ForbiddenState` for a page; toast for an action |
| 404 `not_found` | `Not found` state (6.7); on a module route that the company's kind does not serve, `NotAvailableState` |
| 409 with a specific `code` | a toast with the API's message, unless the screen's spec names the code and places it (a field, an `Alert`) |
| 409 `conflict` (generic) | a toast with the API's message, unless the spec names it. The party specs and the ones that follow them name it: it means "changed at the same time", and they show an `Alert` of the form with the API's message and an "Atualizar" button that loads the record again. In a module whose API is not built yet, the spec may give a fallback text under the field it most likely concerns (for example, the name of a product), and says so |
| 409 with a duplicate code and no `field` (party: `email_in_use`, `phone_in_use`, `document_in_use`, `company_document_in_use`, `partner_document_in_use`, `member_already_exists`; auth: `integration_key_name_in_use`; inventory: `product_name_in_use`, `harvest_name_in_use`; weighing: `scale_name_in_use`; tasks: `area_name_in_use`, `sector_name_in_use`; farming: `field_name_in_use`, `property_name_in_use`; drying: `dryer_name_in_use`, `silo_name_in_use`) | the API's message goes under the field the code names, which the screen's spec maps (`email_in_use` to E-mail, `phone_in_use` to Celular, and the three documents to CPF ou CNPJ; `member_already_exists` to the contact of the person; every name to Nome), with the focus on it |
| 404 `not_found` on a register or an update that names other records (the movement form: a product, harvest, partner, or destination company; the ticket correction: a product, participant, or discount code; the finance forms: a partner, product, harvest, account, category, contract, lousa entry, or ticket; the fiscal forms: a profile, a product, a sale, or the operation of a note) | the API answers with no `field`, so the screen cannot say which one. It does not guess: the spec shows the API's message in an `Alert` of the form (or a toast, where the spec says) and refreshes the pickers. The one exception is a form that names a single other record (the tax rule form names only the profile), where the message goes under that field. Do not confuse it with a 404 on a page's own id (the "Not found" state above) |
| 502 `gateway_error` on a finance, fiscal, farming, or drying route | the module could not read another one (`party`, `inventory`, `finance`, `weighing`) or an external service (SEFAZ): a toast with the API's message on an action, the page's error state on a first load (the costs and the comparison of farming and the drying cost read other modules). After a 502 on issuing a note, the note may exist as Processando (`screens/fiscal/issue-invoice-dialog.md`) |
| 422 `insufficient_stock` (inventory, no `field`) | the specs of the movement form and of the estorno place it: under the quantity, or in the estorno's `Alert`. Do not confuse it with farming's, which has a `field` (below) |
| 422 `last_owner` (party) | the specs of the removal, the leaving, the demotion, and the removal of the account name it: the API's message, "A companhia precisa ter pelo menos um dono.", in an `Alert` inside the dialog or form that tried it |
| 422 `invalid` | the message goes to the field named in `field`; if that field is not in the form, the message goes to the form's `Alert` |
| 422 with another `code` (a business rule: `user_not_found`, `invalid_code`, `contact_unchanged`, `contact_in_use`, `harvest_overlap`, `harvest_has_stock`, `product_has_stock`, `movement_not_reversible`, `cancel_rejected`...) | a toast with the API's message, unless the spec names the code and says where it appears (a field, the form's or dialog's `Alert`, a state of the page) |
| 403 `forbidden` on a task, an observation, or a run the person may not read (tasks) | `ForbiddenState` (the API answers 403 also for an id that does not exist, so the page never says which) |
| 403 `forbidden` on a harvest's closing (finance) | `ForbiddenState` (first query); a toast on the close and the reopening |
| 503 `busy` (any upload) | the file waits and tries again 3 times, then shows the API's message on its row with "Tentar de novo" (`screens/tasks/attachments.md`) |
| 422 `area_in_use` (tasks) | `Alert` inside the removal dialog (`screens/tasks/areas-and-sectors.md`) |
| 422 `task_concluded` (tasks) | `Alert` inside the cancel dialog (`screens/tasks/task-status-dialogs.md`) |
| 422 `run_concluded` (tasks) | the page reads the run again and shows it concluded; what the person had marked and is not in it is listed on the page (`screens/tasks/routine-run.md`) |
| 422 `attachment_limit` (tasks) | the message on the file's row, "Remover da lista" only (`screens/tasks/attachments.md`) |
| 422 `invalid_recipient` (tasks) | `Alert` above the list (`screens/tasks/recipients.md`) |
| 422 `not_an_employee` (staff) | the employee's screens turn into the state "Você não está cadastrado como funcionário" (`screens/staff/employee-home.md`); on a punch, an `Alert` with the API's message |
| 422 `month_closed`, `punch_disregarded` (staff) | `Alert` destructive inside the adjustment dialog with the API's message; the sheet is read again (`screens/staff/punch-adjustments.md`) |
| 422 `month_closed`, `only_registered`, `absence_overlaps` on the expected hours and the absences (staff); `month_closed` on the admission, the termination, and Mudar tipo | `Alert` destructive inside the dialog, or at the top of the employee's form, with the API's message; what was typed stays (`screens/staff/expected-hours-dialogs.md`) |
| 422 `month_not_ended`; 409 `month_already_closed` (staff) | `Alert` destructive inside the closing dialog; the page reads the sheet again (`screens/staff/time-sheet-closing-dialogs.md`) |
| 422 `employee_has_records` (staff) | `Alert` inside the removal dialog; its confirm button becomes "Desligar" (`screens/staff/employees.md`) |
| 409 `employee_exists`, `employee_account_in_use`; 422 `not_a_member` (staff) | `Alert` destructive inside the form or the dialog (`screens/staff/employee-form.md`, `employee-access-dialog.md`) |
| 422 `partner_not_employee` (staff, finance) | under the employee's field (finance); an `Alert` in step 2 (staff, which should not happen) |
| 422 `title_has_settlements` (finance, canceling a payment to an employee) | `Alert` inside the cancel dialog with the link "Ver a conta a pagar" (`screens/finance/employee-payments.md`) |
| 422 `invalid` on `days` (finance) | under "Dias pagos" (`screens/finance/employee-payment-form.md`) |
| 422 `approval_required`, `approval_not_required`, `purchase_request_awaiting_approval`, `choice_not_approved`, `purchase_request_choice_made`, `purchase_request_bought`, `purchase_request_canceled`, `purchase_request_not_awaiting_approval`, `purchase_request_no_choice`, `purchase_request_not_bought`, `purchase_request_has_expense` (procurement, no `field`), and 422 `invalid` on `quote_id` ("Escolha uma das cotações do pedido.") | the request changed while a dialog was open: an `Alert` destructive **inside that dialog** with the API's message and the button "Atualizar", which reads the request again and closes the dialog (`screens/procurement/`) |
| 422 `product_is_grain` (procurement) | the API's message under "Produto do estoque" |
| 422 `purchase_request_not_bought`, `purchase_request_has_expense` on a finance register that names a request | `Alert` destructive at the top of the last step with the API's message and the button "Ver o pedido" (`screens/procurement/expense-from-request.md`) |
| 422 `purchase_request_changed` on a finance register that names a request | the message in a toast, and the request is read again (`screens/procurement/expense-from-request.md`) |
| 409 `conflict` on a purchase request | the rule of `conflict` above: an `Alert` with "Atualizar" (inside the dialog when one is open) |
| 422 `harvest_already_closed` (finance; on the preview and on the close) | the closing form shows the API's message ("A safra Soja 2025/26 já foi fechada em 30/04/2026. Reabra o fechamento para fechar de novo.") in an `Alert` `info` with "Ver o fechamento"; on the close, inside the confirmation, with the confirm disabled (`screens/finance/harvest-closing-form.md`) |
| 422 `harvest_closing_reopened`, 422 `harvest_closing_surplus_pending`, 409 `conflict` (reopening a closing) | `Alert` inside the reopening dialog with the API's message and "Atualizar" (`screens/finance/harvest-closing.md`) |
| 422 `invalid` on `products.<i>.surplus_price_per_sack`, `products.<i>.excluded_ticket_ids` (closing) | the first under the price of that product; the second as an `Alert` in the confirmation, with the loads read again (`harvest-closing-form.md`) |
| 422 `ticket_in_stock` (weighing) | now also for a ticket's discounts (the stock takes the final weight); the correction page locks them with the other fields that move the stock (`screens/weighing/ticket-correction.md`) |
| 422 `invalid` on `discounts.<i>.weight_kg` (weighing) | under the discount row: a fourth decimal place, or a negative weight |
| 422 `insufficient_stock` (farming, `field` `items.<i>.quantity`) | under that item's quantity, with "Disponível: …" when the balance is known; on a refusal after saving, in the application's status block (`screens/farming/application.md`) |
| 422 `field_removed` (farming) | under "Talhão" in the application and colheita forms; an `Alert` in the plantio's dialog |
| 409 `planting_exists` (farming, no `field`) | the API's message under the field that is not known in the plantio's dialog ("Safra" from a talhão, "Talhão" from a safra) |
| 422 `planting_in_use` (farming) | `Alert` inside the removal dialog of the plantio |
| 422 `application_awaiting_stock`, `application_canceled` (farming) | `Alert` inside the cancel dialog; the page reads the application again |
| 422 `application_not_resendable` (farming) | toast with the API's message; the page reads the application again |
| 422 `movement_not_reversible` (inventory) for the exit of an application or the adjustment of a harvest closing | the movement's page offers no "Estornar": "Esta saída é desfeita cancelando a aplicação." with "Ver a aplicação", or "Este ajuste vem do fechamento da safra e não pode ser estornado. Se estiver errado, registre outro ajuste." with "Ver o fechamento" (`screens/inventory/movement.md`) |
| 422 `ticket_not_linkable`, `ticket_not_linked`, `ticket_already_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous` (finance, service contracts, with `error.ticket_id`, no `field`; the last is final, #84 Q-2 and Q-7; also 422 `service_contract_open` on a reopen, no ticket) | link and confirm: an `Alert` destructive with the ticket's code and the API's message, after "Nada foi vinculado." on a link and before "Confira as medições do contrato e refaça a prévia." on a confirm, and the way to take the ticket out or fix it; unlink: an `Alert` inside the dialog. The preview shows the same causes as flags, not as errors (`screens/finance/service-statement-form.md`, `service-contract-ticket-suggestions.md`) |
| 422 `service_contract_billed`, `service_contract_in_use` (finance) | `Alert` destructive at the top of the form, or inside the removal dialog, with the API's message and "Atualizar" (`screens/finance/service-contract-form.md`) |
| 422 `service_contract_closed` (finance) | `Alert` destructive on the page that tried to link or bill, with "Voltar ao contrato" (`screens/finance/service-statement-form.md`) |
| 422 `statement_reversed`, `title_has_settlements` (finance, estorno of a statement) | `Alert` inside the estorno dialog; the second with the link "Ver a conta a receber" (`screens/finance/service-statement.md`) |
| 409 `statement_changed` (finance) | `Alert` destructive above the bar of "Gerar medição" with "Refazer a prévia": nothing was billed (`screens/finance/service-statement-form.md`) |
| 409 `service_contract_number_in_use` (finance, no `field`) | under "Número do contrato", focus on it (`screens/finance/service-contract-form.md`) |
| 429 `too_many_requests` | inline `Alert` on auth screens, toast elsewhere, with the API's message ("Muitas tentativas. Aguarde um minuto.") |
| 500 `internal` | toast "Erro interno. Tente novamente."; for a page's first query, `ErrorState` |
| 502 `gateway_error` | toast with the API's message |

When a message names something the user can fix, the screen shows it next to what they can fix.

---
