# Funrural withheld on grain purchases from producers with a linked note

**Status:** draft, blocked by the questions below (asked 2026-11-22) · **Modules:** `finance` (purchases, fixations, payables, settlements, settings, report); `fiscal` (the producer's received note linked to the purchase: read only); `party` (the producer's document, CPF or CNPJ, per establishment, #28); `weighing` and `inventory`: nothing · **Company kinds:** `GrainMerchant`; `Farm` when it buys grain from another producer (Q2) · **Backlog:** #31

Rules today: [finance, Purchase](../../../backend/crates/finance/CLAUDE.md#purchase), [Fixation](../../../backend/crates/finance/CLAUDE.md#fixation), [Title](../../../backend/crates/finance/CLAUDE.md#title), [Settlement](../../../backend/crates/finance/CLAUDE.md#settlement), [Settings](../../../backend/crates/finance/CLAUDE.md#settings), [Stock and pricing, Titles](../../../backend/crates/finance/docs/stock-and-pricing.md#titles); [fiscal, Invoice](../../../backend/crates/fiscal/CLAUDE.md#invoice), [Keeping a note issued elsewhere](../../../backend/crates/fiscal/CLAUDE.md#keeping-a-note-issued-elsewhere), [fiscal, Pending 7](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined); [branches](branches.md) (#28); [purchase-to-be-fixed](purchase-to-be-fixed.md) (#29). No module doc has a Funrural rule yet: they are written once the user answers.

## The request (user, 2026-11-22, verbatim)

> "a cobrança automática de FunRural deve ser cobrada apenas nas compras de produtores que tenham a nota fiscal vinculada, não apenas o pagamento"

How we read it: the Funrural is withheld automatically only on a purchase from a producer that has its nota fiscal linked to it. A purchase that only has a payment (a settlement), with no note, has nothing withheld. The request talks about an automatic charge that already exists, but the system has none (see Contradictions).

## Problem

When a grain merchant buys grain from a rural producer who is a natural person, the law makes the buyer pay the producer's social security contribution (Funrural: INSS, RAT, and SENAR). The buyer is sub-rogated: it takes the contribution out of what it pays the producer and pays it to the Receita itself. Today the system pays the producer the full value. Whoever pays has to work out the Funrural by hand, type it as a discount on the settlement, and keep a separate list for the accountant. Mistakes go both ways. If nothing is withheld, the company owes the tax. If the Funrural is taken from a purchase that has no producer's note, the producer disputes it, and the company has no document to justify the withholding.

**Who has it:** the financial clerk who pays the producers; the owner, who answers for the tax; the accountant, who declares it every month (DCTFWeb / EFD-Reinf).

## Reconciling with "Funrural stays out of the system"

- [tax-reform-calculator](tax-reform-calculator.md) (Out of scope) and `docs/architecture/tax-calculator-feasibility.md` say that Funrural is not computed. That is a scope line of #26, the IBS/CBS calculator on the NF-e. It was never a user decision: `docs/delivery/decisions.md` has no Funrural entry.
- This feature keeps the calculator as it is. Funrural is still not on any note the company issues. It is a withholding in `finance`, on what the company pays the producer.
- The #26 spec's line now points here. The architecture study is the Software Architect's to update (see Contradictions).

## User stories

- **US-1** As a financial clerk, I want the Funrural taken out automatically when I pay a producer whose note is linked to the purchase, so that I don't compute it by hand.
- **US-2** As a financial clerk, I want nothing withheld when the purchase has no linked note, so that the producer is paid in full until his note arrives.
- **US-3** As an owner, I want to set the Funrural rates the accountant gives me, with the date they start, so that the system follows the law without a new release.
- **US-4** As an owner, I want to mark a producer who contributes on payroll, or who has a court order not to be withheld, so that the right amount is withheld from him (or nothing).
- **US-5** As the accountant, or the owner sending figures to the accountant, I want a monthly report of the Funrural withheld, per producer and purchase, so that I can declare it and pay the guide.
- **US-6** As an owner, I want to see the purchases paid without the Funrural withheld because the note came late, so that I can settle them.
- **US-7** As a user of a system already in production, I want existing purchases and payments left unchanged.

## Acceptance criteria (draft)

These follow the recommended options of the questions below. They change if the user picks other options, and they become final only after the answers. Each one names the module section where its rule will be written. Screen texts and error texts are pending `ux-ui-designer`.

### Which purchases (US-1, US-2)

- **AC-1** Given a purchase (or a purchase contract's fixation) whose producer establishment has a CPF, and a received note in `fiscal` that is linked to that purchase and not removed, when the clerk settles an installment of its payable, then the Funrural is withheld from that settlement (Q6, Q7; to be written in finance, Settlement).
- **AC-2** Given the same purchase with no received note linked, when the clerk settles an installment, then nothing is withheld, and the settlement works as today (Q6).
- **AC-3** Given a received note that was linked and then removed or unlinked before the settlement, then nothing is withheld (Q6).
- **AC-4** Given a producer establishment with a CNPJ, then nothing is withheld (Q4; to be confirmed with the accountant).

### Amount (US-1, US-3, US-4)

- **AC-5** Given the rates in effect on the settlement date (from the company's Funrural rate table, which has a `valid_from` per row), then the amount withheld is the settled `amount` × the total rate, rounded half up to the cent. The sum over all of the installments is the purchase's value × the rate, give or take the rounding (Q3, Q5; to be written in finance, a new rate entity next to Settings).
- **AC-6** Given a producer marked as contributing on payroll for the settlement's year, then only the SENAR rate is withheld (Q8).
- **AC-7** Given a producer marked with a court order not to be withheld, then nothing is withheld, and the settlement shows why (Q9).
- **AC-8** Given no rate in effect on the settlement date, when a settlement would withhold, then it is refused with a rule error (code and text by the designer) that sends the owner to type the rates (Q5).

### How it shows (US-1, US-5)

- **AC-9** Given a settlement with Funrural withheld, then the settlement keeps `funrural_withheld`. The account's transaction is `amount + interest - discount - funrural_withheld`. The installment counts the full `amount` as settled, and the payable stays at the gross value, so the purchase cost and the category report stay gross (Q10).
- **AC-10** Given a month, when an owner (or a member with the report's permission) opens the Funrural report, then it lists each settlement with Funrural withheld in that month: the producer, the CPF, the purchase or fixation, the base, the rates, and the amount, with the totals. It can be exported as CSV (Q10, Q11).
- **AC-11** Given a settlement with Funrural withheld, when it is removed (estorno da baixa), then the withholding goes with it and leaves the report (to be written in finance, Settlement).

### Late notes, existing data, purchases a fixar (US-6, US-7)

- **AC-12** Given a purchase that was partly paid with nothing withheld (no note yet), when its note is linked and a later installment is settled, then that settlement withholds the Funrural of the whole purchase that is still unwithheld, up to that settlement's amount. Whatever doesn't fit is listed as "Funrural não retido" for the owner (Q12).
- **AC-13** Given purchases and settlements registered before the release, then none of them changes, and nothing is withheld retroactively. The rule applies to settlements registered from the release on (Q13).
- **AC-14** Given a fixation's payable under a `PartialFixations` contract, then it withholds only when every purchase the fixation priced has a linked note (Q14; depends on fiscal Pending 7).
- **AC-15** Every settlement with Funrural withheld, every change to the rates, and every change to a producer's payroll or court-order mark records an `ActionPerformed`, with the producer in `subject_ids` where there is one. The company's data export gains the new columns and files, and only adds data.

## Slices

1. **A:** the rates; the producer's marks; the withholding at the settlement when a note is linked; the monthly report; the "Funrural não retido" list.
2. **B** (only if Q11 is (b)): a payable "Funrural a recolher", one per month, to pay the guide.

## Out of scope

- The Funrural the company owes on its own sales, when a `Farm` sells as a producer.
- Issuing the guide (DARF / DCTFWeb) and the EFD-Reinf files: the accountant does that from the report.
- Immunity on exports and other special cases (seeds, seedlings, a buyer who is a natural person).
- Funrural on any note the company issues, and in the #26 calculator.
- Input purchases, withdrawals, and sales to producers.

## Questions for the user

The same questions, in plain Portuguese and split between the user and the accountant, are in [perguntas-para-o-contador](../perguntas-para-o-contador.md), section 1 (2026-11-23).

1. **Q1. Is this new?** Nothing in the system charges Funrural today, and the specs said it stays out. Is this a new feature to build, with the request as its first rule? Recommended: yes, as #31, and the old line applies only to the #26 calculator.
2. **Q2. Who withholds:** (a) only `GrainMerchant` companies; (b) any company that buys grain from a producer, `Farm` included. Recommended: (b). The law looks at who buys, not at our company kind.
3. **Q3. The base:** (a) the purchase's value in the system (the payable's gross value); (b) the total of the linked note. Recommended: (a), with a warning when the note's total differs, because the note may cover more or less than one purchase.
4. **Q4. Producer with a CNPJ:** (a) withhold nothing (as we understand it, a producer that is a legal entity pays its own contribution); (b) withhold at the legal entity's rates. Recommended: (a), confirmed with the accountant. PF or PJ comes from the CPF or CNPJ of the establishment named on the purchase or fixation (#28).
5. **Q5. The rates:** (a) a table per company, typed by the owner with `valid_from`, split into INSS, RAT, and SENAR (today, as we understand it, 1.2% + 0.1% + 0.2% = 1.5% for a natural person); (b) fixed in the code. Recommended: (a). The law has changed these rates before, and with (b) a change waits for a release. Who can type them: the owner, or the finance settings permission?
6. **Q6. What "nota fiscal vinculada" means:** a received note in `fiscal`, not removed, whose operation is that purchase. Does it have to be an NF-e with its XML, or does a paper note or a PDF only (`Other`) count too? Does a note issued by a CPF/CNPJ other than the purchase's (#28 AC-17 warning) still count? Recommended: any kind counts, and so does a note from another CPF/CNPJ (the warning already shows that).
7. **Q7. When it is withheld:** (a) at each settlement, if a note is linked by then; (b) when the note is linked, which lowers the producer's payable and its open installments; (c) only when the purchase is priced, if the note is already linked. Recommended: (a). It follows the payment, partial payments work naturally, and nothing changes a payable after the fact.
8. **Q8. Payroll option:** a producer who chose to contribute on payroll has only the SENAR withheld. Do we keep a per-producer mark with the year (the choice is yearly)? Recommended: yes, the owner sets it, with the producer's declaration attached or kept on file.
9. **Q9. Court orders:** some producers have a court order not to be withheld. Do we add a per-producer "não reter" mark with a reason and a validity date? Recommended: yes, owner only.
10. **Q10. How it shows on the payment:** (a) a new field on the settlement, so the producer gets the net, the payable stays gross, and the purchase cost stays gross; (b) the payable is split when it is generated, net to the producer plus a separate amount for the Funrural; (c) the existing `discount` field. Recommended: (a). (c) would make the Funrural look like a discount and lower the purchase cost.
11. **Q11. The guide:** (a) a monthly report only, for the accountant to declare and pay; (b) also a payable "Funrural a recolher" each month, due on the 20th of the next month (as we understand the deadline). For (b), we need a payee (the Receita as a partner?) and a category (`Impostos`?). Recommended: (a) now, (b) later as slice B.
12. **Q12. Paid before the note arrived:** (a) the next settlements after the note withhold the whole purchase's unwithheld Funrural (up to each settlement's amount), and whatever is left goes on the "não retido" list; (b) withhold only on what is still to pay; (c) create a receivable from the producer for the difference. Recommended: (a).
13. **Q13. Existing purchases in production:** (a) nothing retroactive; only settlements registered from the release on; (b) also show the open purchases with a note, to settle by hand. Recommended: (a). No existing row changes.
14. **Q14. Purchases a fixar:** under `PartialFixations` the payable is per fixation, but the note links to the delivery (purchase), and how the producer issues his note is still fiscal Pending 7. (a) The fixation's payable withholds when every purchase it priced has a linked note; (b) it waits until fiscal Pending 7 is decided, and nothing is withheld on fixations until then. Recommended: (a) now. Pending 7 may change it later. For `PerPurchase` contracts, each purchase follows AC-1.
15. **Q15. Note removed after a withholding:** (a) the settlement keeps its withholding (it happened), and the purchase shows a warning; (b) refuse removing or unlinking a note while a settlement withheld on it. Recommended: (a). Removing a note is a `fiscal` action and shouldn't be blocked by `finance`.

## Contradictions

- The request says "a cobrança automática de FunRural", but no module has Funrural. [tax-reform-calculator](tax-reform-calculator.md) and `docs/architecture/tax-calculator-feasibility.md` (§ on what isn't computed, and the line "the rural producer's Funrural") say it is not computed. That was #26's scope, not a user decision (Q1).
- `fiscal` publishes no event about a note being linked, and `finance` has no port to read `fiscal`. Today `fiscal` reads `finance` (`FinanceDirectory`). With Q7 (a), `finance` needs to read "does this purchase have a linked note?" from `fiscal`, the opposite direction. The Software Architect decides the contract before backend work.
- Under #29 the note links to the purchase, while the payable belongs to the fixation (Q14, fiscal Pending 7).
