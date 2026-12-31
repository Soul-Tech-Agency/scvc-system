# The farm is told when its grain leaves the cerealista (backlog #161, number proposed)

**Status:** built in code, not verified (2026-12-31): slices 1 and 2, the server, and slice 3, the page and the bell; `security-qa` over the three before they go live · no open question of its own · **Track:** Full (company isolation) · **Modules:** `inventory` (owner), `app` (one adapter), frontend (`inventory`, bell) · **Company kinds:** seen in a farm linked to a cerealista · **Input:** user, 2026-12-29 (FAZ-P1, FAZ-41) · **Widens:** what crosses between linked companies, today a balance and the inbound tickets the harvest record reads ([ADR 0002](../../adr/0002-company-links.md), Decision 3 and AC-14) · **Rules:** [company links](../../../backend/crates/party/docs/company-links.md), [Balance at a linked cerealista](../../../backend/crates/inventory/docs/stock-balances.md), [movements](../../../backend/crates/inventory/docs/movements.md)

All names and figures here are invented.

## Problem

Fazenda Exemplo keeps its soy at Cerealista Exemplo. A truck leaves from there straight to the farm's buyer, and nobody in the farm is told: the farm only sees a smaller balance (`stock_balance/at_grain_merchants.rs`). So nobody records the delivery in the farm.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| Grain of the farm that leaves the cerealista | tell the farm, and ask it to confirm | FAZ-P1 ("Avisar a fazenda e pedir a confirmação") |
| What counts as delivered in the farm | only what is recorded in the farm | FAZ-41 |

**Reading taken:** this spec is only the first half, the notice. The confirmation, and what it posts in the farm, waits for question 48 of his list.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- "Left" is every exit out of the farm's own balance there, by a ticket or typed by hand. Grain the cerealista bought from the farm, a correction, a loss and an adjustment are not exits.
- Told is who has `movement:read` (or is the owner) **in both companies**, as the balance already asks for `stock_balance:read` in both.
- The bell counts what was registered there in the last 7 days, and the card ends by itself, as the stock's changes do. Nothing is stored, and old loads don't fill the bell on the first day.

## What the farm may see

| Crosses | Never crosses |
|---|---|
| the cerealista's name (the link already shows it) | the buyer, the contract, the price, the fee, any bill |
| the day, the product's name, the weight that left the farm's balance | plate, driver, carrier, who weighed or typed it, the reason written there |
| the ticket's code, only for who also has `ticket:read` there | other producers, the cerealista's own grain, loads that came in |
| "Desfeita", when the exit was undone there | its harvests, any id, and how many other loads there are |

## User stories

- **US-1** As who looks after the farm, I want to be told when our grain leaves the cerealista, so that I record the delivery and check the weight.
- **US-2** As the cerealista's owner, I want the farm to see only its own grain going out, so that no other customer's business is shown.

## Acceptance criteria

Maria has access to both companies; Pedro only to the farm.

- **AC-1** Given ticket 4521 of 10/01/2027 takes 500,00 sc of soy out of the farm's balance, then Maria, working in the farm, has one card in the bell, in a new category "Fazenda": "Saídas de grão na cerealista", "1 carga da fazenda nos últimos 7 dias.", count 1. It rings and shows the toast as the others, and leads to the page "Saídas na cerealista".
- **AC-2** The page opens on the last 30 days, with a period filter, one block per cerealista, newest first: "10/01/2027 · Soja · 30.000 kg (500,00 sc) · Ticket 4521", the total of the period, and at the top "Só para conferência: nada foi lançado na fazenda.".
- **AC-3** Given a ticket that came out of two harvests there (300 and 200 sc), then it is one line of 500,00 sc.
- **AC-4** Given an exit of 100,00 sc typed by hand, then its line says "Retirada sem ticket".
- **AC-5** Given the exit is undone there, then it leaves the count and the total, and its line stays, marked "Desfeita". Corrected to 490,00 sc: the old line "Desfeita" and a new one.
- **AC-6** Given a load of 02/01 typed on 20/01, then it is in the bell until 27/01 and on the page at 02/01.
- **AC-7** Given Pedro, then he has no card, and the page says "Para ver as saídas em Cerealista Exemplo, peça acesso ao dono.", without a figure and without saying whether there are any.
- **AC-8** Given the farm's record was removed there, then "O cadastro da fazenda na cerealista foi removido.". Given its document is no longer the farm's, then "O cadastro da fazenda nesta cerealista está com outro documento." (default, told to the owner on 2026-12-31). Given the link was undone, then that cerealista isn't listed. In none of them is an exit read.
- **AC-9** Given an integration key of either company, or the assistant, then 403 `forbidden` and nothing is read.
- **AC-10** Never listed nor counted: another producer's or another farm's load, the purchase of the farm's grain, a loss, an adjustment, a correction, a pesagem avulsa, and a ticket still waiting there.
- **AC-11** Given a farm without a link, then no card; the page says "Nenhuma cerealista vinculada." and, to the owner, how to link one.
- **AC-12** Nothing changes in either company: stock, contracts, "Entregue", bills, closed months. A closed month hides nothing. The read writes no audit, as the balance's.

## Data that exists and older versions

Nothing is stored, migrated or rewritten. An older version only lacks the page, so no release has to come first.

## Notes for the Architect

- One read, `GET /movements/at-grain-merchants?from=&to=`, with the farm as the active company, on the pattern of `at_grain_merchants.rs`: the partner comes from the link, never from the request, and each check comes before what it protects, in the same order (membership there, partner removed, document). Per cerealista: status, count of the last 7 days (registered, not undone) and of any day, the 100 newest lines of the period, `more`, and the total of the whole period by product. The page uses the lines and the totals; the bell, the counts.
- Lines: `Exit` movements of a grain product with a line of `owner_id` = the link's partner, grouped by ticket. The ticket's code comes by a small port, in `app`, over `weighing::find_tickets`.
- Found on the way (low): the harvest record's list of tickets of the cerealista (`farming_grain_merchant_tickets.rs`) didn't compare the farm's document, as the balance does. Aligned in slice 2.
- `assistant-operations.txt`: `closed`. Docs in the same change: ADR 0002 (amendment), `company-links.md`, `movements.md`, `app-shell.md` (the category and the card). The page: [farm-exits](../../../frontend/docs/design/screens/inventory/farm-exits.md), `/estoque/saidas-na-cerealista`.

## Slices (each at most a day)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The read, without the ticket's code | `inventory` | nothing |
| 2 | The ticket's code, the assistant's line, the API files | `app` (integration task) | 1 |
| 3 | The page, the card and the category | frontend | 2 |

`security-qa` looks at the three together before they go live.

**Out of scope:** the farm's confirmation and what it posts (question 48); a notice of grain the cerealista buys from the farm; WhatsApp and e-mail.
