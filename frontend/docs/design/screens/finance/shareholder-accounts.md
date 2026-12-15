# Conta corrente de sócios (list)

**Route:** `/financeiro/conta-corrente-de-socios` · **Layout:** App · **Users:** the owner and the office clerk (posts the entries); anyone the owner gave "Ver conta corrente de sócios" reads · **Permission to open:** owner or `shareholder_account:read` · **Actions on this page:** "Novo lançamento" needs owner, or `shareholder_account:post` + `shareholder_account:read` + `transaction:create` · **Company kinds:** `grain_merchant` only (a farm: `NotAvailableState` without calling the API; the API answers 404 there) · **Status:** proposed

Rules: `backend/crates/finance/docs/shareholder-accounts.md` ("SA"), `docs/product/features/partner-current-account.md` (AC-1, AC-2, AC-11, AC-22, AC-23, AC-33). Contract: ADR 0047 D2, D8 and `0047-shareholder-current-account.openapi.yaml` (`finance_shareholder_account_list`, `finance_shareholder_ledger_pending_list`). Patterns: `patterns-states.md` (6.6 to 6.8), `patterns-dialogs.md`, `patterns-badges.md`, `voice-tone.md` (rules of 2026-12-15). Sister screens: `shareholder-statement.md` (the sócio's page), `shareholder-entry-dialogs.md`, `shareholder-bill.md`, `shareholder-title-settle.md`, `shareholder-pending.md`, `shareholder-conversion.md`, `shareholder-history-review.md`; the position of S0 is `shareholder-position.md`.

**About the texts.** Every pt-BR text in the `shareholder-*.md` specs is **proposto** (the user approves texts later), except the ones marked *existente*: words already decided by the user or written in an approved spec ("Retirada de sócio", "Aporte", "Acerto em dinheiro", "Baixa contra a conta corrente", "Estornado", "Não cobrar", "Não cobrado", "A favor de {sócio}", "A favor da empresa", "Zerado", and the AC texts quoted as such). Quotes inside texts are curly, “ ”.

## Purpose

One question: **how much do the Cerealista and each sócio owe each other, right now?** The list shows each sócio with his balance and sends the clerk to his statement. It is the home of the area; the entries are posted from the statement or from here with "Novo lançamento".

- The ledger is **posted** (unlike the Position of S0, which only confers). Everything here moves money or the books, so every action goes through a dialog that shows its effect (`shareholder-entry-dialogs.md`).
- Credit means the company owes him more; debit means he owes the company more. The screens never write a minus sign or red for the balance: the words carry the direction (as `shareholder-position.md` does).

```mermaid
flowchart TD
    M["Menu: Financeiro > Conta corrente de sócios"] --> L["Lista dos sócios"]
    L -->|"linha"| S["Extrato do sócio (shareholder-statement.md)"]
    L -->|"Novo lançamento"| N["Dialog: Aporte, Retirada de sócio ou Acerto em dinheiro"]
    N -->|"201"| S
    L -->|"selo A lançar"| P["Seção A lançar do extrato (shareholder-pending.md)"]
    P --> S
```

## Menu entry

Group **Financeiro**, label **"Conta corrente de sócios"** (proposto), route `/financeiro/conta-corrente-de-socios`, icon `BookUser`, visible to the owner or with `shareholder_account:read`, `grain_merchant` only. Place: right after "Posição dos sócios" (`system/navigation.md`). On the statement the entry stays active (`alsoActiveFor`).

## Layout

```
+--------------------------------------------------------------------------------------------+
| Conta corrente de sócios                                      [ + Novo lançamento ]        |
| O que a Cerealista e cada sócio devem um ao outro, lançamento por lançamento.              |
|                                                                                            |
| (!) 2 itens a lançar. Ficam fora dos saldos até alguém lançar.      [ Ver onde ]           |
|                                                                                            |
| +----------------------------------------------------------------------------------------+ |
| | Sócio                       Saldo                    Último lançamento     A lançar     | |
| | Marco Antônio Martins Ramos  A favor da empresa      20/01/2026            [2 a lançar] | |
| |                              R$ 10.000,00                                         [>]   | |
| | Carlos                       A favor de Carlos       15/01/2026            —            | |
| |                              R$ 3.000,00                                          [>]   | |
| | Ex-sócio Ana [Ex-sócio]      Zerado                  02/11/2025            —            | |
| +----------------------------------------------------------------------------------------+ |
| Saldo de cada sócio com todos os lançamentos até hoje. Estornos entram na conta.           |
+--------------------------------------------------------------------------------------------+
```

(The names and figures are illustrative.) Components: `PageHeader` (action "Novo lançamento"), `Table` (not `DataTable`: no paging, no filters; rows are links, like `shareholder-position.md`), `Alert`, `Badge`, `Money`, `DateTime`, `Skeleton`, `Empty`, `ForbiddenState`, `NotAvailableState`, `RequirePermission`. Local to `features/finance`: `ShareholderNetCell` (reused from `shareholder-position.md`: the direction in words on the first line, the **absolute** amount on the second).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Sócio | the name as a link to the statement, accessible name "Ver o extrato de {nome}"; a `Badge` `outline` "Ex-sócio" when `is_current` is false; `ChevronRight` `aria-hidden` | left | `partner_name` (`null`: "Sem nome"), `is_current` |
| Saldo | `ShareholderNetCell`: "A favor de {nome}" / "A favor da empresa" / "Zerado" and the absolute amount | right | `balance` (sign = who: `> 0` a favor do sócio, `< 0` a favor da empresa) |
| Último lançamento | `dd/MM/yyyy`; "—" when `null` | left, `tabular-nums` | `last_entry_on` |
| A lançar | `Badge` `warning` with `Clock` and "{n} a lançar" when the sócio has open items (see "A lançar" below); "—" otherwise | left | from `GET /shareholder-ledger-pending` grouped by `partner_id` |

- Order: the API's (by name). No row opens by itself, even with one sócio.
- A former sócio (`is_current` false) stays listed while he has entries (AC-11) and shows the badge "Ex-sócio". His statement explains what he still takes (see `shareholder-statement.md`).
- The footer line (`text-muted-foreground`): "Saldo de cada sócio com todos os lançamentos até hoje. Estornos entram na conta."

## "A lançar" on the list

`GET /shareholder-ledger-pending` (unresolved items, `full_read`) is read with the list. When at least one item is open for any sócio: an `Alert` `warning` (`TriangleAlert`) above the table, `role="status"`: title "{n} item a lançar" / "{n} itens a lançar", text "Ficam fora dos saldos até alguém lançar." and the button "Ver onde" (focuses the first sócio with items and sets the row's badge as the link target: it goes to that statement, section "A lançar"). Without `shareholder_account:post` the text adds "Peça a quem pode lançar na conta corrente." Not drawn with no item. If the read of the pending items fails while the list works, the list is drawn and a muted line says "Não foi possível ver os itens a lançar." with "Tentar de novo" (the balance is never blocked by it).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list | reads the sócios and their balances; the pending items | `GET /shareholder-accounts` (`finance_shareholder_account_list`); `GET /shareholder-ledger-pending` |
| Open a sócio (row) | goes to `/financeiro/conta-corrente-de-socios/{partner_id}` | none |
| Novo lançamento | opens `NewEntryDialog` (`shareholder-entry-dialogs.md`) with the sócio field empty (the clerk picks him there); visible to who may post | none until the dialog submits |

TanStack Query keys `shareholderLedgerKeys.accounts()`, `.statement(partnerId, from, to, page)`, `.pending()`; `staleTime` 30 s; every write of this area invalidates `shareholderLedgerKeys.*` and `shareholderKeys.*` (the Position) and the transactions list. Changing the active company clears the cache.

## States

| State | What the user sees |
|---|---|
| Loading, first | header, then a skeleton of 3 rows (5 list rows below 768 px) |
| Loading, again | old rows at `opacity-60`, `aria-busy="true"` |
| Empty (no sócio in Settings and no entries) | `Empty`, icon `BookUser`, title "Nenhum sócio cadastrado", text "Os sócios são escolhidos nas configurações do Financeiro. Quando houver sócios, a conta corrente de cada um aparece aqui.", button "Abrir configurações" (`/financeiro/configuracoes`) only for a member who can open it |
| Error | `Alert` destructive with the API's message (or "Sem conexão com o servidor. Confira a internet e tente de novo.") and "Tentar de novo" (refetch only) |
| No permission (403, or a deep link) | `ForbiddenState`: "Sem permissão para ver esta página" / "Peça a um dono da companhia para liberar o acesso." The menu entry is absent without the permission |
| A farm | `NotAvailableState` ("Esta área não existe para a sua companhia"), no API call |
| Can read but not post | the page without "Novo lançamento"; rows and statements work |
| Success of a new entry | the dialog closes, toast (`shareholder-entry-dialogs.md`), the list reads again, focus to the new row's name link |

## Responsive and accessibility

- ≥ 768 px: the table above. < 768 px: each sócio is a list row (a link, 56 px at least): the name and the "Ex-sócio" badge, then the net block with its words, then "Último lançamento {data}" and the "A lançar" badge; `ChevronRight` at the end. "Novo lançamento" goes under the title at full width, 44 px. At 360 px nothing scrolls sideways.
- Real `table` with a hidden `caption` "Contas correntes dos sócios", `th scope`. The balance is words plus amount, never colour. The `Alert` is `role="status"` (it is information that does not interrupt); the badge "A lançar" is text with an icon. One tab stop per row (the link covers the row).

## Settings: the fee switch goes away (AC-33, decided 2026-12-15)

Sócios never pay storage, cleaning or drying fees (always, no switch). Changes for the owner of `settings.md` and `shareholder-withdrawal-exemption.md` (this spec does not edit them):

- **Hide** the option "Retiradas de sócios sem taxa" (`shareholder_withdrawals_fee_free`) from the Settings screen. The API field stays in `GET/PATCH /finance/settings`; the screen no longer draws it and no longer sends it (PATCH sends only what changed).
- Next to the field that chooses the sócios, a helper `text-muted-foreground` (proposto): "Sócios não pagam taxa de secagem, limpeza nem armazenagem. Quirera pode ser cobrada, em grão."
- Fee receivables already charged to a sócio stay; the office waives them one by one with "Não cobrar" (`patterns-not-charged.md`). Nothing changes on screen for them.
- When a sócio is removed from the sócios, Settings keeps the current save flow; the helper below the field adds (proposto): "Quem sai da lista continua com a conta corrente e só recebe Acerto em dinheiro e estornos." (AC-11).
- The assistant cannot change who is a sócio; if it tries, the API says "Altere os sócios na tela." (the screen is the only path).

## Acceptance criteria covered

AC-1 (the list, balance per sócio, Settings link), AC-2 (balance in words, never stored by hand), AC-11 (a former sócio stays listed, "Ex-sócio"), AC-22 (menu hidden, 403 → `ForbiddenState`), AC-23 (a farm: not available), AC-33 (no fee switch; "Quirera devida" is on the statement), AC-10 (the statement is the next screen).

## Contract gaps and questions for the Architect (proposed)

1. **`version`.** Register and reverse need `version` = "the number of entries of that sócio the client read" (ADR 0047 D8.2). The list and the statement answer only the period's `meta.total`, not all of the sócio's entries. Add `entries_count` (or `version`) to `ShareholderAccountSummary` and to the statement's `data`, and say which the client sends.
2. **Pending items.** `GET /shareholder-ledger-pending` is in the ADR (D4.5) but not in the OpenAPI fragment: its shape is needed (see `shareholder-pending.md`, "Fields read").
3. No `schema.ts` change by this spec; the frontend integration task regenerates it.
