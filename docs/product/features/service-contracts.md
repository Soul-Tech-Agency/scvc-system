# Service contracts (cleaning and drying)

**Status:** decided 2026-11-24 (S1–S19 answered, [decisions](../../delivery/decisions.md) "2026-11-24 — #56 service contracts: answers S1–S19"), except S5 (not answered, asked again) and the S9 follow-up (below); S6 runs only after the user registers the Porto Cereais contract and says "pode aplicar" · **Backlog:** #56 · **Modules:** `finance` (the contract, its lines, ticket links, statements, receivables, categories, permissions, export, the withdrawal fee waiver), `weighing` (ticket queries; the moisture discount alias, S11), `app` (port adapter, permission catalog, the per-router company-kind gate, S15), frontend (contracts screens), `fiscal` (no change in v1; NFS-e is #54) · **Company kinds:** `GrainMerchant` (S15)

Source: the user's request of 2026-11-23 (`.maestri/inbox/2026-11-23-service-contracts-request.md` in the main checkout), written with names from another system; repository conventions and the module docs take precedence (see Conflicts).

Rules (written 2026-11-24): [finance, Service contracts](../../../backend/crates/finance/CLAUDE.md#service-contracts), ServiceContract, ServiceLine, ServiceTicketLink, ServiceStatement, their usecases, Pending 9–10; [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) step 4 and Titles; [weighing, DiscountAlias](../../../backend/crates/weighing/CLAUDE.md#discountalias) (`is_moisture`) and Public queries.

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

**Contract**

- **AC-1** Given a `GrainMerchant` company, a user with `service_contract:create` (S14) registers a service contract with: client (a partner of the company), a `Grain` product, a harvest of the product's crop, a service period (`delivery_from` ≤ `delivery_until`), optional estimated quantity (grams, > 0 when given), payment modality `Term` (days or a date) or `OnDelivery` (S16), billing basis (`net_before_discounts` default, or `final_after_discounts`, S3), `waives_withdrawal_fee` (default off, S7), notes, and at least one service line. A `Farm` company gets 404 on these routes, and granting a `service_*` permission there is `permission_not_for_company_kind` (S15).
- **AC-2** A service line has `service_type` (`cleaning` or `drying`, an enum that only grows) and a pricing model: `per_sack` (cents per 60 kg sack), `per_ton` (cents per tonne), or, only for `drying`, `per_sack_per_moisture_point` (cents per sack per point above `base_moisture`, a percentage with up to 3 decimals). Both `per_sack` and `per_ton` are supported (S1). No moisture table (S2). At most one line per `service_type`. Otherwise 422 `invalid` with the field.
- **AC-3** No price, default price, or base moisture exists in code, seeds, or migrations: every price and the base moisture are typed by the user, required, > 0 (base moisture between 0 and 100); the form starts empty (S1). Tests use example values.
- **AC-4** Trading fields (`pricing`, `price_per_sack`, `premium`, `fixation_deadline`, `purchase_fixation_rule`, `quantity`, `OnFixation`) sent on a service contract are 422 `invalid` with the field, never ignored.
- **AC-5** While the contract has no `Confirmed` statement, every field can be updated; after, only notes, `delivery_until`, estimated quantity, and `waives_withdrawal_fee` (422 `service_contract_billed`). `close` sets it closed (no new links or statements); `remove` only with no linked ticket and no statement (422 `service_contract_in_use`).
- **AC-6** Service contracts never appear in, and never change: purchase or sale contract `list`/`get`, `covered`/`uncovered`, `ContractLink` register (a service contract id on either side is 404), margin, fixations, purchase or sale allocation. Each of these reads has a test with a service contract present.
- **AC-7** Contract number, signed flag, and signed-copy attachment are in v1 (S9); their rules wait for the S9 follow-up question (finance Pending 10). Nothing about them is built until it is answered.

**Linking tickets**

- **AC-8** Only inbound tickets that are not `third_party`, are `Posted`, whose `Producer` participant is linked to the client, and whose product alias is linked to the contract's product, can be linked (422 `ticket_not_linkable` otherwise). A ticket is linked to at most one service contract (S19; 422 `ticket_already_linked`).
- **AC-9** "Sugerir tickets" lists the client's linkable, unlinked inbound tickets of the product with `second_weighing_at` in the service period (Brasília dates); nothing is linked until the user confirms. A link is removed only while its ticket is on no `Confirmed` statement (422 `ticket_billed`).
- **AC-10** Linking or billing a ticket changes neither the ticket, the stock, nor any balance: the client keeps what the ticket posted (today the net weight; #33 may change that for every ticket).

**Statement (medição)**

- **AC-11** The user bills whenever he wants, choosing tickets or a date range of linked unbilled tickets (S4). Preview: per ticket and line, the basis weight, sacks, tonnes, measured moisture and points, the value; and the total. Values: `per_sack` = `grams × price / 60 000`; `per_ton` = `grams × price / 1 000 000`; `per_sack_per_moisture_point` = `grams × price × points / 60 000`; `i128`, half up to the cent, per ticket and line, then summed. Points are proportional (18,5% over 14% = 4,5, S12) and never below 0.
- **AC-12** The moisture is the `measured_value` of the ticket's discount whose alias is marked "Umidade" (S11; one per scale, set by a user with `discount_alias:update`, 422 `moisture_alias_exists` for a second). A ticket without it, on a moisture line, is flagged in the preview and confirm refuses it (422 `ticket_without_moisture`).
- **AC-13** Confirm carries the tickets, `issued_on`, an income category chosen by the user (S13; "Receita de limpeza" and "Receita de secagem" are seeded as suggestions, ordinary categories), and the preview's total; a different recomputed total is 409 `statement_changed`. In one transaction: the statement is frozen and one receivable from the client is created (origin `ServiceStatement`, `Prestação de serviço de {produto} em {dd/mm/aaaa}`, due per the contract's terms from `issued_on`); total 0 creates no title. Preview equals confirmed amounts.
- **AC-14** A confirmed statement is never edited. Reverse only while its receivable has no settlement (422 `title_has_settlements`); it becomes `Reversed` (kept), its title is removed, and its tickets can be billed again.
- **AC-15** Billed quantity, billed amount, received, open, and progress are computed in `get`/`list`, never stored.
- **AC-16** Drying per moisture point: a ticket at 18% with base 14% and R$ 1,00 per sack per point bills `4 × R$ 1,00 × sacks` of its basis weight.
- **AC-17** A billed ticket later reverted, corrected, or removed never changes its statement; the contract shows it flagged ("Ticket alterado depois da medição") for the user to reverse and bill again (S10). An unbilled one in that state can't be billed.

**Withdrawal fee (S7)**

- **AC-18** With `waives_withdrawal_fee` off (default), withdrawals behave exactly as today.
- **AC-19** With it on, a withdrawal created from then on whose producer is the client, of the contract's product, dated in the contract's period, gets fee 0, `Priced`, no title, and names the contract (`waived_by_service_contract_id`); without the Settings fee set, it doesn't wait as `Pending`. Turning the option on or off never changes existing withdrawals.

**Reads, export, audit**

- **AC-20** Receivables count in `GET /titles/summary` like any receivable; no new dashboard metric; #32 unchanged (S17).
- **AC-21** `export_company` adds `contratos_de_servico.csv`, `linhas_dos_contratos_de_servico.csv`, `tickets_dos_contratos_de_servico.csv`, `medicoes.csv`, `itens_das_medicoes.csv`.
- **AC-22** Every write is audited (`finance.service_contract.*`, `finance.service_statement.*`, `finance.service_ticket_link.*`, `weighing.discount_alias.update`), with the client in `subject_ids` and `/notes` in `personal_fields`.
- **AC-23** New permissions only: `service_contract:create/read/update/delete`, `service_statement:create/read/delete` (reverse = delete), `discount_alias:update`; `contract:*` gives no access (S14).
- **AC-24** v1 records the revenue only: no NFS-e, no tax (S18; the accountant question goes with #54).
- **AC-25** Backend tests first (domain and usecases with fakes, then API); frontend texts in pt-BR; rule texts from `ux-ui-designer`, approved by the user.

**Screens** (through `ux-ui-designer`)

- **AC-26** Contracts list: a tab "Prestação de serviço" with client, product, harvest, period, lines, billed volume, billed, received, open; no coverage or margin. Form: the lines editor, the billing basis, and the "Isenta taxa de retirada" switch; no trading fields. Detail: linked tickets (with "Sugerir tickets"), statements, receivables, flagged tickets. "Gerar medição" flow with preview and confirm. Discount aliases screen: mark one as "Umidade" per scale.

**Porto Cereais, November 2026 (S6, production data)**

- **AC-27** Prepared, not run: the list of Porto Cereais' inbound soybean tickets of November 2026 linkable to its contract, and of its November withdrawals that charged the withdrawal fee (with their status and whether their receivable has a settlement). It runs only after the user has registered the Porto contract with its price and says "pode aplicar": the tickets are linked with ticket link register, and the unpaid withdrawal fees are cancelled with `withdrawal cancel` (or set to 0 with `withdrawal update`), all through usecases, audited. Paid ones are listed for the user to decide; nothing is recalculated by a migration.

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
| C15 | Request's AC "tickets → one contract; at most one per service type" | A ticket can then be on two contracts (cleaning on A, drying on B) | Decided S19: one service contract per ticket (AC-8) |

## Decisions (2026-11-24)

| # | Decision |
|---|---|
| S1 | No price in code, seed, or migration; the price is a field of the service line, typed by the user. Per sack and per tonne both required. Tests use example values |
| S2 | Per moisture point above a base, and flat per sack or per tonne; no moisture table |
| S3 | Billing basis per contract, default net weight before discounts |
| S4 | Free cadence: the user bills the tickets or period he chooses |
| S5 | **Not answered; asked again.** Nothing assumed: v1 bills in money; finance Pending 9 |
| S6 | The list of Porto Cereais tickets and withdrawals is prepared; it runs only after the user registers the Porto contract with its price and says "pode aplicar" (AC-27) |
| S7 | No automatic zero fee: a per-contract option "Isenta taxa de retirada", off by default; the user turns it on for Porto Cereais |
| S8 | Service contracts are the per-client mechanism; #34 stays open for the default fee |
| S9 | Contract number, signed flag, and signed copy in v1, "with the same sequence and fields as purchase and sale contracts"; those don't exist (C5): follow-up question below, finance Pending 10 |
| S10 | A billed ticket changed later is flagged; the user reverses the statement |
| S11 | A user marks one discount alias per scale as "Umidade" |
| S12 | Proportional moisture points |
| S13 | One title per statement, in an income category the user picks; "Receita de limpeza" and "Receita de secagem" seeded as suggestions |
| S14 | New `service_contract:*` and `service_statement:*` permissions |
| S15 | Service routes only for `GrainMerchant` (per-router gate in `app`) |
| S16 | `Term` (days or a date) or `OnDelivery`; no `OnFixation` |
| S17 | No dashboard change; #32 unchanged |
| S18 | v1 records revenue only; taxes and NFS-e with the accountant (#54) |
| S19 | One service contract per ticket |

## Follow-up question S9.1 (with the user)

Purchase and sale contracts have no number, no signed flag, and no attachment in this repository. Options:

| | Option | Notes |
|---|---|---|
| (a) | Number, signed flag, and signed copy on **every** contract (purchase, sale, service), one number sequence per company | existing contracts: (a1) stay without a number, or (a2) get numbers by creation order, which changes production data and runs only after "pode aplicar" |
| (b) | Only on service contracts now; purchase and sale later, as a backlog item | two sequences later, or renumbering |

Where the signed copy lives: (i) in `fiscal`'s attachment storage, extended to contracts; (ii) a storage of `finance`'s own. **Recommended:** (a) with (a1) (new numbers from now on, old contracts without a number, no production change), and (i), reusing the storage that already exists.

## Out of scope (v1)

- Payment in grain (fee withheld in sacks): a future second settlement mode of a statement; it will be an `inventory` transfer with a purpose of its own (inventory Pending 1 pattern). Waits for S5 (finance Pending 9).
- Storage fee as a service type (#24); `service_type` only grows.
- NFS-e and service taxes (#54, fiscal Pending 8).
- Per-contract profitability with drying costs.

## Production data

No migration or recalculation changes existing rows. New tables and nullable or defaulted columns only (`finance.withdrawals.waived_by_service_contract_id`, `weighing.discount_aliases.is_moisture`); `finance.titles.origin` only gains a value. Existing withdrawals keep their fees until AC-27 runs after "pode aplicar". S9.1 (a2) would also need "pode aplicar".
