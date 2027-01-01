# Lançamentos

**Route:** `/financeiro/lancamentos` · **Layout:** App · **Users:** the financial clerk (what went in and out of each account, typed entries), the owner or manager (the extrato); read-only for anyone with only `transaction:read` · **Permission to open:** owner or `transaction:read`; the actions need `transaction:create`, `transaction:update` (Editar, `transaction-edit.md`), and `transaction:delete`; the account filter needs `account:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/accounts-and-transactions.md` (Account, Transaction, Transaction usecases, Account usecases: transfer, Routes), `backend/crates/finance/docs/titles-and-settlements.md` (Settlement). Contract: `src/infra/http/transaction.rs` (`finance_transaction_*`) and `account.rs` (`finance_account_transfer`). Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 6.12 (finance pickers), 7.1, 7.4, 8.

## Purpose

The extrato: every entrada and saída of money in the company's accounts, newest first. A lançamento has four origins, and the list says which:

- **Manual:** typed by the clerk (a deposit, a bank fee, a payment with no conta), with a category.
- **Baixa:** made by a baixa on a conta a pagar or a receber; it is read here, never typed, and leaves with the estorno of the baixa.
- **Transferência:** one side of a move between two accounts of the company; the other side is in the other account.
- **Cartão de crédito:** "Pagamento de fatura" (`card_bill`) and "Reembolso no cartão" (`card_refund`), read here and undone on the bill (`card-bills.md`). They have no "Editar", and "Estornar" is disabled with "É de uma fatura de cartão. Estorne pela fatura.". A charge is a manual lançamento on the card's own account: it has neither "Editar" nor "Estornar". All three have "Ver faturas", to the bills of the card, with `title:read` and `account:read`; the card is found by its `credit.account_id`, only while `CREDIT_CARDS_OFFERED` is on. Without `account:read`, or with the card removed, a charge isn't recognised and the API refuses to change it (422 `transaction_on_card`); the interest of a bill's payment is refused the same way (422 `transaction_of_card_bill`).

With the filter "Conta" set, the page is the extrato of that account, and its header says the account's balance now.

## Layout

```
+------------------------------------------------------------------------------------------+
| Lançamentos                                [ Transferir ]  [ + Novo lançamento ]         |
| 46 lançamentos                                                                           |
| Conta: Sicredi Principal · Saldo atual R$ 120.000,00                                     |
|                                                                                          |
| [ Conta: Sicredi Principal v ] [ Período: Este mês v ] [ Sentido: Todos v ]              |
| [ Categoria: Todas v ]                                                  Limpar filtros   |
| +--------------------------------------------------------------------------------------+ |
| | Data         Descrição                          Conta        Entrada       Saída   [..]| |
| |--------------------------------------------------------------------------------------| |
| | 13/11/2026   Pagamento Compra de Soja…          Sicredi             —   R$ 10.980,00 | |
| |              Baixa de conta a pagar                                                  | |
| | 10/11/2026   Transferência para o caixa         Sicredi             —    R$ 5.000,00 | |
| |              Transferência para Caixa da balança                                     | |
| | 09/11/2026   Tarifa bancária                    Sicredi             —       R$ 38,00 | |
| |              Manual · Outras despesas                                                | |
| | 05/11/2026   Depósito de venda no balcão        Sicredi   R$ 2.300,00           —   | |
| |              Manual · Outras receitas                                                | |
| +--------------------------------------------------------------------------------------+ |
| 1–20 de 46      Linhas por página [20 v]                  < Anterior 1 2 3 Próxima >     |
+------------------------------------------------------------------------------------------+
```

