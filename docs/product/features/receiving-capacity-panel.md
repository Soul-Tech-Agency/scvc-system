# Receiving-capacity panel ("Quantas sacas posso receber de terceiros")

**Status:** ready · **Modules:** `finance` (accounts, titles, contracts, fixations, the lousa, settings); `inventory` (the new query `find_grain_balances`); `app` (its adapter to `finance`'s `StockDirectory.grain_balances`, shared with #21 slice 2) · **Company kinds:** the screen only for `GrainMerchant`; the API answers both kinds (as `finance`) · **Backlog:** #31

Rules: [finance, Receiving capacity](../../../backend/crates/finance/docs/receiving-capacity.md), [Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings) (the sócios and the payment terms), [finance Ports](../../../backend/crates/finance/docs/integration.md#ports), [finance Public queries](../../../backend/crates/finance/docs/integration.md#public-queries), [finance Audit](../../../backend/crates/finance/docs/integration.md#audit), [finance permissions](../../../backend/crates/finance/CLAUDE.md#this-modules-permissions) (`receiving_capacity:read`); [inventory Public queries](../../../backend/crates/inventory/docs/integration.md#public-queries); [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock) (the weight a ticket posts).

## Problem

A cerealista that receives producers' grain owes that grain: any producer may sell his sacas at today's lousa, and the company must pay him. It should only take in more grain while the money it has, plus what buyers owe it, covers what it owes and would owe the producers. The owners compute this in a spreadsheet:

- cash in the bank + sale contracts closed and not yet received − (third parties' open sacas × today's price per saca) = how much can still be received, in R$; ÷ the price = sacas; × 60 = kg; "SEM CAIXA — NÃO RECEBA" when it is negative;
- third parties' open sacas = what third parties delivered − what the company bought from them + transfers third parties received − exits third parties made; the grain of the sócios, Magno Antonio Moreira Lemos and Clovis Barbosa da Costa Neto, and of the company itself, isn't third parties';
- the terms: the buyer pays in 2 business days, the company pays the producer in 3; the "folga" is the difference, and "RISCO — você paga antes de receber" shows when it is negative.

The user: "I'd love it; probably in the future more changes to the panel will be needed, because a lot of information will need to be shown."

## Decisions

All by the user.

| Topic | Decision |
|---|---|
| The figure | capacity (R$) = caixa + a receber − a pagar a produtores − third parties' open sacas × today's lousa; in sacas (÷ the lousa) and kg (× 60) |
| The alarm | "SEM CAIXA — NÃO RECEBA" below 0 |
| Caixa | every account, bank and cash, each listed |
| A receber | the open receivables of grain sales and fixations, plus the priced quantity still to deliver in open sale contracts (a fixed contract's remainder at its price, fixations not delivered at theirs), whether or not the sacas are in the silo |
| A pagar a produtores | the open payables of grain purchases, and an unpriced purchase's sacas at the lousa: money appears once, as third parties' grain, as a payable, or out of the bank |
| Third parties' sacas | the balances in the stock of every owner but the company and the sócios, of every harvest and sem safra (the sheet's formula is that balance) |
| Sócios | a list of partners in the finance settings, changed by the owner ("Sócios: o grão deles não conta como de terceiros") |
| Today's price | the lousa in effect now, per product; with several grains, one capacity in R$, shown in sacas per product at its lousa; a product with third parties' grain and no lousa stops the figure |
| Terms | two finance settings, the buyer's and the producer's term in business days, empty until the owner types them; since 2026-12-29 (FIN-02) they also give the due date of a purchase's or a sale's bill without a contract ([Default term](../../../backend/crates/finance/docs/stock-and-pricing.md)) |
| Business days | Monday to Friday, except the national holidays (fixed, plus Carnival, Good Friday, and Corpus Christi), decided 2026-10-26; it replaces the provisional "holidays count as business days" ([Terms](../../../backend/crates/finance/docs/receiving-capacity.md#terms)) |
| What it ignores | the silos' free space, and whether the fixed sacas are physically in the silo |
| Live | computed when the panel opens, never stored |
| Company kinds | the screen only for the cerealista |
| Permission | a new `receiving_capacity:read`, so the person at the scale can see it without the rest of finance |
| More later | the panel is a set of blocks; new figures are added without changing these |

## Slices

| Slice | Delivers |
|---|---|
| 1 | the sócios in the finance settings; the capacity in R$, sacas, and kg, with its parts (each account, a receber, a pagar a produtores, the third parties' sacas per product at its lousa) and the alarm |
| 2 | the payment terms in the settings, the folga, and the risk warning |
| 2b | national holidays left out of the business days (AC-11a); ready, depends on slice 2 |
| 2c | the sócios' names only for who may read partners or the panel (AC-13a); ready, depends on slice 1 |

## User stories

- As an owner, I want to see how many sacas I can still receive from third parties with the money I have and will receive, so that I don't take in grain I can't pay for.
- As the person receiving at the scale, I want a clear "SEM CAIXA — NÃO RECEBA" when the money doesn't cover the third parties' grain, so that I stop receiving without opening the finance screens.
- As an owner, I want to see each part of the figure (the accounts, what buyers owe, what I owe producers, the third parties' sacas and the lousa), so that I trust it and match it with my sheet.
- As an owner, I want to say once that Magno's and Clovito's grain is the house's, so that it never counts as owed to third parties.
- As an owner, I want to be warned when the company pays producers before the buyers pay it, so that I see the risk of the terms (slice 2).

## Acceptance criteria

Example used below (the same harvest as [harvest-position](harvest-position.md)):
- Accounts: Banco do Brasil R$ 350.000,00 and Sicredi R$ 150.000,00.
- Receivables of grain sales: one of R$ 100.000,00, of which R$ 40.000,00 is already settled; the others settled.
- Sale contract V1: `Fixed`, 3.500 sc of Soja 2025/26 at R$ 121,00, 1.500 sc delivered.
- Balances of Soja: João 800 sc and Pedro 1.200 sc (third parties); Magno 18.430 sc and Clovito 13.275 sc (sócios); the company 1.000 sc.
- The lousa of Soja in effect: R$ 120,00. No open payable to producers.

- **AC-1** Given the example, when the owner opens the panel, then it shows "Caixa: R$ 500.000,00" (each account listed), "A receber: R$ 302.000,00" (R$ 60.000,00 of receivables plus V1's 2.000 sc at R$ 121,00), "A pagar a produtores: R$ 0,00", "Grão de terceiros: 2.000,00 sc de Soja × R$ 120,00 = R$ 240.000,00", and "Você ainda pode receber: R$ 562.000,00 · 4.683,33 sc · 281.000 kg" ([The capacity](../../../backend/crates/finance/docs/receiving-capacity.md#the-capacity)).
- **AC-2** Given the example, then Magno's, Clovito's, and the company's balances don't count; when the owner takes Clovito off the sócios, his 13.275 sc count as third parties' (R$ 1.593.000,00 more) and the panel shows "SEM CAIXA — NÃO RECEBA".
- **AC-3** Given the receivable of R$ 100.000,00, when R$ 20.000,00 more of it is settled into Sicredi, then the caixa grows and the a receber falls by R$ 20.000,00, and the capacity doesn't change; when V1 delivers 500 sc more (a sale of R$ 60.500,00, its receivable open), V1's remainder falls by R$ 60.500,00 and the receivables grow by the same, and the capacity doesn't change.
- **AC-4** The a receber counts the open amount of the receivables of grain sales and fixations, overdue ones included; a fixed sale contract's quantity not delivered × its price; a sale contract a fixar's fixations not delivered yet × their prices. It doesn't count the quantity a fixar not fixed yet, the remainder of a contract closed or removed, drying and cleaning fees, or manual receivables.
- **AC-5** Given caixa of R$ 100.000,00, nothing a receber or a pagar, and the third parties' 2.000 sc of Soja at R$ 120,00, then "Você ainda pode receber: −R$ 140.000,00 · −1.166,67 sc · −70.000 kg" and "SEM CAIXA — NÃO RECEBA"; at exactly R$ 0,00 the alarm doesn't show.
- **AC-6** Given the example, when João sells 400 sc at R$ 125,00 (R$ 50.000,00, no tax withheld, payable open), then the third parties' grain falls to 1.600 sc (R$ 192.000,00), "A pagar a produtores: R$ 50.000,00", and the capacity is R$ 560.000,00; when that payable is paid from Sicredi, the capacity stays R$ 560.000,00. Given a purchase of 100 sc registered without a price, its sacas count in a pagar a produtores at the lousa (R$ 12.000,00).
- **AC-7** Given the third parties' 2.000 sc of Soja (lousa R$ 120,00) and 3.000 sc of Milho (lousa R$ 60,00), caixa of R$ 500.000,00, and R$ 40.000,00 a receber, then the capacity is R$ 120.000,00, shown as "Soja: 1.000,00 sc · 60.000 kg" and "Milho: 2.000,00 sc · 120.000 kg".
- **AC-8** Given third parties' Milho and no lousa of Milho in effect, then the panel shows "Não há lousa de Milho em vigor. Cadastre a lousa para calcular."; `missing_board_prices` lists Milho; Milho's `third_party` entry keeps its `quantity`, with `board_price_id`, `price_per_sack`, and `value` `null`, and has no `per_product` entry; `capacity`, `per_product`, and `no_cash` are `null` (and `pending_purchases_value` and `producer_payables` too, when Milho has a purchase without a price); the accounts, `cash`, `receivable_titles`, `contracts_to_deliver`, `receivable`, `producer_payable_titles`, `shareholders`, Soja's entries, and `terms` are still answered. A product with neither third-party grain nor an unpriced purchase needs no lousa ([The capacity](../../../backend/crates/finance/docs/receiving-capacity.md#the-capacity)).
- **AC-9** Given third parties' Soja in Soja 2024/25, in Soja 2025/26, and sem safra, then all of it counts, at the one lousa of Soja.
- **AC-10** Each product's third-party grams are summed, then valued once at its lousa (half up to the cent); the sacas are shown with 2 decimals and the kg whole.
- **AC-11** (slice 2) Given the buyer's term of 2 business days and the producer's of 3, when the panel is opened on Friday 16/10/2026, then it shows "O comprador paga em 20/10/2026 (2 dias úteis)", "Você paga o produtor em 21/10/2026 (3 dias úteis)", and "Folga: 1 dia útil"; with the buyer's 3 and the producer's 2, "Folga: −1 dia útil" and "RISCO — você paga antes de receber"; with both equal, a folga of 0 and no warning ([Terms](../../../backend/crates/finance/docs/receiving-capacity.md#terms)).
- **AC-11a** (slice 2b, national holidays) Given the buyer's term of 2 business days, when the panel is opened on Friday 30/10/2026, then it shows "O comprador paga em 04/11/2026 (2 dias úteis)" (Monday 02/11, Finados, isn't a business day); with a term of 1 business day on Friday 05/02/2027, "10/02/2027" (Carnival on 08 and 09/02); the folga still counts business days only, so it doesn't change with holidays ([Terms](../../../backend/crates/finance/docs/receiving-capacity.md#terms)).
- **AC-12** (slice 2) Given the terms not set, then the block shows "Informe os prazos de pagamento nas configurações do financeiro.", with the link for the owner; a term below 0 or above 365 answers 422 `invalid`.
- **AC-13** Given the owner, when he sets Magno and Clovito as sócios (`PATCH /finance/settings` with `shareholder_ids`), then they are saved, and the settings answer `shareholders` with each one's `partner_id` and `partner_name`; the panel also answers them as `shareholders`, and, while the list is empty, the screen warns that every partner's grain counts as third parties'; a partner that doesn't exist in the company answers 404 `not_found`; more than 50 sócios answers 422 `invalid` on `shareholder_ids` ("Informe no máximo 50 sócios."); a member who isn't the owner can't change it (403); the audit record names the sócios before and after as subjects ([Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings), [finance Audit](../../../backend/crates/finance/docs/integration.md#audit)).
- **AC-13a** (slice 2c) Given Magno and Clovito as sócios, when the owner, or a member or an integration key with `partner:read` or `receiving_capacity:read`, reads the settings (`GET /finance/settings`), then each sócio comes with `partner_id` and `partner_name`; when a member with neither (e.g. only `title:read`) reads them, each sócio comes with its `partner_id` and `partner_name: null`, and no name appears anywhere in the answer; the screen shows no sócio's name (`ux-ui-designer` decides what it shows instead) ([Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings)).
- **AC-14** Given a member without `receiving_capacity:read`, then 403; the owner always sees it.
- **AC-15** Given a farm (`Farm`), then the menu doesn't show the panel.
- **AC-16** Opening the panel writes nothing. The release only adds: the sócios (empty for every company) and the two terms (unset), with no change to existing records ([production data](../../../backend/docs/production-data.md)). The data export's `configuracoes.csv` gains the two terms, and `socios.csv` lists the sócios; the company purge removes them ([finance Public queries](../../../backend/crates/finance/docs/integration.md#public-queries)).
- **AC-17** The third parties' sacas are their balances in the stock: deliveries posted since "Stock by the final weight" ([stock-final-weight](stock-final-weight.md)) count at their final weight, as in the sheet; those posted before count at their net weight until reverted and reposted.
- **AC-18** (built with #84 service contracts; the user's decision #84 Q-3, 2026-11-25; [Grão de terceiros](../../../backend/crates/finance/docs/receiving-capacity.md#the-capacity)) Given the example, when João becomes the client of an open service contract of Soja, then his 800 sc don't count: "Grão de terceiros: 1.200,00 sc de Soja × R$ 120,00 = R$ 144.000,00" and the capacity is R$ 658.000,00; his balances of other products still count. The panel lists him as the sócios are listed (#84 Q-3.1): under "Grão de clientes de serviço (não conta)" (text decided by the user 2026-11-27, Phase 0 review, P-060), "João — Soja: 800,00 sc" (`service_clients`), not valued at the lousa. When that contract is closed or removed, his 800 sc count again from the next read and he leaves the list.

## Out of scope

- The silos' free space, and whether the fixed sacas are physically there.
- Holidays.
- Other money in and out: freights, input purchases, the taxes withheld (owed to the government), commissions, drying fees, manual titles. Candidates for the next blocks.
- Blocking tickets at the scale when the capacity is negative: the panel warns; nothing is blocked.
- A history of the panel, or a WhatsApp alert when it turns negative.
- Using the terms to change the due dates of real payables and receivables.

## Release note

The sócios start empty for every company. Until the owner registers them (Magno and Clovito), their grain counts as third parties' and the panel will most likely show "SEM CAIXA — NÃO RECEBA". The owner registers the sócios in the finance settings before giving anyone `receiving_capacity:read`, and the payment terms before relying on the folga.

## Notes for the team

- One integration task first, shared with #21 slice 2: `StockDirectory.grain_balances` in `finance`, `inventory::find_grain_balances`, and the adapter in `app`.
- Frontend shared changes: a rule per screen in the navigation (`src/lib/navigation.ts`), so the panel shows only for `GrainMerchant` (the menu hides modules by kind today, not screens); the new permission `receiving_capacity:read` in `src/lib/permissions.ts`; `schema.ts` regenerated.
