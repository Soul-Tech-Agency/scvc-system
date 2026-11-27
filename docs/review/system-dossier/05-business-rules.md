# 05 — Business rules checklist

Scope: the rules below, checked against the **production lineage** (`origin/main` = `build/first-round`, commit `ed520ad6`). Paths are relative to the repository root. Branch notes ("IN PROGRESS") read the refs without checking them out. Decisions come from `docs/delivery/decisions.md` on `origin/agent/w192` (latest). Some 2026-11-27 decisions are decided but not built yet.

Verdicts: **IMPLEMENTED** (code enforces it), **PARTIAL** (part of it is enforced, or only the screens enforce it), **NOT IMPLEMENTED** (no code for it; at most it depends on data entry), **CONTRADICTED BY CODE** (production does something different).

This is a read-only review. No code, migration, build, or test was run.

## Verdict table

| # | Rule | Verdict | Where (production) | Test that proves the production behaviour |
|---|---|---|---|---|
| R1 | Funrural only on Cerealista grain purchases that have an NF; "S/ Nota" means no Funrural | **CONTRADICTED BY CODE** | `backend/crates/finance/src/application/usecases/withholding.rs` `choose_taxes`; `backend/crates/finance/docs/withholdings.md` ("Nothing else decides it") | `purchase/register.rs` `the_funrural_is_withheld_by_default_and_the_producer_payable_is_the_net`, `a_producer_on_payroll_has_nothing_withheld_unless_the_request_names_the_tax`, `an_empty_list_withholds_nothing` |
| R2 | Funrural competence month = issue date of the linked NF (fallback: purchase date) | **CONTRADICTED BY CODE** (production always uses the purchase date) | `withholding.rs` `month_changes` / `month_payable` → `first_of_month(purchased_on)`; `enterprise/entities/monthly_withholding.rs` | `purchase/register.rs` `the_month_payable_grows_with_each_purchase_and_the_next_month_starts_its_own` |
| R3 | Importing an NF-e never moves stock on its own | **IMPLEMENTED** | `backend/crates/fiscal` (no `inventory` dependency; publishes only `ActionPerformed`/`FiscalNoteChanged`); `inventory/src/infra/events/mod.rs` (no fiscal subscriber); `finance/docs/titles-from-fiscal-notes.md` | `fiscal/src/application/usecases/import/tests.rs` `import_and_restore_publish_no_stock_event` |
| R4 | Negative producer balances are allowed (a warning, never a block) | **IMPLEMENTED** (manual moves and purchases ask for a confirmation) | `inventory/src/enterprise/stock_policy.rs` `negative_policy`, `balance_may_go_negative`; `finance` purchase `confirm_negative_balance` | `post_ticket_stock.rs` `a_producers_exit_without_enough_anywhere_goes_negative_on_the_latest_harvest_he_has`; `register_purchase_transfer.rs` `a_purchase_beyond_the_producers_balance_leaves_him_negative`; `stock_policy.rs` `the_company_stock_never_goes_negative` |
| R5 | Withdrawals use up the oldest safra first | **CONTRADICTED BY CODE** (newest started safra first; the user may pick one) | `inventory/src/application/usecases/movement/post_ticket_stock.rs` `harvest()` (sort `Reverse(starts_on)`) | `an_outbound_ticket_comes_out_of_the_latest_started_harvest_with_enough`, `the_harvest_a_user_chose_wins_and_an_exit_carries_the_buyer` |
| R6 | The drying/cleaning fee depends on the grain's condition and is charged at withdrawal | **PARTIAL** (charged at withdrawal, but one flat fee per company) | `finance/src/application/usecases/movement/apply.rs` (`Withdrawal::new`, `settings.drying_cleaning_fee_per_sack()`); `enterprise/entities/settings.rs`; `withdrawal/update.rs` | `movement/apply.rs` `an_exit_from_a_producer_is_a_withdrawal_charged_by_the_fee`, `without_a_fee_the_withdrawal_waits`; `withdrawal/update.rs` `setting_the_fee_values_it_and_creates_then_updates_the_receivable` |
| R7 | Porto Cereais soy is a service (taxa de limpeza), not a purchase or sale | **PARTIAL** (depends on data entry; there is no service model) | no service-contract code on production; the grain stays the client's balance (`inventory`); exits become a `Withdrawal` charging the Settings fee (`apply.rs`) | none for Porto Cereais specifically |
| R8 | Integrada venda-futura NFs are NOT launched; only each remessa is launched as compra de insumos (no payable counted twice) | **NOT IMPLEMENTED** (data entry only) | no "venda futura"/"remessa"/CFOP concept anywhere; `finance/docs/titles-from-fiscal-notes.md` (importing never creates a title); `finance/docs/input-purchases.md` | none |
| R9 | Paulo César Arica's salary is not charged to Cerealista accounts | **NOT IMPLEMENTED** as a code rule (data entry only) | `staff/docs/employees.md` (`company_id` per employee); `staff/docs/salary.md` + `app/src/jobs/salary_launch.rs` (daily launch into the employee's company); `finance/docs/intercompany-payments.md` | none (the name appears nowhere in code, docs, or decisions) |
| R10 | One partner entity can hold several CNPJs | **NOT IMPLEMENTED** (one document per partner; workaround: several buyers on a sale contract) | `party/docs/partners.md` (`document: Option<Document>`, unique per company); `finance/src/enterprise/entities/contract.rs` `set_additional_buyers` | `contract.rs` `a_fixed_sale_contract_takes_up_to_nine_additional_buyers` |
| R11 | Partners can be created without CPF/CNPJ/phone and are flagged for completion | **IMPLEMENTED** | `party/src/enterprise/entities/partner.rs` `missing_fields`, `incomplete`; frontend `features/party/components/incomplete-partners-card.tsx`, `partner-labels.ts` ("Cadastro incompleto") | `partner.rs` `a_partner_without_document_and_phone_is_incomplete_and_keeps_the_kind_given`; `partner/register.rs` `registers_without_document_and_phone_as_an_incomplete_partner`; `infra/http/qa_partner_incomplete_tests.rs` `the_user_flow_incomplete_then_completed` |
| R12 | A bank/caixa account's opening balance can change after transactions exist | **IMPLEMENTED** (owner only once there are transactions) | `finance/src/application/usecases/account/update.rs` `handle` (`has_transactions && opening_changed && !actor.is_owner()` → 403) | `account/update.rs` `ac_25_the_owner_corrects_the_opening_balance_and_every_balance_follows`, `ac_27_only_the_owner_corrects_the_opening_once_there_are_transactions` |
| R13 | Production recalculations run only after an explicit human "pode aplicar" | **PARTIAL** (no automatic money recalculation in the current code; two older data migrations triggered automatic stock reposts at deploy) | `app/src/main.rs` `serve`; `app/src/jobs/*`; `weighing/migrations/20261104120000_add_ticket_negative_balance.up.sql`, `20261115120000_flag_refused_tickets_for_repost.up.sql`; `app/src/jobs/ticket_reposts.rs` | `weighing/src/infra/jobs/mod.rs` (repost job tests); `app/src/jobs/mod.rs` `every_job_has_its_own_lock_key` |

