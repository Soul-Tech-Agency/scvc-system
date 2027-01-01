# Fechamento de um mês

**Route:** `/financeiro/fechamento/{aaaa-mm}` (e.g. `/financeiro/fechamento/2026-11`) · **Layout:** App · **Users:** the owner (closes and reopens), the finance clerk, anyone who reads accounts · **Permission to open:** owner or `account:read`, as `period-close-months.md` (ADR 0045 R5.3; **decided by the user 2026-12-16, Q-36 (fech.) (a)**); `bank_statement:*` adds actions only, never the page; the actions: upload and reconcile need `bank_statement:create` / `bank_statement:reconcile`; close, reopen, "Fechar mês", "Reabrir mês", "sem extrato", and first month are owner only · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/period-close.md` (Close per account, Required accounts and the month, Month lock, Reopen, A SEFAZ cancellation). Feature: `docs/product/features/period-close.md`, slices 1 and 2. Patterns: 6.4, 6.5, 6.9, 6.27 (`ChangeHistory`), 6.28, 7.5, 8. Dialogs of this page: `period-close-dialogs.md`.

## Purpose

One month, all accounts. The owner sees what is still open, goes to each account's reconciliation, closes the month's accounts, and, once the month is closed, sees what it locks and reopens it with a reason. The clerk sees where to work.

## Layout

```
+------------------------------------------------------------------------------+
| Fechamento > novembro de 2026                                                |
| Novembro de 2026  [Aberto]                     [ Reabrir mês ] / [ Fechar mês ]|
| 2 de 4 contas fechadas. O mês fecha sozinho quando a última conta fechar.    |
|                                                                              |
| (i) O mês fechado ainda não trava o estoque. (only while locks.stock is false) |
| (!) Uma nota deste mês foi cancelada na SEFAZ depois do fechamento. ...      |
|                                                                              |
| Contas                                                                       |
| +--------------------------------------------------------------------------+ |
| | Conta             Extrato           Diferença      Estado          [..]  | |
| |--------------------------------------------------------------------------| |
| | Sicredi Principal Enviado 03/12     R$ 0,00        [Conciliada]  [Fechar]| |
| | Sicredi - M. Filho [Sem extrato]    —              [Aberta]   [Conferir] | |
| | Caixa da balança  [Sem extrato]     —              [Fechada]     [Ver]   | |
| | Cartão Fazenda    [Sem extrato]     —              [Fechada]     [Ver]   | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| O que este mês trava                                                         |
|  Dinheiro das contas · Valores não cobrados e contas pagas por outra pessoa · |
|  Notas fiscais recebidas · Funrural · ...                                     |
|                                                                              |
| Histórico do fechamento                                                      |
|  14/12/2026 10:32  Magno reabriu a conta Caixa em 10/2026 · "Nota de ..."    |
+------------------------------------------------------------------------------+
```

Regions, top to bottom: breadcrumb (Fechamento > month); header with the month's name, its badge and mark, and the month action; the description; the notices; "Contas"; "O que este mês trava"; "Histórico do fechamento". At 1280 px the first three share the width; no side column.

**Header action (owner only).**

| Month state | Button | Behavior |
|---|---|---|
| Aberto | none; the description says "O mês fecha sozinho quando a última conta fechar." (AC-20) | the month closes with the last account's close |
| Fechado no financeiro | "Reabrir mês" (`outline`, `LockOpen`) | opens `ReopenMonthDialog` |
| Reaberto, every required account closed | "Fechar mês" (`default`, `Lock`) | opens `CloseMonthDialog` |
| Reaberto, some required account open | "Fechar mês" disabled; under it the visible line "Falta fechar: {conta}, {conta}." with each name a link to its reconciliation (AC-38) | none |

A non-owner sees no button. For a month that is Aberto and whose accounts are all conciliated, nothing more is shown here: the close of the accounts is in the table.

## Notices

| Notice | When | Component and text |
|---|---|---|
| Not locked yet | `locks.stock` false, and the month Fechado or about to close | `Alert` info: "O mês fechado ainda não trava o estoque." (user, 2026-12-29: say only what the server locks today). With `locks.stock` true there is no alert |
| After the close | `changed_after_close` true | `Alert` warning, `TriangleAlert`, title "Alterado após o fechamento", text "Depois do fechamento de {mm/aaaa}, uma nota deste mês foi cancelada na SEFAZ. O mês continua fechado. Avise o contador se a apuração dele precisa mudar.", and under it the list of what changed, each with a link: "{dd/mm/aaaa} · Nota {número} cancelada na SEFAZ" → the note |
| Reopened | state Reaberto | `Alert` warning, `LockOpen`: "Este mês está reaberto: notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários voltam a aceitar alterações." (with `locks.stock` true, "estoque" closes the list) |
| Why it is not closed | none: each account's state says it |

How the mark clears (Q-26) is the API's: the page shows the mark when `changed_after_close` is true, and every past mark stays in "Histórico do fechamento" as an event entry. Either answer fits: with (a) a new close starts without the mark and the old one is in the history; with (b) the mark stays and the list under the `Alert` keeps growing.

## Components

`PageHeader` (with `Breadcrumb`), `Badge`, `Button`, `Alert`, `DataTable` (the accounts), `Money`, `ChangeHistory` (event entries, 6.27), `Dialog` and `ConfirmDialog` (`period-close-dialogs.md`), `DropdownMenu`, `Empty`, `Skeleton`, `RequirePermission`, `PeriodLockNotice`.

## "Contas" table

| Column | Content | Alignment | API field |
|---|---|---|---|
| Conta | name as a link to `/financeiro/fechamento/{aaaa-mm}/{conta_id}` and the type badge (Banco, Caixa, Cartão) under it on phones | left | `account.name`, `account.kind` |
| Extrato | "Enviado em {dd/mm}" (with `FileText`), or "Falta enviar" (`warning`, `Clock`), or the badge "Sem extrato" for an account without a statement | left | `statement.uploaded_at`, `statement_mode` |
| Diferença | `Money`, "—" when no statement or no balance yet; "R$ 0,00" with `CheckCircle2` when equal | right, `tabular-nums` | `difference_cents` (null: "—") |
| Estado | the account badge (6.28); for an account not required in this month: "Ainda não exigida" and, in the next line, "Entra no fechamento a partir de {mm/aaaa}." (only under Q-23 (a)) | left | `state`, `required`, `first_close_month` |
| (Ação) | one `outline` `sm` button by state | right | none |

The button by state: Aberta with statement: "Conciliar"; Aberta without statement ("com extrato"): "Enviar extrato" (needs `bank_statement:create`); Aberta "sem extrato": "Conferir saldo"; Conciliada: "Fechar" (owner) or the line "Falta o dono fechar." (others); Fechada: "Ver"; Reaberta: "Fechar" (owner) when `can_close.ok`, else "Conciliar" or "Conferir saldo"; for others, when `can_close.ok`, the line "Falta o dono fechar.". Who has `bank_statement:create` but can't open the reconciliation gets "Substituir extrato" wherever a statement was sent and the account isn't Fechada (under "Falta o dono fechar." too), instead of a link they can't open. The state order is closed > reopened > reconciled > open (ADR 0045 R7.4: a reopened account never reads as Conciliada). A removed account that is required (it had movement) shows its name with "(removida)" and the same buttons. The row menu (`MoreHorizontal`, "Ações da conta {nome}") has: "Ver lançamentos do mês" (`transaction:read`, to `/financeiro/lancamentos?conta={id}&periodo=...` of that month), "Configurar fechamento" (owner), and, for a Fechada account, "Reabrir" (owner; `ReopenAccountDialog`).

"Fechar" in the row opens `CloseAccountDialog` with the checks done there; the row's button is disabled with the reason on a second line when the pre-check fails (6.28). The reasons come from the row's `accounts[].can_close` (the server's pre-check; the client never recomputes them; `can_close` is null above 20 accounts, then the button stays enabled and the dialog's API answer decides; for "sem extrato" `ok` ignores the counted balance, typed at the close): "Feche {mm/aaaa} desta conta antes." (AC-13) with the link to that month; "Escolha o primeiro mês a fechar desta conta." with "Configurar fechamento"; "Esta conta só fecha a partir do primeiro mês escolhido nas configurações." (approved by the Maestro under the user's delegation of 2026-12-19) with "Configurar fechamento" for the owner, when `period_close_order` comes with `can_close.month` null (the month is before the first close month); "Ainda há {n} diferenças." (singular: "Ainda há 1 diferença.") / "O saldo do sistema difere do extrato em {valor}." (AC-11).

For a "sem extrato" account, "Conferir saldo" opens the account's page, where the month's entries list shows at most 50 rows and, above 50, "Mostrando 50 de {N} · Ver no extrato completo" (`reconciliation.md`, "Partial list"; user decision 2026-12-19). Contract need: the total `N` (`meta.total`).

Phone: each account is a list item: name and state badge on the first line; "Extrato enviado em 03/12" or "Sem extrato" and "Diferença R$ 0,00" below; the button full width at 44 px.

## "Funrural deste mês"

Only for the owner of a grain merchant, while the month is not Fechado (#172, AC-6), between "Contas" and "O que este mês trava". Reaberto: "Reabrir o mês não recalcula o Funrural. Simule para ver o que mudaria nas guias. Nada é alterado antes de você confirmar." Aberto: "Use quando o imposto de uma compra ficou no mês errado. Simule para ver o que mudaria nas guias. Nada é alterado antes de você confirmar." "Simular recálculo" (`outline`) writes nothing and shows two tables: "Guias que mudam" (Guia, Antes, Depois, Diferença) and "Guias que não serão alteradas" (Guia, Hoje, Pelo recálculo, Diferença, Motivo), where every guide already paid, even in part, stays. Both come from the server's answer (`held_difference` for the second). "Aplicar recálculo" shows only when there is something to apply and opens a `ConfirmDialog`, whose text names the guides of other open months that also change, each "de R$ X para R$ Y". A refusal or a lost answer reads the month again too. Below 768 px the two tables are lists, one item per guide with its values as pairs. A purchase's page has the same simulation for that purchase alone (`purchase.md`, "Impostos retidos"). Rules: Recompute in `backend/crates/finance/docs/withholdings.md`.

**Correcting a month already paid** (#172, slice 5). The step "Corrigir mesmo com guia paga" of `purchase.md` ("Correcting a month already paid") is here too, under "Guias que não serão alteradas", with the same conditions, field, result, confirmation, refusals and accessibility. What is different:

- It simulates again the purchases of the normal simulation, all with the one reason. The buttons are "Simular com o motivo" and "Aplicar recálculo", and the toast is "Funrural recalculado.". Focus after applying: the heading "Funrural deste mês".
- When no guide changes, "Nenhuma guia muda de valor. Só o mês registrado nas compras é acertado."
- **Several purchases leave the guide together, or none does.** João's R$ 163,00 and Ana's R$ 326,00 are R$ 489,00, and the guide owes R$ 289,00: both stay, though João's alone would fit. When more than one purchase is held on a guide and the sum doesn't fit in what it still owes (`held` > `before.open` > 0), a line under its `notice` says: "Aqui as compras saem juntas. Para corrigir uma só, abra a compra." with the link "Ver os impostos retidos de 11/2026" (`/financeiro/impostos-retidos` of that month). It shows in the normal result too, when `guides` is present.
- The confirmation names every guide that changes, the page's month included, because more than one month with a payment may be among them. Above 5 lines the list scrolls inside the dialog and takes keyboard focus.
- With the month Fechado the whole block is absent, as today.

## "O que este mês trava"

A short list, in plain words, that says what a closed month locks, with the state in front of it:

| Line | Shown for | When the month is Fechado | When it is open or Reaberto |
|---|---|---|---|
| Dinheiro das contas | both | "Travado: lançamentos, baixas e transferências de cada conta fechada" | "Trava conta por conta, quando a conta fecha" |
| Valores não cobrados e contas pagas por outra pessoa | both | "Travado: com data neste mês" | "Trava quando o mês fecha" |
| Notas fiscais recebidas | both | "Travado: notas deste mês; a que chega depois entra como atrasada" | "Trava quando o mês fecha" |
| Compras e vendas de grão | both | "Travado: preço, fixação e cancelamento com data neste mês" | "Trava quando o mês fecha" |
| Contas sem pagamento, fretes e serviços | both | "Travado: contas e fretes que vencem neste mês e serviços emitidos nele" | "Trava quando o mês fecha" |
| Funrural | grain merchant | "Travado: retenções e guias desta competência" | "Trava quando o mês fecha" |
| Folha de pagamento | both | "Travado: folhas, guias e rateios desta competência" | "Trava quando o mês fecha" |
| Pagamentos a funcionários (#174) | both | "Travado: lançar e cancelar os deste mês; pagar continua livre" | "Trava quando o mês fecha" |
| Compensações da troca por insumos | both | "Travado: com data neste mês" | "Trava quando o mês fecha" |
| Pagamentos entre companhias | both | "Travado: com data neste mês, se o mês estiver fechado em qualquer uma das duas companhias" | "Trava quando o mês fecha em qualquer uma das duas companhias" |
| Estoque, `locks.stock` false | both | "Ainda não trava, mesmo com o mês fechado" | idem |
| Estoque, `locks.stock` true | both | "Travado: entradas e saídas com data neste mês, inclusive de ticket, compra e aplicação" | "Trava quando o mês fecha" |

A line that is locked now has `Lock` and the word "Travado"; every other line has `LockOpen` and its words (state never by icon alone). User, 2026-12-29: the list says what the server locks today, so a line moves to "Travado" in the same change that builds its lock. Q-22 (what titles, contracts, and fixations do) adds no line. "Valores não cobrados" includes the ones between companies, which a closed month of either company refuses. "Pagamentos entre companhias" is locked since 2026-12-29 (user): the payment and its reversal need the month open in both companies. A payment with a credit card, not offered yet, keeps its own refusal.

## "Histórico do fechamento"

`ChangeHistory` with event entries, newest first: "Conta {conta} fechada", "Conta {conta} reaberta", "Mês fechado", "Mês reaberto", "Alterado após o fechamento: nota {n} cancelada na SEFAZ", each with who, `DateTime`, and, for a reopen, the reason ("Motivo: …", a personal field: shown here and nowhere else, 6.28). Empty: "Nada foi fechado nem reaberto neste mês ainda.". Visible to the owner and `account:read`.

## Fields

None on the page. The month comes from the route; an invalid `{aaaa-mm}` shows "Registro não encontrado" (6.7); a future month shows the same.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | month state with accounts, locks, history | `GET /period-closes/months/{yyyy-MM}` (`finance_period_month`; proposed) |
| Conciliar / Conferir saldo / Enviar extrato / Substituir extrato | goes to the reconciliation (`reconciliation.md`) or opens `StatementUploadDialog` | none |
| Fechar (account) | `CloseAccountDialog` | `POST /accounts/{id}/period-closes` `{ month }` |
| Reabrir (account) | `ReopenAccountDialog` (reads the row's `close`, `reopen_preview`, and `owner_count` of the page; 409 `period_not_closed` = already reopened) | `POST /accounts/{id}/period-closes/{yyyy-MM}/reopen` `{ reason }` |
| Fechar mês | `CloseMonthDialog` | `POST /period-closes/months/{yyyy-MM}/close` |
| Reabrir mês | `ReopenMonthDialog` | `POST /period-closes/months/{yyyy-MM}/reopen` `{ reason }` |
| Configurar fechamento | `AccountCloseSettingsDialog` | `PATCH /accounts/{id}/close-settings`, sending the row's `close_settings_version` |
| Simular recálculo; Aplicar recálculo; Simular com o motivo (owner, grain merchant) | the month's withheld tax; with the reason, also what a payment held | `POST /purchase-withholdings/recompute-competence`: `dry_run`, then `apply` with the `plan_digest`; with the reason, `force: true` and `note` in both |

(Routes proposed; names are the Architect's. After any write the page reads the month again; focus goes to the page heading.)

## States and texts

| State | What the user sees |
|---|---|
| Loading | header skeleton, 4 skeleton rows, two skeleton lines |
| Error | `Alert` destructive with the API's message, "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not found / future month | "Registro não encontrado", button "Voltar para Fechamento" |
| Current month, not ended | under the header, `Alert` info: "O mês ainda não terminou. O extrato e o fechamento ficam para depois de {dd/mm/aaaa}." ({dd/mm/aaaa} the month's last day; approved by the Maestro under the user's delegation of 2026-12-19). An API answer 422 `period_not_ended` shows "O mês {mm/aaaa} ainda não terminou." (approved, same date) |
| No accounts required | `Empty` "Nenhuma conta exigida neste mês", text "Nenhuma conta estava ativa em {mês por extenso}. Não há o que fechar." |
| Success | toasts of 6.28; the page shows the new state |
| 422 `period_not_reconciled`, `period_close_order` | `Alert` destructive in the dialog with the API's message |
| 409 `conflict` on a close or reopen (someone else changed the same month or account at the same time) | the dialog stays open, `Alert` destructive with the generic message "Outra pessoa mexeu neste fechamento ao mesmo tempo. Tente de novo."; the page refetches the month in the background, and the reason typed stays. A second press of the button sends the request again |
| More than 20 bank accounts in a month | the API answers `difference_cents: null` and state Aberta for accounts it did not reconcile; the cell shows "—" and the button "Conciliar" (the account's own page has the figure) |

## Responsive

Header: the month name wraps; the month button goes under it, full width, 44 px. The accounts table becomes list items below 768 px. "O que este mês trava" is a plain list at every width.

## Accessibility

- Heading order: `h1` the month, `h2` for Contas, O que este mês trava, Histórico.
- The table has a `caption` "Contas exigidas em {mês por extenso}"; the buttons' names include the account ("Fechar Sicredi Principal em 11/2026").
- State changes after an action are announced in a polite status: "Conta Sicredi Principal fechada." / "Mês fechado.".
- The disabled "Fechar mês" keeps its reason as visible text tied by `aria-describedby`.
- `Alert`s for the mark and the reopened state are `role="status"`; color is never the only signal (icon and title).

## Acceptance criteria covered

AC-11 and AC-12 and AC-13 (pre-checks and texts, with the dialogs), AC-18, AC-20 (month closes with the last account), AC-26 (reopen through an account), AC-29 (states), AC-36 (the dialog says who is told), AC-37, AC-38, AC-39 (the mark), AC-14 (owner only).

From `docs/product/features/month-correction.md`: AC-6, and AC-9 to AC-15 in "Funrural deste mês".

## Open points

- Q-21: the stock notice (optional element, 6.28). Q-23: "Ainda não exigida" appears only under (a). Q-26: see Notices.
- Whether the history also shows the clerk's uploads and matches: the audit has them (AC-32), but they would bury the closes; designed out. Option: a second filter "Mostrar também envios e conciliações". Recommended: leave out.
