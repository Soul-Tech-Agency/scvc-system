# Service contracts (cleaning and drying)

**Status:** specified; decided 2026-11-23/24 (S1–S19, S5, S9.1; [decisions](../../delivery/decisions.md)), ported 2026-11-24 from the archived lineage (`archive-main-2026-11-20`, old backlog #56) and adapted to this lineage; aligned with ADR 0034 (proposed, Delta 1) 2026-11-24; seven questions open (#84 Q-1 to Q-7 below; finance Pending 2 to 6). S6 runs only after the user registers the Porto Cereais contract and says "pode aplicar" · **Backlog:** #84 · **Modules:** `finance` (the contract, its lines, ticket links, statements, receivables, categories, number and signed copy, permissions, export, the withdrawal fee waiver), `weighing` (two new ticket queries, `find_service_tickets` and `search_service_tickets`; `find_tickets` unchanged; the moisture mark already exists), `app` (port adapters, mounting the service router through the existing per-router company-kind gate, assistant classification), frontend (contracts screens), `fiscal` (no change in v1) · **Company kinds:** `GrainMerchant` (S15)

Source: the user's request of 2026-11-23 (written with names from another system; kept in the archived lineage's inbox), and the user's answers. Repository conventions and the module docs take precedence (see Conflicts).

Rules: [finance, service contracts](../../../backend/crates/finance/docs/service-contracts.md) (entities, usecases, number and signed copy, audit, export, tables); [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) (Applying a movement, step 4; Titles); [withdrawal](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md) (`waived_by_service_contract_id`); [categories](../../../backend/crates/finance/docs/categories-and-report.md); [finance, Pending 2 to 6](../../../backend/crates/finance/CLAUDE.md); [weighing, DiscountAlias](../../../backend/crates/weighing/docs/linking.md) and [public queries](../../../backend/crates/weighing/docs/integration.md).