## Notes per rule

### R1 — Funrural only when the purchase has an NF

- **Production:** the taxes on a purchase come only from the request's `withholding_tax_ids`. Without them, they come from the producer's own setting (`finance.producer_withholdings`), or else from the tax's `withheld_by_default` (`choose_taxes` → `WithholdingTax::withheld_for`). `withholdings.md` says it outright: "Nothing else decides it: not the producer's document (CPF or CNPJ), and not a contract."
- `finance.purchases` has no NF field and no "S/ Nota" flag. So a purchase with no note still withholds Funrural when the default or the producer's setting says so. That contradicts the rule.
- **Workaround (data entry):** the clerk sends `withholding_tax_ids: []` on a purchase "S/ Nota" (`an_empty_list_withholds_nothing`). Nothing checks or reminds them.
- **"Cerealista only":** enforced only on the screens. `finance::COMPANY_KINDS = [Farm, GrainMerchant]` (`backend/crates/finance/src/lib.rs`), and use cases never check the company kind (`finance/docs/company-kinds.md`, backlog #59). "Grain only" is enforced: a `Purchase` takes only `Grain` products (`product_not_grain`).
- The rule was not found in `decisions.md` (w192) or in any module doc, as a "S/ Nota" or NF-presence condition. Source: UNKNOWN.
- **IN PROGRESS:** `origin/agent/whf1` changes only the competence month (R2). It adds no NF-presence condition.

### R2 — Competence month = issue date of the linked NF

- **Production:** every withholding amount goes to the `MonthlyWithholding` of `first_of_month(purchased_on)` (`withholding.rs` `month_changes`; `MonthlyWithholding::new(tax, purchased_on)`). `withholdings.md`: "month … the first day of the month of its purchases' `purchased_on`". The list `GET /purchase-withholdings` also filters by `purchased_on`.
- **Decided, not in production:** user decisions of 2026-11-18 and 2026-11-25 (F-1..F-10). F-3 sets the order of the sources: fiscal invoice `issued_on` > NF-e access key (AAMM) > the typed issue date of the attached document > purchase date.
- **IN PROGRESS — branch `origin/agent/whf1`:** builds ADR 0028 (rebuilt):
  - new fields `finance.purchases.competence`, `competence_source` and `competence_pending`, and `fiscal_notes.issued_on` (migrations `20261126100000`–`100300`);
  - `enterprise/value_objects/competence.rs`, `competence_plan.rs`, `usecases/withholding_competence/{recompute,refresh}.rs`;
  - the owner-only `POST /purchase-withholdings/recompute-competence` (dry run, then apply with `plan_digest`; forced apply with a note).
  - The migration `20261126100100_fill_purchases_competence` copies `purchased_on`'s month, so no money moves.
  - Board (w192): QA approved and Code Reviewer approved; one delta was still pending. `origin/agent/w190-adr0028` holds only the ADR.

### R3 — Importing an NF-e never moves stock

- The `fiscal` crate depends only on `shared_kernel` and crypto/SEFAZ crates, not on `inventory`.
- Its import (`fiscal/docs/import.md`, ADR 0018) stages files and keeps notes on confirm. The outbox gets only `ActionPerformed` and `FiscalNoteChanged`, and the test `import_and_restore_publish_no_stock_event` asserts it.
- `inventory`'s subscribers (`inventory/src/infra/events/`) are for tickets, purchases, input purchases, field applications, and the company purge. None is for fiscal.
- `finance`'s `FiscalNoteChanged` subscriber only upserts the `finance.fiscal_notes` projection (`usecases/document/fiscal_note.rs`).
- Importing or linking a note never creates a title either (`titles-from-fiscal-notes.md`): a title from duplicatas is a manual, confirmed action.

### R4 — Negative producer balances allowed

- `stock_policy::negative_policy` is the only place that decides it:
  - a ticket `Exit` and a `Purchase` transfer's origin are `Always` allowed;
  - a manual `Exit`, a `Correction` inside the company, a decrease `Adjustment`, and the reversal of a manual move are `OnConfirmation` (`negative_balance_unconfirmed` 422 until `confirm_negative_balance: true`);
  - the company's own stock is `Never` allowed (that refusal produces the sobra técnica).
- The DB check is `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))` (`inventory/docs/stock-balances.md`).
- A finance purchase above the balance also needs `confirm_negative_balance` (`finance/docs/purchases-sales-withdrawals.md`, error `negative_balance_unconfirmed`).
- **Warning:** the ticket keeps `stock_negative_balance`. The stock screen shows the "Saldo negativo" badge and a notice (`frontend/src/features/inventory/components/negative-balances.tsx`, used by `stock-balances-page.tsx`).
- 2026-11-26 decisions: negative balances are normal, and the dashboard card is informational, not an alert (#80, not in production).
- The confirmation step is a deliberate check, not a block. The rule holds.

### R5 — Withdrawals use up the oldest safra first

- **Production:** for an outbound grain ticket with no `harvest_id`, `PostTicketStockUseCase::harvest` sorts the started harvests by `Reverse((starts_on, id))`. It takes the **most recent** started harvest where the owner has enough, then sem safra, then (partners only) the most recent harvest with any balance, sem safra, the most recent started harvest, and finally sem safra (ADR 0013 D2; `inventory/docs/tickets-and-purchases.md`).
- A ticket goes to a single harvest; it is never split across safras.
- A user-chosen harvest wins (`weighing/docs/stock.md`; `POST /tickets/{id}/repost` with `harvest_id`; manual `POST /movements` lines carry `harvest_id`).
- **Decided 2026-11-27 (B13), not built:** FIFO by safra, carrying on into the next safra, with no manual safra choice on the ticket. No branch implements it.

### R6 — Drying/cleaning fee by grain condition, charged at withdrawal

- **What production does:**
  - Every exit from a producer's balance becomes a `Withdrawal` (`movement/apply.rs`).
  - Its `fee_per_sack` starts as the company's single `Settings.drying_cleaning_fee_per_sack`; the withdrawal waits as `Pending` while that is unset.
  - It produces a receivable.
  - The clerk may change the fee per withdrawal while the receivable has no settlement (`withdrawal/update.rs`). There is no permission beyond `withdrawal:update` and no required reason.
- **What is missing:** nothing depends on moisture or impurity.
- **Related mechanism:** the scale's moisture and impurity *discounts* lower the weight that enters stock (`weighing/docs/stock.md`, final weight). That is a weight discount, not the fee.
- **Grain sold to the cerealista** pays no fee: a purchase is a `Purchase` transfer, not an exit, so no `Withdrawal` is made. This matches B10.
- **Decided 2026-11-27 (B10), not built:**
  - a rate table per company and per safra, by moisture and impurity range, versioned and never retroactive;
  - the rate is locked at receipt;
  - an override per ticket needs a permission and a reason, and is audited;
  - the fee is charged at withdrawal with the locked rate.
- **IN PROGRESS — `origin/agent/s84f` / `origin/agent/c84a`:** service contracts add `PerSackPerMoisturePoint` pricing for the drying line, but only for service clients (R7), not for the general withdrawal fee.

### R7 — Porto Cereais soy is a service

- Production has no service-contract model (`grep service_contract` finds nothing on `origin/main`).
- Porto Cereais' inbound tickets post to its own balance. Each exit becomes a `Withdrawal` charging the generic Settings fee, unless the clerk edits `fee_per_sack`.
- Whether it is "not a purchase or sale" depends on the clerk never registering a `Purchase`/`Sale` for it. Nothing in the code prevents that.
- The grain also counts in the receiving capacity as third parties' grain. Q-3 (2026-11-25) excludes it, but that is not built (#84 S1-C, specified).
- **IN PROGRESS — `origin/agent/s84f` (S1-F, approved) + `origin/agent/c84a` (S1-A, in review), also merged into `origin/port/cameras-service-contracts` in part:**
  - `ServiceContract` (its own aggregate; "never creates a purchase, a sale, a fixation, a stock movement…", `finance/docs/service-contracts.md` on c84a);
  - statements billed as receivables;
  - `waives_withdrawal_fee` / `waives_withdrawal_fee_until` ("Isenta taxa de retirada", S7);
  - prices only typed by the user (S1).
  - The Porto Cereais back-office list runs only after the user's "pode aplicar" (S6, AC-28).
  - The service migrations have no `UPDATE`/`INSERT`.

### R8 — Integrada venda futura: only remessas launched

- Nothing in code, docs, or decisions covers venda futura, remessa, or CFOP 5922/6922/5116/5117.
- **What helps:** importing an NF-e never creates a payable (R3; `titles-from-fiscal-notes.md`).
- **What leaves it to the clerk:**
  - a clerk can still click "Criar conta a pagar a partir das duplicatas" on the venda-futura NF;
  - the clerk can also register an input purchase (`InputPurchase`, payable + stock entry) for each remessa;
  - nothing links the two or warns about the double payable. The "Possível duplicidade" warning matches only the same hash, key, or transaction id (`finance/docs/documents.md`).
- So this rule depends entirely on data entry.

### R9 — Paulo César Arica's salary not charged to Cerealista

- The person's name appears nowhere in the repository or in `decisions.md`.
- Each employee belongs to one company (`staff.employees.company_id`). A scheduled salary is launched every day into that company's finance (`app/src/jobs/salary_launch.rs`, `staff/docs/salary.md`, `finance/docs/employee-payments.md`).
- The rule therefore holds only if he is registered as an employee of the Fazenda (not the Cerealista), and if no clerk pays his title from a Cerealista account through shared/intercompany payments (`finance/docs/intercompany-payments.md`, ADR 0025).
- Payroll allocation goes only to cost centers inside the same company (`payroll/CLAUDE.md`).

### R10 — One partner with several CNPJs

- `party.partners.document` is a single optional CPF/CNPJ, unique per company (`partner_document_in_use`). There is no group or entity table.
- The decided workaround (2026-11-03, backlog #71 slice 1) is in production: separate partners, and a sale contract with `additional_buyer_ids` (Fixed pricing, sale only; `contract.rs` `set_additional_buyers`, ADR 0012).
- The 2026-11-10 decisions (#71: "CNPJ a definir", client credit, the "Grupo" filter on receivables) are not built. G-1 says the several-CNPJ entity does not apply to purchase contracts.

### R11 — Partners without CPF/CNPJ/phone, flagged

- `Partner::missing_fields()` lists `document` and `phone`, and `incomplete()` is derived from it, never stored (`party/docs/partners.md`, #79 / ADR 0026, phones AC-48).
- Without a document, a `person_kind` is required.
- The frontend shows "Cadastro incompleto" and an incomplete-partners card.
- NF-e issuing is refused for a recipient or carrier with no document (decision 2026-11-12).
- The staff employee form still requires the document (Q-5).

### R12 — Opening balance changeable after transactions

- `UpdateAccountUseCase::handle`: before the first transaction, anyone with `account:update` may change it. After that, only the owner (403 "Só o dono pode corrigir o saldo inicial ou a data de abertura de uma conta com lançamentos.").
- `opening_on` may not move past the first live transaction. The balance is never stored, so every `balance_after` follows the change.
- Source: decision Q-A of 2026-11-09 and the user's request of 2026-11-13, AC-25..27 of `finance-entry-correction.md`.
- The assistant's preview says every balance shifts (`backend/mcp/src/corrections.rs`, test `an_opening_balance_correction_says_every_balance_shifts`).
- Open: whether "owner only" still stands (asked 2026-11-13; no answer found).

### R13 — Recalculations only after "pode aplicar"

- **Jobs at startup and on a schedule** (`app/src/jobs/mod.rs`, `jobs::all`):
  - `fiscal_note_snapshots` replays `FiscalNoteChanged` once after each startup. In production it only upserts finance's projection; no money moves.
  - `salary_launch` runs at startup + 1 min and daily at 00:05. It launches scheduled salaries, which is a feature decided in ADR 0015, not a recalculation, but it writes payables automatically.
  - `ticket_stock` runs every minute and sends ticket stock requests (normal flow).
  - `ticket_reposts` runs every minute, first after 5 min, and reposts tickets flagged `repost_due`.
  - Alerts, purges, and retention jobs do not touch money or stock.
- **Migrations with `UPDATE` (production):**
  - `weighing/20261104120000_add_ticket_negative_balance` and `weighing/20261115120000_flag_refused_tickets_for_repost` flagged refused producer tickets as `repost_due`. The job then reposted them **automatically at deploy**, which creates stock exits and, in finance, `Withdrawal`s with fee receivables.
  - Both came before the "pode aplicar" decision (2026-11-18). They were part of user-requested hotfixes (2026-11-04, 2026-11-15) and are already applied.
  - In code, `repost_due` is set only by those migrations (and tests), so the set never grows.
  - The other `UPDATE` migrations only copy units or flags: `weighing/20261017190000` (kg → g), `party/2026102*` (phone/email proven_at), `audit/20261105190000` (personal-field marks), `auth/20261028180000`.
- **Manual CLI:** `backfill-installment-companies` (`app/src/main.rs`) runs only by hand.
- No current code recomputes money or stock automatically.
- **IN PROGRESS — `origin/agent/whf1`:**
  - The startup replay then marks purchases `awaiting_recompute` / `competence_only`: it writes versions and audit records, but moves no money (decision F-1).
  - `fill_purchases_competence` copies the `purchased_on` month.
  - Only the owner's recompute moves history; in production that runs only after "pode aplicar" (`withholdings.md` on whf1).
- **IN PROGRESS — c84a:** the service migrations are additive only. The Porto list runs only after "pode aplicar" (S6).

## Open questions for the product owner

**finance — withholdings (Funrural)**

1. R1: Should a purchase carry an "NF / S/ Nota" mark that decides Funrural, replacing or adding to the producer's setting? Today the code never looks at whether there is an NF. Where was this rule decided? It is not in `decisions.md`.
2. R1: Should the API refuse withholding taxes for a `Farm` company (backlog #59), or is the screen-only restriction enough?
3. R2: After the whf1 release, who runs the first recompute dry run on production history, and when?

**finance — withdrawals and fees**

4. R6 / B10: Do the moisture and impurity ranges come from the ticket's discount codes (the moisture mark), from the measured values, or from both? What happens to tickets received before the table exists (the rate locked at receipt is missing)?
5. R6: The per-withdrawal fee override needs only `withdrawal:update` today. Does B10's "permission + mandatory reason" replace it for every withdrawal?
6. R7: Until #84 is deployed, should Porto Cereais' withdrawals keep the generic fee? Should someone correct the ones already charged after "pode aplicar"?

**finance — input purchases and fiscal**

7. R8: Should the system know about venda-futura NFs (CFOP 5922/6922) and block "Criar conta a partir das duplicatas" on them? Should it link each remessa (5116/5117) to its venda futura, warning on a double payable?

**inventory / weighing**

8. R5 / B13: Should a withdrawal larger than the oldest safra's balance be split into several movements (one per safra)? Which safra goes negative when every safra is used up? Does manual harvest choice on `POST /movements` and repost go away too?

**party**

9. R10: When will the "one entity, several CNPJs" group come (the #71 "Grupo" filter, client credit)? Should purchases ever take it? G-1 excludes them for now.

**staff / payroll**

10. R9: Should a guard in the system keep an employee's salary away from Cerealista accounts (e.g. block shared/intercompany payments of salary titles), or is it a data-entry rule (register him only at the Fazenda)?

**finance — accounts**

11. R12: Does "owner only" still stand for correcting an opening balance once there are transactions? The question of 2026-11-13 has no answer in `decisions.md`.

**platform / operations**

12. R13: Should the `salary_launch` startup run, and any future data migration that flags records for reprocessing (like `repost_due`), also need an explicit "pode aplicar"?