The first column of the table is the date; the description is plain text because a lançamento has no page of its own. Under the description, in `text-muted-foreground`, the origin: "Baixa de conta a pagar" or "Baixa de conta a receber" (a link to the conta, `/financeiro/contas-a-pagar/{title_id}` for a saída and `/financeiro/contas-a-receber/{title_id}` for an entrada; the API gives the conta's id, not its description), "Transferência para {conta}" or "Transferência de {conta}" (a link to the extrato of that account; an account removed since reads "Transferência para uma conta removida" or "Transferência de uma conta removida", as plain text), or "Manual · {categoria}" ("Manual · Categoria removida" when the category is gone). A lançamento of origin `intercompany` (#78) reads "Pagamento da {companhia}: {descrição}", its origin line "Pago para a {companhia} · cria uma conta a receber" with "Ver a conta a receber", and its menu has "Estornar pagamento" for an owner, with "Estornar" disabled (`intercompany-payment.md` section 4). An entrada kept as the customer's credit (`customer_credit`) adds " · ficou como crédito do cliente" and is found by no category. A credit given back (origin `credit_return`) reads "Devolução a cliente", has no "Editar", and its "Estornar" is disabled with "É a devolução do crédito de um cliente. Desfaça a devolução na conta a receber." (without `settlement:delete` and `title:read`: "…Peça a quem pode desfazer a devolução na conta a receber.")

**Estornado (FIN-P6; user, 2026-12-29).** A manual lançamento or a transfer that was reversed (`deleted_at`) stays in its place in the list: the value struck through, in `text-muted-foreground`, and, under the origin, the badge "Estornado" with "em {data}. Motivo: {motivo}". Without `reversal_reason` (the member can't read it, or nobody said it) only the date shows. It counts in the number of lançamentos, never in a balance: "Saldo" is the one without it. Its menu has neither "Editar" nor "Estornar". A lançamento of a baixa, a card's bill, a credit or another company leaves the list with the estorno of its origin; an estornada baixa is on its conta (`title.md`).

**Pagamento de pessoal (#158).** For who sees Contas a pagar without “Ver o salário de cada pessoa”, a payroll lançamento comes with `payroll_hidden: true`. The line stays, with the date, the account, the amount and the balance, so the balances are the owner's; in the place of the description and the origin there is only "Pagamento de pessoal", in `text-muted-foreground` after a `Lock` icon (`aria-hidden`). No link and no row menu, on the phone too. A reversed one keeps "Estornado" and its date.

**The extrato.** With the filter "Conta" set, a column "Saldo" (the account's balance after each lançamento, `balance_after`) is drawn at the right of "Saída", `Money`, `tabular-nums`, negative with the minus sign and `text-destructive`; on phones it is the last line of the item ("Saldo R$ 120.000,00"). Without a chosen account the column is not drawn: `balance_after` is the balance of the row's own account, and a column of balances of different accounts would be read as one. Rows come newest first, so the balance of a row is the balance after that row and before the one above it. The balance is the account's real one, counted over all its lançamentos: a period, a direction, or a category that hides rows does not change it, so the numbers may jump between two visible rows. "Entrada" and "Saída" are two columns, so the extrato reads as a bank's does; the amount sits in one of them and the other has "—" with the hidden text "não se aplica". Neither is red or green: the column carries the meaning (the stock screens do the same, 6.9).

Phone (360 px): the period and the account inline; the other two filters inside a "Filtros" sheet. Each lançamento is a list item: the description on the first line with the signed amount at the right ("+R$ 2.300,00", "−R$ 38,00"), the date and the account below, the origin on the last line.

## Components

`PageHeader`, `FilterBar` (`AccountSelect`, `PeriodFilter`, `Select`, `CategorySelect`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Money`, `DateTime` (date only), `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the current month, all accounts, newest first (the API's order: `occurred_on` descending, then registration), 20 per page. "Este mês" is the default because the extrato is read by month; the preset "Todo o período" is enabled on this list.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Conta | "Conta: Todas" | `AccountSelect`, first option "Todas as contas" | `conta` (the id) | `account_id` |
| Período | "Período: Este mês" | the presets of 6.2 plus "Todo o período"; default Este mês; on `occurred_on` | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included), not times |
| Sentido | "Sentido: Todos" | Todos; Entradas (`in`); Saídas (`out`) | `sentido` | `direction` |
| Categoria | "Categoria: Todas" | `CategorySelect` with both kinds, grouped as Despesas and Receitas, first option "Todas as categorias"; one that the API doesn't find, or hides, reads "Categoria: não encontrada" | `categoria` (the id) | `category_id` |
| Talhão | "Safra: {safra}" and "Talhão: Todos" | `PlantingPicker` (6.12): a `HarvestSelect` "Safra" (default the safra in progress; its clear option "Limpar safra"; changing or clearing it clears the talhão, with the polite status of 6.12) then the talhão combobox, first option "Todos"; a farm company and a member with `field:read` | `plantio` (the id) | `planting_id` |
| (chip) Um talhão | "Só deste talhão" with an `X` (`aria-hidden`); one `secondary` button named "Só deste talhão (remover filtro)" (6.2); when the page is opened with `plantio` from a link (a plantio's "Despesas") | none | `plantio` | `planting_id` |

The screen always asks for the reversed ones too (`include_reversed=true`); no filter hides them. A change in any filter goes back to page 1. "Limpar filtros" clears them and puts the period back to Este mês. With one account in the company the "Conta" filter is not drawn.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Data | `occurred_on` | left, `tabular-nums` | `occurred_on` |
| Descrição | the text, cut after 200 characters with "…" when the row has "Editar", whole when it doesn't (there is no other page to read it); the name of the row's menu is always cut; below it the origin line described above | left | `description`, `origin` (`manual`, `settlement`, `transfer`), `category_name`, `counterpart_account_name`, `title_id` |
| Conta | the account's name | left | `account_name` |
| Entrada | `Money` when `direction` is `in` | right, `tabular-nums` | `amount` |
| Saída | `Money` when `direction` is `out` | right, `tabular-nums` | `amount` |
| Saldo | only with an account chosen: the balance of that account after the lançamento | right, `tabular-nums` | `balance_after` |
| (Ações) | `MoreHorizontal` menu | right | — |

The API gives no total of the period (no `meta.totals` on this list): the header shows the count and, with an account chosen, its balance now. A sum of entradas and saídas of the period is not shown (Q35).

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Editar | owner or `transaction:update`, never on a reversed lançamento. On a baixa's lançamento, only for who doesn't have "Corrigir a baixa" (below), disabled with the second line "Vem de uma baixa: peça a quem pode corrigir a baixa." | goes to `/financeiro/lancamentos/{id}/editar` (`transaction-edit.md`); a transfer's side opens the whole transfer |
| Ver a conta | the origin is a baixa and the member may read it | goes to the conta's page |
| Ver o contrato | the lançamento is of a contract's advance (`contract-advances.md`, section 10) and the member has `contract:read` | goes to the contract's page |
| Corrigir a baixa | the origin is a baixa, owner or `settlement:delete` with `settlement:create` and `account:read`, and the item gives the baixa's id | goes to the conta's page with `?baixa={settlement_id}`, which starts `settlement-edit-dialog.md` |
| Ver o extrato de {conta} | the origin is a transfer | sets `conta` to the other account |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=transaction&registro={id}` |
| Estornar | owner or `transaction:delete`, never on a reversed lançamento; separated by a `Separator`, `text-destructive`. Disabled with the second line "Vem de uma baixa: estorne a baixa na conta." for a baixa's lançamento (without `settlement:delete` and `title:read`: "Vem de uma baixa: peça a quem pode estornar a baixa."), and with the sentence of `contract-advances.md`, section 10, for one of an advance | the confirmation below |

The menu button is named "Ações do lançamento {descrição}".

**Estornar confirmation (`simple`, with a required reason; FIN-P6):**

- A manual lançamento: title "Estornar o lançamento “{descrição}”?"; text "O saldo da conta volta ao que era, e o lançamento continua no extrato, marcado como Estornado. Esta ação não pode ser desfeita."
- A transfer: title "Estornar a transferência?"; text "Os dois lados são estornados: a saída de {conta de origem} e a entrada em {conta de destino}. Os dois saldos voltam ao que eram, e os dois lançamentos continuam no extrato, marcados como Estornado. Esta ação não pode ser desfeita."
- "Motivo do estorno": the required `Textarea` of `ConfirmDialog`, with "Obrigatório, pelo menos 10 caracteres." under it, sent trimmed as `reason`. Empty: "Escreva o motivo do estorno (pelo menos 10 caracteres)." under it, and nothing is sent; the API refuses a shorter one with the same sentence (422 `invalid` on `reason`), under the field too.
- Buttons "Cancelar" and "Estornar". Success: toast "Lançamento estornado." ("Transferência estornada.") and the list reloads. If the API refuses with `transaction_from_settlement`, its message shows in an `Alert` inside the dialog, with the line "Para desfazer este lançamento, estorne a baixa na página da conta." and the link "Ver a conta". `transaction_of_contract_advance` and `period_closed` (the month is closed) show their message the same way, with nothing else.

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo lançamento (`transaction:create`) | goes to `/financeiro/lancamentos/novo` (with `conta` when one is chosen) | none |
| Transferir (`transaction:create`, two or more accounts) | goes to `/financeiro/lancamentos/novo?tipo=transferencia` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /transactions?include_reversed=true&page=&per_page=&account_id=&from=&to=&direction=&category_id=` (`finance_transaction_list`) |
| The account's header line | the name and the balance of the chosen account | `GET /accounts/{id}` (`finance_account_get`) |
| Estornar | the confirmation above; a transfer's side reverses both sides | `DELETE /transactions/{id}` with `reason` (`finance_transaction_remove`; 422 `transaction_from_settlement` for a baixa's lançamento) |
| Limpar filtros | as above | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty (the default filters) | `Empty` with icon `BookText`, title "Nenhum lançamento neste período", text "Cada baixa, transferência e lançamento manual aparece aqui. Escolha um período maior para ver mais.", buttons "Mudar o período" and (only with `transaction:create`) "Novo lançamento" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum lançamento corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver as contas. Peça a um dono a permissão “Contas e caixa: Ver”." (or "Você não tem permissão para ver as categorias."); the other filters keep working |
| Reversing | the dialog's confirm button "Estornando…" |
| Success | the toasts above |

## Responsive

360 px as above; the primary button "Novo lançamento" goes under the title, full width, with "Transferir" `outline` beside or under it. From 768 px the table shows all columns; between 768 and 1023 px "Conta" goes under the date in the first column.

## Accessibility

- Table `caption` "Lançamentos das contas"; the entrada and saída columns have headers, and the cell with no amount has the hidden text "não se aplica"; on phones the sign is written ("+" and "−", U+2212).
- The origin is text and a link, never an icon alone. The result count is announced politely after a filter changes.
- "Estornado" is a badge with its text and the date, never only the struck value.
- Focus after a reversal goes to the page heading.

## Acceptance criteria covered

None (no feature spec). Derived from Transaction: `list` is ordered by `occurred_on DESC, created_at DESC, id DESC` and filters by `account_id`, a period, `direction`, and `category_id`; a manual lançamento and a transfer's side can be reversed (a transfer reverses both sides) and stay in the list; one from a baixa only with the baixa (`transaction_from_settlement`); no lançamento is before its account's opening date.

## Open points

- Answered by the API as built: `balance_after` (the running balance, Q35), flat names (`account_name`, `category_name`, `counterpart_account_name`; Q34), and the category filter finds a baixa's lançamento too (a settlement's transaction carries its conta's category). The totals of the period (entradas and saídas) are not offered; Q35 stays open for them.
- The API refuses a reversal without a reason (`REVERSAL_REASON_REQUIRED`), from the integrations too; this screen always asks for it.
