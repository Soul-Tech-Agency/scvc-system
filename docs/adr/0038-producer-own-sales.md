# ADR 0038: A partner's own sale delivered from his balance (contracts 045 and 036): retiring the company contract, linking the withdrawals to the buyer, and the settlement with the cerealista

**Status:** **Decided by the user (2026-12-01 18:20, America/Sao_Paulo)**, reviews pending (Database Architect, Code Reviewer + QA [Security]); nothing built. Proposed the same day at `0b52b46b`. Software Architect. Track **Full** (money, a change to production rows, migrations).

- **Delta 2 (2026-12-01, review round 2 on `0b52b46b`, DBA and Code Reviewer + QA [Security]):** the partner contract pointed to is protected and indexed (DBA M3, CR M2); reclassify also needs `partner_contract:read` and gives no existence oracle (CR M3); the `CHECK`s and the migration written out (DBA L1, L2, CR L5); undo's history lives in the audit (DBA L3); which readers of a removed contract change, the signed copies' read path included (DBA L4, CR L3, CR L4); any active brokerage refuses (DBA L5); purge, counts and export (CR L6); `remove`'s regression test (CR I1); the title filter behind `partner_contract:read` (CR I2, already in Delta 1).
- **Delta 1 (2026-12-01, the user's answers 13-18, `docs/delivery/decisions.md` entry 18:20):** reclassification of 045 and 036 approved (R-d), with the explicit approval to change those two production contracts; they are **not** closed meanwhile. Magno Filho is a registered sócio, so **both** use the partner contract as built (ADR 0019, L-a); the widening to "Venda do produtor" (L-b) is **not** built, kept in the backlog for a future non-sócio case. The settlement is a manual title linked to the partner contract (S-a, `titles.partner_contract_id`); its exact form waits for the accountant. Sócio withdrawals fee-free is company policy, a **separate delivery** with its own spec (pointer only, section 4). No harvest closing exists. Production facts of the two contracts folded in (Context).
- **Source:** `docs/delivery/decisions.md`, entries "2026-12-01 17:40" (A, accountant list item 3) and "18:20"; ADR 0037 section 6 (045 and 036 are not option (a)); ADR 0019 (partner contracts); ADR 0034 D15 (withdrawal fee waiver).
- **Module docs read:** `backend/crates/finance/CLAUDE.md`, `docs/contracts.md`, `docs/contract-attachments.md`, `docs/partner-contracts.md`, `docs/purchases-sales-withdrawals.md`, `docs/stock-and-pricing.md`, `docs/titles-and-settlements.md`, `docs/harvest-position.md`, `docs/receiving-capacity.md`, `docs/board-price-and-settings.md`, `backend/crates/inventory/CLAUDE.md` (Pending 1), `backend/docs/production-data.md` rules as quoted in the root `CLAUDE.md`.

## Context

**The cases (user, 2026-12-01 17:40 and 18:20).**

| | Contract 045/2026 | Contract 036/2026 |
|---|---|---|
| Buyer | Exemplagro Comércio de Cereais Ltda | Nutrimel Nutrição Animal Ltda |
| Who sold | Magno (sócio), directly, in his name | Magno Filho (sócio), in his name (contract and invoice), **with the cerealista's money** (the company's name could not be used) |
| The grain | Magno's balance, stored at the cerealista | Magno Filho's balance |
| The tickets | stay Magno's withdrawals, not converted | stay Magno Filho's withdrawals, not converted |
| Money | not the company's | the economic result is the cerealista's: a settlement between Magno Filho and the cerealista, recorded apart and traceably (note "venda Nutrimel CTR9006"); its form waits for the accountant |

**Production facts** (read-only by the Maestro through the SCVC assistant, `finance_contract_list`, 2026-12-01 ~18:30; the user allowed the read, answer 17):

