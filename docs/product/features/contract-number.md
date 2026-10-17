# Contract number

**Status:** ready · **Modules:** `finance` (contracts) · **Company kinds:** `Farm`, `GrainMerchant` (as `finance`) · **Order:** in `finance` after #26, together with #28 and #29

Rules: [finance, Contract](../../../backend/crates/finance/docs/contracts.md#contract), [Contract number](../../../backend/crates/finance/docs/contracts.md#contract-number), [Contract usecases](../../../backend/crates/finance/docs/contracts.md#usecases), [Routes](../../../backend/crates/finance/docs/contracts.md#routes), [Errors](../../../backend/crates/finance/docs/contracts.md#errors), [Tables](../../../backend/crates/finance/docs/contracts.md#tables).

## Problem

The user's contracts have numbers ("004/2026"), and their sales sheet has a column for it, but the system's contracts have none: a contract is found only by its partner, product, and harvest, and the screens (commissions, links, purchases, and sales of a contract) can't name it the way the office does. The user chose: the system suggests the next number, sequential per year, and the user can change it by hand, e.g., to use the buyer's number.

## Decisions

| Topic | Decision | Who | Why |
|---|---|---|---|
| Suggested and editable | the system suggests the next number; the user may type another | the user (option c) | |
| Format | `NNN/AAAA`, at least 3 digits (`004/2026`) | the user (their format) | |
| Sequences | one per kind (purchase, sale) and year | proposed | purchase and sale contracts are two books, and sale contracts often take the buyer's number; a shared sequence would make those collide more |
| Year | the year of the registration, in Brasília time | proposed | contracts have no signing date |
| The next number | the highest in the system's format of that kind and year, removed contracts included, plus 1; a typed number in that format counts for the year it carries; only sequences of 3 to 18 digits count | proposed | a removed contract's number is never suggested again; typing `010/2026` moves the sequence. Renumbering a live contract away from the format (`010/2026` to `CT-9`) frees `010/2026`, which may be suggested again: no contract holds it (decided after the build) |
| Uniqueness | per company and kind, among contracts not removed, without case | proposed | |
| A typed number that collides | 409 `contract_number_in_use`; nothing is renumbered by itself | proposed | the user knows which number is right |
| Two contracts registered at once | the server assigns the suggestion when saving, under a lock per company, kind, and year | proposed | consecutive numbers, never a collision on the suggestion |
| Changing it later | any time, also on a closed contract | proposed | a contract is renumbered to the buyer's number after it is signed |
| Contracts already in production | no backfill: the column is added nullable, and they show "sem número" until the user types their real number | proposed | their real numbers are on paper; a generated one would contradict them; additive only |
| Personal data | no: a document's number, unmarked in the audit, like an input purchase's `invoice_number` | proposed | |

## User stories

- As a grain trader, I want each new contract numbered as we do on paper, without typing it, so that the office and the system speak of the same contract.
- As a grain trader, I want to replace the suggested number with the buyer's, so that I find the contract by the number he uses.
- As a financial clerk, I want to see the contract's number on purchases, sales, links, and commissions, and to find a contract by it, so that I match the system with the paper.
- As an owner, I want to give the contracts already registered their real numbers, so that the sequence continues from them.

## Acceptance criteria

- **AC-1** Given no sale contract numbered in 2026, when a sale contract is registered without `number` on 10/03/2026, then it gets `001/2026`; the next one gets `002/2026` ([Contract number](../../../backend/crates/finance/docs/contracts.md#contract-number)).
- **AC-2** Given sale contracts up to `004/2026` and purchase contracts up to `011/2026`, then `GET /contracts/next-number?kind=sale` answers `005/2026` and `kind=purchase` answers `012/2026`.
- **AC-3** Given a sale contract registered with the typed number `CT-7781`, then it keeps it, and the sale sequence doesn't move; one typed `010/2026` makes the next suggestion `011/2026`.
- **AC-4** Given a sale contract `004/2026` not removed, when another sale contract is registered or updated with `004/2026` (or ` 004/2026 `), then 409 `contract_number_in_use` ("Já existe um contrato de venda com o número 004/2026."); a purchase contract `004/2026` is accepted.
- **AC-5** Given sale contract `004/2026` removed, then a new contract may type `004/2026`, but the suggestion never returns to it.
- **AC-6** Given two sale contracts registered at the same moment without `number`, then they get two consecutive numbers.
- **AC-7** Given the first contract registered on 01/01/2027 at 00:30 in Brasília time, then its number is `001/2027`.
- **AC-8** Given a closed contract, when the user changes its number, then it changes, with the same rules; a number empty, past 30 characters, or with a control character answers 422 `invalid` on `number`; `null` isn't accepted once a contract has one.
- **AC-9** Given the contracts in production at release, then they have no number ("sem número") and nothing else changes; when the user types `003/2026` on one of them, the next suggestion of that kind in 2026 is at least `004/2026` ([production data](../../../backend/docs/production-data.md)).
- **AC-10** A contract carries `number`; a purchase or sale carries `contract_number`, as a commission does; a link carries both contracts' numbers; `GET /contracts?number=004/2026` finds it ([Routes](../../../backend/crates/finance/docs/contracts.md#routes)).
- **AC-11** The data export's `contratos.csv` has the number; the audit doesn't mark it as personal data ([Audit](../../../backend/crates/finance/docs/integration.md#audit)).

## Out of scope

- Prefixes or formats chosen per company (e.g., `CV-004/2026`).
- Printing the contract with its number (the contract document, later).

## Notes for the team

- Additive only: `finance.contracts.number` nullable, without a backfill. Its unique index, `(company_id, kind, lower(number))` among contracts not removed where `number` is set, covers no existing row (they are all `NULL`), so it narrows nothing; the migration still proves it with its `DO` block ([production data](../../../backend/docs/production-data.md)).
