# Travas do fechamento nas outras telas

**Route:** none: how the screens that already exist behave when they write into a closed account or month · **Users:** every member · **Company kinds:** farm and grain merchant (Funrural: grain merchant only)

Rules: `backend/crates/finance/docs/period-close.md` (The finance lock, Month lock) and the module rules it links. Feature: `docs/product/features/period-close.md`, AC-15 to AC-17, AC-21 to AC-25, AC-27, AC-39, AC-40; slice 2b (AC-23, AC-24, AC-41) is marked. Pattern: 6.28 (`PeriodLockNotice`). This file is the single place of the lock behavior; the existing screen specs get one line pointing here when the frontend task touches them.

## The rule for every screen

1. **Read the state, disable the write, say why** (6.28): the status read (`GET /period-closes/...`, cached per page) tells whether a date falls in a closed (account, month) or month. A control that would write is disabled with its reason visible, or the form shows the `PeriodLockNotice`. The API's 422 `period_closed` is the authority and shows the same text in the form's `Alert`.
2. **Nothing disappears:** a locked row stays in its list and its detail page opens; only the writes are off.
3. **The same text everywhere**: account scope or month scope of 6.28; the scale review and the Funrural label have their own short labels below.
4. **Stays allowed** (AC-17): reading, attaching a comprovante or document to a settlement or a title, a title's description, anything dated in an open period.

## Screens and what changes

