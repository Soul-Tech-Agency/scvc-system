# Contas e caixa

**Route:** `/financeiro/contas` · **Layout:** App · **Users:** the owner or manager (where the money is), the financial clerk; read-only for anyone with only `account:read` · **Permission to open:** owner or `account:read`; the actions need `account:create`, `account:update`, `account:delete`, and `transaction:create` (transfer) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/accounts-and-transactions.md` (Account, Transaction, Account usecases, Routes). Contract: `src/infra/http/account.rs` (`finance_account_*`). Patterns: `design-system.md` 6.1, 6.5, 6.6, 6.9 (accounts), 7.1, 8.

## Purpose

The company's bank accounts, cash boxes (caixas), and cards (cartões, #78 S2), each with its balance now. It answers "quanto temos, e onde?" and is the way into each account's extrato (`transactions.md`), into a transfer between accounts, and into registering or editing an account.

An account is a place for money, not a person: a bank account has its bank, agência, and number; a caixa and a cartão have none. A cartão's balance is negative while its fatura is open (the purchases are saídas), and goes back to zero when the fatura is paid by a transfer from a bank account (AC-16). The balance is never typed: it is the opening balance plus the lançamentos, computed by the API.

## Layout

```
+------------------------------------------------------------------------------+
| Contas e caixa                                           [ + Nova conta ]    |
| 4 contas · Saldo total R$ 125.250,00                                         |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | Conta               Tipo      Banco                        Saldo     [..] | |
| |--------------------------------------------------------------------------| |
| | Sicredi Principal   [Banco]   748 · Ag. 0101 · 12345-6   R$ 120.000,00 [..] | |
| | Caixa da balança    [Caixa]   —                          R$ 13.200,00  [..] | |
| | Cartão Fazenda      [Cartão]  —                          −R$ 3.150,00  [..] | |
| | Itaú Reserva        [Banco]   341 · Ag. 0911 · 55012-3   −R$ 4.800,00  [..] | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

The negative balance has the minus sign and `text-destructive` (7.1). The list is small: the screen requests `per_page=100` and shows the pager only past 100 accounts (6.1). The total in the description is `meta.totals.balance`: every account of the company, without the credit cards that have bills, whose debt is in Contas a pagar (a card account without bills still lowers it). When something is owed on those cards, " · Total devido nos cartões {valor}" (`meta.totals.cards_owed`) comes after it.

Phone (360 px): list rows: the name as a link with the type badge, "Banco 748 · Ag. 0101 · 12345-6" below in `text-muted-foreground`, then "Fechada até {mm/aaaa}" for an account with a closed month, the balance at the right, the actions button at the top right.

The company's debit cards come in a section of their own under this table, and "Novo cartão" (`outline`, `CreditCard`, with `account:create`) is beside "Contas entre companhias": `cards.md`.

## Components

`PageHeader`, `DataTable` with `mobileRow` (no filters, no pager unless needed), `Badge` (6.9), `Money`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Conta | the `name` as a link to `/financeiro/contas/{id}`; under it, for an account with a closed month, "Fechada até {mm/aaaa}" in `text-muted-foreground` (`period-lock.md`) | left | `name`, `last_closed_month` |
| Tipo | the badge Banco, Caixa, or Cartão (6.9) | left | `kind` |
| Banco | "{código} · Ag. {agência} · {número}" for a bank account; "—" for a caixa and a cartão (the screen never reads `bank` for a kind other than `bank`; ADR 0025) | left, `tabular-nums` | `bank.bank_code`, `bank.branch`, `bank.number` |
| Saldo | `Money`, negative in `text-destructive` with the minus sign | right, `tabular-nums` | `balance` |
| (Ações) | `MoreHorizontal` menu | right | — |

The order is the API's (`name, id`). There are no filters: a company has few accounts.

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Ver lançamentos | owner or `transaction:read` | goes to `/financeiro/lancamentos?conta={id}` |
| Transferir | owner or `transaction:create`, and the company has two or more accounts | goes to `/financeiro/lancamentos/novo?tipo=transferencia&conta={id}`, with this account as the origin |
| Editar (or "Ver" without `account:update`) | always | goes to `/financeiro/contas/{id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=account&registro={id}` |
| Remover | owner or `account:delete`; separated by a `Separator`, `text-destructive`. Disabled with the second line "Zere o saldo antes." when the balance is not zero | the confirmation below |

