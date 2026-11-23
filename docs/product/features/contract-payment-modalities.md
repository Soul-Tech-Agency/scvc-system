# Contracts: pricing, payment modalities, harvest, lousa, and links between contracts

**Status:** ready (#29, decided 2026-11-22, changes the purchase contract a fixar for contracts created from then on; the purchase-fixation rules below hold only for the contracts created before, `PerPurchase`) · **Modules:** `finance` (reads `inventory` through `HarvestCatalog`, `ProductCatalog`, `StockDirectory`) · **Company kinds:** `Farm`, `GrainMerchant`

Rules: [finance, Contract](../../../backend/crates/finance/CLAUDE.md#contract), [Fixation](../../../backend/crates/finance/CLAUDE.md#fixation), [ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink), [BoardPrice](../../../backend/crates/finance/CLAUDE.md#boardprice), [Stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) (Pricing, Titles, and the examples).

## Problem

The user described how grain is traded:

> "Existem as vendas que são feitas por contrato e outras por lousa do dia, podem existir contratos de compra e contratos de venda com pagamento por prazo, com pagamento por fixação (fixa no dia e vê o valor da lousa) ou pagamento sobre rodas, e o mesmo se aplica no contrato de compra."

> "Os contratos de compra e venda estão associados a safra (sempre) - Produtor A tem que trazer 500 sacas de Soja no valor de R$60,00 e a Empresa B tem que comprar 10.000 sacas de Soja no valor de R$65,00. Seria interessante se eu pudesse associar os contratos de compra e venda entre si."

> "Sobre roda pode ser pelo valor do contrato (fixo) ou pelo valor da lousa (a fixar)."

> "A lousa muda de valor diariamente as vezes, tome cuidado com isso."

## Decisions

| Topic | Decision | Where |
|---|---|---|
| Harvest | every contract is for one harvest; only purchases and sales of that harvest are allocated to it | Contract |
| Pricing and payment | independent: the pricing is `Fixed` (the contract's price) or `ToBeFixed` (a fixar); the payment modality is a prazo, por fixação, or sobre rodas; only por fixação needs `ToBeFixed` | Contract |
| A prazo | days after each delivery, or one fixed date, chosen by the contract | Contract, Titles |
| Purchase por fixação | contracts created before #29 (`PerPurchase`): the grain stays the producer's until he fixes; each fixation is a purchase at the lousa in effect at that moment, plus the contract's adicional, never typed. Superseded by #29 for contracts created from then on: the grain is the company's on delivery, and partial fixations (still the lousa plus the adicional, never typed) price the deliveries | Stock and pricing, Registering a purchase; [purchase-to-be-fixed](purchase-to-be-fixed.md) |
| Sale por fixação | one receivable per fixation; a fixation's price is the buyer's, typed | Fixation, Titles |
| Spot purchase | the lousa comes from the registry; only the adicional is typed | Purchase, BoardPrice |
| Sale price | the buyer's price, typed (a sale to a producer who buys to withdraw keeps the lousa plus the markup) | Stock and pricing, Pricing |
| Lousa | a price history per product: each entry takes effect at a moment, several per day; every purchase or sale priced by it keeps the entry it used | BoardPrice |
| Lousa per harvest | not now: one history per product; an optional harvest on an entry may come later | BoardPrice |
| Links | a sale contract linked to purchase contracts, each link with a quantity; same product and harvest; for planning and margin only | ContractLink |
| Margin | shown partial, and marked so, while a side isn't fully priced | ContractLink |

## How each combination works

The purchase column of the `ToBeFixed` rows is for contracts created before #29 (`PerPurchase`); from #29 on, each delivery is a `Pending` purchase and each fixation prices deliveries with its own payable, due by the same modality counted from the fixation ([purchase-to-be-fixed](purchase-to-be-fixed.md)).

| Pricing | Payment modality | A purchase contract | A sale contract |
|---|---|---|---|
| `Fixed` | a prazo | each purchase at the contract's price, due `payment_term_days` after it or on `payment_due_on` | each sale at the contract's price, due the same way |
| `Fixed` | sobre rodas | each purchase at the contract's price, due on its date | each sale at the contract's price, due on its date |
| `Fixed` | por fixação | not allowed | not allowed |
| `ToBeFixed` | por fixação | each fixation is a purchase at the lousa in effect plus the adicional, due `payment_term_days` after it | each fixation (typed price) prices the sales, oldest first, with one receivable due `payment_term_days` after it |
| `ToBeFixed` | sobre rodas | each purchase at the lousa in effect plus the adicional when it is registered, due on its date | each fixation's receivable is due on the fixation's date |
| `ToBeFixed` | a prazo | each purchase at the lousa in effect plus the adicional, due as a prazo | each fixation's receivable is due on `payment_due_on`, or `payment_term_days` after the fixation; never before it |

## User stories

- As a grain buyer, I want to register a purchase or sale contract with its harvest, its pricing, and its payment modality, so that the system prices and charges each delivery as agreed.
- As a grain buyer, I want a producer's fixation to take the lousa in effect at that moment, so that I don't type the price, and a later change of the lousa doesn't change it.
- As a clerk, I want to post the lousa whenever it changes during the day, so that each purchase takes the price of its moment.
- As a financial clerk, I want each purchase, sale, or fixation to generate its payable or receivable on the right due date, so that the cash flow is right.
- As an owner, I want to link purchase contracts to sale contracts, so that I see how much of each sale is covered, what is still uncovered, and the margin per saca and in total.

## Acceptance criteria

- **AC-1** Given a contract without a harvest, or with a harvest of another crop, then it is refused (`harvest_crop_mismatch` for the crop) ([Contract](../../../backend/crates/finance/CLAUDE.md#contract)).
- **AC-2** Given a purchase of Soja 2024/25, when it is allocated to a contract of Soja 2025/26, then 422 `contract_harvest_mismatch`.
- **AC-3** Given a contract `Fixed` with payment `OnFixation`, then 422 `invalid` on `payment_modality`; a `Term` contract needs exactly one of `payment_term_days` and `payment_due_on`.
AC-4, AC-8, and AC-10 hold for purchase contracts created before #29 (`PerPurchase`); for the ones created from then on, see [purchase-to-be-fixed](purchase-to-be-fixed.md) AC-9, AC-10, and AC-14.

- **AC-4** Given soybean lousa entries of R$ 120,00 from 08:00 and R$ 121,50 from 14:00 on 10/03/2026, and a `ToBeFixed` purchase contract with an adicional of R$ 1,00, when a fixation of 200 sacas is registered at 11:00, then it is a purchase of 200 sacas at R$ 121,00 (R$ 24.200,00), keeping the 08:00 entry ([Stock and pricing, Examples](../../../backend/crates/finance/docs/stock-and-pricing.md#examples)).
- **AC-5** Given the same purchase, when a new lousa entry is posted later, then the purchase keeps R$ 121,00.
- **AC-6** Given no lousa entry in effect, then 422 `board_price_missing`; a lousa entry can't take effect in the future.
- **AC-7** Given a lousa entry used by a purchase or sale, when someone removes it, then 422 `board_price_in_use`; entries are never edited.
- **AC-8** Given a producer with 100 sacas of that harvest, when a fixation of 200 sacas is registered, then 422 `insufficient_stock`.
- **AC-9** Given a `ToBeFixed` sale contract, when a fixation of 1,000 sacas at R$ 130,00 is registered and 600 sacas were already delivered, then the 600 sacas are priced and one receivable of their value is generated, due by the modality; a later delivery of 400 sacas raises that receivable.
- **AC-10** Given a fixation on a purchase contract, then 422 `fixation_not_allowed`: a purchase contract's fixation is a purchase.
- **AC-11** Given a delivery on 10/03/2026 under a `Fixed` sobre rodas contract, then its title is due on 10/03/2026; under a `Fixed` a prazo contract of 30 days, on 09/04/2026; with `payment_due_on` 30/04/2026, on 30/04/2026.
- **AC-12** Given Produtor A's purchase contract (500 sacas of Soja 2025/26 at R$ 60,00) and Empresa B's sale contract (10,000 sacas of Soja 2025/26 at R$ 65,00), when a 500-saca link is created, then the sale contract shows covered 500, uncovered 9,500, margin R$ 5,00 per saca and R$ 2.500,00 in total, and the purchase contract has nothing left without destination ([ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink)).
- **AC-13** Given that purchase contract fully linked, when another link of 1 saca is created, then 422 `link_exceeds_contract`.
- **AC-14** Given contracts of different products or harvests, then 422 `contracts_not_linkable`.
- **AC-15** Given a `ToBeFixed` sale contract with half of its linked quantity fixed, then the margin uses the fixed half and is marked partial; with nothing fixed, there is no margin ("preço a fixar").
- **AC-16** Creating, changing, or removing a link changes no stock, no purchase or sale, and no title.

## Out of scope

- A position report per harvest (bought, sold, uncovered, in stock): a natural follow-up.
- Hedging, futures, and exchange-based prices (B3, CBOT).
- Freight and taxes in the margin.
- A lousa per harvest (not now).

## Confirmed by the user

- The lousa can change more than once in the same day: several entries per day, each from a moment.
- A purchase fixation is priced at the lousa in effect plus the contract's adicional, never typed (confirmed again for partial fixations, #29 F2, 2026-11-22); a sale fixation takes the buyer's price, typed.
- A sale contract a fixar paid a prazo counts the days from each fixation, unless the contract has a fixed date.

## Still open

0. **Rules review of 2026-11-23 (awaiting decision, before this feature is built):** B2.4 the lousa of a past-dated purchase (backlog #36), B2.5 a negative premium (#37), B2.6 a typed purchase fixation price (#38, reopens #29 F2), B2.7 confirming one lousa per product (#39, the "Lousa per harvest" decision above), and B4.18 the "Margem bruta" label (#50). Options in [decisoes-para-o-luan](../decisoes-para-o-luan.md); rules pending in [finance, Pending](../../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined).
1. **A sale a fixar and its note:** the grain of a `ToBeFixed` sale contract leaves before it is priced, but `fiscal` issues a note only for a priced sale. To define with the accountant (an estimated price, then a complementary note?); see [fiscal, Pending 3](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined). It doesn't block building contracts, but such a sale can't get its note until then.
