# A load goes by itself to the customer's only sale contract (backlog #159, number proposed)

**Status:** slices 1 (the list, `awaiting_contract` of `GET /sales`) and 2 (its screens) built in code, not verified (2026-12-31), in the same version; slice 3 (the rule) built in code, not verified (2026-12-31), off until the user chooses the day (`LOAD_TO_CONTRACT_ACTIVE`); Q1 open, only slice 4 waits for it · **Track:** Full (money) · **Modules:** `finance` (owner), frontend (`finance`, bell) · **Company kinds:** both, as sales · **Input:** user, 2026-12-29 (BAL-54, CON-P1, CON-23) · **Replaces:** "No automatic path puts a load on a contract" ([Allocations of a sale](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md)) and "never by a contract" ([Barter, One hook](../../../backend/crates/finance/docs/contracts.md)) · **Rules:** those two files and [Closed month](../../../backend/crates/finance/docs/period-close.md)

## Problem

Every load of the company's own grain makes a sale with the buyer and without a contract (`movement/apply.rs:272`). Until someone opens it and picks the contract, it has no price, no bill, and isn't in "Entregue", even when the buyer has one contract only. (All names and figures here are invented.)

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| The customer's contract | the load goes to it by itself | BAL-54 ("eles precisam ir de forma automática") |
| Dividing a load | by hand, with a notice | BAL-54 ("precisa manter sendo manual e ter um aviso sobre isso") |
| Above the contract | only with a person's confirmation, so never by itself | CON-P1 |

**Reading taken:** by itself only when there is one contract to choose. With two or more, a person chooses and is told. The system choosing among several is Q1.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- A contract **counts** when "Dividir entre contratos" would fill it today (`sale_candidates` and `fill_in_order`): a sale contract, open, by quantity, of the load's product and harvest, with the load's buyer as main or additional buyer, not complete (tolerance included) and with something left.
- The load goes by itself when **exactly one** counts, the buyer has no open contract by value for that product and harvest, the load's day is inside the delivery period, and the whole load fits in what is left. It is never divided and never passes the contract.
- In any other case the sale is born as today. If the buyer has an open contract of that product and harvest, the load waits for a person, in the bell.
- It is decided once, when the sale is born. Nothing goes back to a sale that exists: a contract registered, changed, or reopened later moves no load.

## Which loads go and which wait

Comprador Exemplo; 500 sc of Soja 2026/27 leave on 10/01/2027, unless the case says otherwise.

| Case | Result |
|---|---|
| 901/2026 at R$ 120,00, 2.000 sc left, delivery 02/01 to 31/01 | goes: bill of R$ 60.000,00, due by the contract |
| 901 and also 902/2026, 3.000 sc left, whatever its dates | waits |
| 901 already complete, and 902 with delivery in January | goes to 902 |
| Only 901, with 400 sc left | waits; by hand, it asks to confirm the 100 sc above |
| Only 901, and the load is of 05/02 (late) or 28/12 (early) | waits; an old load follows its own day, not the day it was typed |
| A contract by value, alone or with others | waits: the split leaves it out, and it has no quantity to compare |
| 901 is "a fixar" | goes: takes the free fixações, oldest first; the rest waits for its price, as by hand |
| Ticket undone | the sale leaves the contract, as today |
| Ticket corrected and posted again (a new sale) | the rule runs again, unless the earlier sale was to another buyer, or a person had divided it, taken it out of the contract, typed its price, or canceled it: then it waits |
| Load taken from two harvests | two sales; each follows its own harvest |
| Day of the load in a closed month | waits |
| No buyer or no harvest, sale to a producer, or a buyer without an open contract | as today, no notice |

## User stories

- **US-1** As who looks after the sales, I want the load of a customer with one contract to go there by itself, so that it has price and bill on the same day.
- **US-2** As who looks after the sales, I want to be told which loads wait for me, so that none stays without a price.

## Acceptance criteria

- **AC-1** Given 901 and the load of the first line, when the exit enters the stock, then the sale is born on 901 with what "Dividir entre contratos" would write: bill, troca, and the commission of the contract's broker. "Entregue" goes up 500 sc. Audit `finance.sale.allocations.set`, author System, `after.automatic: true`.
- **AC-2** Given each case that waits, then the sale is as today: no contract, no price, no bill, no commission.
- **AC-3** Given 901 with 600 sc left and two loads of 500 sc at the same time, then one goes and the other waits.
- **AC-4** Given a rule of the split refuses the contract (a closed month, for example), then the sale is born without it. The exit is never refused or held because of this rule.
- **AC-5** Given loads waiting, then the bell has one card in "Contratos", "Cargas para escolher o contrato", "O cliente tem contrato aberto. Escolha para qual a carga vai.", with the count, sound and toast as the other cards. It opens Vendas on those loads. There is no "Estou ciente": a load leaves the count when it gets a contract or a price, or is undone.
- **AC-6** The card and the filter are for the owner, or for who has `sale:read`, `sale:update` and `contract:read`. Only contracts of the sale's own company count; one the same customer has in another company is never read.
- **AC-7** Given the day the rule is turned on, then no sale, bill, commission or contract changes. The card also counts the loads that were already waiting.
- **AC-8** Given a load that went by itself, then a person with `sale:update` takes it out in "Dividir entre contratos", with today's rules: refused with a payment (`title_has_settlements`) or in a closed month (`period_closed`), and with a nota as the split answers then. It never goes back by itself.
- **AC-9** The split page says "A divisão entre contratos é feita por você. Confira as quantidades."
- **AC-10** The rule is the same whether the ticket came from the scale, a person or an integration key; none of them, nor the assistant, can ask for it or turn it off. The assistant still divides with its preview and the person's confirmation.

## Data that exists and older versions

Nothing new is stored: the row is the one the split writes today, and an older version reads it, so no release has to come first. The rule is behind a constant (`LOAD_TO_CONTRACT_ACTIVE`, off), only for the owner to choose the day.

## Notes for the Architect

- One place: after `Sale::new` in `ApplyMovementUseCase::exit`, the engine of `sale/reallocation.rs`, in the same `Changes`. AC-3 comes from the contract's version (the event is delivered again and decides anew).
- "A person had decided" is already stored on the ticket's earlier sale: `sale_allocations.ended_by`, two parts, or a typed price.
- The card: a derived filter on `GET /sales`, `awaiting_contract=true` (the name the screens send), read with `per_page=1` for `meta.total`; it counts before the page is cut and joins the other filters. Docs in the same change: the two replaced sentences, `app-shell.md`, `sale-allocations.md`.

## Slices (each at most a day; none has a migration)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The list of loads that wait (AC-6, AC-7) | `finance` | nothing |
| 2 | The card, the filter in Vendas, the sentence of the split page (AC-5, AC-9) | frontend | 1 |
| 3 | The rule, behind the constant (AC-1 to AC-4, AC-8, AC-10) | `finance` | nothing |
| 4 | Only if Q1 is (b) or (c) | `finance` | 3 and Q1 |

**Out of scope:** moving loads that already left; purchases and service contracts; a mark on the sale saying it went by itself (the audit says it).

## Open question

- **Q1. With more than one contract, may the system choose by itself?** The customer has 901 (January, R$ 120,00) and 902 (February, R$ 130,00); 500 sc leave on 10/01: R$ 60.000,00 on one, R$ 65.000,00 on the other. (a) no, a person chooses; (b) yes, when only one is inside its delivery period that day (here, 901), and with two inside it a person chooses; (c) yes, always the one whose delivery started first. **Recommended: (b).** Until the answer it is (a).
