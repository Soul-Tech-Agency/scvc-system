# Permissions in the interface and errors from the API (sections 8 and 9)

## 8. Permissions in the interface

The member's role and permissions in the active company (see Q1 in section 14 about their source) decide what the interface offers. The API stays the authority: the interface only avoids offering what would fail.

- `useCan('partner:create')` is true for an owner and for a member holding the permission.
- **Hide, don't disable,** what the member can never do in this company: the "Novo parceiro" button without `partner:create`, the row's "Remover" without `partner:delete`, a menu item without its `:read`.
- **Disable with a reason** what depends on a state: a checkbox of the matrix the editor does not hold (tooltip + helper text), the confirm button until the typed text matches.
- **Owner-only actions** (removing the company, making someone an owner, asking for the company to be erased and cancelling that request, the fiscal profile and its certificate) are hidden from everyone who is not an owner.
- A page the member may not open shows `ForbiddenState`. A 403 from the API on a page's first query does the same; a 403 on an action shows the API's message in a toast ("Você não tem permissão para esta ação.") and the interface refreshes the member's permissions.
- Members without `:read` of a list never see its menu item, even though the API would answer 403.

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
| 409 with a duplicate code and no `field` (party: `email_in_use`, `phone_in_use`, `document_in_use`, `company_document_in_use`, `partner_document_in_use`, `member_already_exists`; auth: `integration_key_name_in_use`; inventory: `product_name_in_use`, `harvest_name_in_use`; weighing: `scale_name_in_use`) | the API's message goes under the field the code names, which the screen's spec maps (`email_in_use` to E-mail, `phone_in_use` to Celular, and the three documents to CPF ou CNPJ; `member_already_exists` to the contact of the person; the four names to Nome), with the focus on it |
| 404 `not_found` on a register or an update that names other records (the movement form: a product, harvest, partner, or destination company; the ticket correction: a product, participant, or discount code; the finance forms: a partner, product, harvest, account, category, contract, lousa entry, or ticket; the fiscal forms: a profile, a product, a sale, or the operation of a note) | the API answers with no `field`, so the screen cannot say which one. It does not guess: the spec shows the API's message in an `Alert` of the form (or a toast, where the spec says) and refreshes the pickers. The one exception is a form that names a single other record (the tax rule form names only the profile), where the message goes under that field. Do not confuse it with a 404 on a page's own id (the "Not found" state above) |
| 502 `gateway_error` on a finance or fiscal route | the module could not read another one (`party`, `inventory`, `finance`, `weighing`) or an external service (SEFAZ): a toast with the API's message on an action, the page's error state on a first load. After a 502 on issuing a note, the note may exist as Processando (`screens/fiscal/issue-invoice-dialog.md`) |
| 422 `insufficient_stock` (inventory, no `field`) | the specs of the movement form and of the estorno place it: under the quantity, or in the estorno's `Alert` |
| 422 `last_owner` (party) | the specs of the removal, the leaving, the demotion, and the removal of the account name it: the API's message, "A companhia precisa ter pelo menos um dono.", in an `Alert` inside the dialog or form that tried it |
| 422 `invalid` | the message goes to the field named in `field`; if that field is not in the form, the message goes to the form's `Alert` |
| 422 with another `code` (a business rule: `user_not_found`, `invalid_code`, `contact_unchanged`, `contact_in_use`, `harvest_overlap`, `harvest_has_stock`, `product_has_stock`, `movement_not_reversible`, `cancel_rejected`...) | a toast with the API's message, unless the spec names the code and says where it appears (a field, the form's or dialog's `Alert`, a state of the page) |
| 429 `too_many_requests` | inline `Alert` on auth screens, toast elsewhere, with the API's message ("Muitas tentativas. Aguarde um minuto.") |
| 500 `internal` | toast "Erro interno. Tente novamente."; for a page's first query, `ErrorState` |
| 502 `gateway_error` | toast with the API's message |

When a message names something the user can fix, the screen shows it next to what they can fix.

---
