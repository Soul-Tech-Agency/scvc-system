# Service contracts (cleaning and drying)

**Status:** specified, awaiting decision (S1–S19 below are with the user; S6 touches production data and nothing runs until the user says "pode aplicar") · **Backlog:** #56 · **Modules:** `finance` (the contract, its lines, ticket links, statements, receivables, categories, permissions, export), `weighing` (a public query for the tickets finance links; the moisture kind of a discount alias, S11), `app` (port adapter, permission catalog, the company-kind gate, S15), frontend (contracts screens), `fiscal` (no change in v1; NFS-e is #54) · **Company kinds:** `GrainMerchant` (S15)

Source: the user's request of 2026-11-23 (`.maestri/inbox/2026-11-23-service-contracts-request.md` in the main checkout), written with names from another system; repository conventions and the module docs take precedence (see Conflicts).

Rules this spec is checked against: [backend](../../../backend/CLAUDE.md) (Company kinds, Authorization, Changing what is already in production, Table design); [finance](../../../backend/crates/finance/CLAUDE.md) (The stock and the money, Contract, ContractLink, Withdrawal, Settings, Category, Title, permissions, Pending 2); [finance, stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) (Applying a movement, step 4; Titles); [weighing](../../../backend/crates/weighing/CLAUDE.md) (Ticket, Discount, DiscountAlias, Stock, Correcting a ticket, Pending 1); [inventory](../../../backend/crates/inventory/CLAUDE.md) (Stock and owners, Pending 1–3); [party](../../../backend/crates/party/CLAUDE.md) (permission catalog); [fiscal](../../../backend/crates/fiscal/CLAUDE.md) (Pending 8); [negative grain balance](negative-grain-balance.md) (N8); [home dashboard](home-dashboard.md); [decisoes-para-o-luan](../decisoes-para-o-luan.md) B1.1, B1.2.

## Problem

