# Contracts, fixations, and contract links

A grain merchant's feature on the screens (purchase contracts and links only; sale contracts are both kinds'): see `docs/company-kinds.md`.

## Entities

### Contract

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| kind | `ContractKind` | `Purchase` (with a producer) or `Sale` (with a buyer) |
| number | `Option<String>` | the contract's number, e.g., `004/2026`: suggested by the system, changeable by hand (see Contract number); every contract registered since numbers exist has one; older contracts have none until a user gives them one |
| partner_id | `Uuid` | must exist in the company (`PartnerDirectory`) |
| product_id | `Uuid` | a `Grain` product of the company |
| harvest_id | `Uuid` | required: every contract is for one harvest (e.g., 500 sacas of Soja 2025/26); an `inventory` harvest of the company (`HarvestCatalog`, `NotFound` otherwise) of the product's crop (`DomainError::Rule` with code `harvest_crop_mismatch`) |
| quantity | `Option<i64>` | grams; greater than 0; always set: `None` is only read, see By value below |
| agreed_value | `Option<i64>` | cents; greater than 0; set exactly when `quantity` is not: a contract by value (#149), written only with the switch on (see Contract below) |
| pricing | `Pricing` | `Fixed(price_per_sack)`: the contract's price; or `ToBeFixed`: a purchase contract's purchases take the last lousa posted when each one is registered, or a typed price, plus `premium` on the lousa; a sale contract's sales take the prices of its fixations (the buyer's, typed); or `BoardPrice` (`board_price`): only a sale contract by value, only read |
| premium | `Option<i64>` | only for a `ToBeFixed` purchase contract, where it is required: the adicional over the lousa, in cents per saca; greater than or equal to 0; default 0. A `BoardPrice` sale contract has one too, by the same rule |
| payment_modality | `PaymentModality` | `Term` (a prazo), `OnFixation` (por fixação), or `OnDelivery` (sobre rodas); independent of the pricing, except that `OnFixation` needs `ToBeFixed` (`DomainError::Invalid` with field `payment_modality`). The due dates are in Titles in `docs/stock-and-pricing.md` |
| payment_term_days | `Option<i32>` | greater than or equal to 0; for `Term`, the days after each purchase or sale (after each fixation, for a `ToBeFixed` sale contract), unless `payment_due_on` is set; for `OnFixation`, the days after each fixation (default 0); absent for `OnDelivery` |
| payment_due_on | `Option<NaiveDate>` | only for `Term`: one due date for every purchase or sale (never before the purchase, sale, or fixation it pays); a `Term` contract has exactly one of `payment_term_days` and `payment_due_on` |
| delivery_from | `NaiveDate` | start of the delivery period |
| delivery_until | `NaiveDate` | end of the delivery period; not before `delivery_from` |
| notes | `Option<String>` | |
| brokerage | `Option<Brokerage>` | the current broker and his commission, on a purchase or sale contract; see `docs/brokerage.md` |
| quality_items | `Vec<QualityItem>` | only on a sale contract: its classification standard, empty for none; see `docs/quality-standards.md` |
| additional_buyer_ids | `Vec<Uuid>` | the additional buyers of a sale contract, besides `partner_id`, the principal (see Several buyers); empty for none |
| closed_at | `Option<DateTime<Utc>>` | set by `close`; a closed contract takes no new allocations, fixations, or links |
| shortfall | `Option<ContractShortfall>` | what was charged when it was closed short (#148), kept as it was at the closing; only on a closed contract, set by `close_short` with `closed_at`; a save that would reopen a closed contract answers `conflict` |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove`, cleared by `restore`; who removed it and why (`removed_by`, `removal_reason`) are kept beside it, never in the entity |

Computed in `get` and `list`: `delivered` (the quantity of the purchases or sales allocated to it that stand: `Pending` and `Priced` ones; an undone load leaves the contract (CON-25), and of a `Reverted` split sale only the parts its reversal kept count, each until the last payment of its bill is reversed; for a sale contract, the quantity of its active allocations (`finance.sale_allocations`, `ended_at IS NULL`) of such sales, never the ticket's whole quantity, see Allocations of a sale in `docs/purchases-sales-withdrawals.md`; the priced quantity, its average price, and `unpriced_delivered` sum the items of those allocations; built in #121 B2, ADR 0037 D4), `missing` (`max(quantity - delivered, 0)`: what a `close` leaves undelivered, "Faltaram {n} sc"; #148), `complete` (`delivered >= quantity`, "Contrato completo") and `over_delivered` (`delivered > quantity`, "Acima do contrato"), both kinds, derived and never stored (a reversal or a correction that takes `delivered` below the quantity clears them; the contract stays open until the user's `close`; ADR 0041 A2, spec `sale-allocations.md` AC-27b), `fixed` (for a sale contract, the sum of its fixations; for a purchase contract, the same as `delivered`, since each purchase is priced when registered), and, from its links, `covered`, `uncovered`, and the margin (see ContractLink).

Only purchases and sales of the contract's harvest are allocated to it: one of another harvest, or sem safra, is `DomainError::Rule` with code `contract_harvest_mismatch` ("A safra da compra ou da venda não é a safra do contrato."). A sale whose grain left from another harvest is fixed in `inventory` or `weighing` (a ticket is reverted and reposted with the contract's harvest).

