# Fechamento: lista dos meses

**Route:** `/financeiro/fechamento` · **Layout:** App · **Users:** the owner (closes, reopens), the finance clerk (uploads and reconciles), anyone who reads accounts (state only) · **Permission to open:** owner or `account:read` (ADR 0045 R5.3, AC-29; **decided by the user 2026-12-16, Q-36 (fech.) (a)**); `bank_statement:create` and `bank_statement:reconcile` add actions only, never the page · **Company kinds:** farm and grain merchant (the Funrural line appears only for a grain merchant)

Rules: `backend/crates/finance/docs/period-close.md` (Required accounts and the month, Who does what). Feature: `docs/product/features/period-close.md`, slices 1 and 2, AC-20, AC-29. Patterns: `design-system.md` 6.1, 6.6, 6.9, 6.28, 7.5, 8. Routes and fields named here are proposed; the Architect decides the contract (usecase names in parentheses).

## Purpose

The home of the close. It answers "até que mês o dinheiro está conferido com o banco?" and "qual mês falta fechar?". One row per month, newest first, with how many accounts are closed and the month's state. A row opens the month (`period-close-month.md`).

Sidebar entry (navigation, section 4): group Financeiro, after "Lançamentos": **Fechamento**, `/financeiro/fechamento`, icon `CalendarCheck`, visible with the permission above (owner or `account:read`; pending Q-36 (fech.), recommended (a)), both kinds. A member with `bank_statement:*` and without `account:read` does not see the entry; the owner grants `account:read` too. (A shared change: see the report.)

## Layout

```
+------------------------------------------------------------------------------+
| Fechamento                                                                   |
| Último mês fechado no financeiro: outubro de 2026                            |
|                                                                              |
| [ Ano: 2026 v ]                                                              |
| +--------------------------------------------------------------------------+ |
| | Mês        Contas fechadas   Estado                                  [..]| |
| |--------------------------------------------------------------------------| |
| | 12/2026    0 de 4            [Aberto]                        [ Abrir ]   | |
| | 11/2026    2 de 4            [Aberto]                        [ Abrir ]   | |
| | 10/2026    4 de 4            [Fechado no financeiro]         [ Ver ]     | |
| | 09/2026    4 de 4            [Reaberto]                      [ Ver ]     | |
| | 08/2026    4 de 4            [Fechado no financeiro]                     | |
| |                              [Alterado após o fechamento]    [ Ver ]     | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

Phone (360 px): each month is a list item: "11/2026" and the state badge on the first line; "2 de 4 contas fechadas" below; the mark on its own line; the whole item is a link. No button column.

The description line is `Último mês fechado no financeiro: {mês por extenso}` (S), or "Nenhum mês fechado ainda." when none. It comes from the status read (AC-29: the finance home shows the same sentence in its own spec).

## Components

`PageHeader`, `DataTable` with `mobileRow` (no pager), `Select` (year), `Badge` (6.28), `Button`, `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Mês | `mm/aaaa` as a link to `/financeiro/fechamento/{aaaa-mm}`; hidden text "novembro de 2026" | left, `tabular-nums` | `month` |
| Contas fechadas | "{n} de {total}" (accounts required for that month) | right, `tabular-nums` | `closed_accounts`, `required_accounts` (names as in the ADR's month list read) |
| Estado | the month badge and, beside it, the mark when present (6.28) | left | `state`, `changed_after_close` |
| (Ação) | `outline` `sm` button "Abrir" (month not closed) or "Ver" (closed or reopened): same link as the first column, for a mouse; hidden on phones | right | none |

Order: newest first; the list starts at the last ended calendar month plus the current one, and goes back to the oldest month any account may close (the earliest first month chosen, or the earliest `opening_on`). Future months are not listed.

## Filters

Only "Ano" (`Select`, default: the year of the month to close next; "Todos" is not offered). URL `ano`. There is no pager: a year holds at most 12 rows, so the year filter is enough (ADR 0045, R3.6). No search.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list | loads the months with their states | `GET /period-closes/months?year=` (`finance_period_months`; proposed) |
| Abrir / Ver / the month link | goes to the month | none |

There are no write actions on this page: closing and reopening start from the month and the account.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 6 skeleton rows (4 list items on a phone) |
| Empty | `Empty`, icon `CalendarCheck`, title "Nenhuma conta para fechar" (S), text "O fechamento confere cada conta com o extrato do banco, mês a mês. Cadastre as contas da companhia para começar." (S), button "Cadastrar conta" (only with `account:create`, goes to `/financeiro/contas/nova`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Month with the mark | the badge "Alterado após o fechamento" beside the state |

## Responsive

As above. The year `Select` is full width on a phone, 44 px.

## Accessibility

- Table `caption` "Meses do fechamento, do mais recente para o mais antigo" (S); the month link has the accessible name "Abrir novembro de 2026" (S).
- State is a word with an icon; "2 de 4" is read as "2 de 4 contas fechadas" through hidden text.
- Focus after changing the year goes to the table's first row link; a polite status says "{n} meses." (singular: "1 mês.") (S).

## Acceptance criteria covered

AC-20 (the page shows "mês fechado no financeiro"), AC-29 (months and their states; the last closed month), AC-37/AC-38 (the "Reaberto" state), AC-39 (the mark).

## Open points

- The oldest month listed depends on each account's first month (Q-8) and on Q-23: with (a) the company's months before an account's first month exist and close without it; with (b) the oldest month is the earliest first month. The list reads whatever the API returns; no screen text changes.
