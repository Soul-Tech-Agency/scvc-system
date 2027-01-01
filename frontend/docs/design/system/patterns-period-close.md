# Patterns: period close and locks (section 6.28)

### 6.28 Period close: states, the lock, and the texts

Used by the screens of `screens/finance/period-close-*.md`, `reconciliation.md`, and by every screen that can write into a closed month (`screens/finance/period-lock.md`). Rules: `backend/crates/finance/docs/period-close.md`; feature `docs/product/features/period-close.md` (#129). The texts were approved by the user on 2026-12-15 (voice rules in `voice-tone.md`: "mês" not "período", "antes" not "primeiro", curly quotes, a singular form for every {n}); **S** marks the designer's secondary texts.

**Words.** "Fechar", "Reabrir", "Conciliar", "extrato". The screens say "Mês fechado no financeiro" wherever "mês fechado" could be confused with the time sheet's (`staff`). A month is always written "novembro de 2026" in titles and sentences and "11/2026" in tables and chips (`MonthInput`, 7.5); never "2026-11".

**State badges** (icon and word, never color alone; the marks sit beside the state, 6.9 style):

| State | Where | Variant | Icon | Text |
|---|---|---|---|---|
| Account open | account in a month | `outline` neutral | `Circle` | Aberta |
| Account reconciled, not closed | account in a month | `info` | `CircleCheck` | Conciliada |
| Account closed | account in a month | `success` | `Lock` | Fechada |
| Account reopened | account in a month | `warning` | `LockOpen` | Reaberta |
| Month open | month | `outline` neutral | `Circle` | Aberto |
| Month closed | month | `success` | `Lock` | Fechado no financeiro |
| Month reopened | month | `warning` | `LockOpen` | Reaberto |
| Mark | beside a month | `warning` | `TriangleAlert` | Alterado após o fechamento |
| No statement setting | account | `outline` neutral | `Hand` | Sem extrato |
| Not required yet | account in a month | `outline` neutral | `CalendarClock` | Ainda não exigida |

A month that was reopened and closed again is "Fechado no financeiro". A mark never replaces the state. Marks and states come from the API as words (`state`, `changed_after_close`), the screen never derives them from dates.

**The lock notice (`PeriodLockNotice`, shared).** One component for every place that says "this is locked". It is an `Alert` (`info`, icon `Lock`, `role="status"`) when it explains a page or a form, and a visible second line of text (`text-muted-foreground`, `Lock` icon 14 px) inside a disabled row action or field. Never only a `Tooltip` (desktop only, 6.4), never only a color. Props: `scope` (`account` with the account's name, or `month`), `month` (`yyyy-MM`), `canReopen` (the member is the owner), and `variant` (`alert` or `inline`).

| Scope | Text | Status |
|---|---|---|
| account | "A conta {conta} está fechada em {mm/aaaa}. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta." | approved (AC-16) |
| month | "O mês {mm/aaaa} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês." | approved (AC-16) |
| two companies | "O mês {MM/AAAA} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas." | approved (API text; the user's own, 2026-12-19) |
| inline, row action | "Mês fechado" (month) or "Conta fechada" (account) as the second line of the disabled item | S |
| link, owner only | "Ir para o fechamento" to `/financeiro/fechamento/{aaaa-mm}`; for a non-owner the sentence already says who reopens | S |

- A control that would write into a closed period is **disabled with its reason visible** (as "Remover" with "Zere o saldo antes." in `accounts.md`). The check before the call uses the status read (`GET` of months and accounts, cached); the API stays the authority: a 422 `period_closed` that gets through (the month closed while the form was open) shows the same text as an `Alert` destructive inside the form or dialog, the form's data stays, and the status read is fetched again.
- A date field that falls in a closed period shows, after blur, a `FieldError` with the same text ("A conta Sicredi Principal está fechada em 11/2026…"); the save button is not disabled by it (the API decides), so the person can change the date and go on.
- Pages open for reading stay readable: the lock disables writes only (AC-17: comprovantes, documents, and a title's description stay enabled).

**Reason of a reopen.** One component `ReasonField`: single-line `Input` (line breaks are refused by the API), no counter, at least 10 characters, trimmed; the ceiling of 5.000 is never shown. Messages: "O motivo precisa ter pelo menos 10 caracteres." (AC-18) and "O motivo é grande demais para guardar." The reason is a personal field: shown only in the history of the close, never in a toast, never in a title.

**Closing and reopening are weighed.** Close uses `ConfirmDialog` simple with a `default` button (it is not a removal); reopen uses a `Dialog` with `ReasonField` and a `default` button; neither uses `destructive`. Each says in the body what it locks or lifts and who is told (Q-14).

**Consequence lines (shared by the dialogs).**

| Line | Shown when | Status |
|---|---|---|
| "Depois de fechada, ninguém lança, altera nem remove movimentos desta conta em {mês por extenso}. Só o dono pode reabrir, com um motivo." | closing an account | approved |
| "Esta é a última conta aberta: o mês {mm/aaaa} também fecha e trava notas fiscais, compras, vendas, contas sem pagamento, valores não cobrados, contas pagas por outra pessoa, pagamentos entre companhias, folha e pagamentos a funcionários. Lance antes as contas e os salários que faltam." | closing the last required account | proposed 2026-12-29 |
| "O mês fechado ainda não trava o estoque." | the month is closed or about to close, and `locks.stock` is false | proposed 2026-12-29 |
| "Os outros donos serão avisados aqui no sistema, com o seu nome e o motivo." | reopening an account; the other owners see it in the bell, with sound (user, 2026-12-29). The month dialog keeps its own line, and its reopening shows in the bell too | approved |

**What the month locks today (user, 2026-12-29).** The screens say only what the server locks. Stock follows one flag of the month's state (`locks.stock`): false, it is among what is not locked yet; true, it joins the list of locks. Received invoices, Funrural, payroll, and the barter offsets have no lock yet: when one is built, its name moves from the notice to the list in the same change.

**Who sees what.** The owner sees every action. A member with `bank_statement:create` or `bank_statement:reconcile` sees the reconciliation and its actions but not the close buttons; where the close would be, a line says "Falta o dono fechar." when the account is reconciled (S), so the clerk knows the next step is not his. A member with only `account:read` reads the states. The close, reopen, "Fechar mês", "Reabrir mês", "sem extrato", and first-month actions are hidden for non-owners (8); the 403 net shows the API's message.

**Personal data.** Statement memos carry third parties' names and CPFs. They are shown only in the lists of the reconciliation and to members who may read it. They never go in a toast, a title, a breadcrumb, a `document.title`, a live-region announcement, or an `aria-label` of a control outside its row. An announcement names the date and the amount ("Conciliada a linha de 12/11, R$ 1.200,00").

**Standard strings.** Success toasts: "Extrato enviado." · "Extrato substituído." · "Conciliado." · "Conciliação desfeita." · "Conta fechada." · "Conta fechada. O mês {mm/aaaa} também foi fechado." · "Conta reaberta." · "Mês fechado." · "Mês reaberto." · "Saldo informado." · "Configuração salva." (main texts, approved: "Conta fechada.", "Conta fechada. O mês {mm/aaaa} também foi fechado.", "Mês fechado.", "Mês reaberto."; "Conciliado." and "Saldo informado." approved by the Maestro under the user's delegation of 2026-12-19; the rest are S).
