# Taxes withheld on grain purchases (Funrural and others)

**Status:** ready · **Modules:** `finance` (reads `party` through `PartnerDirectory`); `fiscal` unchanged (the producer's note stays attached to the purchase) · **Company kinds:** `Farm`, `GrainMerchant` (as `finance`)

Rules: [finance, Taxes withheld on purchases](../../../backend/crates/finance/docs/withholdings.md) (WithholdingTax, ProducerWithholding, PurchaseWithholding, MonthlyWithholding, Withholding on a purchase, Changing them, Undoing, The payable to the government), [Purchase](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#purchase), [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), [Titles](../../../backend/crates/finance/docs/stock-and-pricing.md#titles), [Examples](../../../backend/crates/finance/docs/stock-and-pricing.md#examples), [Category](../../../backend/crates/finance/docs/categories-and-report.md#category), [Audit](../../../backend/crates/finance/docs/integration.md#audit), [Public queries](../../../backend/crates/finance/docs/integration.md#public-queries).

## Problem

The user (SCVC Cerealista):

> "Hoje todo produtor teve o Funrural retido, mas não é padrão: a retenção pode ser na nota ou no pagamento da folha, tem que ser opcional. Podem existir mais tipos de impostos: quero uma opção onde eu possa adicionar impostos e seus percentuais."

> "Com a retenção na nota, nós (a cerealista) é que pagamos. Quando o pagamento é na folha, não fazemos o desconto, porque é o produtor que tem que cuidar disso."

Their closing procedure (POP-ORG-001): gross = sacas × price per saca; Funrural (1,63%) = gross × 1,63%; to pay the producer = gross − Funrural (500 sc × R$ 60,00 = R$ 30.000,00; − R$ 489,00; R$ 29.511,00). Their purchase contract model, clause 5.1: the buyer withholds the taxes the law requires (such as the Funrural) and pays them. Today `finance` generates the producer's payable for the gross value, so the clerk computes the net by hand and follows the tax outside the system.

## Decisions

| Topic | Decision | Where |
|---|---|---|
| Registry | each company keeps its withheld taxes: name, rate (up to 2 decimal places), "retido por padrão", active, the payee (the government, registered as a partner), and the due day of the month's payable | WithholdingTax |
| "Na nota" / "na folha" | "na nota": the company withholds and pays it; "na folha": the company withholds nothing, of any part: the producer pays it on his payroll. The 1,63% is not split into parts | the module's intro, ProducerWithholding |
| Defaults | the tax's "retido por padrão", overridden per producer by hand; no year; nothing on contracts; no rule by CPF or CNPJ | ProducerWithholding |
| Per purchase | starts with the producer's taxes, can be changed; name and rate copied, so a later rate change never changes it | Withholding on a purchase |
| Computation | on the gross value (the adicional included), each tax on its own, rounded half up per tax | Withholding on a purchase |
| Producer's payable | the net value; installments add up to the net | Withholding on a purchase, Titles |
| Fixing a mistake | a priced purchase's taxes can change while its payable has no settlement | Changing them |
| A tax deactivated later | an update may keep it on a purchase that already has it (with its copied rate), never add it | Changing them |
| Owed to the government | one payable per tax and month (by the purchase's date; from slice 4, by its competence), growing with each purchase, to the tax's payee, due on the tax's day of the next month, in the system category `Impostos retidos`, so the report by category shows the taxes paid: it matches the monthly DARF | MonthlyWithholding, The payable to the government |
| A purchase undone or changed after its month was paid (proposed, no real choice left) | canceled: its amount leaves the month's payable, or, when that month was already paid with it, stays there marked "revertido" for the accountant to compensate; the system never takes it off another month by itself. Reverted (the producer already paid): its withholdings stay, as the producer's payable does. A change of taxes that would lower a paid month is refused | Changing them, Undoing |
| Sales | the Funrural that buyers withhold from the farm's sales is a separate feature (backlog #41) | — |

## Slices

| Slice | Delivers |
|---|---|
| 1 | the registry; the taxes on each purchase, from each tax's "retido por padrão"; the net payable; the list of withheld amounts per period, tax, and producer |
| 2 | each producer's setting ("Funrural na folha"); changing a priced purchase's taxes |
| 3 | the month's payable to the government, with its growth, undoing, and changes |
| 4 | the month follows the competence: the issue date of the producer's NF, with fallbacks; guards on paid months; the owner's recompute with dry run. Spec: [withholding-competence-by-nf](withholding-competence-by-nf.md) (ready; it replaces "by the purchase's date" below and in AC-19 to AC-23 by the purchase's competence, and the period of the list in AC-14 is by competence by default) |

## User stories

- As a purchasing clerk, I want the Funrural withheld when I register a purchase, so that the producer's payable is the net value without my computing it by hand.
- As a purchasing clerk, I want to set once that a producer contributes on payroll, so that his purchases start without the Funrural.
- As a purchasing clerk, I want to turn a tax off on one purchase, or fix a priced purchase before it is paid, so that the producer is paid the right value.
- As an owner, I want to register the taxes we withhold and their rates, and change a rate when the law changes, so that new purchases use the new rate and past ones keep theirs.
- As a financial clerk, I want the month's withheld amounts per tax and per producer, so that I pay the government and send the accountant what he declares.
- As a financial clerk, I want one payable per tax and month that grows with each purchase, so that it matches the DARF I pay (slice 3).
- As an owner, I want the taxes paid in the report by category, so that I see how much goes to taxes (slice 3).

## Acceptance criteria

- **AC-1** Given an owner, when he registers `Funrural` at 1,63%, retido por padrão, active, with the partner `Receita Federal` as payee and due day 20, then it is listed; a rate of 0, above 100, or with more than 2 decimal places answers 422 `invalid` on `rate`; a due day outside 1 to 31, 422 `invalid` on `due_day`; a name another tax already has answers 409 `withholding_tax_name_in_use` ([WithholdingTax](../../../backend/crates/finance/docs/withholdings.md#withholdingtax), [Errors](../../../backend/crates/finance/docs/withholdings.md#errors)).
- **AC-2** Given that tax and producer Pedro without a setting, when a purchase of 30.000 kg (500 sacas) at R$ 60,00 is registered, then it starts with the Funrural, its gross value is R$ 30.000,00, the Funrural R$ 489,00, and the payable to Pedro R$ 29.511,00 ([Withholding on a purchase](../../../backend/crates/finance/docs/withholdings.md#withholding-on-a-purchase), [Examples](../../../backend/crates/finance/docs/stock-and-pricing.md#examples)).
- **AC-3** Given producer Luiz with the Funrural set as not withheld (he contributes on payroll), when the same purchase is registered, then nothing is withheld and the payable is R$ 30.000,00; a request with `withholding_tax_ids` overrides the setting for that purchase ([ProducerWithholding](../../../backend/crates/finance/docs/withholdings.md#producerwithholding)).
- **AC-4** Given a purchase registered with the Funrural at 1,63%, when the owner changes the rate to 1,50%, then that purchase keeps 1,63% and R$ 489,00, and the next purchase of 500 sacas at R$ 60,00 withholds R$ 450,00.
- **AC-5** Given two taxes on a purchase of R$ 30.000,00, at 1,50% and 0,20%, then they withhold R$ 450,00 and R$ 60,00, each on the gross, and the payable is R$ 29.490,00.
- **AC-6** Given a purchase of R$ 21.960,00 with the Funrural at 1,63%, then the Funrural is R$ 357,95 (357,948 rounded half up) and the payable R$ 21.602,05.
- **AC-7** Given a purchase of R$ 30.000,00 with the Funrural at 1,63% and installments of R$ 15.000,00 and R$ 15.000,00, then 422 `installments_total_mismatch` ("O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos)."); with two of R$ 14.755,50, it is registered ([Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase)).
- **AC-8** Given taxes whose rates together reach 100%, then 422 `invalid` on `withholding_tax_ids` ("Os impostos retidos somam 100% ou mais do valor da compra."); given a tiny purchase whose amounts, rounded per tax, reach its gross, then 422 `invalid` on `withholding_tax_ids` ("Os impostos retidos não podem somar o valor total da compra."), at registration, at pricing later, or on a tax change; a purchase whose gross rounds to 0 withholds 0 and has no payable.
- **AC-9** Given a purchase registered unpriced with the Funrural, when it is priced later (`purchase update`), then the Funrural is computed at the rate copied at registration, and the payable is the net ([Pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#pricing)).
- **AC-10** Given a fixation of a purchase contract a fixar, then its taxes are withheld as on any purchase, and the contract's margin stays gross ([ContractLink](../../../backend/crates/finance/docs/contracts.md#contractlink)).
- **AC-11** Given an inactive tax, when a new purchase names it, or an update adds it to a purchase that didn't have it, then 422 `withholding_tax_inactive`; a tax some purchase withheld can't be removed (422 `withholding_tax_in_use`), only deactivated. Removing one no purchase withheld asks for the reason, at least 10 characters (422 `invalid` on `reason`; user, 2026-12-30; built in code, not verified, 2026-12-31, its field on the screen still to come).
- **AC-11a** Given a purchase with the Funrural at 1,63%, and the Funrural deactivated since, when the clerk changes that purchase's taxes keeping the Funrural (e.g., adding another tax), then it is accepted and the Funrural keeps 1,63%; removing it from the purchase is also accepted, but it can't be added back while inactive ([Changing them](../../../backend/crates/finance/docs/withholdings.md#changing-them)).
- **AC-12** Given a priced purchase whose payable has no settlement, when the clerk turns the Funrural off, then the amounts are computed again and the payable becomes the new net, keeping its due date when it has one installment; with several installments, the request must bring new ones adding up to the new net; once the payable has a settlement, 422 `title_has_settlements` ([Withholding on a purchase](../../../backend/crates/finance/docs/withholdings.md#withholding-on-a-purchase)).
- **AC-13** Given a priced purchase with the Funrural, when `inventory` rejects it or its movement is reversed before its producer's payable has a settlement, then it is canceled as today and its withholdings are canceled; when that payable already has a settlement, the purchase is reverted as today and its withholdings stay ([Undoing](../../../backend/crates/finance/docs/withholdings.md#undoing), [Applying a movement](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement)).
- **AC-14** Given the purchases of 01/03/2026 to 31/03/2026, when the financial clerk lists the withheld amounts of that period, then each priced purchase's withholdings are listed (the purchase, to open it, its date, producer, product, gross value, tax, rate, amount, status, the month's payable) with the totals per tax, the reverted ones apart; canceled ones are left out ([Routes](../../../backend/crates/finance/docs/withholdings.md#routes)).
- **AC-15** Given a purchase, then it carries its withholdings, `gross_value`, `withheld_value`, and `net_value`; its payable's description stays `Compra de {produto} em {dd/mm/aaaa}`.
- **AC-16** Given the purchases that exist in production at release, then none has withholdings and their payables don't change ([production data](../../../backend/docs/production-data.md)).
- **AC-17** Given a member without `withholding_tax:*`, then he can't change the registry or a producer's setting (403); only an owner grants `withholding_tax:create`, `withholding_tax:update`, and `withholding_tax:delete` ([accountant-tax-rules](accountant-tax-rules.md) AC-8); choosing a purchase's taxes is part of `purchase:create` and `purchase:update` ([finance permissions](../../../backend/crates/finance/CLAUDE.md#this-modules-permissions)).
- **AC-18** The audit records mark the tax's name, and its copy on a purchase, as personal fields, and name the payee and the producer as subjects; the data export adds `impostos_retidos.csv`, `retencoes_dos_produtores.csv`, `retencoes_das_compras.csv`, and `retencoes_mensais.csv` to `financeiro/` ([Audit](../../../backend/crates/finance/docs/integration.md#audit), [Public queries](../../../backend/crates/finance/docs/integration.md#public-queries)).
- **AC-19** (slice 3) Given the Funrural due on day 20 to the Receita Federal, when Pedro's purchase of 10/03/2026 withholds R$ 489,00, then a payable `Funrural retido em 03/2026` of R$ 489,00 to the Receita Federal, category `Impostos retidos`, due on 20/04/2026, is created; a second purchase of 25/03/2026 withholding R$ 450,00 raises it to R$ 939,00; a purchase of 02/04/2026 starts `Funrural retido em 04/2026`, due on 20/05/2026 ([MonthlyWithholding](../../../backend/crates/finance/docs/withholdings.md#monthlywithholding), [The payable to the government](../../../backend/crates/finance/docs/withholdings.md#the-payable-to-the-government)).
- **AC-20** (slice 3) Given a tax with due day 31, then February's payable is due on 31/03 and March's on 30/04; a change of the tax's day, rate, or payee applies only to months created from then on.
- **AC-21** (slice 3) Given March's payable of R$ 939,00 not paid yet, when the purchase of 25/03/2026 is canceled, then the payable shrinks to R$ 489,00; when it reaches 0 without a payment, it is removed.
- **AC-22** (slice 3) Given March's payable of R$ 939,00 paid in full, when the purchase of 25/03/2026 is canceled, then the payable stays R$ 939,00, that withholding becomes "revertido" and shows apart in the list for the accountant to compensate, and no other month changes; the same when it was paid only in part (user, 2026-12-28) ([Undoing](../../../backend/crates/finance/docs/withholdings.md#undoing)).
- **AC-23** (slice 3) Given March's payable paid in full, when the clerk turns the Funrural off on a purchase of March whose producer payable has no settlement, then 422 `withholding_month_settled`; paid only in part, the change goes through, March's payable stays as it is, and the amount shows as "revertido" (user, 2026-12-28); adding a tax, or a purchase of March priced only in May, raises March's payable, whose open remainder is owed (and overdue after 20/04) ([Changing them](../../../backend/crates/finance/docs/withholdings.md#changing-them)).
- **AC-24** (slice 3) Given the month's payable, then the report by category shows it under `Impostos retidos`, due and paid; its due date can be moved by hand like any payable while it has no settlement ([Category](../../../backend/crates/finance/docs/categories-and-report.md#category)).

## Out of scope

- Withholding on sales (the Funrural buyers withhold from the farm's sales): backlog #41.
- Issuing the counter-note, or reading the withholding from the producer's note's XML.
- The tax returns (EFD-Reinf, DCTFWeb) and the DARF itself: the list in AC-14 feeds the accountant.
- Withholding on services or input purchases.

## Notes for the team

- New `TitleOrigin::MonthlyWithholding(id)` and `SystemCategory::WithheldTax`, both only added values; the new system category reaches existing companies as in [Category](../../../backend/crates/finance/docs/categories-and-report.md#category).
- The due date isn't moved to a business day (there is no holiday calendar yet); the clerk moves it by hand.
- Additive only: new tables `finance.withholding_taxes`, `finance.producer_withholdings`, `finance.purchase_withholdings`, and `finance.monthly_withholdings`.