The menu button is named "Ações da conta {nome}".

**Remover confirmation (`simple`):** title "Remover a conta {nome}?"; text "Ela sai da lista de contas. Só é possível com o saldo zerado. Os lançamentos que ela teve continuam no histórico. Se precisar dela de novo, restaure em “Contas removidas”."; buttons "Cancelar" and "Remover". Success: toast "Conta removida." and the list reloads. If the API refuses with `account_has_balance`, its message appears in an `Alert` inside the dialog, with the line "Zere o saldo com uma transferência ou um lançamento e tente de novo." and the link "Ver lançamentos" (with `transaction:read`). Purging an account (owner only, only one with no lançamentos) has no screen (Q11).

**With closed months** (`last_closed_month` not null; user, 2026-12-29): the same title and buttons, and the text is "Esta conta tem meses fechados até {mm/aaaa}. Removida, ela sai do fechamento. O histórico fica guardado." Only an owner removes it: "Remover" sends `confirm_closed_months=true`; for anyone else the text ends with "Só um dono pode removê-la." and "Remover" is disabled. A 422 `account_has_closed_months` (a month closed meanwhile) shows its message inside the dialog.

## Actions

| Action | What it does | Call |
|---|---|---|
| Nova conta (`account:create`) | goes to `/financeiro/contas/nova` | none |
| Contas removidas (owner or `account:delete`; `outline`, `Archive`, before "Contas entre companhias"; in "Mais ações" on a phone) | goes to `/financeiro/contas/removidas` (`removed-accounts.md`) | none |
| Contas entre companhias (owner only; `outline`, `Building2`, beside "Nova conta"; in "Mais ações" on a phone) | goes to `/financeiro/contas/entre-companhias` (`shared-accounts.md`, #78) | none |
| Open the list | loads the accounts with their `balance` (opening balance plus the lançamentos not removed); the list takes only `page` and `per_page` | `GET /accounts?page=1&per_page=100` (`finance_account_list`) |
| Remover | the confirmation above | `DELETE /accounts/{id}` (`finance_account_remove`; 422 `account_has_balance` when the balance is not zero; 409 `conflict` when it changed at the same time) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 4 skeleton rows (3 list items on a phone) |
| Empty | `Empty` with icon `Landmark`, title "Nenhuma conta cadastrada", text "Cadastre as contas bancárias, os caixas e os cartões da companhia. As baixas, as transferências e os lançamentos usam essas contas.", button "Cadastrar conta" (only with `account:create`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Removing | the dialog's confirm button "Removendo…" |
| Success | toast "Conta removida." |

## Responsive

360 px as above; the primary button goes under the title, full width.

## Accessibility

- Table `caption` "Lista de contas e caixa"; the first column is the link; the type is a word in a badge with an icon.
- A negative balance is written with the minus sign; the red is never the only signal.
- Focus after a removal goes to the page heading.

## Acceptance criteria covered

#78 S2: AC-15 (a cartão is listed and chosen like any account), AC-16 (its negative balance while the fatura is open, in the row and in the total). #129: AC-15 (until when the account is closed, under its name). Otherwise none (no feature spec). Derived from Account: the balance is computed, not stored; `list` is ordered by `name, id`; a name is unique among the accounts not removed; an account is removed only with a zero balance.

## Open points

- **#78 S2, for the PO:** a row action "Pagar fatura" on a cartão (a transfer with the cartão as the destination) would save steps, but the transfer form takes only the origin from the link today (`conta={id}`), and the spec makes paying the fatura an ordinary transfer. Not designed; "Transferir" stays as for any account. The page title "Contas e caixa" is kept (the menu and breadcrumbs use it); renaming it is a navigation decision for the PO.

- The sum of balances (Q35) is computed on the screen, only when the list fits one page; the API gives no total for accounts.
- Whether a removed account's name can be reused is the API's rule (uniqueness ignores removed ones); the form shows the API's message on a duplicate.