Checked against: [finance](../../../backend/crates/finance/CLAUDE.md) and its topics [contracts](../../../backend/crates/finance/docs/contracts.md) (Contract number), [contract attachments](../../../backend/crates/finance/docs/contract-attachments.md), [partner contracts](../../../backend/crates/finance/docs/partner-contracts.md) (a separate aggregate's precedent, ADR 0019), [company kinds](../../../backend/crates/finance/docs/company-kinds.md), [integration](../../../backend/crates/finance/docs/integration.md); [weighing](../../../backend/crates/weighing/CLAUDE.md) (tickets, final weight #45, moisture mark #38); [drying](../../../backend/crates/drying/CLAUDE.md); [authorization](../../../backend/docs/authorization.md) (Company kinds, #59); [production data](../../../backend/docs/production-data.md); ADR 0013 (negative balances), ADR 0016 (attachments), ADR 0019 (partner contracts).

## Problem

A cerealista also cleans and dries grain it does not own. Real case now: Porto Cereais LTDA delivers soybean (inbound tickets on its own balance, not the company's), the grain is cleaned and shipped to Granosul and Induspar, and the cerealista charges a cleaning fee. There is no purchase or sale, so a purchase or sale contract would distort coverage, margin, the contracts totals, the harvest position, and every trading figure. Today the only fee the system knows is the withdrawal's flat `drying_cleaning_fee_per_sack`, charged when grain leaves a partner's balance, the same for every partner.

## Who

| Who | Needs |
|---|---|
| Owner, office clerk | register a service contract per client with its prices; link the client's tickets; bill a period; follow what is billed, received, and open; keep the signed copy |
| Client (Porto Cereais) | a statement listing each ticket, its weight, and the amount, matching the receivable |

## User stories

- **US-1** As an office clerk, I want to register a service contract with a client, for a product, harvest, and period, with one or more service lines (cleaning, drying) and their prices, so that the fee follows what was negotiated with that client.
- **US-2** As an office clerk, I want the system to suggest the client's unlinked inbound tickets of the product in the service period, and to confirm which ones belong to the contract, so that nothing is linked by mistake.
- **US-3** As an office clerk, I want to preview and confirm a statement (medição) for a set of linked tickets, so that a receivable is created for exactly the amount the client sees.
- **US-4** As an office clerk, I want to reverse a statement that was wrong, while it isn't paid, and bill again, so that corrections never edit an amount.
- **US-5** As an owner, I want service contracts kept out of coverage, links, margin, the contracts totals, and the harvest position, so that trading figures stay right.
- **US-6** As an owner, I want to see per service contract the billed volume, billed amount, received, and open, so that I know what each client owes.
- **US-7** As an office clerk, I want the service contract numbered and its signed copy attached like a purchase or sale contract, so that the paper and the system match.

## Acceptance criteria

**Contract** ([finance, service contracts](../../../backend/crates/finance/docs/service-contracts.md), ServiceContract, ServiceLine)

- **AC-1** Given a `GrainMerchant` company, a user with `service_contract:create` (S14) registers a service contract with: client (a partner of the company), a `Grain` product, a harvest of the product's crop, a service period (`delivery_from` ≤ `delivery_until`), optional estimated quantity (grams, > 0 when given), payment modality `Term` (days or a date) or `OnDelivery` (S16), billing basis (`net_before_discounts` default, or `final_after_discounts`, S3), `waives_withdrawal_fee` (default off, S7), notes, and at least one service line. Given a `Farm` company, every service route answers 404 (S15).
- **AC-2** A service line has `service_type` (`cleaning` or `drying`, an enum that only grows) and a pricing model: `per_sack` (cents per 60 kg saca), `per_ton` (cents per tonne), or, only for `drying`, `per_sack_per_moisture_point` (cents per saca per point above `base_moisture`, a percentage with up to 3 decimals). Both `per_sack` and `per_ton` are supported (S1). No moisture table (S2). At most one line per `service_type`. Otherwise 422 `invalid` with the field.
- **AC-3** No price, default price, or base moisture exists in code, seeds, or migrations: every price and the base moisture are typed by the user, required, > 0 (base moisture between 0 and 100); the form starts empty (S1). Tests use example values.
- **AC-4** Trading fields (`pricing`, `price_per_sack`, `premium`, `quantity`, `brokerage`, `quality_items`, `additional_buyer_ids`, `barter`, `on_fixation`) sent on a service contract, an explicit `null` included, are 422 `invalid` with the field, never ignored; any other unknown field, read-only ones included (`id`, `company_id`, `closed_at`, `deleted_at`, `status`, `figures`, `created_at`, `version` on register), is 400 `bad_request`.
- **AC-5** An update carries the contract's `version`; a stale one is 409 `conflict`. While the contract has no `Confirmed` statement, every field can be updated, and `lines`, when sent, replaces the whole set; after, only the number, notes, `delivery_until`, estimated quantity, and `waives_withdrawal_fee` (422 `service_contract_billed`). The client or the product can't change while the contract has any linked ticket (422 `service_contract_in_use`). `close` sets it closed (a new link or statement on it is 422 `service_contract_closed`; its statements can still be reversed; billing again on it waits for Q-5); `remove` only with no linked ticket and no statement (422 `service_contract_in_use`).
- **AC-6** Service contracts never appear in, and never change: purchase or sale contract `list`/`get`, `covered`/`uncovered`, `ContractLink` register (a service contract id on either side is 404), margin, fixations, purchase or sale allocation, `GET /finance/reports/contracts-totals` (#70), the harvest position and its closing (#21, #32), the receiving capacity (#31), partner contracts (#75), and the export's `contratos.csv`. Each of these reads has a test with a service contract present.
- **AC-7** (S9, S9.1) The service contract has a number, the `signed` mark, and signed copies with the rules of purchase and sale contracts ([contracts, Contract number](../../../backend/crates/finance/docs/contracts.md); [contract attachments](../../../backend/crates/finance/docs/contract-attachments.md)): typed or changed by hand, unique among the company's service contracts not removed (409 `service_contract_number_in_use`, as `contract_number_in_use`); up to 10 PDF or photo copies (stored in `finance.service_contract_attachments`, `original_name` kept); "Assinado" / "Sem via assinada"; the list's `signed` filter. Send and remove with `service_contract:update`, view with `service_contract:read`. No new field beyond those, and no existing contract is renumbered. Which sequence the number counts in waits for Q-1 (finance Pending 2): until answered, register requires a number typed by the user, and neither the `NNN/AAAA` suggestion nor `GET /service-contracts/next-number` is built.

**Linking tickets** (ServiceTicketLink)

- **AC-8** Only inbound tickets that are not `third_party`, are `Posted`, whose `Producer` participant is linked to the client, and whose product alias is linked to the contract's product, can be linked (422 `ticket_not_linkable` otherwise, with `ticket_id`). Another company's, a removed, and a nonexistent ticket answer the same 422 body, with no weight or moisture. A ticket is linked to at most one service contract (S19; 422 `ticket_already_linked`). One call links 1 to 500 tickets, all or none (the first refused ticket answers).
- **AC-9** "Sugerir tickets" lists the client's linkable, unlinked inbound tickets of the product with `second_weighing_at` in the service period (Brasília dates), a page at a time (cursor: `after`, `limit` up to 100, `next_cursor`); nothing is linked until the user confirms. The contract's linked tickets are listed in pages of at most 100. A link is removed only while its ticket is on no `Confirmed` statement (422 `ticket_billed`).
- **AC-10** Linking or billing a ticket changes neither the ticket, the stock, nor any balance: the client keeps what the ticket posted, its final weight after the scale's discounts (#45).

**Statement (medição)** (ServiceStatement)

- **AC-11** The user bills whenever he wants, choosing tickets (1 to 500) or a date range of linked unbilled tickets (S4; at most 500, by weighing time, with `truncated` when there are more). Preview: the contract's `version`, per-ticket flags (`ticket_not_linkable`, `ticket_not_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous`), the billable tickets, and per ticket and line, the basis weight, sacas, tonnes, measured moisture and points, the value; and the total. Values: `per_sack` = `grams × price / 60 000`; `per_ton` = `grams × price / 1 000 000`; `per_sack_per_moisture_point` = `grams × price × points / 60 000`; `i128`, half up to the cent, per ticket and line, then summed. Points are proportional (18,5% over 14% = 4,5, S12) and never below 0. The basis weight is the net weight (`net_before_discounts`) or the final weight (`final_after_discounts`); a ticket whose basis weight is missing or ≤ 0 is `ticket_not_linkable`.
- **AC-12** The moisture is the `measured_value` of the ticket's discount whose alias is marked moisture in `weighing` (S11; the mark exists, set with `discount_alias:update`). A ticket without it, on a moisture line, is flagged in the preview and confirm refuses it (422 `ticket_without_moisture`). A ticket with more than one marked discount carrying a value waits for Q-2 (finance Pending 3), and a moisture above 100 waits for Q-7 (finance Pending 6); until then each is flagged in the preview and confirm refuses it, provisionally with its own code, 422 `ticket_moisture_ambiguous`, so the user knows to fix the marks or the ticket at the scale (its text approved by the user with the UX texts).
- **AC-13** Confirm carries the preview's contract `version`, `ticket_ids` only (1 to 500, the preview's billable list; a period exists only in the preview), `issued_on` (not in the future), an income category of the company chosen by the user (S13; "Receita de limpeza" and "Receita de secagem", ordinary categories, created as suggestions by the register of the company's first service contract ever, removed ones included, each only if missing; [categories](../../../backend/crates/finance/docs/categories-and-report.md)), and the preview's total. A different recomputed total, or a stale contract version (the contract, its links, or its statements changed since the preview, e.g. its prices), is 409 `statement_changed`; a ticket refused now is 422 with its code and `ticket_id`; on a closed contract, 422 `service_contract_closed`. Nothing is written in any of these. In one transaction: the statement is frozen and one receivable from the client is created (origin `ServiceStatement`, `Prestação de serviço de {produto} em {dd/mm/aaaa}`, due per the contract's terms from `issued_on`); total 0 creates no title. Preview equals confirmed amounts.
- **AC-14** A confirmed statement is never edited. Reverse only a `Confirmed` statement (a reversed one is 422 `statement_reversed`) whose receivable has no settlement (422 `title_has_settlements`; a settlement registered meanwhile is 409 `conflict`); allowed on a closed contract; it becomes `Reversed` (kept), its title is removed, and its tickets can be billed again. A ticket is on at most one `Confirmed` statement, held by the database (the link's `statement_id`, set on confirm, cleared on reverse).
- **AC-15** Billed quantity, billed amount, received, open, and progress are computed in `get`/`list`, never stored. Billed quantity counts each ticket's basis weight once, even when the ticket is billed on two lines.
- **AC-16** Drying per moisture point: a ticket at 18% with base 14% and R$ 1,00 per saca per point bills `4 × R$ 1,00 × sacas` of its basis weight.
- **AC-17** A billed ticket later reverted, corrected, or removed never changes its statement; the contract and its linked tickets list show it flagged ("Ticket alterado depois da medição") for the user to reverse and bill again (S10); the contract's detail checks at most its first 1 000 billed tickets and says when it stopped early. The flag is for billed tickets only; an unbilled one in that state can't be billed (`ticket_not_linkable`).
- **AC-18** (S5) v1 settles a statement in money only (a receivable). The statement keeps its value apart from how it is paid, so payment in grain can be added later as a second settlement mode without changing a statement; nothing about it is built now.

**Withdrawal fee (S7)** ([stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md), step 4)

- **AC-19** With `waives_withdrawal_fee` off (default), withdrawals behave exactly as today.
- **AC-20** With it on, a withdrawal created from then on whose producer is the client, of the contract's product, dated in the contract's period, gets fee 0, `Priced`, no title, and names the contract (`waived_by_service_contract_id`; the oldest, by `created_at, id`, when several match), recorded in the withdrawal's audit record; without the Settings fee set, it doesn't wait as `Pending`. Only an open contract waives (whether the waiver gets its own end date: Q-6). Turning the option on or off, closing the contract, or changing its dates never changes existing withdrawals.

**Reads, export, audit**

- **AC-21** The receivables count in the titles' lists, and the category report like any receivable; no new dashboard metric (S17).
- **AC-22** `export_company` adds `contratos_de_servico.csv`, `linhas_dos_contratos_de_servico.csv`, `tickets_dos_contratos_de_servico.csv`, `medicoes.csv`, `itens_das_medicoes.csv`, `anexos_dos_contratos_de_servico.csv`, and the signed copies under `financeiro/contratos-assinados/servico/`; `retiradas.csv` gains `waived_by_service_contract_id` as its last column. A company purge deletes the six service tables after the withdrawals and before the categories.
- **AC-23** Every write is audited (`finance.service_contract.*`, `finance.service_ticket_link.*` with entity `service_contract` and the ticket ids, `finance.service_statement.*`, `finance.service_contract_attachment.*`, and `finance.category.register_defaults` only for suggested categories actually created), with the client in `subject_ids` and `/notes` (and an attachment's `/original_name`) in `personal_fields`; the withdrawal's register record carries `waived_by_service_contract_id`.
- **AC-24** New permissions only: `service_contract:create/read/update/delete`, `service_statement:create/read/delete` (reverse = delete); `contract:*` gives no access, and `service_*` gives none to purchase or sale contracts (S14). `service_contract:read` and `service_statement:*` show the weights, moisture, and weighing time of tickets of the same company that can be or are linked, without `ticket:read` (accepted, ADR 0034 security I4).
- **AC-25** v1 records the revenue only: no NFS-e, no tax (S18).
- **AC-26** Backend tests first (domain and usecases with fakes, then API); frontend texts in pt-BR; rule texts from `ux-ui-designer`, approved by the user.

**Screens** (through `ux-ui-designer`)

- **AC-27** Contracts list: a tab "Prestação de serviço" with number, client, product, harvest, period, lines, billed volume, billed, received, open, "Assinado"; no coverage or margin. Form: the number (typed; suggested only once Q-1 is answered), the lines editor, the billing basis, and the "Isenta taxa de retirada" switch; no trading fields. Detail: linked tickets (with "Sugerir tickets"), statements, receivables, flagged tickets, signed copies. "Gerar medição" flow with preview and confirm. Discount codes screen: the existing "Umidade" mark. Not shown to a farm.

**Porto Cereais, November 2026 (S6, production data)**

- **AC-28** Prepared, not run: one read-only query (in the delivery task, never in a migration, the code, or the repository; run in a read-only transaction, the company id as a literal, returning ids, dates, weights, amounts, and statuses only, no names or documents; its output goes to the user only, never to the repository, `docs/delivery/`, or agent reports; ADR 0034 D11, security I3) listing Porto Cereais' linkable inbound soybean tickets of November 2026, and its November withdrawals that charged the withdrawal fee (with their status, their title, and whether it has a settlement). Even that read-only query runs on production only on the user's go. After the user has registered the Porto contract with its price and says "pode aplicar", the actions go through the API: the tickets are linked with `POST /service-contracts/{id}/tickets`, and the unpaid withdrawal fees are cancelled with withdrawal `cancel` (or set to 0 with withdrawal `update`), all through usecases, audited. Paid ones are listed for the user to decide; no migration or script writes data, and no price appears in code, seed, migration, or test fixture.

## Conflicts with this lineage (resolved by adaptation)

| # | The archived spec or request says | This lineage has | Adaptation |
|---|---|---|---|
| C1 | Withdrawal not mentioned | Every exit from a partner's balance creates a `Withdrawal` charging the Settings fee: Porto Cereais would pay twice | S7 (AC-19, AC-20) |
| C2 | Overlaps old #34 (fee on receipt, tiered by moisture, for every depositor; S8 kept it open) | No such proposal or backlog row here (#34 here is Employees) | S8 needs nothing kept open here; a fee on receipt for every depositor would be a new idea |
| C3 | "Discounts already reduce the client's stock, as today" (false in the archived lineage) | True here: the stock takes the final weight (#45) | AC-10 states it; no question |
| C4 | Moisture from "the ticket's moisture discount"; S11 one marked code per scale, with `moisture_alias_exists` | `weighing` already has the `moisture` mark on `DiscountAlias` (#38), several codes per scale allowed, set with `discount_alias:update` | AC-12 reuses the existing mark; no new column; the "one per scale" rule is Q-2 |
| C5 | Contract number, signed flag, signed copy (archived: didn't exist) | They exist (#43 number per kind and year, `finance_contract_next_number`; #68 attachments, `signed`) | AC-7 reuses their rules (S9.1); the sequence is Q-1 |
| C6 | Excluded from contracts totals, harvest position, free stock, receiving capacity (archived: didn't exist) | #70, #21, #32, #31 exist | AC-6 lists them; the client's balance stays a third party's balance in them (Q-3) |
| C7 | Reject `barter`, `brokerage`, `additional_buyer_ids`, `quality_items` (archived: didn't exist) | They exist on contracts | AC-4 lists them |
| C8 | A third `kind` on the existing contract | `finance.contracts` carries pricing `CHECK`s, coverage, totals, barter, buyers | A separate aggregate in `finance` (own tables, like partner contracts, ADR 0019), shown under its own tab; no existing table, `CHECK`, or row changes |
| C9 | grain_merchant only | `finance` serves both kinds; for its other grain-merchant features only the screens restrict (#59 enforces later); no permission catalog per kind | S15 kept: a router of its own with `GrainMerchant` (404 to a farm). Refusing to grant `service_*` in a farm waits for #59 (the archived `permission_not_for_company_kind` doesn't exist here) |
| C10 | `own_stock: false` on inbound tickets | `own_stock` is a `Producer` alias flag | A client's ticket is one whose `Producer` alias is linked to the client (AC-8) |
| C11 | Ticket data in finance | `TicketDirectory` gives direction, net weight, carrier, second weighing | Two new `weighing` queries, `find_service_tickets` and `search_service_tickets` (only adds; `find_tickets` unchanged; ADR 0034 D3; weighing integration) |
| C12 | Revenue categories "Receita de limpeza" / "Receita de secagem" | System income category `Taxa de secagem e limpeza` (`DryingCleaningFee`) for withdrawals | S13: ordinary suggestions, user picks per statement |
| C13 | Pipeline: Software Architect → Database Architect | ADRs come first for new aggregates here (ADR 0019 precedent) | An ADR for C8, C9, C11, AC-7's storage, and the assistant classification before `backend-dev` |
| C14 | Taxes on service revenue | No NFS-e item in `fiscal` docs or the backlog here (archived #54 is dryer alerts here) | S18; v1 records revenue only; NFS-e has no backlog row yet |
| C15 | "Tickets → one contract; at most one per service type" | A ticket could be on two contracts | S19: one service contract per ticket (AC-8) |
| C16 | — | The drying cost report (#38) compares the cost per saca with the Settings fee only | Service revenue is not in that comparison (out of scope, as per-contract profitability) |

## Decisions (2026-11-23/24)

| # | Decision |
|---|---|
| S1 | No price in code, seed, or migration; the price is a field of the service line, typed by the user. Per saca and per tonne both supported. Tests use example values |
| S2 | Per moisture point above a base, and flat per saca or per tonne; no moisture table |
| S3 | Billing basis per contract, default net weight before discounts |
| S4 | Free cadence: the user bills the tickets or period he chooses |
| S5 | No client pays in grain; v1 in money only; the statement design must allow adding payment in grain later (AC-18) |
| S6 | The list of Porto Cereais tickets and withdrawals is prepared; it runs only after the user registers the Porto contract with its price and says "pode aplicar" (AC-28) |
| S7 | No automatic zero fee: a per-contract option "Isenta taxa de retirada", off by default; the user turns it on for Porto Cereais |
| S8 | Service contracts are the per-client mechanism (the archived #34 has no counterpart here) |
| S9 | Contract number, signed flag, and signed copy in v1, with the same sequence and fields as purchase and sale contracts |
| S9.1 | Production already has them (`016/2026`, `finance_contract_next_number`, `signed`, `finance_contract_attachment_remove`): the service contract uses those same fields and sequence; no new fields, no renumbering (sequence: Q-1) |
| S10 | A billed ticket changed later is flagged; the user reverses the statement |
| S11 | A user marks one discount code per scale as "Umidade" (existing mark; Q-2) |
| S12 | Proportional moisture points |
| S13 | One title per statement, in an income category the user picks; "Receita de limpeza" and "Receita de secagem" seeded as suggestions |
| S14 | New `service_contract:*` and `service_statement:*` permissions |
| S15 | Service routes only for `GrainMerchant` (per-router gate in `app`) |
| S16 | `Term` (days or a date) or `OnDelivery`; no `OnFixation` |
| S17 | No dashboard change |
| S18 | v1 records revenue only; taxes and NFS-e with the accountant |
| S19 | One service contract per ticket |

## Open questions

Numbered #84 Q-n (ADR 0034 uses the same numbers), so they don't clash with #85's.

- **Q-1 (finance Pending 2) The number's sequence.** Here purchase and sale contracts count apart (per kind and year), and partner contracts have their own. Options: (a) a sequence of its own per company and year, label "Contrato de prestação de serviço" (like partner contracts; numbers may repeat across books, as purchase and sale do today); (b) share the sale contracts' sequence (no repeated number between sale and service, but the sale book gets gaps); (c) share the purchase contracts'. **Recommended: (a)**.
- **Q-2 (finance Pending 3) More than one moisture mark.** Several codes of a scale may already be marked (#38). Options: (a) keep several marks; a ticket with two marked discounts carrying a value is flagged and refused on a moisture line, the user fixes the marks or the ticket; (b) one mark per scale, as S11 said (a narrowing: needs a production check and the user's approval if a scale has several marked). **Recommended: (a)**.
- **Q-3 Receiving capacity.** The client's grain is a third party's balance, so the receiving capacity (#31) counts it at the lousa as grain that may be sold to the company. Options: (a) as today (conservative); (b) leave out the balances of clients with an open service contract for that product. **Recommended: (a)** for v1.
- **Q-4 Assistant (#57).** New routes must be classified in `backend/assistant-operations.txt`. Recommended: the same classes as purchase and sale contracts' operations (reads open, writes with preview and confirmation, the attachment removal and the ticket unlink `write physical`, sending and downloading the signed copy `closed`). Until answered, every service operation is `closed` and the service permissions are never granted to the assistant (ADR 0034 D7, D9).
- **Q-5 (finance Pending 4) Billing again on a closed contract.** A statement of a closed contract can be reversed, but no new statement can be confirmed on it, so its tickets stay unbilled. Options: (a) allow a statement on a closed contract, only for tickets already linked; (b) a "Reabrir contrato" action, as partner contracts have (closing keeps meaning "nothing new", and reopening records who reopened). **Recommended: (b)**. Until answered, reverse is allowed and confirm is refused on a closed contract.
- **Q-6 (finance Pending 5) The waiver's own end date.** The waiver applies only to withdrawals dated in the contract's period and while it is open, but the clean grain often leaves after the service ends or after the contract is closed. Options: (a) as it is; (b) the waiver gets its own end date ("Isenta até", starting equal to the period's end), independent of the contract being open. **Recommended: (b)**. Until answered, built as (a).
- **Q-7 (finance Pending 6) Moisture above 100%.** The scale may send a moisture above 100 (a typing or reading error; `weighing` has no upper bound). Options: (a) the ticket isn't billable on a drying line, flagged for the user to fix at the scale, as Q-2; (b) accept the value as it comes. **Recommended: (a)**. Until answered, it is (a), with the provisional code `ticket_moisture_ambiguous`.

## Out of scope (v1)

- Payment in grain (fee withheld in sacas): a future second settlement mode (AC-18); it would be an `inventory` transfer with a purpose of its own.
- Storage fee as a service type (#24); `service_type` only grows.
- NFS-e and service taxes (no backlog row yet).
- Per-contract profitability with drying costs (#38's report unchanged).
- A drying and cleaning fee on receipt for every depositor.

## Production data

No migration or recalculation changes existing rows. New tables and nullable or defaulted columns only (`finance.withdrawals.waived_by_service_contract_id`; `finance.service_contract_attachments`); `finance.titles.origin` only gains `service_statement`; `weighing` adds two queries only. Existing withdrawals keep their fees until AC-28 runs after "pode aplicar".