| | 045/2026 | 036/2026 |
|---|---|---|
| id | `0196000d-0000-7000-8000-0000000000d5` | `0196000e-0000-7000-8000-0000000000e5` |
| Kind, product, harvest | sale, Milho, "Milho safrinha 2026" | sale, Milho, "Milho safrinha 2026" |
| Quantity, price | 240,000,000 g (4,000 sc), R$ 58,00/sc fixed | 90,000,000 g (1,500 sc), R$ 60,00/sc fixed |
| Payment, delivery | term 0 days; 2026-08-25..2026-09-05 | due 2026-11-25; 2026-10-26..2026-11-25 |
| State | open, signed, delivered 0, covered 0, no brokerage, no barter, not removed | the same |
| Notes | "Planilha: EXEMPLAGRO-I. R$97.480,25 (Positivo). Recebimento à vista (PIX) a cada carga, conforme aba SAÍDA." | "Planilha: CTR9006/2026" |

Nothing delivered, fixed, linked, brokered or bartered: the reclassification's refusals (section 1) do not apply to either. Both are **signed** (signed copies exist and are kept). The withdrawals of Magno and Magno Filho were **not** read in this session (no SCVC assistant tool was available to the Architect); the task that registers the partner contracts reads them (section 5, step 1).

Both contracts today inflate the contracts totals (`contracted`, `to_move`), the harvest position's `to_deliver` and `uncovered`, and the receiving capacity's contracts to deliver: 5,500 sc of Milho safrinha 2026 to deliver that the company will never deliver.

**Facts from the code and docs.**

