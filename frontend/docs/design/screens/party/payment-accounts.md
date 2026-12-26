# Contas para pagamento de um parceiro

**Route:** `/parceiros/{id}/contas-para-pagamento` · **Layout:** App · **Users:** the financial clerk (looks the account up at each payment, keeps it right), the owner · **Permission to open:** owner or `partner_payment_account:read` **and** `partner:read` (the page shows the partner's name); the actions need `partner_payment_account:create`, `partner_payment_account:update`, `partner_payment_account:delete` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/party/docs/payment-accounts.md` (PartnerPaymentAccount, The primary, Personal data, The owners are told, Usecases, Routes, Errors), `docs/product/features/partner-payment-accounts.md` (AC-1, AC-2, AC-5, AC-7, AC-9, AC-10). Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1, 6.3 (the copy button), 6.5, 6.9, 7.6, 7.7, 7.10 (`PaymentAccountSummary`), 8, 9. The routes are the module's own, as documented; the backend named the operations `party_partner_payment_account_{register,list,get,update,remove}`, which this spec uses (`openapi.json` has them once the backend is built).

## Purpose

Show how the company pays one partner and which way is the **principal** (the one to use by default), so the clerk pays without asking by paper or WhatsApp each time. A partner can have several: a PIX key, a bank account for a TED, and the ways that hold nothing but a holder and a note (boleto, cheque, dinheiro). Any partner can have them: a producer, a carrier, a broker.

This is where money is sent, so the page treats the data with care:

- It shows the key and the account in full, to people who have the permission: the clerk needs them. Each value that is copied into a bank app has a "Copiar" button.
- Changing where money goes is a fraud risk, so the system **tells the owners** whenever an account is added or changed (the principal included), without the key or the account. The page says so, in one line, so nobody is surprised. It does not promise delivery of the message (the screens that start a notice never do).
- Making another account the principal asks first, and removing the principal is refused while there are others.

## Layout

Desktop, a partner with two accounts:

```
+------------------------------------------------------------------+
| Parceiros / Pedro                                                |
|                                                                  |
| Contas para pagamento de Pedro      [ + Nova conta para pagamento ] |
| Como a companhia paga Pedro. A principal é a que vale para os    |
| próximos pagamentos.                                             |
|                                                                  |
| Dados   Contas para pagamento   Impostos retidos                 |
|         ---------------------                                    |
| Cadastrar ou mudar uma conta para pagamento gera um aviso aos    |
| donos da companhia, por e-mail e WhatsApp. O aviso não leva a    |
| chave nem os dados da conta.                                     |
|                                                                  |
| +--------------------------------------------------------------+ |
| | [Principal]  PIX                                       [..]  | |
| |   Tipo da chave   Celular                                    | |
| |   Chave           (14) 99999-1111               [ Copiar ]   | |
| |   Titular         O próprio Pedro                            | |
| |   Observações     —                                          | |
| |--------------------------------------------------------------| |
| |  Conta bancária (TED)                                  [..]  | |
| |   Banco           001 · Corrente                             | |
| |   Agência         0101                          [ Copiar ]   | |
| |   Conta           12345-6                       [ Copiar ]   | |
| |   Titular         Maria Souza · 123.456.789-09               | |
| |   Observações     Conta da esposa                            | |
| +--------------------------------------------------------------+ |
+------------------------------------------------------------------+
```

`max-w-3xl`. The accounts are a plain list (an `ul`, one bordered block per account, no cards inside cards), the principal first, then by creation (the API's order). Each block is a `PaymentAccountSummary` (7.10) with the badge **Principal** (`default`, `Star`) on the principal, and the menu "Ações da conta para pagamento {resumo}" at the right. The `SectionNav` is the partner's (`partner-form.md`, "The partner's pages").

Phone (360 px): the primary button goes under the title, full width; each block shows its pairs stacked, the "Copiar" buttons full width at 44 px under their value, and the menu button at the top right.

## Components

`PageHeader` with `Breadcrumb`, `SectionNav`, `PaymentAccountSummary` (7.10, `components/shared`), `Badge` (6.9), `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Row actions

The menu button is named "Ações da conta para pagamento {resumo}" ("…PIX (celular) de Maria Souza", "…Conta bancária 001, agência 0101"). `{resumo}` is unique within the list (below).

| Item | Visible when | What it does |
|---|---|---|
| Editar (or "Ver" without `partner_payment_account:update`) | always | goes to `/parceiros/{id}/contas-para-pagamento/{conta_id}` |
| Tornar principal | owner or `partner_payment_account:update`; the account is not the principal | the confirmation below |
| Remover | owner or `partner_payment_account:delete`; after a `Separator`, `text-destructive`. On the principal while there are other accounts it is disabled, with the second line "É a conta principal. Escolha outra antes de removê-la." | the confirmation below |

**Tornar principal (`simple`):** title "Tornar esta a conta principal de {nome}?"; text "Os próximos pagamentos usam esta conta. A mudança gera um aviso aos donos da companhia."; buttons "Cancelar" and "Tornar principal" (pending "Salvando…"). Success: toast "Conta principal alterada." and the list is read again with the badge moved.

**Remover (`simple`):** title "Remover a conta para pagamento {resumo}?"; text "Ela sai da lista de contas de {nome}. Esta ação não pode ser desfeita." (the only account: "Ela sai da lista, e {nome} fica sem conta para pagamento. Esta ação não pode ser desfeita."); buttons "Cancelar" and "Remover" (pending "Removendo…"). Success: toast "Conta para pagamento removida." If the API refuses with `primary_payment_account` ("Esta é a conta principal. Escolha outra conta principal antes de removê-la."), its message shows in an `Alert` inside the dialog (it should not happen, since the menu item is disabled; it covers a page that was out of date). Removing sends no notice to the owners.

**`{resumo}` names one account and is unique in the partner's list**, so two menus, two dialogs, and two titles never read the same. One function builds it from the account and from the whole list of the partner's accounts (the list is complete: it has no pager). It never contains the key or the account number.

1. **The way:** "PIX (CPF ou CNPJ)", "PIX (celular)", "PIX (e-mail)", "PIX (chave aleatória)"; "Conta bancária 001, agência 0101" (the bank's code and the agency, which are shown on the screen anyway); "Boleto"; "Cheque"; "Dinheiro".
2. **The holder**, when someone else receives: " de {nome do titular}" ("PIX (celular) de Maria Souza"). Nothing when the partner himself receives.
3. **If another account of the list has the same text so far**, add ", cadastrada em {dd/MM/yyyy às HH:mm}" (from `created_at`, in Brasília time): "PIX (celular), cadastrada em 12/10/2026 às 14:32" and "PIX (celular), cadastrada em 15/10/2026 às 09:10".
4. **If two still have the same text** (registered in the same minute, which "Cadastrar e adicionar outra" can do), add " ({n} de {total})", where n is its position among the equal ones in the list's order (the principal first, then `created_at`, `id`): "PIX (celular), cadastrada em 12/10/2026 às 14:32 (2 de 2)".

The text only gets longer for an account that needs it, so the usual name stays short ("PIX (celular)"). It is used in the menu button's name, in the title of "Remover", in the title of the edit page (`payment-account-form.md`, which reads the same list), and as the `aria-label` of the block of the account (a `div role="group"` inside the `li`, so that its "Copiar" buttons are read inside their account).

## Actions

| Action | What it does | Call |
|---|---|---|
| Nova conta para pagamento (`partner_payment_account:create`) | goes to `/parceiros/{id}/contas-para-pagamento/nova` | none |
| Open the page | loads the partner and its accounts | `GET /partners/{id}` (`party_partner_get`); `GET /partners/{id}/payment-accounts` (`party_partner_payment_account_list`) → `{ data: [{ id, partner_id, method, pix: { key_type, key }, bank_account: { bank_code, branch, number, kind }, holder: { name, document }, notes, primary, created_at }] }`, the principal first, then by `created_at`, `id`; the object of another method, and `holder` of the partner himself, are `null` |
| Tornar principal | the confirmation | `PATCH /partners/{id}/payment-accounts/{conta_id}` `{ primary: true }` (`party_partner_payment_account_update`); `primary: false` is never sent |
| Remover | the confirmation | `DELETE /partners/{id}/payment-accounts/{conta_id}` (`party_partner_payment_account_remove`) |
| Copiar | copies one value (6.3) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the real title and the `SectionNav`; 2 skeleton blocks |
| Empty | `Empty` with icon `Landmark`, title "Nenhuma conta para pagamento", text "Cadastre como {nome} recebe: PIX, conta bancária, boleto, cheque ou dinheiro. A primeira conta cadastrada vira a principal.", button "Cadastrar conta para pagamento" (only with `partner_payment_account:create`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Not found | the partner is removed or does not exist (404 `not_found`): the not-found state (6.7), "Voltar para parceiros" |
| No permission | `ForbiddenState` (without `partner_payment_account:read`, or without `partner:read`) |
| Tornando principal, Removendo | the dialog's confirm button "Salvando…" / "Removendo…" |
| 409 `conflict` | toast with the API's message; the list is read again |
| Copied | the button reads "Copiado" for 3 seconds (6.3) |
| Success | the toasts above |

## Responsive

360 px as above. The confirmations stay in the center, 16 px from the edges, with stacked footers (6.4); the menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` "Contas para pagamento de Pedro" (`<title>` "Contas para pagamento de Pedro · {APP_NAME}"); each account is a list item whose heading-less text starts with its method; the pairs are `dl`.
- **Principal** is a word with a star icon, never color alone. The copy buttons follow 6.3: "Copiar chave PIX", "Copiar agência", "Copiar número da conta" as their accessible names, a hidden polite status "Chave PIX copiada." (never the value), and "Copiado" for 3 seconds with the `Check` icon. The key is real selectable text.
- The sentence about the notice to the owners is plain text under the `SectionNav`, read before the list.
- Each account is a `div role="group"` named by its `{resumo}` (unique in the list), so two accounts of the same way are told apart by name and the buttons inside keep their short names ("Copiar chave PIX").
- The disabled "Remover" keeps its reason as visible text. Focus after a removal goes to the page heading; after "Tornar principal", to the list itself (the `ul` of the accounts, with `tabIndex={-1}`), which is named by the page title through `aria-labelledby` pointing to the `h1` ("Contas para pagamento de Pedro"), because the page has no heading of its own above the list.

## Acceptance criteria covered

From `docs/product/features/partner-payment-accounts.md`:

| AC | Where |
|---|---|
| AC-1 (a first PIX key of type CPF is saved without punctuation and is the principal) | the badge **Principal** on the first account; the form is `payment-account-form.md` |
| AC-2 (a second account is not principal; making it principal moves the badge; `primary: false` is refused) | "Tornar principal" and its confirmation; the page never sends `primary: false` |
| AC-7 (the principal is not removed while there are others; the only account can be) | the disabled "Remover" and the sentence of the confirmation |
| AC-9 (without `partner_payment_account:read` the accounts are not seen; without `:create`, `:update`, `:delete` they are not changed) | `ForbiddenState`; the actions are absent without their permission |
| AC-10 (the owners are told when an account is added or changed, never with the key or the account; nothing when one is removed) | the line under the `SectionNav`, the sentence of "Tornar principal", and the absence of any such sentence in "Remover" |

AC-3, AC-4, AC-5, AC-6, and AC-8 are in `payment-account-form.md`; AC-14 (slice 2) is in `screens/finance/title.md`; AC-11, AC-12, and AC-13 are the audit, the purge, and the export, with no screen of their own.

## Open points

- The shape of an account in the response is assumed from the request's (`pix`, `bank_account`, `holder`, `notes`, `primary`), as the module documents the routes and the DTO is not built yet; the screen follows the real names when it is.
- The "Copiar" buttons put a PIX key, an agency, or an account number on the clipboard. They are in the screen because the clerk's whole task is pasting them into the bank's app; `security-qa` may want them confirmed.