A cerealista also cleans and dries grain it does not own. Real case now: Porto Cereais LTDA delivers soybean (inbound tickets on its own balance, not the company's), the grain is cleaned and shipped to Granosul and Induspar, and the cerealista charges a cleaning fee. There is no purchase or sale, so a purchase or sale contract would distort coverage, margin, and every trading figure. Today the only fee the system knows is the withdrawal's flat `drying_cleaning_fee_per_sack`, charged when grain leaves a partner's balance, the same for every partner.

## Who

| Who | Needs |
|---|---|
| Owner, office clerk | register a service contract per client with its prices; link the client's tickets; bill a period; follow what is billed, received, and open |
| Client (Porto Cereais) | a statement listing each ticket, its weight, and the amount, matching the receivable |

## User stories

- **US-1** As an office clerk, I want to register a service contract with a client, for a product, harvest, and period, with one or more service lines (cleaning, drying) and their prices, so that the fee follows what was negotiated with that client.
- **US-2** As an office clerk, I want the system to suggest the client's unlinked inbound tickets of the product in the service period, and to confirm which ones belong to the contract, so that nothing is linked by mistake.
- **US-3** As an office clerk, I want to preview and confirm a statement (medição) for a set of linked tickets, so that a receivable is created for exactly the amount the client sees.
- **US-4** As an office clerk, I want to reverse a statement that was wrong, while it isn't paid, and bill again, so that corrections never edit an amount.
- **US-5** As an owner, I want service contracts kept out of coverage, links, and margin, so that trading figures stay right.
- **US-6** As an owner, I want to see per service contract the billed volume, billed amount, received, and open, so that I know what each client owes.

## Acceptance criteria

Each AC is subject to the decisions S1–S19; where an AC depends on one, it names it.

**Contract**

- **AC-1** Given a `GrainMerchant` company, a user with `service_contract:create` (S14) registers a service contract with: client (`partner_id`, a partner of the company), a `Grain` product, a harvest of the product's crop, a service period (`delivery_from` ≤ `delivery_until`), optional estimated quantity (grams, > 0 when given), payment modality and term (S16), billing basis (`net_before_discounts` default, or `final_after_discounts`, S3), notes, and at least one service line. A `Farm` company gets 404 on these routes (S15).
- **AC-2** A service line has `service_type` (`cleaning` or `drying`, an enum that only grows; `storage` is future, #24) and a pricing model: `per_sack` (cents per 60 kg sack), `per_ton` (cents per tonne), or, only for `drying`, `per_sack_per_moisture_point` (cents per sack per point above `base_moisture`, a percentage with up to 3 decimals, required, no hardcoded default; the form proposes 14). A fourth model `moisture_table` only if S2 says so. At most one line per `service_type` in a contract. Prices > 0. Otherwise 422 `invalid` with the field.
- **AC-3** Trading fields (pricing fixed/to-fix, `price_per_sack`, `premium`, `fixation_deadline`, `purchase_fixation_rule`, `OnFixation`) sent on a service contract are 422 `invalid` with the field, never ignored.
- **AC-4** A service contract can be updated (lines, prices, billing basis, period, estimated quantity, terms, notes) only while it has no confirmed statement that isn't reversed; after that only the notes, the period end, and the estimated quantity (422 `service_contract_billed` otherwise; text from `ux-ui-designer`). Closed with `close` (no new links or statements after); removed only with no linked ticket and no statement.
- **AC-5** Service contracts never appear in, and never change: purchase or sale contract `list`/`get` and their `kind` filter, `covered`/`uncovered`, `ContractLink` register (a service contract on either side is 404), margin, fixations, purchase or sale allocation. Each of these reads has a test with a service contract present.

**Linking tickets**

- **AC-6** Only inbound tickets that are not `third_party`, are `Posted` in the stock, whose `Producer` participant is linked to the contract's client, and whose product alias is linked to the contract's product, can be linked; anything else is 422 `ticket_not_linkable`. Linking a ticket already linked to another open or closed service contract that has a line of the same `service_type` is 422 `ticket_already_linked` (as asked; with S19 (b), linked to any other service contract).
- **AC-7** "Sugerir tickets" lists the client's linkable, unlinked inbound tickets of the product with `second_weighing_at` in the service period (Brasília dates); nothing is linked until the user confirms. A ticket can be unlinked while it is not on a confirmed statement.
- **AC-8** Linking a ticket doesn't change the ticket, the stock, or any balance: the client's balance stays exactly as the ticket posted it (today the net weight; B1.1 / #33 may change that for every ticket, independently).

**Statement (medição)**

- **AC-9** Preview: for the chosen linked, unbilled tickets (default: those of a date range), each ticket's basis weight (net, or final after discounts, per the contract), sacks (`grams / 60 000`), tonnes, and for a moisture line the measured moisture and points above base; each line's amount and the total. Amounts: `per_sack` = `grams × price / 60 000`; `per_ton` = `grams × price / 1 000 000`; `per_sack_per_moisture_point` = `grams × price × points / 60 000`; computed in `i128` per ticket and line, rounded half up to the cent, summed. Points below base are 0. Fractional points per S12.
- **AC-10** A ticket on a moisture line without a measured moisture (no discount of the moisture kind, S11, or `measured_value` empty) is flagged in the preview and can't be confirmed in that statement (422 `ticket_without_moisture`) until the ticket is corrected (a weighing correction) or left out.
- **AC-11** Confirm returns exactly the preview's amounts (the confirm request carries the tickets and the preview's total; a different total, because a price or a ticket changed in between, is 409 `statement_changed` and the user previews again). On confirm, in one transaction: the statement is frozen (tickets, weights, moisture, prices, amounts per line), and one receivable title from the client is created with origin `ServiceStatement(id)`, the category chosen per S13, due per the contract's terms counted from the statement date, with an `ActionPerformed` and the client in `subject_ids`. A statement of R$ 0,00 creates no title.
- **AC-12** A confirmed statement is never edited. Reverse: allowed only while its receivable has no settlement (`title_has_settlements` otherwise, "O título já tem baixas. Estorne-as antes."); the statement becomes `Reversed` (kept, never deleted), its title is removed, and its tickets are free to bill again.
- **AC-13** The billed quantity, billed amount, received, open, and the contract's progress against the estimated quantity are computed in `get`/`list`, never stored.
- **AC-14** Drying per moisture point: a ticket at 18% with base 14% and R$ 1,00 per sack per point bills `4 × R$ 1,00 × sacks` of its basis weight.
- **AC-15** A linked ticket that is reverted in the stock, corrected, or removed after being billed doesn't change the statement; the contract's detail flags it ("Ticket alterado depois da medição") for the user to reverse the statement (S10). An unbilled linked ticket that is reverted or removed leaves the suggestions and can't be billed.

**Withdrawal fee (S7)**

- **AC-16** Per S7: the client's outbound tickets of the contract's product in the service period never charge the withdrawal fee twice (recommended: the withdrawal is created with `fee_per_sack` 0, `Priced`, no title, and its detail names the service contract).

**Reads, export, audit**

- **AC-17** `GET /titles/summary` (dashboard #27) counts service receivables like any receivable; no new dashboard metric in v1 (S17).
- **AC-18** `export_company` adds `contratos_de_servico.csv`, `linhas_dos_contratos_de_servico.csv`, `tickets_dos_contratos_de_servico.csv`, `medicoes.csv`, `itens_das_medicoes.csv`; the category report shows the service revenue category.
- **AC-19** Every write is audited (`finance.service_contract.*`, `finance.service_statement.*`), with the client in `subject_ids` and `/notes` in `personal_fields` when it holds text.
- **AC-20** Backend tests first (domain and usecases with fakes, then API); frontend texts in pt-BR.

**Screens** (after the decisions, through `ux-ui-designer`)

- **AC-21** Contracts list: a tab "Prestação de serviço" with client, product, harvest, period, lines, billed volume, billed, received, open; no coverage or margin columns. Form: kind "Prestação de serviço" shows the lines editor and hides trading fields. Detail: linked tickets (with "Sugerir tickets"), statements, receivables. "Gerar medição" flow with preview and confirm.

## Conflicts with the repository and module rules

| # | The request says | The repository has | Proposed resolution |
|---|---|---|---|
| C1 | Withdrawal is not mentioned | Every exit from a partner's balance creates a `Withdrawal` charging `drying_cleaning_fee_per_sack` on the whole quantity (finance, The stock and the money; stock-and-pricing step 4; #32 N8). Porto Cereais' outbound tickets to Granosul/Induspar already generate that receivable: **the client would pay twice** | S7 |
| C2 | Overlaps #34 | B1.2 (#34, finance Pending 2) proposes charging the drying/cleaning fee on receipt, tiered by moisture, per ticket: the same need as a service contract, for every depositor | S8 |
| C3 | Rule 3: "discounts already reduce the client's stock, as today" | False today: the stock gets the net weight; discounts are only recorded on the ticket (weighing, Stock; B1.1 / #33 pending). "Weight loss remains as before" therefore means the client keeps the net weight | AC-8 keeps today's behavior; #33 decides it for everyone. The user must know Porto Cereais' balance does not shrink by the quebra today |
| C4 | Moisture "comes from the ticket's moisture discount record" | Discount kinds are free per scale; an alias has nothing to link to (weighing, DiscountAlias; Linking, item 6). The system can't tell which discount is moisture | S11 |
| C5 | Contract number from `finance_contract_next_number`; signed flag; attachment of the signed copy | No contract number, signed flag, or contract attachment exists in this repository (attachments are `fiscal`'s, for notes) | S9 |
| C6 | Excluded from `finance_contracts_totals`, `finance_harvest_position`, free-stock formula, receiving capacity | None of these exist: the position per harvest is #21 (idea); there is no totals read, free-stock formula, or receiving capacity | AC-5 covers the reads that exist; #21 inherits "service contracts never count" when specified |
| C7 | Reject `barter`, `brokerage`, `additional_buyer_ids`, `quality_items` | These fields don't exist on contracts | AC-3 lists the fields that exist |
| C8 | A third `kind` on the existing contract | `finance.contracts` has `quantity > 0` required, `CHECK`s tying pricing, price, premium and modality, and every contract read counts coverage and margin; a third kind touches every one of them | Recommended for the Architect: a separate aggregate in `finance` (`ServiceContract` with its lines, own tables), shown in the same screen under its own tab. No existing table, `CHECK`, or row changes; nothing to narrow |
| C9 | grain_merchant only | `finance` serves `Farm` and `GrainMerchant`; `app` gates by module, and usecases never check the kind (backend, Company kinds) | S15 |
| C10 | `own_stock: false` on inbound tickets | `own_stock` is a flag of a `Producer` participant alias (the company itself), not of a ticket. A ticket of the client is one whose `Producer` alias is linked to the client partner | AC-6 |
| C11 | Ticket data in finance | finance reads tickets only through `TicketDirectory` (direction, net weight, carrier, second weighing). It needs more: owner partner, product, final weight, `third_party`, stock status, the moisture reading, and a search by partner/product/period | A wider `weighing` public query and port (only adds) |
| C12 | Receivable revenue categories "Receita de limpeza" / "Receita de secagem" | A system income category `Taxa de secagem e limpeza` (`DryingCleaningFee`) already exists for withdrawals | S13 |
| C13 | Pipeline: Software Architect → Database Architect | The repository's order is product-owner → ux-ui-designer → backend-dev/qa → frontend-dev/qa → security-qa; previous features had an ADR first (#55) | An ADR for C8, C9, C11 before backend-dev |
| C14 | Taxes on service revenue | NFS-e and service taxes wait for the accountant (fiscal Pending 8, #54); v1 only records revenue | S18; no change in `fiscal` |
| C15 | Request's AC "tickets → one contract; at most one per service type" | A ticket can then be on two contracts (cleaning on A, drying on B) | Kept as asked (AC-6); S19 confirms |

## Open questions for the user

The request's section 5 (S1–S6) plus the ones found here. Each has a recommendation; nothing is built until answered.

| # | Question | Options | Recommendation |
|---|---|---|---|
| S1 | How is Porto Cereais charged today, and how much? | (a) R$ per sack; (b) R$ per tonne; (c) other | the user's value; v1 supports (a) and (b) |
| S2 | Drying: per moisture point, a moisture table (faixas), or flat? | (a) per point above a base moisture; (b) a table of moisture bands; (c) flat per sack | the real practice; (a) and (c) are in v1, (b) adds a fourth model and a bands editor |
| S3 | Billing basis for the current clients | (a) net weight before discounts; (b) final weight after discounts | (a) as the default, kept as a per-contract setting |
| S4 | Billing cadence | (a) free: the clerk picks the tickets or a date range whenever he bills; (b) fixed per contract (per ticket, weekly, monthly, at the end) | (a): one flow covers every cadence; a reminder per cadence can come later |
| S5 | Is payment in grain (fee withheld in sacks) needed now for any client? | (a) no, v1 in money only; (b) yes, it moves into v1 | (a) unless a current client pays in grain; (b) adds an `inventory` transfer with a purpose of its own and a price per sack |
| S6 | Link Porto Cereais' November 2026 tickets to a new service contract retroactively? Their November outbound tickets may already have withdrawals charging the withdrawal fee (see S7) | (a) yes: register the contract, link the tickets, and cancel those withdrawal fees with the existing `withdrawal cancel` (only unpaid ones), all through usecases, audited; (b) only from now on | (a), **only after the user says "pode aplicar"**, showing first the list of tickets and withdrawals affected |
| S7 | Double charge with the withdrawal fee (C1) | (a) while the client has a service contract for the product covering the date, his withdrawals are created with fee 0 automatically (no title), naming the contract; (b) the clerk cancels each withdrawal by hand; (c) charge both | (a): automatic, audited, and forward only |
| S8 | Relationship with #34 (fee on receipt by moisture band, for every depositor) | (a) service contracts are the per-client mechanism; #34 stays open for the default fee; (b) decide #34 now as "a depositor is charged only through a service contract"; (c) drop service contracts and do #34 | (a): ships Porto Cereais now without deciding the general rule |
| S9 | Contract number, "signed" flag, and signed-copy attachment (C5) | (a) leave out of v1; (b) add to service contracts only; (c) add to every contract (a separate backlog item) | (a) for v1, and a backlog item for (c) if wanted |
| S10 | A billed ticket later reverted, corrected, or removed | (a) flag it on the contract; the user reverses the statement and bills again; (b) block the weighing change (couples `weighing` to `finance`) | (a) |
| S11 | How the system knows which discount is moisture (C4) | (a) the user marks a discount alias as "Umidade" once per scale (a new field on `DiscountAlias`, only added); (b) match by the alias name; (c) the clerk types the moisture per ticket | (a) |
| S12 | Fractional moisture points (18,5% over 14%) | (a) proportional (4,5 points); (b) round up; (c) round down | (a) |
| S13 | Revenue category of the receivable | (a) two new system categories, "Receita de limpeza" and "Receita de secagem", and one title per line; (b) one title per statement in the existing "Taxa de secagem e limpeza"; (c) one title per statement in an income category the user picks, with (a)'s two seeded as suggestions | (c) |
| S14 | Permissions | (a) new `service_contract:create/read/update/delete` and `service_statement:create/read/delete` (reverse = delete); (b) reuse `contract:*` | (a): a member allowed trading contracts doesn't get billing by surprise |
| S15 | Farm companies (C9) | (a) the service routes only for `GrainMerchant` (an `app` change: company kinds per router, not only per module); (b) visible to farms too (no tickets there, so unused); (c) a new module | (a) |
| S16 | Payment terms | (a) `Term` with days or a date, and `OnDelivery` = due on the statement date; no `OnFixation`; (b) only days after the statement | (a) |
| S17 | Dashboard #27 and negative balance #32 | (a) nothing new: receivables already count in "a receber", and a client shipping more than he delivered goes negative like any depositor; (b) a new metric "serviços a faturar" | (a) in v1 |
| S18 | Taxes on service revenue (ISS, PIS/COFINS) and NFS-e | (a) v1 records revenue only; the question goes to the accountant with #54; (b) wait for the accountant before building | (a) |
| S19 | A ticket on two contracts (cleaning on one, drying on another) (C15) | (a) allowed, as asked; (b) one service contract per ticket | (b), simpler and one client per ticket; (a) only if it really happens |

## Out of scope (v1)

- Payment in grain (fee withheld in sacks): a future second settlement mode of a statement; it will be an `inventory` transfer with a purpose of its own (inventory Pending 1 pattern). Moves into v1 only if S5 says a current client pays that way.
- Storage fee as a service type (#24); `service_type` only grows.
- NFS-e and service taxes (#54, fiscal Pending 8).
- Per-contract profitability with drying costs.

## Production data

No migration or recalculation changes existing rows. New tables only. Existing withdrawals keep their fees unless the user decides S6 (a) and says "pode aplicar"; then the clerk's actions go through `withdrawal cancel` and the new usecases, audited.
