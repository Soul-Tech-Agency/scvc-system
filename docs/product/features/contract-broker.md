# Broker (corretor) on contracts

**Status:** ready · **Modules:** `finance` (contracts, purchases, sales, titles, categories; reads `party` through `PartnerDirectory`); `shared_kernel` (`PartnerType::Broker`), with `party` and `weighing` (their `CHECK` on the partner type) · **Company kinds:** `Farm`, `GrainMerchant` (as `finance`)

Rules: [finance, Brokerage](../../../backend/crates/finance/docs/brokerage.md) (Brokerage, Commission, Commissions, The payable, Changing a brokerage, The margin after the commission), [Contract](../../../backend/crates/finance/docs/contracts.md#contract), [ContractLink](../../../backend/crates/finance/docs/contracts.md#contractlink), [Titles](../../../backend/crates/finance/docs/stock-and-pricing.md#titles), [Title](../../../backend/crates/finance/docs/titles-and-settlements.md#title), [Category](../../../backend/crates/finance/docs/categories-and-report.md#category), [Audit](../../../backend/crates/finance/docs/integration.md#audit); [shared_kernel, PartnerType](../../../backend/crates/shared_kernel/docs/value-objects.md#the-others); [party, Partner](../../../backend/crates/party/docs/partners.md#partner).

## Problem

The user:

> "Os contratos podem ou não ter um corretor, que ganha por cada venda."

> "Até agora o pagamento é por quantidade de sacas por contrato, ex.: 1 saca = R$ 0,10."

> "Às vezes (nem sempre) o corretor combina uma data para receber, ou espera a safra acabar; no nosso caso esta safra demorou mais do que devia, então ele recebeu depois."

Evidence: their sales sheet has the columns corretor, comissão, imposto, and valor líquido per sale; a contract record names the broker too. Today the broker and his commission live only in that sheet.

## Decisions

| Topic | Decision | Where |
|---|---|---|
| Which contracts | purchase and sale contracts; one broker per contract; the company pays every commission | Brokerage |
| The commission | R$ per saca (today's way), a percentage of each delivery's value, or a fixed amount for the contract | Brokerage, Commissions |
| What earns | each delivery (a purchase or sale allocated to the contract) under per saca or percentage; the contract once under a fixed amount | Commissions |
| When it is paid | on the date agreed with the broker, on the contract; when none is agreed yet (e.g., "at the end of the harvest"), on a date set later | Brokerage, The payable |
| The payable | one per contract and broker (a brokerage), growing with the deliveries, due on the agreed date; without a date, the commissions wait, with no payable | The payable |
| Changes | the broker, the commission, and the date can change at any time; what was paid never changes | Changing a brokerage |
| Margin | stays gross; the margin after the commission is shown beside it | The margin after the commission |
| Partner type | a new type `Corretor`; the contract accepts any partner as broker | shared_kernel PartnerType |
| Tax on the commission | can exist, but isn't part of their work now: backlog #42 | — |

How the payable works, decided from the user's account: the broker is paid once for the contract (on a date or at the harvest's end), so one payable per contract and broker fits better than one per delivery, which would mean hundreds of small payables for one payment.

## Slices

| Slice | Delivers |
|---|---|
| 1 | first, the shared change (`PartnerType::Broker`); then the broker with R$ per saca on purchase and sale contracts, the date or none, the payable per contract, the changes, and the commissions' list |
| 2 | the percentage and the fixed amount; the margin after the commission |

## User stories

- As a grain trader, I want to record the broker, his commission, and the payment date agreed on a contract, so that the deal's terms are in one place.
- As a financial clerk, I want each delivery of a contract with a broker to add to the broker's payable, so that I never compute commissions in a spreadsheet nor forget one.
- As a financial clerk, I want to set the payment date later when the broker waits for the harvest to end, so that the payable appears when it is due.
- As a financial clerk, I want each broker's commissions by period, with what is open and paid, so that I can settle with him.
- As an owner, I want the margin after the commission beside the gross margin, so that I know what the deal really leaves.
- As a clerk, I want to mark a partner as a broker, so that I find him quickly when I register a contract.

## Acceptance criteria

- **AC-1** Given the partner `Valdemar` of type `Corretor`, when a sale contract is registered with him as broker at R$ 0,10 per saca and the date 30/06/2026, then the contract shows its brokerage ([Brokerage](../../../backend/crates/finance/docs/brokerage.md#brokerage)).
- **AC-2** Given that contract, when a sale of 30.000 kg (500 sacas) is allocated to it, then a commission of R$ 50,00 is earned, and the payable to Valdemar, in the category `Comissão de corretagem`, described `Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)`, is R$ 50,00, due on 30/06/2026; a second sale of 27.450 kg (457,5 sacas) earns R$ 45,75 and raises the payable to R$ 95,75 ([Commissions](../../../backend/crates/finance/docs/brokerage.md#commissions), [The payable](../../../backend/crates/finance/docs/brokerage.md#the-payable)).
- **AC-3** Given a purchase contract with a broker at R$ 0,10 per saca, when a purchase of 500 sacas is registered under it, then the same happens on the purchase side, and the company pays the broker.
- **AC-4** Given a contract whose broker waits for the harvest to end (no date), when sales are allocated, then their commissions are earned with no payable, shown as "a pagar, sem data"; when the date is set, also after the contract is closed, then one payable of their total is generated, due on that date ([Changing a brokerage](../../../backend/crates/finance/docs/brokerage.md#changing-a-brokerage)).
- **AC-5** Given a contract without a broker, then its deliveries earn nothing; the contracts in production have no broker and nothing about them changes ([production data](../../../backend/docs/production-data.md)).
- **AC-6** Given a broker who isn't a partner of the company, then 404 `not_found`; a broker without a rate, a rate of 0 or less, or a percentage above 100 or with more than 2 decimal places, answers 422 `invalid` on `rate`.
- **AC-7** Given a delivery with a commission, when it is canceled (or its movement reversed while its own title has no settlement), then its commission is canceled and leaves the broker's payable; when that payable would fall below what was already paid, the commission stays as reverted, for the user to settle by hand; when the delivery ends reverted (its own title already paid), its commission stays ([Commissions](../../../backend/crates/finance/docs/brokerage.md#commissions)).
- **AC-8** Given a brokerage whose payable has no payment, when the rate changes to R$ 0,12 per saca, then every commission is valued again and the payable follows; when the broker changes, the new one takes every commission and the payable; when the broker is removed, the brokerage, its commissions, and its payable are removed ([Changing a brokerage](../../../backend/crates/finance/docs/brokerage.md#changing-a-brokerage)).
- **AC-9** Given a brokerage whose payable has a payment, when the broker, the rate, or the date changes, then the commissions earned, their broker, and their payable stay as they are, and a new brokerage with the new terms takes the deliveries dated from that day on (AC-18).
- **AC-10** (slice 2) Given a sale contract with a commission of 0,50%, when a sale of 500 sacas is priced at R$ 65,00 (R$ 32.500,00), then its commission is R$ 162,50; under a sale contract a fixar, it is valued once the sale is fully priced by its fixations.
- **AC-11** (slice 2) Given a contract with a fixed commission of R$ 500,00, then the commission is earned once, when the brokerage starts; after R$ 300,00 is paid, the amount can change to R$ 600,00 (the payable follows) but not to R$ 200,00 (422 `commission_below_paid`).
- **AC-12** (slice 2) Given the purchase contract of 500 sacas at R$ 60,00 linked to the sale contract at R$ 65,00 with a broker at R$ 0,10 per saca, then the sale contract shows the margin of R$ 5,00 per saca and R$ 2.500,00 as today, and, beside it, the commission of R$ 0,10 per saca and the margin after the commission of R$ 4,90 per saca and R$ 2.450,00 ([The margin after the commission](../../../backend/crates/finance/docs/brokerage.md#the-margin-after-the-commission)).
- **AC-13** Given a contract with a brokerage payable already paid, when someone removes the contract (without deliveries), then 422 `title_has_settlements`.
- **AC-14** Given the commissions of a broker, when the financial clerk lists them by broker, contract, and period, then each shows its contract (kind, partner, product, harvest), its delivery (kind and id, to open it), date, rate, value, status, and its brokerage's payment date and payable, or "a pagar, sem data" without one, with the totals earned, without a date, open, and paid ([Routes](../../../backend/crates/finance/docs/brokerage.md#routes)).
- **AC-15** Given a member without `contract:create` or `contract:update`, then he can't set or change a broker; listing commissions needs `commission:read`; commissions are never created, changed, or removed through the API ([finance permissions](../../../backend/crates/finance/CLAUDE.md#this-modules-permissions)).
- **AC-15a** Given a member with `purchase:read`, `sale:read`, and `contract:read` but without `commission:read`, when he reads a purchase or sale with a commission, then its `commission` is `null`; when he reads the contract, then he sees the broker, the rate, and the date, but the commissions' total and the payable's fields are `null`; the owner, or a member with `commission:read`, sees them all ([Routes](../../../backend/crates/finance/docs/brokerage.md#routes)).
- **AC-16** A contract's records and the records that create, value, or undo commissions carry the broker among their subjects; a broker's purge keeps the commissions with his id; the data export adds `corretagens.csv` and `comissoes.csv` to `financeiro/` ([Audit](../../../backend/crates/finance/docs/integration.md#audit), [Public queries](../../../backend/crates/finance/docs/integration.md#public-queries)).
- **AC-17** Given the new partner type, then a partner can be registered as `Corretor` and the partner list filters by it; the scales' tickets are unchanged ([party, Partner](../../../backend/crates/party/docs/partners.md#value-objects), [shared_kernel, PartnerType](../../../backend/crates/shared_kernel/docs/value-objects.md#the-others)).
- **AC-18** (user, 2026-12-30; server built) Given a broker replaced on 10/03, when a sale dated 09/03 is allocated later, then its commission is of the old broker, never of the new one; when it was decided not to pay him the rest, nobody earns it; when the rest was passed on, the new one does ([Commissions](../../../backend/crates/finance/docs/brokerage.md#commissions)).
- **AC-19** (user, 2026-12-30; server built) Given a broker's payable of R$ 50,00 due in January, closed, when a new sale, purchase or fixation adds R$ 50,00 to it, then January's installment stays R$ 50,00 and another of R$ 50,00 is due on the last day of the current month ([The payable](../../../backend/crates/finance/docs/brokerage.md#the-payable)).
- **AC-20** (user, 2026-12-29 and 2026-12-30; server built, the screen still asks only for a fixed amount) Given a broker per saca or by percentage who earned R$ 100,00 and received R$ 10,00, when he is replaced, then the person may pay him the R$ 90,00, not pay them, or pass up to R$ 90,00 to the new broker beside his own rate; when he is removed, only the first two ([What is left when a paid broker leaves](../../../backend/crates/finance/docs/brokerage.md#what-is-left-when-a-paid-broker-leaves-cor-contradiction-1-k3)).

## Out of scope

- More than one broker per contract, or a commission split between brokers.
- A commission on a spot purchase or sale (without a contract).
- A tax withheld from the commission (backlog #42).
- Sending the broker his statement.

## Notes for the team

- **Shared change first**, in one integration task: `PartnerType::Broker` (`broker`, Corretor) in `shared_kernel`, with the migrations adding `broker` to the `CHECK` on `party.partners.types` and on `weighing.participant_aliases` and `weighing.ticket_participants` (widening: additive).
- New `TitleOrigin::Brokerage(id)` and `SystemCategory::BrokerCommission`, both only added values; the new system category reaches existing companies as in [Category](../../../backend/crates/finance/docs/categories-and-report.md#category).
- Additive only: new tables `finance.brokerages` and `finance.commissions`.
