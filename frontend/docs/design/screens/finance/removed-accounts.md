# Contas removidas

**Route:** `/financeiro/contas/removidas` · **Layout:** App · **Users:** the owner and whoever may remove an account · **Permission to open:** owner or `account:delete` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/accounts-and-transactions.md` (Account usecases: list removed, restore). Contract: `src/infra/http/account.rs` (`finance_account_removed_list`, `finance_account_restore`). Patterns: `design-system.md` 6.1, 6.5, 6.6, 6.9 (accounts), 7.1, 8. Texts approved by the user on 2026-12-24 and 2026-12-25.

## Purpose

An account that was removed leaves every list and total, but keeps its lançamentos. This page lists the removed accounts and brings one back.

Entry: the `outline` button "Contas removidas" (`Archive`) in "Contas e caixa" (`accounts.md`).

## Layout

```
+------------------------------------------------------------------------------+
| Contas e caixa / Removidas                                                   |
| Contas removidas                                                             |
| 2 contas                                                                     |
| Uma conta removida não recebe baixas, transferências nem lançamentos.        |
| Restaure a conta para usá-la de novo.                                        |
|                                                                              |
| | Conta            Tipo     Banco                  Removida em      Saldo  |             |
| | Itaú Reserva     [Banco]  341 · Ag. 0911 · 55…   20/12/2026     R$ 0,00  | [Restaurar] |
| | Caixa antigo     [Caixa]  —                      03/11/2026     R$ 0,00  | [Restaurar] |
+------------------------------------------------------------------------------+
```

Between 768 and 1023 px "Tipo" and "Banco" go below the name in the same cell, so the table keeps four columns.

Phone (360 px): list rows: the name with the type badge, the balance at the right, "Banco 341 · Ag. 0911 · 55012-3" below, "Removida em {data}", and "Restaurar" at full width.

## Components

`PageHeader` with `PageBreadcrumb`, `DataTable` with `mobileRow`, `AccountKindBadge`, `Money`, `ConfirmDialog` (`simple`, `default`), `EmptyState`, `LoadingState`, `Button`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Conta | the name, plain text (a removed account has no page to open) | left | `name` |
| Tipo | the badge Banco, Caixa, or Cartão | left | `kind` |
| Banco | as in `accounts.md` | left, `tabular-nums` | `bank` |
| Removida em | `dd/MM/yyyy` | right | `deleted_at` |
| Saldo | `Money`, negative in `text-destructive` with the minus sign | right | `balance` |
| (Ações) | `outline` button "Restaurar", named "Restaurar a conta {nome}" | right | — |

The order is the API's, the latest removed first. The screen requests `per_page=100` and shows the pager only past it.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list | loads the removed accounts | `GET /accounts/removed?page=1&per_page=100` |
| Restaurar | the confirmation below | `POST /accounts/{id}/restore` with the `version` of the row |

**Restaurar confirmation:** title "Restaurar a conta {nome}?"; text "Ela volta para a lista de contas, com os lançamentos que já tinha, e pode ser usada de novo."; with a balance other than zero, also "O saldo dela, {valor}, volta a contar no saldo total."; when the row's `shared` is true, also "Se outra companhia usava esta conta, compartilhe de novo."; buttons "Cancelar" and "Restaurar".

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 3 skeleton rows |
| Empty | icon `Archive`, title "Nenhuma conta removida", text "As contas que você remover aparecem aqui, caso precise delas de novo.", button "Voltar às contas" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Restoring | "Restaurando…" |
| Success | toast "Conta restaurada.", only while the company of the restore is still the active one; the row leaves the list |
| 409 `account_name_in_use` | inside the dialog, the API's message and "Mude o nome da outra conta e tente de novo." |
| 409 `conflict` | toast with the API's message; the list is read again and the dialog stays open, so a second try uses the new version |
| 404 `not_found` | toast with the API's message; the dialog closes and the list is read again |

## Accessibility

- Table `caption` "Lista de contas removidas"; each button names its account.
- Focus after a restore goes to the page heading.