1. **`contract remove` destroys history.** `ContractRemoveUseCase` (`backend/crates/finance/src/application/usecases/contract/remove.rs`, lines 73-110) sets `deleted_at`, but in the same transaction **hard-deletes the contract links**, **removes the brokerages, commissions and their payables** (`remove_brokerages`), and marks every signed copy removed and **deletes its files from the bucket after the commit**, "no trash and no way back" (`docs/contract-attachments.md`, Removal). It records no reason.
2. **`contract close`** sets `closed_at` only; a closed contract still counts in the totals' `closed.*.contracted`, the list, `contratos.csv` and the assistant as a company sale contract.
3. **Every read of company figures already filters `deleted_at IS NULL`** (`contract_repository.rs` lines 38, 265, 527; the totals' aggregate, the harvest position, the coverage, the receiving capacity). Some other readers don't, on purpose, and none puts a removed contract back in a figure: `contratos.csv` (`export/mod.rs` ~696, history), `totals` (`contract_repository.rs` 348), the sale's contract buyers (`queries.rs` 110-116, history), `next-number` (174, removed numbers held). The signed-copy reads do filter it (`contract_attachment_repository.rs` 170-179, `ContractGone`) (rev2 CR L3, DBA L4).
4. **Partner contracts are built** (ADR 0019): S1a, S1b (withdrawal link, reversal unlink, linkable read, harvest position section; commits `22cd1cf6`, `8f5d8270`) and S1c (attachments, `usecases/partner_contract/attachment/`). `docs/partner-contracts.md` still lists S1b and S1c under "Pending": **for the PO**, stale. A partner contract counts in no company figure, creates no title (test `partner_contract_writes_never_create_a_title`), and its seller must be a current sócio at register: Magno and Magno Filho are (answer 14).
5. **Manual titles already carry optional links**: `purchase_request_id`, `fiscal_invoice_id`, `planting_id` (`docs/titles-and-settlements.md`, Title).

### Partner withdrawals and the fee (confirmed against the code)

**Not exempt today.** `movement/apply.rs` lines 209-253 charge `drying_cleaning_fee_per_sack` on every exit from a producer's balance, a sócio's included; the only exception is ADR 0034's service-contract waiver; no line reads `settings_shareholders`. Docs: `docs/stock-and-pricing.md` step 4; `docs/purchases-sales-withdrawals.md` lines 11 and 61; `docs/harvest-position.md` line 10; ADR 0019 Context and Decision 3 (AC-8). The storage fee is not built for anyone (#24, `inventory` Pending 1); cleaning and drying at receipt are charged only to service-contract clients (ADR 0034); the drying and cleaning fee **is** the withdrawal fee. Today the office removes it by hand (`POST /withdrawals/{id}/cancel` or `fee_per_sack` 0). The user's policy (answer 16) is a separate delivery (section 4).

## 1. Retiring 045 and 036: "Reclassificar como venda do produtor" (R-d, decided)

A new usecase `ReclassifyContractUseCase`, `POST /contracts/{id}/reclassify`, body `{ version, reason, partner_contract_id }`:

- **Who** (rev2 CR M3): the owner, or a member with `contract:delete` **and** `partner_contract:read` (`contract:*` and `partner_contract:*` grant nothing on each other's records, ADR 0019); otherwise 403 before the body is read. A `partner_contract_id` that doesn't exist, is removed, or is another company's answers the same 404 `not_found`, so the route is no oracle on partner contracts.

- **Out of every company figure through the existing filter:** it sets `deleted_at` (fact 3), so the totals, coverage, harvest position, receiving capacity, `contract:read` lists, the assistant and every future read leave it out with no new filter.
- **Keeps what `remove` deletes:** it does **not** delete links, brokerages, commissions or signed copies. It is **refused** while the contract has allocations of purchases or sales not `Canceled`, fixations, contract links, **any active brokerage** (`ended_at IS NULL`, with or without commissions; the user ends it first; rev2 DBA L5), or barter input purchases (422 `contract_reclassify_blocked`, "O contrato tem {entregas | fixações | ligações | corretagem | troca}: resolva antes de reclassificar.", listing each). 045 and 036 have none (Context).
- **The target:** `partner_contract_id` must be a partner contract of the company, not removed, of the **same product**, whose buyer is the contract's buyer (principal) (422 `invalid` on `partner_contract_id`, "A venda do sócio deve ser do mesmo produto e do mesmo comprador."). The harvest and quantity are not compared (the sócio's sale may differ).
- **New nullable columns on `finance.contracts`** (additive, no backfill, existing rows untouched): `removal_kind TEXT` (`'removed'` written by `remove` from then on, `'reclassified'` by this usecase; `NULL` for older removals), `removal_reason TEXT` (1..500 trimmed, personal in the audit), `removed_by UUID`, `reclassified_to_partner_contract_id UUID` with a composite FK `(reclassified_to_partner_contract_id, company_id)` → `finance.partner_contracts (id, company_id)`. Named `CHECK`s: `contracts_removal_kind_check (removal_kind IN ('removed', 'reclassified'))`, `contracts_removal_kind_deleted_check (removal_kind IS NULL OR deleted_at IS NOT NULL)`, `contracts_reclassified_check (removal_kind IS DISTINCT FROM 'reclassified' OR (removal_reason IS NOT NULL AND reclassified_to_partner_contract_id IS NOT NULL))`, `contracts_removal_reason_length_check (removal_reason IS NULL OR char_length(removal_reason) BETWEEN 1 AND 500)`, `contracts_removed_by_check (removal_kind IS NULL OR removed_by IS NOT NULL)`, `contracts_reclassified_target_check (reclassified_to_partner_contract_id IS NULL OR removal_kind = 'reclassified')` (rev2 DBA L1). Index `contracts_reclassified_to_idx (reclassified_to_partner_contract_id) WHERE reclassified_to_partner_contract_id IS NOT NULL` (rev2 DBA M3).
- **The partner contract pointed to is protected** (rev2 DBA M3, CR M2): ADR 0019's `remove` (`usecases/partner_contract/remove.rs`, today refused only with loads, a soft delete that deletes its attachments' files) is refused while a contract not undone points to it (`reclassified_to_partner_contract_id`) or a title not removed names it (section 3): 422 `partner_contract_in_use` (text by the PO; proposed "Esta venda do sócio está ligada a um contrato da empresa reclassificado ou a uma conta: não pode ser removida."). So the pointer never reaches a removed record; the contract's `get` still answers `reclassified_to` with `removed: true` if one ever does (defensive, for rows changed outside the API).
- **Still readable as history:** `GET /contracts/{id}` of a reclassified contract answers 200 read-only (`status: "reclassified"`, `removal_reason`, `reclassified_to: { id, number, label }` only for a caller with `partner_contract:read`, `null` otherwise), with its signed copies viewable; every write answers 404 as for a removed contract.
- **Readers that change for a reclassified contract** (rev2 DBA L4, CR L4), each with a test in B1: `GET /contracts/{id}` (reads it with `deleted_at` when `removal_kind = 'reclassified'`); the signed copies' **list, view and download** (`contract_attachment/get_file.rs` 76 and the attachment repository's `ContractGone` at 170-179 accept a reclassified parent); their **send and remove** keep answering 404 (`send.rs` 303); `GET /contracts?status=reclassified`; `contratos.csv`. Every reader of company figures stays as it is (fact 3). `GET /contracts?status=reclassified` lists them (not in the default list). `contratos.csv` gains `situação` and `motivo da remoção` (removed contracts are already history rows of the export, `docs/contracts.md` line 112).
- **The number** stays held: never suggested again (`docs/contracts.md`, Contract number); a typed number may repeat it, as for any removed contract.
- **Harvest closings:** none exists (answer 18); a future closing reads the live figures, already without them.
- **Undo:** `POST /contracts/{id}/reclassify/undo` (owner only), while its number is still free among contracts not removed (`contracts_number_key` is partial on `deleted_at IS NULL`, 409 `contract_number_in_use` otherwise); clears `deleted_at` and the four columns; audited. The change is reversible. **The reclassification's reason, author and pointer then survive only in the audit** (`finance.contract.reclassify` and `.reclassify_undo`, before and after); `contratos.csv` shows the current state only (rev2 DBA L3).
- **`remove` from then on** writes `removal_kind = 'removed'` and `removed_by`; B1 tests that everything else of `remove` is unchanged (rev2 CR I1).
- **Audit:** `finance.contract.reclassify` / `.reclassify_undo`, before and after, the reason (personal) and the partner contract; `subject_ids` the buyer and the sócio.
- **Assistant:** `finance_contract_reclassify` `write_s` (alone in its batch), preview "Contrato {nº} de {comprador}: sai dos contratos da empresa e passa a ser a venda do sócio {vendedor}, contrato de sócio {nº}. Motivo: {motivo}."
- **Migration** (`finance`, B1; rev2 DBA L2): `SET LOCAL lock_timeout = '5s'`; `ALTER TABLE finance.contracts ADD COLUMN removal_kind TEXT, ADD COLUMN removal_reason TEXT, ADD COLUMN removed_by UUID, ADD COLUMN reclassified_to_partner_contract_id UUID` (catalog only); the five `CHECK`s and the composite FK `ADD … NOT VALID`; the partial index; then a second migration `VALIDATE`s them. No backfill: older removals keep `removal_kind NULL`. **Down:** refuses while a row has `removal_kind = 'reclassified'`; then drops what the up added.
- **Purge, counts, export** (rev2 CR L6): the purge deletes `titles` and `contracts` before `partner_contracts` (`company_data_repository.rs` 56, 74, 83), so both new FKs fit the current order unchanged; `CompanyFinanceCounts` needs no new count (no new table); `contratos.csv` gains `situação`, `tipo de remoção`, `motivo da remoção`, `removido por`, `contrato de sócio` (its id); `titulos.csv` gains `partner_contract_id` (section 3); `backend/crates/data_export/docs/contents-and-format.md` by the integration task.
- **Production data:** the migration adds nullable columns only. The two contracts change only through this usecase, run once each when it is built, audited and reversible. **The user's explicit approval is recorded** (2026-12-01 18:20, answer 13); **do not close them meanwhile** (same answer).

