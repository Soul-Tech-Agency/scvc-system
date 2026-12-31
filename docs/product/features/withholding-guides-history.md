# Withheld-tax guides: history, second guide and late notes (backlog #155, number proposed)

**Status:** in progress (parts 1 to 7 built, and of AC-48 the guide a new amount goes to; part 10 built, off, with its migrations, and an amount on two guides, FIN-P7, written with the same switch, except the move of one to another month, which is next; parts 8 and 9 built, off, except what depends on widening the two guards of an "Estornada" bill, AC-45, which waits for the user's yes: a guide emptied by several reversals, AC-16, isn't marked "Estornada" and takes the month's next amount; rules decided by the user on 2026-12-28 and 2026-12-29, the database change of part 10 approved by the user on 2026-12-30; four questions open, each with a default, none blocks) · **Track:** Full (money, migrations) · **Modules:** `finance` (writes), `mcp` (two new reads), frontend · **Company kinds:** `GrainMerchant` (a farm withholds nothing and gets 404, as today) · **Parent:** [purchase-tax-withholding](purchase-tax-withholding.md) (#26), [withholding-competence-by-nf](withholding-competence-by-nf.md), [funrural-due-date](funrural-due-date.md)

Three linked slices: **F3**, the purchases whose note is missing (the list "pendente de NF" that backlog #106 asks for) or arrived late; **F5**, a guide that decreases keeps its history; **F6**, a second guide for a month already paid. A **guide** is the bill to the government for one withheld tax in one competence month (the payable of a `MonthlyWithholding`). The screen where the owner corrects months (F7) is another feature: see [What F7 will need](#what-f7-will-need).

Where each case is settled: two purchases at the same moment, AC-29; undoing a purchase of the first or of the second guide, AC-30 and AC-31; a decrease larger than the open part, AC-23; the month's total and the counts, AC-34; the three states on the list and on the bill, AC-35 and AC-36; the note that arrives, AC-7 to AC-12; notices, AC-40; export and assistant, AC-41 and AC-42; closed months, AC-43 and AC-44; the way back, [Releases](#releases-and-the-way-back) and AC-45 to AC-48.

The rules live in the module docs. The criteria name them like this; a rule that is new goes into the section named, in the change that builds it ([Docs to change](#docs-to-change-with-each-part)):

| Name | Section |
|---|---|
| Note | [The producer's note](../../../backend/crates/finance/docs/withholdings.md#the-producers-note) |
| Change | [Changing them](../../../backend/crates/finance/docs/withholdings.md#changing-them) |
| Undo | [Undoing](../../../backend/crates/finance/docs/withholdings.md#undoing) |
| Source | [Resolving it](../../../backend/crates/finance/docs/withholdings.md#resolving-it) |
| Moves | [Moves](../../../backend/crates/finance/docs/withholdings.md#moves) |
| Month | [MonthlyWithholding](../../../backend/crates/finance/docs/withholdings.md#monthlywithholding) |
| Guide | [The payable to the government](../../../backend/crates/finance/docs/withholdings.md#the-payable-to-the-government) |
| Due | [The due date](../../../backend/crates/finance/docs/withholdings.md#the-due-date) |
| Setting | [Changing the setting](../../../backend/crates/finance/docs/withholdings.md#changing-the-setting) |
| Bell | [The bell](../../../backend/crates/finance/docs/withholdings.md#the-bell) |
| Routes | [Routes](../../../backend/crates/finance/docs/withholdings.md#routes) |
| Tables | [Tables](../../../backend/crates/finance/docs/withholdings.md#tables) |
| Reversal | [Titles, Waiving a charge or debt](../../../backend/crates/finance/docs/titles-and-settlements.md#waiving-a-charge-or-debt-140), the "Reversal" and "Retired titles" items |
| Closed | [Period close, Funrural](../../../backend/crates/finance/docs/period-close.md#funrural-decision-3-q-11-q-30-fech) |
| Report | [Category and report](../../../backend/crates/finance/docs/categories-and-report.md#category-and-report), [The cash forecast](../../../backend/crates/finance/docs/cash-forecast.md#figures) |
| Export | [Public queries](../../../backend/crates/finance/docs/integration.md#public-queries) |
| Production | [Changing what is already in production](../../../backend/docs/production-data.md) |

## Problem

The financial clerk pays each month's guide and has to trust its amount. Today:

- A guide that loses a purchase is edited in place: R$ 489,00 becomes R$ 326,00 and nothing on the screen says why. At zero it disappears.
- A purchase that enters a month already paid grows the paid guide, which owes money again. The clerk can't match it to the guide he paid.
- Nothing shows, before the guide is due, which of its purchases still have no note. The likelier mistake, the user says, is a note that already existed and was never entered, which leaves the guide with the wrong amount.
- A note that arrives for a purchase registered as "Não tem nota" says nothing about the tax that was not withheld, whether or not there is still time to withhold it.

## Decisions (user)

| # | Decision | Answers |
|---|---|---|
| G-1 | A guide with nothing paid adjusts by itself, and the original stays visible: a decrease is a reversal with its reason, and only the difference is left to pay. R$ 489,00 less R$ 163,00 shows original R$ 489,00, "Estornado" R$ 163,00, "a pagar" R$ 326,00 | FIS-20, FIS-21 |
| G-2 | A guide that reaches zero becomes "Estornada" and stays in the list. The next purchase of the month opens another. The month's total counts only what is in force | FIS-22 |
| G-3 | A guide with any payment, even one cent, never changes by itself. The difference is shown; no credit and no offset is created. A payment made is never lowered | FIS-23 |
| G-4 | A new amount in a month whose guide is paid opens a second guide, for the same month and with the same due-date rule | FIS-19, FIS-P3, FIN-P7 |
| G-5 | The database protection that allows one guide per month may be replaced. The guides that exist don't change | approved by the user on 2026-12-30; only `titles_origin_active_key` -> `titles_origin_live_key` |
| G-6 | The month shows the purchases waiting for a note, before the guide is due | FIS-19 |
| G-7 | A note that arrives after the producer was paid: only a warning. Nothing is charged, credited or written by itself until the accountant answers | the plan's question on a note after the payment, not the answer FIS-P1 (which is the purchase's question about the note) |
| G-8 | A tax that leaves a purchase needs a reason. A purchase of a closed month is refused | FIS-08, FIS-25 |
| G-9 | Migrations only add, except G-5. No existing row is rewritten | Production |

## Readings

Ours, taken from the decisions and from the module docs. The user may correct any of them.

| # | Reading | From |
|---|---|---|
| R-1 | "Paid" is every baixa of the guide not undone, whoever paid it. A system reversal is not a payment: a guide that only lost purchases is still unpaid, its date can be moved by hand, and it follows the tax's due-date setting | [funrural-due-date](funrural-due-date.md) DD-9; Reversal |
| R-2 | An amount is whole on one guide and leaves only that guide. The difference of one guide is never taken from another | G-3 |
| R-3 | No guide opens while the month has one in force with nothing paid. If there are two (a payment was undone), the next amount goes to the newest | G-4 |
| R-4 | "Stays in the list": always in "Guias do período" (AC-34). In Contas a pagar an "Estornada" is found by the filters "Estornadas" and "Todas" and is hidden by default, as any other bill | user, 2026-12-28 |
| R-5 | A purchase with a tax withheld and no note linked is waiting for a note whatever its answer, because the tax exists only with the note. So the purchases registered before the question existed are in the list, as "Não informado" | FIS-10; user, 2026-12-14 (A-7); G-6 |
| R-6 | On a guide with a payment, a tax change is compared with what that guide still owes, as today: it goes through when it fits, it is refused when it doesn't | FIS-09; Change |
| R-7 | The amount the late-note warning shows uses the producer's taxes and today's rates, the ones the change would take. It is computed at each reading and never stored | Note |

## The example

Every number below is invented. The Funrural is 1,63%, due on day 20, moved to the previous business day: 11/2026 is due 18/12/2026 and 12/2026 is due 20/01/2027.

| Purchase | Gross value | Funrural |
|---|---|---|
| A | R$ 20.000,00 | R$ 326,00 |
| B | R$ 10.000,00 | R$ 163,00 |
| C | R$ 6.000,00 | R$ 97,80 |
| D | R$ 12.000,00 | R$ 195,60 |
| E | R$ 10.000,00 | R$ 163,00 |

**The November guide** is the guide of 11/2026 with A and B: R$ 489,00, one parcela, due 18/12/2026, nothing paid, unless the criterion says otherwise.

What each figure of a guide means, on every screen:

| Figure | Meaning |
|---|---|
| Valor original | everything that entered the guide |
| Estornado | what left it by reversal |
| Pago | the payments, less the ones undone (R-1) |
| A pagar | original − Estornado − Pago |
| Em vigor | original − Estornado; what counts in the month's total |
| A mais (the difference) | the sum of its amounts "Revertido": they left a purchase after a payment and stayed on the guide |

And what happens to an amount:

| Guides of the tax and month | An amount enters | An amount leaves |
|---|---|---|
| none, or only "Estornada" | the next guide opens | |
| one in force with nothing paid | that guide grows, in its last parcela | a reversal on its own guide; at zero the guide becomes "Estornada" |
| all in force have a payment | the next guide opens with only that amount | its guide is not written; the amount becomes "Revertido" and shows as the difference |

## Parts

Each part is at most one day of one developer, with its own QA. They go in this order.

| Part | Slice | Delivers | Who | Goes live alone? |
|---|---|---|---|---|
| 1 | F3 | the read of the purchases waiting for a note (AC-1 to AC-6, and its line of AC-42); no migration | backend | yes; nobody sees it yet |
| 2 | F3 | on the purchase, what a late note would change, or the warning (AC-7 to AC-11); no migration | backend | yes; nobody sees it yet |
| 3 | F3 | the screens of parts 1 and 2 (built; each shows once its read is in the API: [missing-notes](../../../frontend/docs/design/screens/finance/missing-notes.md)) | designer, then frontend | **yes, after 1 and 2**: the first thing the user sees, and what G-6 asks for |
| 4 | F5, F6 | the migration that only adds, and reading what it brings (AC-45) | Database Architect, then backend | yes; invisible |
| 5 | F5, F6 | reading by guide: the guides of a period, the rows, the situation, the difference, the assistant (AC-34, AC-35, AC-37, AC-38, AC-42) | backend | yes, after 4; the answers are today's while a month has one guide |
| 6 | F5, F6 | reading the bill: its reversals with reason and purchase, the totals of money, the export (AC-36, AC-39, AC-41) | backend | yes, after 4 |
| 7 | F5, F6 | the screens of parts 5 and 6 (built: [guides-history](../../../frontend/docs/design/screens/finance/guides-history.md)) | designer, then frontend | **yes, after 5 and 6**: it also shows the difference of guides already paid and corrects how every "Estornada" bill reads today (AC-36) |
| 8 | F5 | writing the decrease of an undo or a tax change, the "Estornada" and the guide that follows it, behind a switch that is off (AC-13 to AC-18, AC-22, AC-23, AC-40, AC-43, AC-47) | backend | yes, off |
| 9 | F5 | the decrease of a move between months, and what a guide with a reversal still accepts: parcelas, dates, the tax's setting, payments (AC-12, AC-19 to AC-21, AC-24, AC-25, AC-44, AC-48) | backend | yes, off; F5 is turned on only with 8 and 9 |
| 10 | F6 | the migration that replaces the protection (G-5) and writing the second guide, behind its own switch, off (AC-26 to AC-33, AC-46) | Database Architect, then backend | yes, off, after 8 and 9 |

### Releases and the way back

The previous version knows one guide per month, so the new one is read first and written later. The two switches are house constants that start `false` (*names proposed*): `GUIDE_REVERSAL_ACTIVE` (F5) and `SECOND_GUIDE_ACTIVE` (F6).

| Release | Brings | Can we go back to the one before? |
|---|---|---|
| 1 | parts 1 to 3 | yes, freely: nothing is stored |
| 2 (may be cut in two after part 7) | parts 4 to 10, both switches off | yes: the old code with the new migration files, as the house does. Nothing it can't read was written |
| 3 | F5 on | only to release 2, which reads everything release 3 writes |
| 4 | F6 on | only to release 3 or 2 |

After release 3 is in use, never go back to release 1 or before: that version would edit an "Estornada" guide in place and mix the guides of a month.

## User stories

- As a financial clerk, I want to see, before a guide is due, which of its purchases have no note, so that I look for a forgotten note before I pay.
- As a purchasing clerk, I want to be offered the tax, with the amounts, when the note of a purchase "sem nota" arrives and the producer was not paid, so that I withhold it while there is time.
- As an owner, I want a purchase whose note arrived after the payment to say how much was not withheld, and nothing to be charged by itself, so that I settle it with the accountant.
- As a financial clerk, I want a guide that decreased to show its original amount, what was reversed and why, so that I trust what I pay.
- As an owner, I want a guide that reached zero to stay as "Estornada", so that nothing disappears.
- As a financial clerk, I want a guide already paid never to change, with the difference shown, so that it matches what I paid.
- As a financial clerk, I want a purchase of a month already paid to open a second guide, so that I pay only what is missing.
- As an owner, I want the month's total to count only what is in force, so that I know what the month costs.

## Acceptance criteria

Screen texts are *proposed* unless a module doc already has them. Layout is the designer's.

### F3: the purchases waiting for a note

- **AC-1** (G-6, R-5) Given, in 11/2026, A ("Tem nota"), B ("A nota ainda vai chegar") and C (registered before the question existed), each with the Funrural withheld, no note linked, and their guide due 18/12/2026 with nothing paid, when the clerk opens `/financeiro/impostos-retidos` on 10/12/2026, then the block "Compras à espera de nota" shows "Funrural retido em 11/2026 · vence 18/12/2026 · 3 compras · R$ 586,80" and, under it, each purchase with its producer, date, product, gross value, tax, amount and answer: "Tem nota", "A nota ainda vai chegar", "Não informado" (Note, Routes). Test: `a_purchase_with_a_tax_withheld_and_no_note_waits_for_a_note`.
- **AC-2** Given a purchase answered "Não tem nota", one with nothing withheld (the producer contributes on his payroll), one without a price, an undone one, and an amount "Revertido", then none of them is in the list (Note, Undo). Test: `only_taxes_in_force_of_live_purchases_wait_for_a_note`.
- **AC-3** Given AC-1, when a note is linked to B, then B leaves the list ("2 compras · R$ 423,80"); when the link is removed or the note is canceled, B is back. Linked means the same as for the competence month: an active received invoice linked to the purchase or to the producer's bill, or a nota fiscal document linked to that bill and not purged. Here its key and its date don't matter (Source). Test: `a_linked_note_takes_the_purchase_off_the_waiting_list`.
- **AC-4** Given guides of several months, then the list is grouped by guide, the earliest due date first. It starts with the guides that still have something to pay, the late ones marked "Vencida"; a filter also shows those already paid, marked "Guia paga". A purchase with two taxes waits once in each tax's guide. The list writes nothing and never stops a payment (Guide, Due). Test: `the_waiting_list_starts_with_the_guides_still_to_pay_by_due_date`.
- **AC-5** Given the guide of AC-1 opened in Contas a pagar, then the bill says "3 compras desta guia estão à espera de nota (R$ 586,80). Confira antes de pagar." ("1 compra desta guia está…" for one), with the link "Ver as compras" for who has `purchase:read`. With no purchase waiting it says nothing (Guide). Test: `the_bill_of_a_guide_says_how_many_purchases_wait_for_a_note`.
- **AC-6** Given a member with `purchase:read`, then he opens the list: there is no new permission. A farm gets 404. With nothing waiting, the block says "Nenhuma compra à espera de nota nas guias a pagar." (Routes). Test: `the_waiting_list_needs_only_to_read_purchases`.

### F3: a note that arrives late

- **AC-7** (G-7) Given a purchase of R$ 10.000,00 answered "Não tem nota", of a producer from whom the Funrural would be withheld, with his bill of R$ 10.000,00 and nothing paid, when a note is linked to it, then the link is saved and no bill, guide or withholding changes. The purchase shows "A nota desta compra chegou. Com ela, o Funrural (1,63%) seria de R$ 163,00, e o produtor receberia R$ 9.837,00 em vez de R$ 10.000,00." and, for who has `purchase:update`, the button "Reter o imposto", which opens the page that changes the purchase's taxes with "Sim, tem nota" chosen. Only saving there changes anything. Not used, the offer stays; it can't be dismissed (Note, Change). Test: `a_late_note_before_the_payment_offers_the_tax_and_writes_nothing`.
- **AC-8** Given that offer, when the person saves, then the producer's bill becomes R$ 9.837,00 and the R$ 163,00 enter the guide of the note's month as any new amount: a guide with nothing paid grows, and in a month already paid the next guide opens (AC-26; until F6 is on, the paid guide grows, as with any purchase today) (Change, Guide). Test: `accepting_the_late_note_puts_the_tax_on_the_guide_of_the_notes_month`.
- **AC-9** (G-7) Given the same purchase with any baixa on the producer's bill (R$ 0,01, R$ 4.000,00, the whole R$ 10.000,00, or a compensation instead of money), when the note is linked, then the link is saved and nothing else is written: no bill, guide, withholding, credit or charge. The purchase shows "A nota chegou depois do pagamento" and "O Funrural (1,63%) desta compra, R$ 163,00, não foi retido. O sistema não cobra, não credita e não muda nada sozinho: confira com o contador.", with no button. The server refuses the change in a direct call too (`title_has_settlements`, as today) (Note). Test: `a_note_after_any_payment_to_the_producer_only_warns`.
- **AC-10** Given AC-9, when every baixa of the producer's bill is undone, then the offer of AC-7 is back; given AC-7, when a baixa is registered, then the warning of AC-9 takes its place. The case is read each time and never stored (R-7). Test: `the_late_note_follows_what_the_producer_was_paid`.
- **AC-11** Given a purchase as in AC-7: with no tax to withhold from its producer, or undone, it shows nothing; without a price, the offer says "O valor é calculado quando a compra tiver preço."; with its competence month closed, the text of a closed month (AC-43) takes the button's place (Note, Closed). Test: `the_late_note_offers_nothing_it_can_not_do`.
- **AC-12** Given B with the tax withheld, whatever was paid to the producer, when its note, issued in 12/2026, is linked, then the note only moves the month (Moves, Closed, Bell). The guide of 11/2026 shows the reversal once F5 is on; until then it goes to R$ 326,00 in place, as today. Test: `a_note_of_another_month_moves_only_between_guides_with_nothing_paid`.

| Guide of 11/2026 | Guide of 12/2026 | What happens |
|---|---|---|
| R$ 489,00, nothing paid | none, or nothing paid | B moves by itself. 11/2026 shows original R$ 489,00, "Estornado" R$ 163,00 and a pagar R$ 326,00. 12/2026 opens with R$ 163,00, due 20/01/2027, or grows by it. The bell says "Retenção mudou de mês", as today |
| any payment, R$ 0,01 included | any | B stays in 11/2026, "Mantida no mês já pago". No guide is written |
| nothing paid | any payment | B stays in 11/2026, held as today, until question Q-1 is answered |
| one of the two months closed | | B stays, "Mês fechado", as today |

### F5: a guide that decreases keeps its history

- **AC-13** (G-1) Given the November guide, when B is undone, then in the same save, with no action from anyone, the guide keeps R$ 489,00, gets a reversal of R$ 163,00 with its reason, and has R$ 326,00 to pay, still "Em aberto". No parcela changes its number, amount or date. B's withholding becomes `Canceled`. The same holds when B loses the tax by a change (its row leaves the purchase, as today) or moves to another month (Undo, Change, Moves, Guide). Test: `a_decrease_of_an_unpaid_guide_is_a_reversal_that_keeps_the_original_amount`.
- **AC-14** (G-1, G-8) Given a decrease, then the reason says its cause (Reversal, Change). Test: `each_cause_of_a_decrease_has_its_own_reason`.

| Cause | Reason on the guide |
|---|---|
| the purchase was undone, or the stock refused it | "Retenção saiu do mês: compra desfeita" |
| the tax was taken off the purchase, which asks the person for a reason, as today | "Retenção saiu do mês: imposto da compra alterado" |
| the note moved the purchase to another month | "Retenção saiu do mês: compra mudou de competência" |

The reversal of AC-14 also says which purchase it came from, by product and date, never by the producer's name. What the person typed stays on the purchase and is not copied to the guide. A purchase with two taxes writes one reversal on each tax's guide.

- **AC-15** Given a purchase undone, then the guide's reversal has the date and the author of the reversal of the producer's bill made in the same save, the closed-month shift and its remark included. A tax change or a move has today's date and who saved it, and no author when the note came in by itself. Each guide written has its audit record, with the purchase's act as its cause (Reversal). Test: `the_guides_reversal_has_the_date_of_the_producers_bill_reversal`.
- **AC-16** (G-2) Given the November guide, when A and B are undone, one after the other or together, then it shows original R$ 489,00, "Estornado" R$ 489,00, a pagar R$ 0,00, and becomes "Estornada". From then on it is never deleted, paid, reopened, moved in date or overdue (Guide, Reversal). Test: `a_guide_emptied_in_steps_becomes_reversed_and_is_kept`.
- **AC-17** (G-2) Given that "Estornada" guide, when D is registered in 11/2026, then "Funrural retido em 11/2026 (guia 2)" opens with R$ 195,60, due by the rule, and the month's total is R$ 195,60. The number is the guide's place among the ones the month shows, without any removed before F5; the first has no number (Guide, Due). Test: `a_purchase_after_a_reversed_guide_opens_the_next_one`.
- **AC-18** Given the November guide after B lost the tax (R$ 489,00, R$ 163,00, R$ 326,00), when C is registered, then it shows R$ 586,80, R$ 163,00 and R$ 423,80. When B gets the tax back instead, it shows R$ 652,00, R$ 163,00 and R$ 489,00: a reversal is final, and what comes back is a new amount (Guide, Reversal). Test: `a_guide_grows_after_a_reversal_and_the_reversal_counts_once`.
- **AC-19** Given the November guide split by hand into R$ 300,00 due 10/12/2026 and R$ 189,00 due 18/12/2026, when A is undone, then the reversal takes the open parcelas from the last to the first: R$ 189,00 of the second and R$ 137,00 of the first, which still owes R$ 163,00. Nothing is refused, held or left "Revertido" because of the parcelas of a guide with nothing paid (Guide, Moves). Test: `a_decrease_takes_the_open_parcels_from_the_last_to_the_first`.
- **AC-20** (R-1) Given the November guide after B's reversal, then the clerk may still move its date by hand; a change of the tax's due day or adjustment still moves it, while it has one parcela; and paying R$ 326,00 makes it "Paga", with the R$ 163,00 "Estornado" still shown. It can no longer be split nor have its amounts edited, as any bill with something settled today (Due, Setting). Test: `a_system_reversal_is_not_a_payment_of_the_guide`.
- **AC-21** (G-9) Given a guide from before the release, already lowered in place from R$ 652,00 to R$ 489,00, then nothing about it changes when F5 is turned on: its original is the stored R$ 489,00, and the rule holds from its next change. A guide removed at zero before is not brought back (Production). Test: `a_guide_from_before_the_rule_changes_only_by_its_next_reversal`.
- **AC-22** (G-3) Given the November guide with R$ 0,01 paid, when B is undone, then nothing is written on the guide: same amount, parcelas and version. B becomes "Revertido" and the guide shows R$ 163,00 "a mais" (AC-35). No credit, no offset, and no other guide or month changes (Undo, Guide). Test: `a_guide_with_one_cent_paid_is_never_written_by_a_decrease`.
- **AC-23** (G-3, R-6) Given the November guide with R$ 200,00 paid, so R$ 289,00 open (Change, Undo). Test: `a_decrease_larger_than_the_open_part_never_touches_the_guide`.

| What happens | Fits in R$ 289,00? | Result |
|---|---|---|
| A (R$ 326,00) is undone | no | accepted: an undo is not refused by the guide. The guide stays R$ 489,00, paid R$ 200,00, owing R$ 289,00. A becomes "Revertido"; R$ 326,00 "a mais" |
| the tax is taken off A | no | refused, nothing saved: "O Funrural de 11/2026 já foi pago ao governo com esta retenção. Acerte com o contador antes de mudar os impostos desta compra." |
| the tax is taken off B (R$ 163,00), with a reason | yes | accepted: the producer's bill goes from R$ 9.837,00 to R$ 10.000,00. The guide is not written. B becomes "Revertido"; R$ 163,00 "a mais" |

- **AC-24** Given a paid guide that shows R$ 163,00 "a mais", when its payment is undone, then nothing else is written, as today: it owes R$ 489,00 again and still shows the difference. From then on a purchase that leaves it is reversed on it (AC-13). Whether the R$ 163,00 should also leave is question Q-3 (Guide). Test: `undoing_the_payment_of_a_guide_writes_nothing_else_on_it`.
- **AC-25** Given the November guide, when a payment of R$ 489,00 and the undoing of B are saved at the same moment, then the first one saved decides. Payment first: the guide is not written, B becomes "Revertido" and R$ 163,00 show "a mais". Undo first: the payment answers 409 `conflict`, the screen shows R$ 326,00 to pay, and the person confirms again. Nothing is half saved (Guide). Test: `a_payment_and_a_decrease_at_the_same_moment_never_both_win`.

### F6: a second guide for a month already paid

- **AC-26** (G-4) Given the November guide paid in full, when E is saved on 22/12/2026 with competence 11/2026, then the first guide is not written (R$ 489,00, "Paga", same date), and "Funrural retido em 11/2026 (guia 2)" opens with R$ 163,00: same month, payee and category, due by the same rule with the tax's setting of that day. That is 18/12/2026, so it is born "Vencida" (Guide, Month, Due). Test: `a_new_amount_in_a_paid_month_opens_a_second_guide`.
- **AC-27** (G-4) Given the November guide with R$ 200,00 paid, when C is saved, then guide 2 opens with R$ 97,80 and the first still owes R$ 289,00. The same with R$ 0,01 paid (Guide). Test: `a_partly_paid_guide_never_grows`.
- **AC-28** (R-3) A new amount is: a purchase registered with a price, a purchase priced later, a tax added to a purchase, the late-note offer accepted (AC-8), and what the owner's forced recompute puts in a month. It goes to the newest guide in force with nothing paid; with none, the next guide opens. Example: while guide 2 (R$ 97,80) has nothing paid, D goes into it (R$ 293,40); once it has a payment, E opens guide 3. A month moved by a note stays as in AC-12 (Guide, Moves). Test: `a_new_amount_goes_to_the_newest_guide_with_nothing_paid`.
- **AC-29** Given the November guide paid, when C and E are saved at the same moment by two people, then one second guide opens with R$ 260,80, both purchases are saved, and neither person sees an error: the second waits for the first. The same when the month has only an "Estornada" guide. If the wait runs out, that purchase is not saved and answers 409 `conflict`, as today. A request sent again adds nothing (Guide). Test: `two_purchases_at_the_same_moment_open_one_second_guide`.
- **AC-30** Given guide 1 paid (A, B) and guide 2 with C and E (R$ 260,80, nothing paid), when E is undone, then guide 2 shows R$ 260,80, "Estornado" R$ 163,00 and a pagar R$ 97,80, and guide 1 is not written. When C is undone too, guide 2 becomes "Estornada" (Undo, Guide). Test: `undoing_a_purchase_of_the_second_guide_never_changes_the_first`.
- **AC-31** (R-2) Given the same guides, when B is undone, then guide 1 is not written: R$ 489,00, "Paga", R$ 163,00 "a mais", B "Revertido". Guide 2 still owes R$ 260,80: the difference of the first never lowers it (Undo, Guide). Test: `undoing_a_purchase_of_the_first_guide_never_changes_the_second`.
- **AC-32** Three cases that leave the guides as they are (Guide, Change). Test: `a_guide_keeps_its_amounts_when_payments_and_taxes_come_back`.
  - The payment of guide 1 is undone while guide 2 has nothing paid: both stay, and the next amount goes to guide 2.
  - B, "Revertido" on guide 1 by a tax change, gets the tax again: it is `Withheld` again on guide 1, as today.
  - A guide that grew after being paid, before F6 (R$ 652,00, paid R$ 489,00, owing R$ 163,00): it stays one guide, and the next amount opens guide 2.
- **AC-33** Given guide 1 paid and guide 2 unpaid with one parcela, when the tax's due day changes from 20 to 15, then guide 2 is due 15/12/2026 and guide 1 keeps its date. The month counts once in `months_recalculated`; a month where no guide took the date, a closed one included, counts once in `months_kept`; one with only "Estornada" guides counts in neither (Setting). Test: `a_due_day_change_moves_only_the_guides_with_nothing_paid`.

### What the screens show

- **AC-34** (G-2) Given 11/2026 with guide 1 (A, B) paid and then B undone, guide 2 (E) emptied, and guide 3 (C, D) with C undone, when the clerk opens Impostos retidos for 11/2026, then the block "Guias do período" shows (Guide, Routes). Test: `the_months_total_counts_only_the_guides_in_force`.

| Guia | Valor original | Estornado | Pago | A pagar | Situação |
|---|---|---|---|---|---|
| Funrural retido em 11/2026 | R$ 489,00 | R$ 0,00 | R$ 489,00 | R$ 0,00 | Paga · R$ 163,00 a mais |
| Funrural retido em 11/2026 (guia 2) | R$ 163,00 | R$ 163,00 | R$ 0,00 | R$ 0,00 | Estornada |
| Funrural retido em 11/2026 (guia 3) | R$ 293,40 | R$ 97,80 | R$ 0,00 | R$ 195,60 | Em aberto |
| **Em vigor no mês: R$ 684,60** | | | **R$ 489,00** | **R$ 195,60** | 3 guias, 1 estornada |

  - R$ 684,60 is also the sum of the rows of the list and of "Retido no período": A R$ 326,00, B R$ 163,00 ("Revertido") and D R$ 195,60. The list says "3 retenções encontradas"; C and E, canceled, are out of it, as today.
  - In Contas a pagar, "Em aberto" has 1 guide and R$ 195,60, "Pagas" 1, "Estornadas" 1 and "Todas" 3.

- **AC-35** Given a guide in each of the three states, then it reads the same everywhere (Guide, Reversal). Test: `the_three_states_of_a_guide_read_the_same_on_every_screen`.

| | Lost a purchase, nothing paid | Reached zero | Has a payment and a difference |
|---|---|---|---|
| Example | R$ 489,00, B undone | R$ 163,00, E undone | R$ 489,00 paid, then B undone |
| Situation | "Em aberto", and "Vencida" after its date. Never "Parcial" | "Estornada". Never "Vencida" or "Paga" | "Parcial" or "Paga", with the mark "R$ 163,00 a mais" |
| Contas a pagar, the row | total R$ 489,00, "Estornado R$ 163,00" beside it, em aberto R$ 326,00 | only under "Estornadas" and "Todas"; em aberto R$ 0,00 | as today, plus the mark |
| The bill, "A conta" | "Valor original" R$ 489,00, "Estornado" R$ 163,00, "Pago" R$ 0,00, "A pagar" R$ 326,00 | the same four figures, a pagar R$ 0,00; no "Dar baixa" | the same four figures, and the difference |
| The bill, notice | the general one (below) | "Todas as compras desta guia saíram dela. Uma compra nova do mês abre outra guia." | "R$ 163,00 desta guia são de compras desfeitas ou que deixaram de reter o imposto depois do pagamento. O sistema não cria crédito nem desconta de outra guia: confira com o contador." With F6 on, while a payment stands, "Esta guia já tem pagamento e não muda mais." comes first (AC-24) |

General notice of a guide, with F5 and F6 on, in place of today's: "Esta é a guia do mês: ela soma o imposto retido nas compras do mês. Enquanto nada foi pago, cresce a cada compra e, se uma compra sai do mês, o valor sai por estorno. Depois de qualquer pagamento ela não muda mais: uma compra nova do mês abre outra guia." and "O vencimento pode ser mudado à mão enquanto nada foi pago.". With F5 on and F6 off, see [Rollout notes](#rollout-notes-tell-the-user-before-each-release).

- **AC-36** Given a bill with a reversal, a guide or any other, then its page has the section "Estornos", each with its date, amount, reason and who did it ("Sistema" when nobody did) and, on a guide, the purchase (product and date), a link for who has `purchase:read`. "Baixas" no longer lists it, and no reversal has "Estornar" or "Corrigir", which the server refuses. A bill closed only by reversals reads "Estornada", a guide or any other: today the badge says "Estornado" and the filter "Estornadas" (Reversal). Test: `a_reversal_is_never_listed_as_a_payment_of_the_bill`.
- **AC-37** Given a month with several guides, then each withheld amount is one row of the list, with the link, the due date and the situation of its own guide ("Competência 11/2026 · guia 2 · vence 18/12/2026"). No row is repeated and the count does not change (Routes, Due). Test: `a_withheld_amount_is_listed_once_with_its_own_guide`.
- **AC-38** Given the filters of the screen, then "Guias do período" follows the period and the tax. A producer or a situation chosen never cuts a guide: "As guias somam todas as compras do mês, mesmo com a lista filtrada.". The block is not drawn with "Período por: Data da compra", nor without `title:read`, which its route asks for besides `purchase:read` (Routes). Test: `the_guides_block_shows_whole_guides_whatever_the_filter`.
- **AC-39** Given the November guide after B is undone, then every total of money counts R$ 326,00 to pay: Contas a pagar, the dashboard, the cash forecast on 18/12/2026, and the category report, which shows R$ 326,00 due and R$ 163,00 as "Estornado" in the month of the reversal. No account balance moves (Report, Reversal). Test: `what_a_guide_lost_is_in_no_total_to_pay`.

### Notices, export and assistant

- **AC-40** Given what these slices do, then only this is told, always inside the system, never by e-mail or WhatsApp (Bell). Test: `a_guide_that_changes_stores_no_new_kind_of_notice`.

| What happened | Who is told, and how |
|---|---|
| B lost the Funrural (R$ 163,00) by a change of its taxes | the owners except who did it, in the bell: "Imposto tirado de uma compra", with the reason, as today |
| B's note moved it from 11/2026 to 12/2026 | who reads the payables, in the bell: "Retenção mudou de mês", as today; one notice, even when it opened a guide |
| a guide lost R$ 163,00, became "Estornada" or shows a difference; a second guide opened | nobody apart: Impostos retidos and the bill show it, and an open or overdue guide counts in Contas a pagar as any bill |
| 3 purchases wait for a note (R$ 586,80); a note arrived after the payment | nobody apart: the list, the bill of the guide and the purchase show it. A notice in the bell is question Q-2 |

- **AC-41** Given the guides of AC-34, when the owner exports the company's data, then the files bring only what is stored, with no computed total (Export). Test: `the_export_ties_each_withheld_amount_to_its_guide`.

| File in `financeiro/` | What it brings |
|---|---|
| `titulos.csv` | three rows, one per guide, the "Estornada" included, with the same "Id da origem" (columns that exist) |
| `parcelas.csv` | guide 3 with "Valor" 293,40 and "Valor estornado" 97,80 (columns that exist) |
| `baixas.csv`, `compensacoes.csv` | each reversal, as "Estorno", with its amount, date, reason and code (columns that exist) |
| `retencoes_das_compras.csv` | a new last column, "Id do título da guia" (*proposed*): guide 3 for C and D. Empty for an amount saved before F5: it is on the month's first guide |

- **AC-42** Given a member who asks the assistant "Quanto falta pagar do Funrural de 11/2026?", with the guides of AC-34, then it can answer R$ 195,60, on guide 3, due 18/12/2026, and that guide 1 is paid with R$ 163,00 "a mais". Two reads are added to `backend/assistant-operations.txt`, class `read`, each in the part that creates its route: the purchases waiting for a note (part 1) and the guides of a period (part 5), with the permissions of the screen. It gains no write: it can't reverse or open a guide, run the recompute or read the bell. A purchase saved through it (preview, then the member's confirmation, as today) follows the same rules (Routes). Test: `the_assistant_reads_the_guides_and_never_writes_them`.

### Closed months

- **AC-43** (G-8) Given 11/2026 closed, when someone registers, prices, undoes or changes the taxes of a purchase of that competence, then it is refused with "O mês 11/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.", no guide is written and no second guide opens. Example: E, dated 27/11/2026 and typed on 11/01/2027. A purchase undone in the instant its month closed waits there, "Compra desfeita", as today; after the reopen, the owner's recompute takes it out by a reversal when its guide has nothing paid (Closed). Test: `a_closed_month_opens_and_reverses_no_guide`.
- **AC-44** Given 11/2026 open and 12/2026 closed, when B is undone, then the November guide, due 18/12/2026, gets its reversal of R$ 163,00: what enters or leaves a guide is locked by its competence month, not by the month it is due in. As today, its date can't be moved by hand while 12/2026 is closed, and a payment of any guide is locked only by the payment's own month (Closed). Test: `a_guide_changes_by_its_competence_month_not_by_its_due_month`.

### Database, switches and the way back

- **AC-45** (G-9) Given a copy of the database with guides unpaid, partly paid, paid, grown after being paid, and removed at zero, when the migration of part 4 runs, then no guide, parcela, baixa or withholding changes, and every list and bill answers the same. It only adds (Tables, Production). Test: `the_guides_migration_changes_no_existing_row`.
  - The guide of each amount, nullable: `finance.purchase_withholdings.guide_title_id`. Empty means the month's first guide.
  - The purchase a guide's reversal came from, nullable.
  - The reason code `withholding_left_month` (**built ahead of the rest**, only read: migration `20270305100000`).
  - The two database guards of an "Estornada" bill, which take one whole reversal, also take several that add up to the bill, only on a month's guide.
- **AC-46** (G-5) Given the migration of part 10, then the protection that allows one live bill per operation (`titles_origin_active_key`) is replaced by the same one without the months' guides: the new one is created first, and the old one is dropped in a migration of its own that checks the new one is there. Every other operation keeps one live bill, and two guides of a month never have the same number (`titles_origin_seq_key`). The migration first proves that no row breaks it, and the agent's task carries the user's approval (Production). Test: `only_the_months_guides_may_have_two_live_bills`.
- **AC-47** Given both switches off, then every write is today's. B undone takes the unpaid November guide from R$ 489,00 to R$ 326,00 in place, and at zero it is removed. A guide with a payment never decreases, and E takes the paid one to R$ 652,00, owing R$ 163,00. The current tests pass unchanged (Guide). Test: `with_the_switches_off_a_guide_is_written_as_before`.
- **AC-48** Given 11/2026 with guide 1 paid (R$ 489,00) and guide 2 of R$ 260,80 with R$ 163,00 "Estornado", when the system goes back to release 2, with the switches off, then both read the same and nothing is reopened, merged or edited in place (Guide, Production). Test: `turning_the_switches_off_keeps_the_guides_already_written`.
  - An amount still leaves only its own guide, and a guide that has a reversal still decreases by reversal: C undone makes guide 2 "Estornada", and guide 1 is not written.
  - A new amount goes to the newest guide in force with nothing paid. With none, the newest one in force grows, as before F6: D registered after that takes guide 1 to R$ 684,60, owing R$ 195,60. With only "Estornada" ones, the next guide opens.
  - Only what is new stops: the first reversal of a guide, and a new second guide.

## What F7 will need

F7 is the owner's screen to correct months, with a simulation and a reason. It stays out. From here it takes:

- the guide of each amount (part 4), so that it moves one amount and names the guide it leaves;
- the two writes built here: put an amount in the newest unpaid guide or open the next (part 10), and reverse part of a guide with its reason (part 8);
- the difference of each guide (part 5) and the refusal of a closed month (built).

And it adds what these slices refuse to do by themselves: reversing the open part of a guide partly paid, only by the owner and with his reason, never below what was paid; and a simulation that shows each guide apart, since the recompute's dry run has one line per tax and month. Until F7, the forced recompute (owner, API only, no screen) keeps its rules when it takes an amount out of a guide with a payment.

## Out of scope

- Any credit, offset or charge for a difference or for a tax not withheld (G-3, G-7).
- Correcting a guide by hand (F7), and the month of a late note of a closed month (another slice, open with the user and the accountant).
- Changing a purchase's taxes after the producer was paid, with the proof that the money came back (FIS-09, another slice, on hold). Until then a change needs the producer's bill with no baixa, as today.
- The DARF itself, fines and interest of a guide paid late.
- Splitting, or editing the amounts of, a guide that already has a reversal.
- A list of every purchase whose note arrived after the payment: each purchase shows its own. Nothing is stored, so the list can be added at any time after the accountant answers.
- A purchase with no answer and nothing withheld whose note is linked: it shows no offer and no warning.
- A priced purchase that changes contract ([ADR 0043](../../adr/0043-part-money-sources-and-assistant-split.md) section 14): when it is built, its decrease follows AC-13, with a reason of its own, and its increase goes to the guide AC-28 names, in a parcela of its own, as section 14.4 decided.
- The Funrural withheld from the farm's sales (#41).

## Open questions

For the user, in his words. None blocks: each has a default, which is what the system does today.

| # | Pergunta | Exemplo | Opções | Recomendação | Até a resposta |
|---|---|---|---|---|---|
| Q-1 | A nota mostra que a compra é de um mês cuja guia já foi paga. O imposto muda de mês sozinho? | Compra de R$ 10.000,00 lançada em 03/11. A nota é de 30/10, e a guia de outubro já foi paga. São R$ 163,00 de Funrural | (a) fica na guia de novembro, com o aviso, e o dono decide na tela de correção (F7); (b) muda sozinho: sai de novembro por estorno e abre uma segunda guia de outubro, que já nasce vencida | (b), depois que o contador disser como se paga uma segunda guia de mês vencido (C-1). Segue "mudar sozinho e avisar" e não mexe na guia paga | (a) |
| Q-2 | Quer um aviso no sino para as compras à espera de nota e para uma segunda guia que abriu? | Em 08/12: "A guia do Funrural de 11/2026 vence em 18/12/2026 e 3 compras dela estão sem nota (R$ 586,80)." | (a) só na tela e na conta a pagar; (b) também no sino, nos 10 dias antes do vencimento, para quem vê as contas a pagar | (b): é quando ainda dá tempo de achar a nota | (a) |
| Q-3 | O pagamento de uma guia com valor a mais é estornado. A guia se ajusta sozinha? | Guia de R$ 489,00 paga. Uma compra de R$ 163,00 é desfeita depois. Alguém estorna o pagamento da guia | (a) baixa para R$ 326,00 quando a pessoa diz que o pagamento não aconteceu; se é só para corrigir a conta ou a data, fica em R$ 489,00 para o pagamento ser lançado de novo; (b) fica em R$ 489,00, mostrando a diferença, e o dono corrige na F7 | (a): guia sem pagamento se ajusta, e um pagamento que aconteceu não se perde | (b) |
| Q-4 | A compra foi desfeita depois de o produtor receber, e depois ele devolveu o dinheiro. O imposto sai da guia nessa hora? | O produtor recebeu R$ 9.837,00 e devolveu. A conta dele fica Estornada, mas os R$ 163,00 continuam na guia | (a) sai quando a última baixa do produtor é estornada: por estorno na guia sem pagamento, como diferença na guia paga; (b) continua na guia | (a): hoje ninguém consegue tirar à mão, porque a guia não aceita mudar o valor | (b) |

### Only the accountant can answer

| # | Pergunta para o contador | Exemplo | What waits for it |
|---|---|---|---|
| C-1 | Depois de paga a guia do mês, aparece mais imposto do mesmo mês. Como se recolhe a diferença? | Guia de novembro paga (R$ 489,00) e mais R$ 163,00 de novembro: outra guia do mesmo mês, com multa e juros se já venceu, ou junto com a seguinte? | nothing here: the second guide opens anyway. Q-1 waits |
| C-2 | A guia foi paga a mais. Como o valor volta? | R$ 163,00 de uma compra desfeita depois do pagamento: compensação, restituição ou correção da declaração? | what the difference's notice may advise |
| C-3 | A nota chegou depois de o produtor receber o valor cheio. A empresa recolhe mesmo sem ter descontado? | Compra de R$ 10.000,00 paga inteira; Funrural de R$ 163,00 não retido. Pode descontar de outra compra? | anything beyond the warning of AC-9 (G-7) |
| C-4 | No dia de pagar, há compras sem nota. Elas entram na guia? | 3 compras, R$ 586,80, sem nota em 18/12 | what the clerk does with the list of AC-1 |
| C-5 | Uma compra foi desfeita antes de pagar a guia, mas o mês já virou. Basta pagar menos? | Pagar R$ 326,00 em vez de R$ 489,00, ou corrigir a declaração? | nothing here |

The month of the tax of a note that belongs to a closed month is already open (FEC-Q1) and is not asked again.

## What still holds of ADR 0043 section 14.5

That section was written on 2026-12-28 and never merged. This spec replaces it.

**Holds, and is above:** every decrease is a partial reversal with `withholding_left_month`, by cause; at zero the guide is kept as "Estornada" and the next one takes the next `origin_seq` on the same month; nothing automatic on a guide with a payment; the second guide with only its own amount; existing guides not rewritten; "paid" never counts a reversal; only guides in force receive amounts; per guide, parcelas less reversals equal its `Withheld` plus `Reverted`; the guide recorded on each amount; the two database guards widened; the month's row lock, with `titles_origin_seq_key` behind it; the index replaced, the new one first; no member's route writes a guide's reversal; its list of tests.

| No longer holds | Now |
|---|---|
| a tax change is refused as soon as anything is paid | refused only when it doesn't fit in what the guide still owes (R-6) |
| the lock of a closed month had to be built | built on 2026-12-29 (Closed) |
| what the owner's recompute may take out of a paid guide was open | the owner may, by hand and with a reason (FIS-P4): F7 |
| the bill of an undone purchase was removed | it becomes "Estornada" (built), and the guide's reversal takes its date (AC-15) |
| the guide's reversal came before "Estornado" on purchases | that is already built |

## Docs to change with each part

| Part | Module docs and screen specs |
|---|---|
| 1 to 3 | [decisions](../../delivery/decisions.md): G-5 and G-7, with their dates. `withholdings.md`: The producer's note ("not decided (question 5 to the user)" becomes G-7 and AC-7 to AC-11), Routes. Screens: [withholdings](../../../frontend/docs/design/screens/finance/withholdings.md), [purchase](../../../frontend/docs/design/screens/finance/purchase.md), [purchase-withholding-form](../../../frontend/docs/design/screens/finance/purchase-withholding-form.md) (opened with the answer chosen), [title](../../../frontend/docs/design/screens/finance/title.md) |
| 4 to 6 | `withholdings.md`: Routes, Tables, The due date (a row's date is its own guide's); `titles-and-settlements.md`: the reason code and the several reversals; `integration.md`: Public queries |
| 7 | screens withholdings, title (the notice of a month's tax, "Baixas", "Estornos") and [titles](../../../frontend/docs/design/screens/finance/titles.md); the badge "Estornada" in the design system |
| 8 and 9 | `withholdings.md`: Changing them, Undoing, Moves, The payable to the government, Changing the setting; `titles-and-settlements.md`: who writes a reversal; `purchases-sales-withdrawals.md`: the guide's own reversal; `integration.md`: Concurrency |
| 10 | `withholdings.md`: MonthlyWithholding, The payable to the government, Moves, Tables |

`withholdings.md` also still says, in Recompute, that the forced recompute is open with the user: he allowed it (FIS-P4), and F7 builds its screen.

Criteria of earlier specs that this one replaces, each when its switch is turned on:

| Criterion | What changes |
|---|---|
| [purchase-tax-withholding](purchase-tax-withholding.md) AC-21 | the guide no longer shrinks or is removed: AC-13, AC-16 |
| purchase-tax-withholding AC-23, last part | a paid guide no longer grows: AC-26 |
| [withholding-competence-by-nf](withholding-competence-by-nf.md) AC-7 | the old month is reversed, not shrunk or removed: AC-12 |
| withholding-competence-by-nf D-8 and AC-10 | a new amount no longer grows a paid month: AC-26 |
| withholding-competence-by-nf AC-17a, without force | the parcelas of an unpaid guide no longer hold a move: AC-19 |
| [funrural-due-date](funrural-due-date.md) AC-18 and AC-21 | "never settled" means never paid: a system reversal doesn't count (R-1) |

## Rollout notes (tell the user before each release)

- **Release 1:** the list starts long, because it brings the purchases registered before the question about the note. That is what it is for. Accepting the offer of AC-7 in a month already paid still grows the paid guide until release 4, as any purchase does today.
- **Release 2:** nothing changes in how guides are written. "Estornada" bills of any kind start to show their reason, and guides already paid show their difference.
- **Release 3 (F5 on):** from that day a decrease is a reversal. The notice on the bill becomes "Esta é a guia do mês: ela soma o imposto retido nas compras do mês. Cresce a cada compra. Se uma compra sai do mês antes de qualquer pagamento, o valor sai por estorno. Se ela já foi paga e cresceu, o que falta é o que ainda se deve.", since a paid guide still grows until release 4.
- **Release 4 (F6 on):** the notice of AC-35. A second guide of a past month is born "Vencida": tell who pays the guides.
- Each switch is turned on in a release of its own, after the release that reads what it writes is in production.

## Notes for the team

Route and field names are *proposed*: `GET /purchase-withholdings/guides`, `GET /purchase-withholdings/waiting-for-note`, and `late_note` on a purchase.

What today's code does that these rules change:

- `apply_months` (`infra/database/unit_of_work.rs`) already compares per guide, with the reversals taken out. With the switch off it still shrinks a guide in place and removes it at zero, unless it already has a reversal.
- `own_guide` (`usecases/withholding.rs`) and `month_inputs` (`infra/database/competence.rs`) already read the guide of the amount. The join of the withheld list would repeat each row with two guides, and its `title_status` counts a reversal as a payment.
- `Title::settled()` includes reversals. `can_adjust`, `empties`, `replace_installments`, `has_settlements` in the API and `titles_ever_settled` (the change of the tax's day, which counts any settlement row, a reversal's included) must look at payments only (done with parts 8 and 9: `MonthGuide::can_lose`, `Title::redate`, `Title::counts_settled`).
- `Title::reverse` refuses a month's guide: only `Title::leave_guide` writes on it, with `withholding_left_month` (part 8, off).
- On an unpaid guide whose last parcela can't take a decrease, a tax change is refused and an undone purchase is left "Revertido" (AC-19): until the switch of part 8 is on.
- The bill's page has no "Estornado", lists a reversal in "Baixas" as "Conta removida" with a button "Estornar" the server refuses, and gets no reason from the API. It writes "Estornado" where the commissions and the filter write "Estornada".
- `finance.withholding_notices`: a stored kind the previous version doesn't know makes its whole bell fail. That is why AC-40 stores none, and why Q-2 (b) would count from the lists, without a table.
- A guide removed at zero before F5 is a deleted title of the same month: "the month's first guide" is the first one not deleted.
- `backend/crates/finance/docs/queries/l1-payable-vs-withheld.sql` and `e5-month-payables-due-date.sql` read one payable per month and need the same change before they are run again.
- AC-25 and AC-29 are tested against a real Postgres, with the two transactions open at the same time.

Pieces of parts 4, 5 and 8 were written on 2026-12-29 and never merged: the reason code with its migration, the "Estornada" at zero and the guide after it, the difference in the answer of the withheld list, and tests with two transactions at once. Reuse them, but don't merge them as they are. They differ from this spec in four points:

- the migration's number comes before others already merged;
- a decrease that doesn't reach zero still edits the guide in place (against AC-13);
- a new amount of a month already paid enters no bill, so what is owed is in no total until F6; here the guide keeps growing until then (AC-47);
- undoing the last payment always sets the guide to the month's total, which is what Q-3 asks.
