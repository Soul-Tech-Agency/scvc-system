# Receiving capacity

How much grain the company can still receive from third parties ("Quantas sacas posso receber de terceiros"): the money it has and will receive, minus what customers left with it as credit, what it already owes producers and what it would owe if every third party sold his grain at today's lousa. Computed when asked, never stored. It ignores the silos' free space and whether the sold sacas are physically in the silo.

A cerealista's figure: `finance` serves both company kinds, so the route answers both, and the frontend shows it only to a `GrainMerchant` company, as a card of the summary page (the screen of its own was removed: user, 2026-12-24).

## The capacity

`ReceivingCapacityUseCase`, `GET /finance/reports/receiving-capacity`: owner or `receiving_capacity:read`. "Today" is Brasília's date; "now", the request's moment.

| Figure | pt-BR | How |
|---|---|---|
| `accounts`, `cash` | Caixa | every account not removed, bank and cash, with its balance (see Account in `docs/accounts-and-transactions.md`), and their sum |
| `customer_credits` | Crédito de clientes | what is left of the customers' credits (`docs/titles-and-settlements.md`): the money is in `cash`, but it is theirs, to use on a bill or to get back |
| `receivable_titles` | Vendas a receber | the open amount (`amount` minus what is settled) of the receivables not removed whose origin is `Sale`, `SaleAllocation` (#121), or `Fixation`, overdue ones included |
| `contracts_to_deliver` | Contratos fechados a entregar | over the open sale contracts not removed: a `Fixed` contract's `quantity − delivered`, when positive, at its price; a `ToBeFixed` contract's fixations' free quantity (see Items in `docs/stock-and-pricing.md`), each at its fixation's price. A quantity a fixar not fixed yet counts nothing. A contract by value (#149) adds what is left of its value, `agreed_value − delivered_value` when positive, directly, in both price modes; a load without a price takes nothing off until it is priced |
| `receivable` | A receber | `receivable_titles + contracts_to_deliver` |
| `producer_payable_titles` | Contas a pagar de compras | the open amount of the payables not removed whose origin is `Purchase` (the producer's net value) |
| `pending_purchases_value` | Compras sem preço | each `Pending` purchase's quantity at the lousa in effect now for its product |
| `producer_payables` | A pagar a produtores | `producer_payable_titles + pending_purchases_value` |
| `shareholders` | Sócios | the sócios of the settings, each with `partner_id` and `partner_name`: their grain, like the company's, isn't counted below; an empty list means every partner's grain counts as third parties' |
| `service_clients` | Grão de clientes de serviço (não conta) (text by `ux-ui-designer`, decided by the user 2026-11-27, Phase 0 review, P-060) | the service clients left out of `third_party` (below; #84 Q-3.1), as the sócios are listed: one entry per client and product with a balance above 0, with `partner_id`, `partner_name`, `product_id`, `product_name`, and `quantity` (the sum of his balances of that product above 0, of every harvest and sem safra); by product name, then client name, then ids; an empty list when there is none; never valued at the lousa |
| `third_party` | Grão de terceiros | for each `Grain` product: the sum of the balances above 0, of every harvest and sem safra, whose owner is neither the company, nor a sócio (see Settings in `docs/board-price-and-settings.md`), nor a service client of that product (below), from `StockDirectory.grain_balances`; the lousa in effect now for the product (`board_price_id`, `price_per_sack`); and the sum's value at it |
| `capacity` | Você ainda pode receber | `cash + receivable − customer_credits − producer_payables − Σ third_party values` |
| `per_product` | Em sacas e kg | for each `Grain` product with a lousa in effect now: its price and `capacity × 60_000 / price_per_sack` grams, rounded half up (half away from zero when negative); the screen shows sacas with 2 decimals and whole kg |
| `no_cash` | SEM CAIXA — NÃO RECEBA | `capacity` below 0; at exactly 0 there is no alarm |
| `missing_board_prices` | Sem lousa | the products (`product_id`, `product_name`) with third-party grain or a `Pending` purchase and no lousa in effect now; the screen shows "Não há lousa de {produto} em vigor. Cadastre a lousa para calcular." |

**A product without a lousa in effect.** Its `third_party` entry keeps its `quantity`, with `board_price_id`, `price_per_sack`, and `value` `null`; it has no `per_product` entry. While `missing_board_prices` isn't empty, `capacity`, `per_product`, and `no_cash` are `null`, and so are `pending_purchases_value` and `producer_payables` when the product has a `Pending` purchase. `accounts`, `cash`, `customer_credits`, `receivable_titles`, `contracts_to_deliver`, `receivable`, `producer_payable_titles`, `shareholders`, `service_clients`, the other products' entries, and `terms` are always answered.

- **Service clients' grain is left out** (#84 Q-3, decided by the user 2026-11-25): a partner who is the client of a service contract (`docs/service-contracts.md`) of a product, open (not closed) and not removed, is a service client of that product: his balances of that product, of every harvest and sem safra, don't count in `third_party`, because the company cleans or dries that grain and can't buy it. His balances of other products count as any third party's. Read from `finance`'s own service contracts when the figure is computed, never stored: closing, removing, or reopening the contract changes the next read. A product whose only third-party grain is a service client's has none for this figure, so it is not in `missing_board_prices` on that account. The panel lists what was left out in `service_clients` (#84 Q-3.1, decided by the user 2026-11-25), so the owner sees why the capacity changed.
- **Money appears once.** A sale contract's money is in `contracts_to_deliver` until it is delivered, in `receivable_titles` until it is settled, then in `cash`. When a payment of an undone sale stays as the customer's credit, it is in `cash` and in `customer_credits` until it is used on a bill or returned. A purchase's is in `third_party` while the grain is the producer's, in `producer_payables` once bought and until paid, then out of `cash`.
- **Values:** each product's grams are summed, then valued once (`quantity × price / 60_000`, half up), with the money rules in Money, prices, and quantities (the module's `CLAUDE.md`).
- **Not counted** (candidates for later figures): drying fees and manual receivables; freights, input purchases, the taxes withheld from producers (owed to the government), commissions, and manual payables.

### Terms

| Figure | pt-BR | How |
|---|---|---|
| `terms` | Prazos | `null` while either term isn't set in Settings; otherwise `buyer_days`, `producer_days`, `buyer_pays_on` (today plus `buyer_days` business days), `producer_paid_on` (today plus `producer_days` business days), `slack_days` (`producer_days − buyer_days`, "Folga: {n} dia(s) útil(eis)"), and `risk` (`slack_days` below 0: "RISCO — você paga antes de receber") |

- Business days are Monday to Friday, except the national holidays (decided by the user, 2026-10-26; it replaces the provisional rule that counted holidays as business days). The count starts the day after today: 2 business days from Friday 16/10/2026 is Tuesday 20/10/2026, and 3 is Wednesday 21/10/2026; 2 from Friday 30/10/2026 is Wednesday 04/11/2026 (Monday 02/11 is Finados).
- **National holidays** (the banks' national calendar, since the terms are payments): the fixed ones, 01/01, 21/04, 01/05, 07/09, 12/10, 02/11, 15/11, 20/11, and 25/12; and the movable ones, computed from Easter Sunday of each year: Carnival Monday and Tuesday (Easter − 48 and − 47 days), Good Friday (Easter − 2), and Corpus Christi (Easter + 60). 1 business day from Friday 05/02/2027 is Wednesday 10/02/2027 (Carnival on 08 and 09/02). Ash Wednesday counts as a business day. State and city holidays don't count as holidays. The calendar is computed by `finance`: no table and no screen to keep it.
- The terms also give the due date of a bill born without a contract (Default term in `docs/stock-and-pricing.md`). Changing them never moves a bill that exists.

**Example.** Accounts Banco do Brasil R$ 350.000,00 and Sicredi R$ 150.000,00; a receivable of R$ 100.000,00 with R$ 40.000,00 settled; sale contract V1 (`Fixed`, 3.500 sc at R$ 121,00, 1.500 sc delivered); balances of Soja: João 800 sc and Pedro 1.200 sc, Magno and Clovito (sócios) 31.705 sc, the company 1.000 sc; the lousa of Soja R$ 120,00; no open payable to producers. Cash R$ 500.000,00; a receber R$ 60.000,00 + 2.000 × R$ 121,00 = R$ 302.000,00; terceiros 2.000 sc × R$ 120,00 = R$ 240.000,00; capacity R$ 562.000,00, that is 4.683,33 sc (281.000 kg) of Soja. When João sells 400 sc at R$ 125,00 (payable R$ 50.000,00, open), terceiros fall to R$ 192.000,00, a pagar a produtores is R$ 50.000,00, and the capacity is R$ 560.000,00; paying that payable leaves it at R$ 560.000,00.

## Routes

- `GET /finance/reports/receiving-capacity` answers the figures above, money in cents and quantities in grams: each account with `account_id`, `account_name`, and `balance`; each `third_party` entry with `product_id`, `product_name`, `quantity`, `board_price_id`, `price_per_sack`, and `value`; each `per_product` entry with `product_id`, `product_name`, `price_per_sack`, and `quantity` (the capacity in grams); each `service_clients` entry with `partner_id`, `partner_name`, `product_id`, `product_name`, and `quantity` (grams).
- The sócios list starts empty for every company: until the owner registers them, their grain counts as third parties'. The owner registers them before giving anyone `receiving_capacity:read`.