| Screen (spec) | What is locked | What the user sees | AC |
|---|---|---|---|
| Lançamentos (`transactions.md`, `transaction-edit.md`, `transaction-form.md`) | edit and remove of a manual lançamento or a transfer side in a closed (account, month); the date and account fields of a form that point to one | row menu items "Editar" and "Remover" disabled, second line "Conta fechada"; the edit page opens read-only with `PeriodLockNotice` (account); in the new-lançamento form a date in a closed month shows the `FieldError` of 6.28 after blur, the API decides on save | AC-15, AC-16 |
| Baixa and its estorno (`settlement-dialog.md`, `settlement-edit-dialog.md`, the estorno on titles, purchases, sales, withdrawals, fixations, service statements) | register, edit, estorno | the dialog's date field with the `FieldError`; the estorno confirmation shows the `Alert` destructive "A conta … está fechada em …" when the API refuses; the "Estornar" menu item is disabled with "Conta fechada" when the status read already tells | AC-15 |
| Contas e caixa (`accounts.md`, `account-form.md`) | `opening_balance` and `opening_on` of an account with any closed month; a new account with `opening_on` in a closed month of the company | the two fields disabled with the line "Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura." (for the new account: the `FieldError` "O mês {mm/aaaa} está fechado no financeiro. Escolha uma data de um mês aberto."); the list row gains the text "Fechada até {mm/aaaa}" under the name | AC-15 |
| A title (`title.md`, `title-form.md`) | change of its category while a live baixa is in a closed (account, month); not value, due date, installments, or description (Q-22, recommended open) | the category field disabled with "Há baixas em mês fechado. Um dono precisa reabrir {conta bancária} em {mm/aaaa} para mudar a categoria." ({conta bancária} is the account's name) | AC-15, AC-17 |
| Purchases (`purchase.md`, `purchases.md`, `purchase-form.md`) (Funrural, grain merchant) | register or price a purchase whose competence month is closed; change its taxes; undo it | the date and the competence show the `FieldError` (month scope); "Desfazer compra" disabled with "Mês fechado no financeiro" and the notice "Esta compra é de {mm/aaaa}, que está fechado. Um dono precisa reabrir o mês para desfazer." | AC-21 (a)(c)(d) |
| The purchase's withholding competence (`purchase-withholding-form.md`, `withholdings`) | a competence move into or out of a closed month is held | a muted label "Mês fechado" (`outline` neutral, `Lock`) in the place the reason `held_period_closed` is shown, with the text "A competência muda depois que o mês {mm/aaaa} for reaberto."; the recompute button is disabled with the same line | AC-21 (b) |
| Notas fiscais recebidas (`screens/fiscal/*`: attach, import, edit, remove, purge of a received note) | the notes whose `issued_on` is in a closed month, and a date change into or out of it | attach form: `FieldError` on the issue date (month scope); the note's page shows `PeriodLockNotice` (month) and disables "Alterar" and "Remover"; **the import** lists each refused note in its result row with the status "Mês fechado no financeiro" (`destructive`, `Lock`) and the text of the month scope; the other notes of the batch are imported. Issuing an NF-e is not affected | AC-22 |
| A SEFAZ cancellation of a note of a closed month (`screens/fiscal/*`, the note's page) | never refused | the cancellation is shown as usual; the note's page adds the line "Cancelada depois do fechamento de {mm/aaaa}." with a link "Ver fechamento"; the month shows the mark "Alterado após o fechamento" (`period-close-month.md`) | AC-39 |
| Payroll (`screens/payroll/*`: record a run, a correction, a reversal) | the runs and their versions of a closed competência | the competência field with the `FieldError` (month scope), the "Registrar", "Corrigir" and "Estornar" buttons disabled with "Mês fechado no financeiro"; charge profiles and provisions stay open (no notice there). The accountant's PDF: see Q-24 below | AC-25 |
| Encontro de contas (#126) and troca (barter) compensation | an offset or its reversal dated in a closed month; the barter compensation by the month of the sale (Q-22 recommended) | the date field `FieldError` (month scope); "Estornar encontro" disabled with "Mês fechado" | AC-40, Q-22 |
| Pagamento entre companhias (`intercompany-payment.md`) | refused when A's account is closed or B's month is closed | `Alert` destructive in the form with "O mês {MM/AAAA} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas." (the user's text, 2026-12-19; the same for every user) and the link "Ver fechamento" for the owner of the current company; the estorno likewise | AC-27 |
| Estoque (slice 2b): `screens/inventory/*` manual movements and batches | a movement dated in a closed month; a transfer between companies whose origin or destination has the month closed | the date field `FieldError` (month scope); in a batch the refused item is named in the result list with "Mês fechado no financeiro" | AC-23 |
| Revisão da balança (slice 2b) (`screens/weighing/*`) | a ticket dated in a closed month is not posted | the ticket enters the review with the reason "Mês fechado no financeiro" and the text "Entra no estoque depois que o dono reabrir {mm/aaaa}."; the review's decision buttons that would post it are disabled with that line; nothing is lost; after the reopen it follows the normal review | AC-24 |
| Aplicações (slice 2b) (`screens/farming/application.md`) | an application whose exits fall in a closed month | the application shows `Rejeitada` (`destructive`) with the reason "Mês fechado no financeiro" and the button "Lançar de novo" (enabled after the reopen; before it the button is disabled with "Um dono precisa reabrir {mm/aaaa} para lançar de novo."; an owner reads the variant "Reabra {mm/aaaa} para lançar de novo.") | AC-41 |

Slice 2b rows are written now so the frontend builds them with the flag `locks.stock`: until it is true those screens behave as today, and the optional notice of 6.28 is the only thing about stock the user reads (Q-21).

## The notice on a locked page

`PeriodLockNotice` `alert` variant at the top of the content (above the form or the detail), once per page, never one per field. For the owner it ends with "Ir para o fechamento" (link). Example, a locked lançamento's page:

```
| (lock) A conta Sicredi Principal está fechada em 11/2026. Para lançar ou      |
|        corrigir nesse mês, o dono precisa reabrir a conta.  [Ir para o fechamento] |
```

## Main texts of this file (approved by the user on 2026-12-15)

The account and month texts of 6.28 (AC-16), the intercompany text (replaced by the user's own on 2026-12-19: "O mês {MM/AAAA} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas."), "Mês fechado no financeiro" (the label in the import, the scale review, the payroll buttons, and the application), and "Alterado após o fechamento". The secondary texts of the table were approved on 2026-12-16 (L-1 to L-8; L-1, L-4 and L-5 with the user's own wording). The application re-post line (L-9) and the payroll PDF line (L-10) became R-1 to R-4 (non-owner and owner variants) and were approved on 2026-12-16. **Rule (user, 2026-12-16):** a person who is not an owner never reads "Reabra…": the text says "Um dono precisa reabrir…". Where the screen knows the reader is an owner, a variant with "Reabra…" may be used.

## Open points

- **Q-24 (payroll PDF), both answers drawn.** The PDF attach/replace control takes the lock flag as a prop of `PeriodLockNotice` `inline`: under (a) it stays enabled with no notice (as a comprovante); under (b) it is disabled with "Mês fechado no financeiro. Um dono precisa reabrir o mês para trocar o PDF."; an owner reads "Mês fechado no financeiro. Reabra o mês para trocar o PDF.". One condition in one component; nothing else changes.
- **Q-22 (what titles, contracts, fixations, sale or withdrawal cancellations without a baixa do), both answers fit.** With the recommended answer (open) those screens have no lock and no notice; if the user answers "locked", each gets the same `FieldError` on its date and the disabled action, in the table above, a row per screen (one task, no new pattern).
- **Q-D5 Where the check before the call comes from.** The frontend needs a cheap read of "is this date locked?" for forms. Option: use the months status read (`GET /period-closes/months`) already cached by the form's page. Alternative: a dedicated `GET /period-closes/check?account_id=&date=`. Recommended: the cached status read; the API stays the authority.