**Decided by the user, 2026-12-27, built in parts:**
- **Tolerated difference:** `Tolerar diferença` (`POST /contracts/{id}/tolerance` with `tolerated`, `contract:update`, a user) records who, when, and how much was missing (`tolerated_at`, `tolerated_by`, `tolerated_missing`, grams or cents by value) and can be taken back. It shows while something is missing and no more than was accepted; past that the warning comes back. A contract that passes from quantity to value, or back, loses it: what was accepted was in the other unit. It stops the warning of what is missing only (the `Faltaram` lines); no quantity or value is rounded and no account changes.
- **Tolerated percentage:** each contract may tolerate a percentage missing (`POST /contracts/{id}/tolerance-percent` with `percent`, `contract:update`; above 0, up to 100, 2 decimals; `null` takes it off). While what is missing fits in it (of the quantity, or of the agreed value), there is no warning (`within_tolerance`); with none, only the button silences it. No quantity, value, or account changes.
- **Reopening:** only the owner, never an integration key or the assistant, opens a closed contract again (`POST /contracts/{id}/reopen` with `reason`, 10 to 200 characters; `reopened_at`, `reopened_by`, `reopen_reason` keep the last one). The `shortfall` is cleared and its account is never removed: it becomes "Estornada", with the reason `contract_reopened` (user, 2026-12-29; an account removed before this rule is not brought back), and closing again with a charge makes a new account. Refused (`contract_shortfall_paid`) while that account has a payment or a write-off, even a partial one: the person reverses it first. Closing creates no commission, so none changes.
- **Closed short (#148):** when a contract is closed with less delivered than contracted, the difference may be charged: an option at the closing, never automatic. Suggested amount, changeable, above 0: missing sacas × (lousa of the closing day − contract price); when that isn't above 0, or there is no price or no lousa, nothing is suggested and the amount is typed. In a purchase contract the producer owes; in a sale contract whoever closes chooses each time who owes, with neither preselected. The charge takes a "Não cobrar" both ways: "Não cobrado" when it is a receivable, "Perdoado pelo credor" when the company owes the buyer (Waiving a charge or debt in `docs/titles-and-settlements.md`). It is in the sócio's position only while the partner who owes is a sócio of the Settings (`docs/shareholder-position.md`); anyone else has an ordinary receivable. Spec: `docs/product/features/contract-short-close-charge.md` (at the repository root). Built so far: `missing` in the contract's answers, and the charge on a purchase contract (slice 3): `close` with a `charge` (`amount`, `due_on`) creates the receivable in the same transaction, and `shortfall` in the contract's answers says what was charged, with the account's `title_id`. The server keeps the suggested amount but never fills it in. A sale contract with a `charge` answers `contract_shortfall_unavailable` (slice 4). Slice 3 goes in the third contracts release; slice 1, which reads the origin, went in the first.
- **By value (#149):** a contract may have no quantity, only a defined value, with the price mode chosen per contract; the rules are in By value below. Existing contracts keep their quantity. Spec: `docs/product/features/contract-by-value.md` (at the repository root). Built so far: slices 1 and 2a (release R1), the table takes a contract by value and the code reads it (`quantity` empty, `agreed_value`, `BoardPrice`, the `premium` of a sale); slice 2b, `register` and `update` write one, by the rules in By value below. The switch, the constant `CONTRACTS_BY_VALUE_OPEN` (`usecases/contract/mod.rs`), is on since 2026-12-31 (slice 9), so going back is only to a version that reads one; off, a request with `agreed_value` is refused (`contract_by_value_unavailable`). A contract by value:
  - has `missing` and `uncovered` `null`; slice 2c computes its `delivered_value` and `missing_value` in reais (`max(agreed_value - delivered_value, 0)`), kept at the `close`, and compares values in `complete`, `over_delivered`, and the `complete` filter;
  - adds 0 to every saca figure of what is contracted or left: the totals by safra, the harvest position, and the dashboard; what it delivered counts in `bought` and `sold`. Slice 4 computes what is left apart, in reais, with how many open contracts still lack something (`ValueLeft`), for a sale and for a purchase, in the three; the answers of the first two and the closing's preview carry it (`by_value`, and `to_deliver_by_value` and `to_receive_by_value`), and a dashboard card only says that it leaves them out (`contracts_by_value_left_out`). The receiving capacity adds a sale contract's directly;
  - takes sales in both modes, switch on or off, and is not updated while it is off (`contract_by_value_unavailable`, 422);
  - takes no fixation (`fixation_not_allowed`), link (`contracts_not_linkable`), or barter (`invalid`, field `barter`); a commission of a fixed amount has no `commission_per_sack`;
  - exports an empty "Quantidade (kg)", with "Lousa do dia" as the "Tipo de preço" of `BoardPrice`; since slice 6 three last columns, in every contract's row, say "Contrato por" ("Quantidade de sacas" or "Valor em reais"), "Valor do contrato", and "Preço de cada carga" ("Lousa do dia" or "Preço fixo"), the last two empty by quantity;
  - is offered and found for printing since slice 3, with its value and no quantity (`printable_forms`, `docs/issue.md`);
  - has its `agreed_value` in the audit record and, since slice 6, in the API's answers, with `delivered_value` and `missing_value` (cents; the three `null` in a contract by quantity) and `quantity: null`; the OpenAPI spec has `quantity`, `missing`, and `uncovered` nullable, and both `quantity` and `agreed_value` optional in the bodies of `POST` and `PATCH`.

### By value

Decided by the user, 2026-12-27 ("Pode ser escolhido ou lousa do dia ou um preço fixo"); #149; see Contract above. `quantity` may be empty in the table: explicitly approved by the user the same day. The contract has a value in reais instead of a quantity, completed by its loads (purchases or sales), each at a price per saca. Whoever registers it chooses the mode:

| Mode (pt-BR) | Purchase contract | Sale contract |
|---|---|---|
| Preço fixo | `Fixed`, as today | `Fixed`, as today |
| Lousa do dia | `ToBeFixed`, as today: the last lousa posted plus `premium` for each purchase, or a typed price | **new:** the lousa in effect at the sale's `occurred_at`, not the buyer's fixações, plus an optional `premium` ("Adicional por saca"), default 0 |

- A purchase takes the last lousa posted or a typed price (Free purchase price in `docs/purchases-sales-withdrawals.md`, user 2026-12-29). A sale load takes the lousa in effect at its moment, the last one before it, of that day or an earlier one (user, 2026-12-27), and without one waits `Pending` until a lousa in effect at that moment is registered (`docs/stock-and-pricing.md`).
- `delivered` is also counted in reais: the gross value of the priced items; each rounded once when it was priced; an unpriced load takes nothing off, and is in `unpriced_delivered`. `complete` and `over_delivered` compare values; the load that passes the value is accepted whole. What is left at the `close` stays visible.
- Charging the difference at the `close` (user, 2026-12-27): an option, never automatic, only in the `Fixed` mode, by #148's rules. Suggested amount, changeable, above 0: missing sacas (value left ÷ fixed price) × (lousa of the closing day − fixed price); typed when the lousa isn't above the price or there is none. At the lousa of the day there is no difference to charge, and a charge is refused.
- The first version has no barter and no links.
- A request sends exactly one of `quantity` and `agreed_value` (`invalid`); in `update`, sending one of them replaces the other.
- "Quantity or value", the mode, the fixed price, and the `premium` change only before any allocation (`contract_in_use`); the value, at any time while open (`contract_closed`), never below what is delivered (`contract_quantity_below_used`), which is the gross value of its priced loads without the canceled and the reversed ones. A `Canceled` load frees the mode again; and so does a `Reverted` one (CON-25). A linked contract keeps its quantity (`contract_linked`).
- Each purchase or sale makes its title by the contract's modality, as today; the contract makes none. It takes no fixation, so a sale contract by value is never `OnFixation`.
- An undone load counts in no figure of any contract, by value or by quantity, neither in sacas nor in reais: delivered, missing, totals, dashboard, harvest position, over-contract check, the fixations it was priced by, and the block on removing the contract. A split sale undone in part keeps only its live parts (CON-25, replaces the 2026-12-27 rule for contracts by quantity).
- What is left counts in no saca figure; in the receiving capacity, a sale contract's adds directly in reais.
- Several buyers need the `Fixed` mode, as today. A farm has no lousa: its screens offer only "Preço fixo", and the API doesn't refuse the lousa, as with today's "a fixar".

### Contract number

- **Its own sequence per kind and year:** purchase contracts and sale contracts are numbered apart (a company's purchase `004/2026` and sale `004/2026` are two contracts), because they are two books, and a sale often takes the buyer's number. A new contract's year is the year of its registration, in Brasília time; a typed number counts for the year it carries (`010/2025` typed in 2026 counts for 2025).
- **The system's format:** `NNN/AAAA`, the sequence with at least 3 digits (`004/2026`, `1000/2026`). A sequence counts only with 3 to 18 digits, a guard against overflow: a longer one is kept as typed but doesn't move the sequence.
- **The suggestion:** the highest sequence in the system's format among the company's contracts of that kind and year, removed ones included, plus 1; `001/{year}` when there is none. A typed number in that format counts (typing `010/2026` makes the next `011/2026`); any other text (the buyer's `CT-7781`) doesn't. Only the numbers contracts hold count: renumbering a contract not removed away from the format (`010/2026` to `CT-9`) frees `010/2026`, which may be suggested again, since no contract holds it; a removed contract keeps its number, so it is never suggested again.
- **On `register`:** without `number`, the contract gets the suggestion when it is saved, under a lock per company, kind, and year, so two contracts registered at once get consecutive numbers. With `number`, it takes the typed one.
- **Typed numbers:** trimmed, from 1 to 30 characters, without control characters. Unique within the company and kind among contracts not removed, compared without case; a repeated one answers 409 `contract_number_in_use`, whose message shows the typed number, trimmed, and nothing is changed or renumbered by itself: the user types another.
- **Changing it:** contract `update` changes it at any time, also on a closed contract, with the same rules; `null` isn't accepted once a contract has a number, and on a contract without one it is accepted and changes nothing.
- **Contracts registered before numbers existed** keep `number` empty ("sem número"): the column is added nullable and not filled, because their real numbers are on paper and a generated number would contradict them. The user types each one's real number; those in the system's format then count for the suggestion.
- A contract's number is a document's number, not personal data: it isn't marked in the audit, like an input purchase's `invoice_number`.

### Fixation

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| contract_id | `Uuid` | an open sale contract with `ToBeFixed` pricing; a purchase contract has no fixations, because each of its purchases is priced when registered (`DomainError::Rule` with code `fixation_not_allowed`) |
| quantity | `i64` | grams; greater than 0; the contract's fixations together can't exceed its quantity |
| price_per_sack | `i64` | cents; greater than 0; the buyer's price, typed |
| fixed_on | `NaiveDate` | not in the future |
| created_at | `DateTime<Utc>` | set in `new` |

A fixation generates one receivable from the buyer (a title with the fixation as origin), for the value of the sale items it prices, due by the contract's payment modality (see Titles in `docs/stock-and-pricing.md`).

### ContractLink

Which purchase contract covers which sale contract, and for how much: for planning and margin only. A link never moves stock or money, never allocates purchases or sales, and never creates or changes a title.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| sale_contract_id | `Uuid` | a sale contract of the company, open and not removed |
| purchase_contract_id | `Uuid` | a purchase contract of the company, open and not removed, of the same product and the same harvest as the sale contract (`DomainError::Rule` with code `contracts_not_linkable`, "Só é possível ligar contratos abertos do mesmo produto e da mesma safra."); one link per pair |
| quantity | `i64` | grams; greater than 0; a contract's links together never exceed its quantity, on either side (`DomainError::Rule` with code `link_exceeds_contract`, "A quantidade ligada passa do que o contrato ainda tem livre.") |
| created_at | `DateTime<Utc>` | set in `new` |

- A sale contract can be linked to several purchase contracts, and a purchase contract to several sale contracts.
- Closing a contract keeps its links as history; removing a contract removes its links.
- Computed in a contract's `get` and `list`:

| Figure | pt-BR | How |
|---|---|---|
| `covered` | Coberto | the sum of its links' quantities |
| `uncovered` | Descoberto (sem destino, for a purchase contract) | its quantity minus `covered` |
| `average_linked_price` | Preço médio do outro lado | the linked contracts' prices, weighted by each link's quantity |
| `margin_per_sack` | Margem por saca | the sale price minus the average purchase price |
| `margin_total` | Margem total | the sum, over the links, of the value of the link's quantity at (sale price minus purchase price), with the money rules in Money, prices, and quantities (the module's `CLAUDE.md`) |
| `margin_partial` | Parcial | true while a side's price isn't known for all of the linked quantity |

- A contract's price for the margin: `Fixed`, its price; a `ToBeFixed` purchase contract, the average price of its purchases; a `ToBeFixed` sale contract, the average price of its fixations. While part of it isn't priced yet, the margin uses what is priced and is marked partial; with nothing priced on a side, there is no margin ("preço a fixar").
- The margin is gross: no freight, drying, taxes, commissions, or the cost of the payment terms. The screens label it "Margem bruta" (user, 2026-11-27; backlog #105), with the help text "Diferença entre o preço de venda e o preço médio de compra. Não desconta frete, secagem, impostos, comissões nem o custo do prazo de pagamento." (approved by the user 2026-11-27, Phase 0 review, V-MARGIN). The margin after the brokers' commissions is shown beside it (see The margin after the commission in `docs/brokerage.md`).
- A `margin_total` too large to compute in a 64-bit integer of cents (only with absurd quantities, around 10^17 grams or more) is `null`, with `margin_per_sack` still shown; the quantities themselves are never refused for it.

### Value objects

- `ContractKind`: `Purchase` or `Sale`. Stored as `purchase` / `sale`.
- `Pricing`: `Fixed(price_per_sack)` or `ToBeFixed`. Stored as two columns: `pricing` (`fixed` / `to_be_fixed`) and `price_per_sack` (`NULL` for `to_be_fixed`).
- `ContractShortfall`: `owed_by` (`ShortfallDebtor`: `Partner`, or `Company` only in a sale contract; stored as `partner` / `company`), `quantity` (the grams missing), `contract_price` and `board_price` (cents per saca; `None` when there was none), `suggested_amount` (cents; only from the two prices, `None` when nothing was suggested), and `amount` (the cents charged). Every value is greater than 0.
- `PaymentModality`: `Term` (a prazo), `OnFixation` (por fixação), or `OnDelivery` (sobre rodas). Stored as `term` / `on_fixation` / `on_delivery`.

## A contract whose sales were all undone

R1, decided by the user 2026-12-28, **not built**: undoing every sale of a fixation keeps the fixation, and its contract. A contract registered by mistake, with every sale reversed, must be able to leave the default list (by a status or a filter) and is never deleted for it.

## Several buyers

A sale contract with additional buyers (CNPJs) besides `partner_id`, the receivable following the CNPJ of the authorized note: `docs/adr/0012-sale-contract-several-buyers.md` (at the repository root), spec `docs/product/features/sale-contract-several-buyers.md` (#71). Slice 1 is built (the buyers on the contract and the allocation of their sales); choosing the note's recipient and the receivable following it (slice 2) are not.

- `partner_id` stays the **principal buyer** and never moves. `additional_buyer_ids` is part of the contract aggregate (`finance.contract_buyers`), saved with the contract under its `version`, replaced by difference.
- Set by `register` and `update` (`additional_buyer_ids`; on `update` it replaces the set, absent leaves it, `[]` clears it) with the contract's own permission, at any time, also on a closed contract.
- Only a sale contract (`DomainError::Invalid` with field `additional_buyer_ids`, "Só o contrato de venda aceita mais de um comprador."), only `Fixed` pricing ("Contrato a fixar ainda não aceita mais de um comprador."; a pricing change to `to_be_fixed` while it has buyers: field `pricing`), at most 9 ("O contrato aceita no máximo 9 compradores além do principal."), never the principal ("O comprador principal já está no contrato."), no repeated id ("Um comprador aparece mais de uma vez.").
- Never with a barter part, in either order: `DomainError::Rule` with code `barter_several_buyers`.
- Each added buyer must be a partner of the company (checked in one `PartnerDirectory.names` call, `NotFound` otherwise: another company's partner is 404); a buyer already on the contract is not checked again.
- **Removal:** refused while a sale not `Canceled` with an active allocation to the contract has it as `buyer_id` (`contract_buyer_in_use`). From slice 2, also while an authorized note names it.
- **Allocation:** a sale may be allocated to the contract when its buyer is the principal or an additional buyer (`Contract::is_buyer`; `contract_mismatch` otherwise). The receivable stays the sale's buyer's.
- **Reads:** the list's and the totals' `partner_id` filter finds a contract by its principal or by any additional buyer; a contract counts whole (its figures stay per contract). `get`, `register`, `update`, and `close` of a sale contract answer `buyers` (`partner_id`, `name`, `document`, `principal`), the principal first, then by name compared without case or accents (`PartnerDirectory.summaries`); `document` only for a caller with `partner:read` (the owner has it), `null` otherwise, as party gates documents; a purchase contract answers no `buyers` and reads no document. Every answer carries `additional_buyers_count`, the list without `buyers`.
- **Audit:** `register` and `update` carry `additional_buyer_ids` before and after; the subjects are everyone who is or was in the contract (Audit in `docs/integration.md`), with the partners added; no partner data is copied.
- **Export and purge:** `financeiro/compradores_dos_contratos.csv`; `CompanyPurged` deletes the rows; `PartnerPurged` keeps them (ids only, as history). A removed contract keeps its rows.

## Barter

A sale contract paid, in whole or in part, in inputs (the troca): the buyer delivers fertilizer, seed, or other inputs before the harvest, and the company pays them in sacas. Decided by the user, 2026-10-27 (backlog #60); spec: `docs/product/features/barter.md` (at the repository root). Both company kinds (see `docs/company-kinds.md`: sale contracts).

- **The barter part** is on the sale contract: the input purchases it pays (see `docs/input-purchases.md`), each linked to one contract only, and their sacas = their total ÷ the contract's `price_per_sack`, to 2 places. The input purchases stay as they are, with their payable.
- Only a `Fixed` contract has a barter part (`ToBeFixed`: `DomainError::Invalid` with field `pricing`, "A troca precisa de preço fixo no contrato.").
- The barter part changes only before the contract's first allocation, like its price (`contract_in_use`); its sacas never exceed the contract's quantity (`DomainError::Invalid` with field `barter`, "A troca passa da quantidade do contrato."), and a quantity `update` below them is `contract_quantity_below_used`. Each offset is dated on its sale's date. Decided by the user, 2026-10-27 (`docs/adr/0003-barter-offset.md`).
- Only input purchases whose `supplier_id` is the contract's buyer (`partner_id`) (else code `barter_supplier_not_buyer`); a triangular troca (inputs from a third party) is not supported.
- **Part in troca, part in money:** the contract's sacas beyond the barter part follow its `payment_modality`, as any sale.
- **Paying the troca (offset):** each sale delivered under the contract makes its receivable as today (see Titles in `docs/stock-and-pricing.md`); while the barter part isn't paid, the receivable is offset against the inputs' payables, oldest due first, up to the amount left: both titles get a settlement of kind offset ("Compensado na troca", see Settlement in `docs/titles-and-settlements.md`), with no account and no account movement. The rest of the receivable, beyond the barter part, stays open by the contract's modality.
- Cancelling the sale, or reversing (estorno) either settlement of an offset, reverses both sides together.
- **Short at the closing:** when the contract closes with barter sacas not delivered, the inputs' payables keep the rest open, in money, on their own due dates; the contract shows "Troca não quitada: {n} sacas".
- The offsets move no account: the inputs stay an expense of their category and the grain a sale, each on its own date. `inventory` and `fiscal` don't change.

**Technical design** (accepted in `docs/adr/0003-barter-offset.md` at the repository root, with the bodies; slice 1 built, the short closing not):

- The contract carries `barter_purchase_ids` (empty: no barter), set by `register` and `update` with `barter: { input_purchase_ids }` (`null` clears it), with the contract's own permission; the purchases must be of the company and not canceled (`NotFound` otherwise). At most 50 input purchases per contract (`DomainError::Invalid` with field `barter`, "A troca aceita no máximo 50 compras de insumo."; decided by the user 2026-11-27, Phase 0 review, P-041); their total is summed without overflow ("Quantidade ou preço grande demais." past the cents range).
- **One hook:** wherever a sale's own receivable is generated under a contract with a barter part (the engine of `sale/reallocation.rs`: a person's choice or, while `LOAD_TO_CONTRACT_ACTIVE` is on, a load born in its only contract, `docs/purchases-sales-withdrawals.md`), the offset is planned and saved in the same `Changes`, so the receivable is never saved without it. It runs with that usecase's actor and records `finance.offset.register` (subject: the buyer). No event.
- **Reversal:** the `Reversal` of the sale's movement reverses its offsets first (sale `cancel` refuses a sale with an offset on a receivable, `title_has_settlements`), in the same transaction; then the existing rule decides `Canceled` or `Reverted` from the settlements left. Any other change to a title with an offset meets `title_has_settlements`, as with a payment.
- **Answer:** `barter` (`null` without one): `input_purchases` (`id`, `purchased_on`, `invoice_number`, `total`, `payable_open_amount`), `value`, `quantity` (grams: sacas to 2 places × 60 000), `offset_value`, `remaining_value`, `remaining_quantity`. `GET /input-purchases` takes `in_barter` and answers `barter_contract_id`.

| Code | Status | Message | When |
|---|---|---|---|
| `barter_supplier_not_buyer` | 422 | A troca só paga insumos comprados do próprio comprador do contrato. | a barter part with an input purchase of another supplier |
| `barter_purchase_linked` | 422 | Esta compra de insumos já está em outro contrato de troca. | an input purchase already in another contract's barter part |
| `invalid` (field `barter`) | 422 | A troca só vale para contrato de venda. (decided by the user 2026-11-27, Phase 0 review, P-038) | a barter part on a purchase contract |
| `invalid` (field `barter`) | 422 | A troca aceita no máximo 50 compras de insumo. (decided by the user 2026-11-27, Phase 0 review, P-041) | a barter part with more than 50 input purchases |

## Advances

Money paid to the producer (purchase contract) or received from the buyer (sale contract) before the bill it pays exists (user, 2026-12-29 and 2026-12-30; spec `docs/product/features/contract-advances.md`). Built: register, link an old entry, reverse, deduct from a bill, undo a deduction, give it back with an undone load, reading, export. Not built: a fixation's bill, returning.

- `ContractAdvance` (`enterprise/entities/contract_advance.rs`): `contract_id`, `transaction_id` (one manual entry, `Out` on a purchase contract and `In` on a sale one, in "Compra de grão" or "Venda de grão"), `linked` (the entry already existed), `amount`, `notes` (at most 200 characters), `created_by`, and the reversal (`reversed_by`, `reversed_at`, `reversal_reason`). No bill is created.
- `ContractAdvanceMove`: a part deducted from a bill (`offset_id`, an offset of purpose `contract_advance`) or returned (`transaction_id`). The balance is the amount less the live moves, computed, never stored; it never becomes a bill and never moves to another contract.
- **Register** (`usecases/contract_advance/register.rs`, `POST /contracts/{id}/advances`, `settlement:create`): open contract, own bank or cash account, not after today nor before the account's opening. Above what the contract is still worth (its open bills plus the missing sacas at its price, less the balance already there) it answers `advance_above_contract` and saves only with `confirm_above_contract`; a contract with sacas still without a price has no limit. Optional `Idempotency-Key`. Off while `CONTRACT_ADVANCE_ACTIVE` is `false` (`contract_advance_unavailable`): the versions before this one can't read the offset purpose, so it is turned on one release later.
- **Link** (`usecases/contract_advance/link.rs`, `POST /contracts/{id}/advances/link`, `settlement:create` and `transaction:read`): money typed before as an ordinary entry becomes an advance, whole, on an open contract. `GET /contracts/{id}/advances/linkable-transactions` (`search`: part of the description, or the value) lists what may be linked: live, typed by hand, in a bank or cash account, in the contract's direction, and not yet the money of an advance or of a return. An entry of a payroll category is never offered nor linked, whoever asks. Any other entry answers `transaction_not_linkable`. Asks `advance_above_contract` as registering does. The entry, its account and the reports don't change, so a closed month doesn't refuse it; it only gets a new `version`, so of linking and changing or removing it at once, one gets `conflict`. Bills already paid are not linked. Off with the same switch; undone by Reverse.
- **Reverse** (`usecases/contract_advance/reverse.rs`, `POST /contract-advances/{id}/reverse`, `settlement:delete`, a reason of 10 to 200 characters): refused with a live move. The entry leaves the account, except a linked one, which stays. The advance stays in the history. Works with the switch off.
- **Deduct** (`usecases/contract_advance/deduct.rs`, `POST /titles/{id}/advance-deductions { amount, version }`, `settlement:create`, optional `Idempotency-Key`): takes a part of the contract's balance off the bill of one of its loads (a purchase, a sale, or a part of a split sale), on an open or closed contract, always dated today and always asked by a person. Oldest advance first: one `contract_advance` offset and one move per advance; the bill's installments, earliest due first. No account moves, and the taxes withheld and the commission don't change. Refused: above the balance or above what the bill owes (`invalid` on `amount`), any other bill (`contract_advance_other_bill`), the bill of an undone load (`contract_advance_bill_undone`), a reversed bill, and one marked to be paid back to a person. Off with the switch.
- **Undo a deduction** (`usecases/contract_advance/undo_deduction.rs`, through `POST /offsets/{id}/reverse`, `settlement:delete`, a reason of 10 to 200 characters and the bill's `version`): the bill opens again, the balance comes back, and the move stays in the history. Refused when its month is closed or its installment was marked afterwards to be paid back to a person (`installment_marked_for_reimbursement`). Works with the switch off.
- **A load undone** (`give_back_deductions` in `usecases/contract_advance/undo_deduction.rs`): undoing a purchase or a sale, canceling a sale, and a purchase the stock rejects give its deductions back to the contract by themselves, with a fixed reason and one `finance.contract_advance.undo_deduction` each; no proof is asked, because no money came back. When anything else settles the bill too, nothing goes back and the undo is refused as today (`title_has_settlements`). A deduction dated in a closed month refuses the undo and the cancel (`period_closed`); if the month closes between the stock's undo and its event, the deduction goes back with the load. Done by an event, `reversed_by` is the nil id: the stock's history has who undid it.
- **A load changed:** another contract, buyer, price or quantity that makes its bill again is refused while the bill has a live deduction: `title_has_settlements` (`sale_split_locked` on the `PATCH` of a split sale), "Desfaça o abatimento do adiantamento antes." when deductions are all that settles it. The new bill never inherits it. A change of contract always reverses the old bill, so of deducting and changing at once, one gets `conflict`.
- The commit writes a move only under its advance's lock, while the advance is live, and never above its amount: of two at once, one gets `conflict`.
- All of them also need `contract:read` and `title:read`, and only a person on screen: an integration key and the assistant are refused. Registering locks the contract's version and undoing locks the advance's row: of two people at once, one gets `conflict`.
- **Reads:** `GET /contracts/{id}` answers `advances` (figures and items, reversed ones included) and, as the list, `advance_balance` (absent at zero), only with `title:read`; the account's name needs `account:read`. `GET /transactions` and `/transactions/{id}` answer `contract_advance` (`contract_id`, `linked`) on the entry of a live advance, only with `contract:read` and `title:read`.
- A live advance keeps its contract (`contract_in_use` on remove), its entry (`docs/accounts-and-transactions.md`), and starts the contract for the broker (`docs/brokerage.md`).

## Usecases

### Contract, Fixation, and ContractLink

| Usecase | Who can | Rules |
|---|---|---|
| contract register | owner or `contract:create` | see Contract; a non-`Grain` product is `DomainError::Rule` with code `product_not_grain`; may set the broker (`docs/brokerage.md`); a sale contract takes the request's `quality_items`, or none (`docs/quality-standards.md`) |
| contract get / list | owner or `contract:read` | with the computed figures (see Contract and ContractLink); filters: `kind`, `partner_id` (the principal or any additional buyer), `product_id`, `harvest_id`, `payment_modality`, open or closed, `signed` (see `docs/contract-attachments.md`). `status=removed` lists only the removed ones, the latest removal first; without it none comes, and the totals refuse it (`invalid`, `status`). `GET /contracts/{id}` answers a removed one too, with `removed_by_name` ("Integração" for a key), `removal_reason`, and its `version`; every other route answers 404 for it |
| contracts totals | owner or `contract:read` | `ContractsTotalsUseCase`, read-only: the open and closed figures and the situation of the contracts the list filters, by safra and product (see Contracts totals); the single definition of the remainder (`ContractRepository::aggregate`), also used by the harvest position (`docs/harvest-position.md`) |
| contract next number | owner or `contract:create` | `GET /contracts/next-number?kind=`: the suggestion for a new contract of that kind (see Contract number), answered as `{ "data": { "number": "005/2026" } }`; the number saved may be a later one if another contract takes it first |
| contract update | owner or `contract:update` | the number at any time (see Contract number); the notes, the delivery period, and the payment term (`payment_term_days` or `payment_due_on`, for purchases and sales from then on); the quantity, if not below what is delivered, fixed, or linked; the pricing, the `premium`, the payment modality, and the harvest only before any allocation or fixation; the broker, his commission, and the date at any time, also on a closed contract; a contract with no broker takes none once it started (see Commissions and Changing a brokerage in `docs/brokerage.md`); a sale contract's `quality_items` while it is open; a sale contract's `additional_buyer_ids` at any time, also on a closed contract (see Several buyers) |
| contract close | owner or `contract:update`; with a `charge`, `title:create` too, never the assistant until slice 5 gives it its preview | `CloseContractUseCase`: sets `closed_at`; with a `charge`, also `shortfall` and one receivable of origin `contract_shortfall`; on a closed contract nothing changes and nothing is charged (see Closed short above) |
| contract remove | owner or `contract:delete` | with a `reason`, from everyone (a key and the assistant too): 10 to 10,000 characters, line breaks allowed; without one, 422 `invalid`, "Informe o motivo, com pelo menos 10 caracteres.". Only without allocations, fixations, a live advance, and a live charge of its difference (a title of origin `ContractShortfall` not removed nor reversed: `contract_in_use`); also removes its links, its barter, and its brokerages, commissions, and their payables, refused while one of those payables has a settlement (`title_has_settlements`, `docs/brokerage.md`); refused `contract_has_commission_history` when it would delete a commission of a sale from before the split (`docs/brokerage.md`, Errors). Its signed copies stay with it (see Removal in `docs/contract-attachments.md`). Removed ones from before this rule have no reason, and their copies are gone |
| contract restore | owner or `contract:delete`, never the assistant (#162; user, 2026-12-29, CON-26) | `POST /contracts/{id}/restore` with the `version` read: the contract comes back open or closed as it was, with its signed copies, without what left with it (links, barter, broker). Who, when, and why leave the contract and stay in the history (`finance.contract.restore`). Refused when its partner or one of its additional buyers was removed meanwhile (`contract_partner_removed`), as `register` refuses them: a removed partner never comes back, so the contract is typed again. Refused while a live contract of its kind has its number (`contract_number_in_use`). It writes no bill and no stock, so no closed month refuses it |
| fixation register | owner or `fixation:create` | see Fixation (`fixation_exceeds_contract`); then prices what waits for it and generates its receivable (see `docs/stock-and-pricing.md`). A purchase contract's fixation is a purchase register. With an `Idempotency-Key`, the same request again answers the fixation it saved (see Routes) |
| fixation get / list | owner or `fixation:read` | filter: `contract_id` |
| fixation remove | owner or `fixation:delete` | refused only while a load it priced has an NF-e (`sale_invoiced`: A sale with an NF-e, `docs/purchases-sales-withdrawals.md`), money is received on its receivable (`title_has_settlements`; user, 2026-12-29, CON-09), or a live encontro or Não cobrado closes part of it: the note is canceled, and each of the others reversed, first. The loads it priced go back to waiting for a price, what the receivable has open is reversed (`fixation_released`; the account stays, Estornada) and a percentage commission is reversed (`fixation_released` too) and waits again. What was paid of one stays paid and is proposed as a debit of its broker, as in a sale undone; the one of a broker who left with a choice stays as the choice left it (`docs/brokerage.md`). An unused fixation is hard deleted with its receivable, or, when that one had an encontro, a Não cobrado or a reversal, the receivable stays, Estornada. A closed month refuses the reversal. The audit keeps who, when, why and the loads released |
| contract link register | owner or `contract_link:create` | see ContractLink |
| contract link get / list | owner or `contract_link:read` | filters: `sale_contract_id`, `purchase_contract_id` |
| contract link update | owner or `contract_link:update` | only the quantity, with the same limits |
| contract link remove | owner or `contract_link:delete` | a hard delete |

## Routes

- `POST /contracts` takes an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): 200 for the same key and body again, with no other number, brokerage, commission, or payable. A caller with `contract:read` gets the contract as it is now. Without it, a contract nothing changed since is shown as registered, and one changed since, or with a barter part (its purchases' payables change apart from the contract), answers `idempotency_key_reused`. A contract removed since answers `idempotency_record_removed`.
- `POST /fixations` takes an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): 200 for the same key and body again, also after the contract is full or closed; no quantity is fixed and no sale is priced again. A caller with `fixation:read` gets the fixation as it is now; without it, `used_quantity` is 0 and the receivable's fields are `null`. A fixation removed since answers `idempotency_record_removed`.
- A contract carries `status` (`open` or `closed`), its figures (`delivered`, `missing`, `fixed`, `covered`, `uncovered`, `average_linked_price`, `margin_per_sack`, `margin_total`, `margin_partial`), `effective_price` (the fixed price, or the average price of a purchase contract's purchases or of a sale contract's fixations, rounded to the cent; `null` while nothing is priced), and `unpriced_delivered` (only for a sale contract a fixar: the delivered grams no fixation priced yet; `null` otherwise), plus `signed` and `attachments` (the signed copies, see `docs/contract-attachments.md`; the list's items carry `signed` only), plus its current `brokerage` (its `commissions_total` and payable cover only that brokerage; an ended one's commissions are in `GET /commissions`), `commission_per_sack`, `margin_after_commission_per_sack`, and `margin_after_commission_total` (see Routes in `docs/brokerage.md`) and its `quality_items`. `GET /contracts` and `GET /finance/reports/contracts-totals` take `complete=true|false` (the contracts whose `delivered` reaches their quantity, or not; filtered in SQL before the page and the totals, with the same sum as `delivered`; anything else is `invalid` with field `complete`), `status=open|closed`, `broker_id` (the contracts whose current brokerage has that broker), and `number` (the whole number, compared trimmed and without case; a blank one is ignored). A contract carries its `number` (`null` for one registered before numbers existed). A link carries both contracts (number, partner, quantity, pricing, price, `effective_price`, `covered`, `uncovered`, `status`) and their product and harvest. A fixation carries `used_quantity`, `free_quantity`, and its receivable.

### Contracts totals

`GET /finance/reports/contracts-totals` (ADR 0011 and its amendment 1) answers `{ company_kind, groups }` at the top level, with no `{ "data": ... }`, unlike the module's other reports. Read-only; opening it writes nothing.

- **Params:** exactly the list's: `kind`, `partner_id`, `product_id`, `harvest_id`, `payment_modality`, `status` (`open` or `closed`), `number`, `broker_id`, `signed`, parsed by the same code as `GET /contracts` (`ContractFilterInput::into_filter`), with the same 422 `invalid` messages. No `page` or `per_page`.
- **Answer:** `groups` by safra (`harvest.starts_on` descending, then name, id), each with `products` (`product_name`, then id). A product carries `open` and `closed`, each `{ sale, purchase }`, plus `situation`, `has_closed`, and `situation_unavailable`. A side is `{ contracted, to_move }` (`to_move`: to deliver for a sale, to receive for a purchase); a closed side is the `contracted` figure only. A figure is `{ quantity, value, unpriced_quantity }`: quantities in grams, `value` in cents, only for the priced part; `null` when it does not fit `i64`; partial when `unpriced_quantity > 0`. `situation` is `{ contracted, to_move }`, each `{ direction: sale_over | purchase_over | balanced, difference }` (grams, ≥ 0), from the open contracts only. There is no R$ difference (decision A).
- **Groups and `status`:** a (safra, product) appears when any contract of it, open or closed, passes the filters other than `status`; the figures do respect `status`. No contract: `groups: []`, never an error. `has_closed` is true when a closed contract, not removed, passes every filter except `status`.
- **Masking** (done in the usecase, not by the screen):
  - `status=open`: every `closed.*` is `null`.
  - `status=closed`: every `open.*` is `null`, and `situation` is `null` with `situation_unavailable = "closed_only"`.
  - `Farm` company: the kind is forced to `Sale`, `purchase` is `null` on both sections, and `situation` is `null` with `"farm"`. The company kind comes from the caller's context; without it the route answers 500, never assuming a grain merchant.
  - `kind` filter: the other kind's side is `null` and `situation` is `null` with `"kind_filter"`.
  - When more than one applies, `situation_unavailable` follows the order `farm`, `closed_only`, `kind_filter`.
- **Remainder:** per contract `max(quantity − delivered, 0)` before the grouping, so an over-delivered contract never reduces another's; money is exact, rounded once, half up to the cent, per group, side, and basis. A purchase contract a fixar has all its `to_move` unpriced (the Pending purchase has no price yet); the priced part of a sale a fixar's remainder is `max(fixed − priced, 0)`, valued at the fixations' average price.
- **By value (#149):** a contract by value adds 0 to `contracted`, `to_move`, and `situation`. What the open ones lack is in each open side's `by_value`: `{ contracts, value }`, the contracts with something left and the sum in cents; a complete one isn't counted. Zero contracts and zero cents when nothing is left; a closed side has none.
- **Errors:** 403 without owner or `contract:read`; 404 for a `harvest_id`, `product_id`, `partner_id`, or `broker_id` of another company or missing. This differs from `GET /contracts`, which answers an empty page for those ids; the list stays as it is (AC-12). 422 `invalid` for a malformed filter.
- Tested with a priced purchase only: through the entities a purchase gets a `contract_id` only when priced, so the delivered-and-unpriced purchase case is handled by the SQL and the fake but not built in a test.

A fixation's removal takes an optional `reason` (10 to 200 characters; the screen asks for it), kept in the history as personal data with who removed it and when.

## Notices

`GET /contracts/notices` (`contract:read`) answers, for open contracts, the sacks delivered above the quantity and the sacks loaded outside the delivery period, and the contracts removed in the last 30 days with who removed them and why; a removal's notice leaves by itself when the contract comes back. `POST /contracts/{id}/notice-seen` (`contract:update`) takes one off for the company; `over` and `outside_period` send the `quantity` the person saw, and the notice comes back when the current quantity differs from it, larger or smaller. A removal by an integration key is noticed too, as "Integração". A contract by value has no notice above it.

A fixation above the contract's quantity stays after the extra load is undone, until someone removes it. The receiving capacity counts a contract's free fixations only up to what is left of the quantity, oldest first.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `product_not_grain` | 422 | A lousa e os contratos são só para produtos da categoria Grão. | a board price, contract, or purchase of a product outside `Grain` |
| `harvest_crop_mismatch` | 422 | A safra é de outra cultura, não da cultura do produto. | a contract or purchase with a harvest of another crop |
| `contract_closed` | 422 | O contrato está encerrado e não recebe novas entregas, fixações ou ligações. | allocating a purchase or sale to, or fixing, a closed contract |
| `contract_mismatch` | 422 | O contrato não é deste parceiro e deste produto, ou não é do tipo desta operação. | allocating a purchase or sale to a contract of another partner (for a sale, one that is neither the principal nor an additional buyer), product, or kind |
| `contract_harvest_mismatch` | 422 | A safra da compra ou da venda não é a safra do contrato. | allocating a purchase or sale of another harvest, or sem safra |
| `contract_in_use` | 422 | O contrato já tem compras, vendas ou fixações: o preço, o adicional, a modalidade de pagamento e a safra não mudam mais. / O contrato já tem compras, vendas ou fixações e não pode ser removido. / O contrato tem uma cobrança da diferença e não pode ser removido. / O contrato tem adiantamento e não pode ser removido. Estorne o adiantamento antes. | contract `update` of the terms, or `remove`, after a purchase, an active allocation of a sale not `Canceled`, or a fixation; `remove` while the charge of its difference is live |
| `contract_advance_unavailable` | 422 | O adiantamento de contrato ainda não está disponível. | advance `register` while the switch is off |
| `advance_above_contract` | 422 | Este adiantamento passa em R$ 10.000,00 o que falta do contrato. Confirme para registrar assim. | advance `register` above what the contract is still worth, without the confirmation |
| `contract_advance_in_use` | 422 | Desfaça os abatimentos e as devoluções deste adiantamento antes. | advance `reverse` with a live move |
| `contract_advance_reversed` | 422 | Esse adiantamento já foi estornado. | advance `reverse` again |
| `contract_linked` | 422 | A safra não pode mudar enquanto o contrato tem ligações com outros contratos. / Um contrato ligado a outros não pode passar a ser por valor. | contract `update` of the harvest while it has links, or from a quantity to a value |
| `contract_quantity_below_used` | 422 | A quantidade não pode ficar abaixo do que já foi entregue, fixado ou ligado. / O valor não pode ficar abaixo do que já foi entregue. | contract `update` of the quantity below what is delivered, fixed, or linked, or of the value below what is delivered |
| `contract_nothing_missing` | 422 | Não falta nada neste contrato. | tolerating the difference of a contract with nothing missing |
| `contract_shortfall_unavailable` | 422 | A diferença de um contrato de venda ainda não pode ser cobrada aqui. | contract `close` of a sale contract with a `charge` |
| `contract_by_value_unavailable` | 422 | Contrato por valor ainda não pode ser registrado nem alterado. | contract `register` or `update` by value while the switch is off |
| `fixation_not_allowed` | 422 | Num contrato de compra, cada fixação é uma compra: registre a compra pelo contrato. / Só contratos de venda a fixar recebem fixações. | fixation `register` on a purchase contract or a fixed sale contract, or on one by value |
| `fixation_exceeds_contract` | 422 | As fixações passam da quantidade do contrato e do que já foi entregue. | fixation `register` past the contract's quantity and what was delivered on it |
| `contracts_not_linkable` | 422 | Só é possível ligar contratos abertos do mesmo produto e da mesma safra. | contract link `register` of contracts that aren't an open sale and an open purchase contract of the same product and harvest, or with one by value |
| `link_exceeds_contract` | 422 | A quantidade ligada passa do que o contrato ainda tem livre. | contract link `register` or `update` past a contract's quantity |
| `contract_link_exists` | 409 | Esses contratos já estão ligados. Altere a quantidade da ligação. | contract link `register` of a pair already linked |
| `barter_several_buyers` | 422 | A troca ainda não aceita mais de um comprador. | additional buyers on a contract with a barter part, or a barter part on a contract with additional buyers |
| `contract_buyer_in_use` | 422 | Este comprador já tem entregas neste contrato. | contract `update` removing an additional buyer that a sale of the contract, not canceled, names |
| `contract_number_in_use` | 409 | Já existe um contrato de {compra\|venda} com o número {número}. | contract `register` or `update` with the number of another contract of the same kind, not removed |
| `contract_number_in_use` | 409 | Já existe um contrato de {compra\|venda} com o número {número}. Mude o número dele antes de trazer este de volta. | contract `restore`, when its number was taken meanwhile |
| `contract_partner_removed` | 422 | O cadastro de um parceiro deste contrato foi removido, por isso o contrato não pode voltar. Cadastre o parceiro de novo, se precisar, e digite o contrato outra vez. | contract `restore`, when its partner or one of its additional buyers was removed meanwhile; before the number is checked |

## Tables

| Table | Description |
|---|---|
| `finance.contracts` | contracts; with `version`; `number` nullable (no backfill), unique `(company_id, kind, lower(number))` among those not removed where it is set; `agreed_value` nullable (#149): `CHECK` exactly one of `quantity` and `agreed_value`, and `board_price` only in a sale contract with a value; the down migration refuses while a contract without a quantity exists; `removed_by`, `removal_reason` (`CHECK` 10 to 10,000 characters; the down migration refuses while one exists) and `removal_seen_at`, empty while it isn't removed; `former_partner_ids` nullable: who left it without a row (`PartnerPurged` in `docs/integration.md`; the down migration refuses while one exists); six nullable `shortfall_*` columns (#148), all empty or, on a closed contract, a whole `ContractShortfall`: `CHECK`, and the down migration refuses while a charge exists; `CHECK` constraints tying `price_per_sack` and `premium` to `pricing`, `on_fixation` to `to_be_fixed`, and `payment_term_days` and `payment_due_on` to `payment_modality` |
| `finance.fixations` | fixations |
| `finance.contract_links` | links between a sale contract and a purchase contract; unique `(sale_contract_id, purchase_contract_id)`; index on `purchase_contract_id` |
| `finance.contract_advances` | the advances (`20270225100000`): `contract_id`, `transaction_id` (unique among the live ones), `linked`, `amount` (greater than 0), `notes`, `created_by`, `created_at`, and `reversed_by`, `reversed_at`, `reversal_reason` |
| `finance.contract_advance_moves` | what was deducted and returned of each advance (same migration): `contract_advance_id`, either `offset_id` or `transaction_id`, `amount`, `moved_on`, `created_by`, `created_at`, and the reversal |
| `finance.contract_buyers` | a sale contract's additional buyers (ADR 0012); primary key `(contract_id, partner_id)`, foreign key to `finance.contracts`; `company_id` from the aggregate; index `(company_id, partner_id)`; the down migration refuses while it has rows |
| `finance.barter_purchases` | a contract's barter part (ADR 0003); primary key `input_purchase_id` (one contract per input purchase); index on `contract_id`; a company purge deletes it and `finance.offsets` right after the settlements; the down migration refuses while either has rows |