**Rejected:** closing (R-a: still a company contract in the totals' closed side and the lists; and the user said not to); the existing `remove` (R-b: deletes links, brokerages and the signed-copy files, no reason); a status read as a second filter (R-c: one forgotten filter puts the contract back in the company's figures, ADR 0019 Decision 1's reason).

## 2. Linking the withdrawals to the buyer: the partner contract as built (L-a, decided)

For **both** cases, with no code (ADR 0019, built): register a "Contrato de sócio" per case and link the sócio's withdrawals to it.

| | 045 | 036 |
|---|---|---|
| Seller | Magno | Magno Filho |
| Buyer | Exemplagro Comércio de Cereais Ltda | Nutrimel Nutrição Animal Ltda |
| Product, harvest | Milho, Milho safrinha 2026 | Milho, Milho safrinha 2026 |
| Quantity, price, period | from 045: 4,000 sc, R$ 58,00/sc, 2026-08-25..2026-09-05 | from 036: 1,500 sc, R$ 60,00/sc, 2026-10-26..2026-11-25 |
| Number (own sequence) | the suggestion, or a typed reference (the user's choice) | the suggestion, or "CTR9006/2026" typed |
| Notes | a reference to company contract 045/2026 | a reference to company contract 036/2026 and "venda Nutrimel CTR9006" |
| Attachments | the sócio's note and, if wanted, the signed copy uploaded again (the company contract keeps its own) | the same |

- The loads: `PUT /withdrawals/{id}/partner-contract` for each of the sócio's withdrawals that went to that buyer (identified by the office from the tickets; a load of another harvest is allowed, ADR 0019 AC-11). The partner contract's `delivered` then sums them, and the harvest position shows them in the partner section, never in a company figure.
- Its fee: the link doesn't touch it (AC-8); a fee charged on these withdrawals is removed by hand as today, until the policy of section 4 is built.
- **Rejected for now:** L-b, widening the partner contract to "Venda do produtor" for any producer (not needed: Magno Filho is a sócio; **backlog** for a future non-sócio case, answer 14); L-c, a new aggregate (duplicates ADR 0019); L-d, a free-text note on the withdrawal (nothing a report can sum).

## 3. Magno Filho's settlement with the cerealista: a manual title linked to the partner contract (S-a, decided; form pending the accountant)

- **`finance.titles.partner_contract_id UUID NULL`**, composite FK `(partner_contract_id, company_id)` → `finance.partner_contracts (id, company_id)`, `CHECK titles_partner_contract_manual_check (partner_contract_id IS NULL OR origin = 'manual')`, index `titles_partner_contract_idx (company_id, partner_contract_id) WHERE partner_contract_id IS NOT NULL` (serves `GET /titles?partner_contract_id=`, `settlement_titles` and the `partner_contract_in_use` check; rev2 DBA M3). **Migration** (B2; rev2 CR L5, DBA L2): as `20261109100000_add_titles_fiscal_invoice`: `SET LOCAL lock_timeout = '5s'`, `ADD COLUMN` (catalog only), the `CHECK` and the FK `NOT VALID`, the index, then `VALIDATE` in a second migration. Down: refuses while any title has it set. The fourth optional link of a manual title (fact 5).
- **Set** by title `register` and `update` (with `title:create` / `title:update` **and** `partner_contract:update`); only on a manual title (`invalid` on `partner_contract_id` otherwise); only when the title's partner is the partner contract's seller (422 `invalid` on `partner_contract_id`, "A conta deve ser do vendedor desta venda."); cleared with `null` only while the title has no settlement. A removed partner contract can't be named; a partner contract with a linked title can't be removed (the same `partner_contract_in_use` refusal as section 1).
- **The form the accountant fills:** kind (a receber or a pagar, or one of each), partner Magno Filho, category (the user's), description ("venda Nutrimel CTR9006"), installments and due dates, documents (ADR 0016). Several titles per partner contract are allowed. Nothing in the rule fixes the direction, the amount or the category.
- **Traceability:** title → partner contract → its linked withdrawals → tickets. The partner contract's `get` gains `settlement_titles: [{ id, kind, amount, open_amount, status }]` (only with `title:read`; `null` otherwise); the title answers `partner_contract: { id, number, label }` only with `partner_contract:read` (`null` otherwise); `GET /titles?partner_contract_id=` only for a caller with `partner_contract:read` (403 otherwise, as `GET /withdrawals?partner_contract_id=`).
- **ADR 0019's "no money" holds:** no partner-contract write creates or touches a title; the test `partner_contract_writes_never_create_a_title` stays.
- **Company figures:** an ordinary manual title (cash flow, report by category, receiving capacity). Whether to leave it out of any report is the accountant's.
- **Audit:** `finance.title.register` / `.update` carry `partner_contract_id`; export `titulos.csv` gains it.
- **Until built:** a manual title with the reference in its description (S-b); B2 lets the user link it later through `update`.
- The same link serves Magno (045) if a settlement is ever needed there; none is expected (not the company's money).

## 4. Sócio withdrawals fee-free: a separate delivery (pointer only)

Company policy (answer 16): a sócio's withdrawals pay no fee. **Not part of this ADR.** It changes step 4 of `docs/stock-and-pricing.md` (today the fee is charged and removed by hand) and gets its own spec (PO) and design, next to ADR 0034 D15's waiver. Points that spec will face: the sócio list at the withdrawal's date vs today; recording why a withdrawal is fee 0; the withdrawals already charged (Magno's and Magno Filho's included); a sócio who is also a service client.

## 5. Order and slices (each ≤ 1 day, Full track)

1. **Now, no code (the office, with the Maestro):** read Magno's and Magno Filho's withdrawals in production (allowed, answer 17); register the two partner contracts (section 2) and link the loads; remove by hand any fee charged on them, as today; register the 036 settlement as a manual title with the reference in its text when the accountant answers. **Do not close 045 or 036.**
2. Slices:

| # | Who | What |
|---|---|---|
| P0 | `product-owner` | the rules into `docs/contracts.md` (reclassification), `docs/titles-and-settlements.md` and `docs/partner-contracts.md` (the title link, `partner_contract_in_use`; S1b and S1c no longer pending); texts; L-b into the backlog |
| B1 | `backend-dev` (`Owns: finance`) | section 1: migration (nullable columns, FK, `CHECK`s; down refuses while a row has `removal_kind = 'reclassified'`), usecase and undo, refusals, read-only get and list filter, audit, export columns, `partner_contract_in_use` on partner `remove` |
| B2 | `backend-dev` (`Owns: finance`) | section 3: `titles.partner_contract_id` (migration; down refuses while set), checks, reads and filter, audit, export |
| B3 | `backend-dev` (Integration) | `openapi.json`, `schema.ts`, `assistant-operations.txt` (`finance_contract_reclassify` `write_s`, its enricher) |
| F1 | `frontend-dev` | the reclassify dialog (reason, partner contract picker) and the read-only contract with its pointer |
| F2 | `frontend-dev` | the partner-contract link on the manual title form and the settlement titles on the partner contract |
| — | `backend-qa`, `frontend-qa`, `security-qa` (the pointers' visibility across `contract:*`, `partner_contract:*`, `title:*`) | |

3. **After release:** reclassify 045 into Magno's partner contract and 036 into Magno Filho's (approved, answer 13); check the Milho safrinha 2026 `to_deliver` drops by 5,500 sc and nothing else changes.

## 6. Risks

- **R-1 A wrong reclassification.** Refusals, the target check, the reason, the audit and the owner-only undo.
- **R-2 Readers of removed contracts.** The list of readers that change is in section 1 (rev2 DBA L4, CR L3/L4); B1's QA still greps every `deleted_at` reader and the audit screen shows the new action.
- **R-3 Visibility crossing.** Every pointer between company contracts, partner contracts and titles is shown only with the other side's read permission (ADR 0019 AC-27, AC-31).
- **R-4 The accountant's answer.** The title takes any direction and category; a fiscal note (retorno de depósito, venda à ordem) is `fiscal`'s pending work, not this ADR.

## Questions for the user

Answered 2026-12-01 18:20 (13-18): Q-1 reclassify, approved for production, don't close meanwhile; Q-2 Magno Filho is a sócio, partner contract as built, no widening; Q-3 the settlement as a manual title linked to the partner contract; Q-5 fee-free sócio withdrawals, separate delivery; Q-6 the production read allowed; Q-7 no closings exist.

**Still with the accountant** (accountant list item 3): the settlement's direction, amount, category and whether it stays out of any report. Nothing to build waits for it.
