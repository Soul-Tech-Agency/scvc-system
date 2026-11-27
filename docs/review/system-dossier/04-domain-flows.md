# 04 — Domain flows (end to end)

## Flows 1–7

Scope: partners, grain receipt, ownership and balances, contracts and fixações, withdrawals, the lousa, Funrural withholding. Baseline: the production lineage (`origin/main` = `build/first-round` @ `ed520ad6`), read from `/home/dev/projects/scvc-system.wt/dossier`. In-flight branches were read with `git show` / `git diff origin/main...<ref>` and are labelled **IN PROGRESS — branch X**. User decisions come from `docs/delivery/decisions.md` on `origin/agent/w192` (cited below as "decisions.md, <date>, <id>"). The PO's write-ups of the 2026-11-27 decisions are on `origin/agent/po-rules` and are not merged.

Status legend: **IMPLEMENTED** (code + tests on the production lineage), **PARTIAL**, **SPEC ONLY** (decided or specified, no code in production), **IDEA**, **NOT STARTED**, **NOT FOUND** (no trace in code, docs or decisions).

Paths are relative to the repository root. `backend/crates/<m>` is shortened to `<m>/`. Test names are Rust `fn` names in the file cited.

General note: several rows of `docs/product/backlog.md` are stale against the code. For example, #79 reads "specified" but its migration and tests are in production, and #43 reads "in progress" but contract numbers are built. Trust module docs and code over the backlog's state column.

---

### Flow 1 — Partners / entities (`party`)

**Trigger.** A member with `partner:create` registers a partner on the partner screen, from a picker (ticket linking, contracts, payables), or through the assistant (`party_preview_partners` / `preview_write` → `apply_confirmed`, up to 100 items per preview; `backend/mcp/src/writes.rs`, const `PARTNERS`).

**Steps (as built).**
1. `RegisterPartnerUseCase` (`party/src/application/usecases/partner/register.rs`) validates the request.
   - Name: trimmed; refused when empty, when it holds a control character, or above 200 characters (`party/CLAUDE.md`, "Text fields").
   - `document` (CPF/CNPJ): optional since #79 (ADR 0026 D1). Blank counts as none. A non-blank value must be valid and is unique per company among partners that are not removed (409 `partner_document_in_use`).
   - `person_kind` (`individual` / `company`): taken from the document when there is one. Without a document it is required ("Informe se é pessoa física ou jurídica."). When both are present and disagree, the request is refused (`PersonKind::effective`).
   - `phones`: 0 to 5, exactly one main phone, no repeats (`PartnerPhones`).
   - At least one `PartnerType` (`customer`, `producer`, `carrier`, `grain_merchant`, `driver`, `broker`, `employee`, `supplier`). Partners are typed, not split into separate registries.
2. `incomplete` and `missing_fields` are derived by `Partner::missing_fields()` (`party/src/enterprise/entities/partner.rs`) and never stored. A partner with no document or no phone is saved and answered as incomplete. The "warning" is the response flag plus the frontend's non-blocking notice "Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone." (AC-14 of `docs/product/features/partner-incomplete.md`). The assistant tool description repeats that sentence.
3. Fiscal guardrail: NF-e issuance refuses an incomplete recipient or carrier (`fiscal/.../invoice/issuing.rs::prepare`, codes `recipient_incomplete` / `carrier_incomplete`; ADR 0026 D5).
4. The list can be filtered with `incomplete=true|false`, plus `search` by normalized name (`normalize_for_search`), by document prefix, or by phone digits.

**Tables written.** `party.partners` (`document` and `person_kind` nullable, `partners_document_or_person_kind_check`), `party.partner_phones` (with dual write of the main phone to `party.partners.phone`, `''` when there is none), `party.partner_addresses`, `party.partner_payment_accounts`; the outbox (`PartnerPurged` on purge); `ActionPerformed` audit with personal fields marked.

**Derived results.** `incomplete`, `missing_fields`, `phone` (the main phone), `person_kind`. The partner is referenced by UUID from `weighing` aliases, `inventory` balances (`owner_id`), and `finance` contracts and titles. There are no foreign keys across modules.

**Sub-topics.**

| Topic | Status | Evidence |
|---|---|---|
| Create without CPF/CNPJ or phone, with a warning | **IMPLEMENTED** | migration `party/migrations/20261112100000_make_partner_document_optional.*`; entity `Partner::missing_fields`/`incomplete`; spec #79 |
| Several CNPJs per entity ("grupo"/afiliados) | **SPEC ONLY** (decided) | The user asked for it on 2026-11-03 22:45 and reaffirmed it on 2026-11-10 ("uma entidade consiga ter mais de um CNPJ (afiliados)"). Spec `docs/product/features/sale-contract-several-buyers.md` §4 (AC-20..AC-22, slice 4/S5, "group home in party"). **No group entity exists in `party`**: no table or entity in `party/src/enterprise/entities/`, and no group migration. What is built is the sale-contract workaround in `finance` (`additional_buyer_ids`, see Flow 4). Decision G-1 (2026-11-10): groups do not apply to purchase contracts in this delivery. |
| Title-case names | **NOT FOUND** | No title-casing exists in `party` (names are only trimmed), in the frontend, or in any spec or decision found. The only normalization is search-only (`normalized_name`: lowercase, no accents). State registration is upper-cased (`value_objects/partner/state_registration.rs`). |
| Legacy migration (importing partners from a previous system/sheet) | **NOT FOUND** as a dedicated import | No partner import route, script or ops doc exists (`docs/ops/` has only `farm-grain-merchant-records.sql` and `weighing-stale-kg.sql`). The practical bulk path is the assistant's partner preview (up to 100 items, `backend/mcp/src/writes.rs::PARTNERS`). Data migrations of existing rows that do exist: `20261103120100_fill_partner_phones` (legacy phone column → `partner_phones`) and the #79 migration (no backfill; old rows read their kind from the document). Contracts registered before numbering stay "sem número" (finance `docs/contracts.md`). |
| Permanent deletion blocked while there is a grain balance, open account or open contract (B11) | **SPEC ONLY** (decided 2026-11-27, B11) | Today `purge` is owner-only and checks no balance, title or contract (`party/docs/partners.md`, usecase table). |
| Typed-name review on partner deletion (A4) | **SPEC ONLY** (decided 2026-11-27) | `docs/product/features/partner-purge-name-review.md` on `origin/agent/po-rules` |
| Document dispute / platform admin | **SPEC ONLY** | `party/CLAUDE.md` Pending 1; `docs/product/features/platform-admin.md`; approved 2026-11-27 as a minimal role |

**Tests.**
- `party/src/infra/http/partner_incomplete_tests.rs`: `registers_without_document_and_phone_as_incomplete`, `a_document_keeps_every_rule_and_gives_the_kind`, `the_kind_is_required_without_a_document_and_must_agree_with_one`, `two_partners_without_a_document_and_the_same_name_are_both_saved`, `patch_clears_fills_or_keeps_the_document`, `the_incomplete_filter_combines_and_counts_only_the_company`, `a_bad_incomplete_value_is_a_bad_request`, `get_answers_a_partner_without_a_document`.
- `party/src/infra/http/qa_partner_incomplete_tests.rs`: `the_user_flow_incomplete_then_completed`, `filling_a_document_in_use_is_a_conflict_and_changes_nothing`, `a_cleared_document_is_free_for_another_partner_and_stays_unique`, `documents_and_incomplete_partners_stay_inside_their_company`, `concurrent_registrations_of_one_document_create_one_partner`, `the_partner_person_kind_schema_does_not_take_the_tasks_name`.
- `party/src/infra/database/partner_document_migration_tests.rs`: `up_validates_over_legacy_rows_active_and_removed`, `null_documents_never_collide_and_a_present_one_stays_unique_per_company`, `down_refuses_while_an_active_or_a_removed_partner_has_no_document`.
- `party/src/infra/database/qa_partner_incomplete_tests.rs`: `up_down_up_through_sqlx_keeps_every_partner_and_phone`, `a_blank_legacy_document_rolls_the_whole_up_back`.
- Entity: `party/src/enterprise/entities/partner.rs::a_partner_without_document_and_phone_is_incomplete_and_keeps_the_kind_given`, `missing_fields_lists_only_what_is_missing_in_order`.
- Phone migration: `party/src/infra/database/partner_phone_migration_tests.rs`.
- MCP: `backend/mcp/src/tests/qa_partner_incomplete.rs`.

**Known gaps.**
- There is no multi-CNPJ entity, although the user has insisted on it twice.
- Duplicate-name protection is frontend-only (AC-19a). The backend accepts duplicates without a document by design.
- Partners without a phone are stored with `party.partners.phone = ''`, legacy dual write. The R3 drop needs approval, and no rollback below #79 is possible after the first NULL document (`partners.md`, deploy rules).
- The B11 deletion guard is missing.
- The `weighing` Pending item: a ticket's audit record keeps names and plates that a later partner purge does not anonymize.

---

### Flow 2 — Grain receipt at the Cerealista (`weighing` → `inventory` → `finance`/`drying`)

**Trigger.** The truck's second weighing finishes at the scale. The Windows scale app (`desktop/scale-app`, ADR 0006; adapter `crates/source-bj` for Balanças Jundiaí) reads the scale program's SQL Server read-only. It queues the ticket durably with one `event_id` (`crates/core`, `docs/queue.md`) and sends `POST /tickets` with an integration key.

**Steps.**
1. Scale app: the core validates brand-free rules (gross ≥ tare > 0, discounts only inbound, discount kg ≥ 0 with ≤ 3 decimals, percentage 0–100, total ≤ net) and drops tickets before the start date (`desktop/scale-app/CLAUDE.md`, "Adapter contract"). Edited tickets are resent with a new `event_id`.
2. `RegisterTicketUseCase` (`weighing/src/application/usecases/ticket/register.rs`):
   - Stores the `Ticket` with its `TicketProduct`, `Participant`s (by `PartnerType`), `Discount`s (`measured_value`, `discount_percentage`, `weight_kg` to the gram), plates and `sent_fingerprint`. Resends are compared by fingerprint (`ticket_conflict`). Unknown scale codes become unlinked aliases (`ParticipantAlias`, `ProductAlias`, `DiscountAlias`).
   - **Discounts are computed by the scale and stored as received; `weighing` never recalculates them** (`weighing/docs/tickets.md`).
   - `final_weight_kg = net − Σ discounts`, exact to the gram. Outbound tickets carry no discounts.
3. Stock decision (`weighing/docs/stock.md`):
   - `Skipped`: pesagem avulsa (`third_party`), no product, product alias `no_stock`, or final weight 0.
   - `AwaitingLinks`: the product alias or the Producer participant alias is not linked. A WhatsApp alert goes to the scale's responsible member (`DispatchAwaitingAlertsUseCase` / `AlertAwaitingTicketsUseCase`, ADR 0009).
   - Otherwise `Requested`: `TicketStockRequested` is published with `owner_id` = the partner linked to the Producer participant, or `None` when the alias is `own_stock`; `quantity_grams` = final weight; `harvest_id` = the user's choice or `None`.
   - A job every minute (`RequestTicketStockUseCase`) promotes tickets whose links have since completed, oldest first.
4. `PostTicketStockUseCase` (`inventory/src/application/usecases/movement/post_ticket_stock.rs`) validates the product, the kilogram unit, the owner and the harvest. It then writes an `Entry` with origin `Ticket`. The harvest for an inbound ticket is the harvest whose period contains the ticket's Brasília date, else sem safra. The answer is `TicketStockPosted` / `TicketStockRejected`.
5. `finance` `ApplyMovementUseCase` ignores an inbound `Entry`: a deposit creates no money record (`finance/docs/stock-and-pricing.md`, "Applying a movement" step 6).
6. Corrections: `UpdateTicketUseCase` (`PATCH /tickets/{id}`, "Corrigido"). Undo with `revert`, then `repost`, which can also set the harvest (`weighing/docs/corrections.md`, `stock.md`).

**Classification.** Only what the scale sends as discounts: `measured_value` (for example moisture %) and `discount_percentage`.
- One discount code per scale can be marked `moisture` on `DiscountAlias` (`weighing/docs/linking.md`; `discount_alias/update.rs`).
- There is **no impurity mark** and no classification table at receipt.
- Sale-contract quality standards (`finance/docs/quality-standards.md`) are a contract copy, not a receipt classification.

**Drying/cleaning fee at receipt.**
- Production: **no fee is computed at receipt.** The fee is one flat `drying_cleaning_fee_per_sack` in `finance.settings`, charged only at withdrawal (Flow 5).
- `drying` only reports the dryer's cost per saca received or dried against that fee (`drying/docs/drying-cost.md`, `DryingCostReportUseCase`; read-only, from `TicketDirectory.inbound_totals`).
- **Decided, not built (B10, decisions.md 2026-11-27):** a variable rate from a table per company and safra, by moisture range and impurity range. The rate is locked at receipt from the measured values, with a per-ticket override that needs a permission and a reason, and is charged at withdrawal with the locked rate. Grain sold to the cerealista pays no fee. → **SPEC ONLY**: `docs/product/features/drying-cleaning-fee-table.md` (#98) on `origin/agent/po-rules`, blocked by Q-F1..Q-F7 and the Architect. Proposed permissions: `drying_fee_table:update`, `drying_fee_override:update`.

**Tables written.**
- `weighing.tickets` (+ product, participants, discounts, corrections tables), `weighing.ticket_stock`, `weighing.ticket_alerts`, aliases tables.
- `inventory.movements`, `inventory.movement_lines`, `inventory.stock_balances`.
- Outboxes of both modules; `ActionPerformed`.

**Derived.** `net_weight_kg`, `final_weight_kg`, `stock_weight_kg`, `stock_status`; the producer's balance per product and harvest (`inventory.stock_balances`); drying cost per saca (computed on read).

**Status.** Receipt, discounts as received, stock by final weight, and alerts: **IMPLEMENTED** (#45 built; scale app #62 built per decisions and branches, Windows build verified only in CI per `desktop/scale-app/CLAUDE.md` Pending). Variable fee table: **SPEC ONLY**. Impurity capture as a typed value: **NOT STARTED** (needs an impurity mark, per the #98 spec "Modules").

**Tests.**
- `weighing/src/application/usecases/ticket/register.rs`: `a_linked_ticket_is_requested_in_the_stock_with_its_final_weight`, `codes_never_seen_become_aliases_and_the_ticket_waits_for_links`, `a_third_party_weighing_is_skipped_and_never_requested`, `a_ticket_without_product_or_net_weight_is_skipped`, `the_stock_takes_the_final_weight_after_the_discounts_exact_to_the_gram`, `a_discount_weight_is_kept_exactly_with_up_to_three_decimals`, `a_discount_weight_with_more_than_three_decimals_or_negative_is_refused`, `a_resend_that_moves_the_stock_of_a_ticket_in_the_stock_waits_for_its_revert`, `the_scale_wins_over_a_hand_correction_which_stays_in_the_history`, `a_repeated_event_returns_the_ticket_as_it_is_now_and_writes_nothing`.
- `inventory/.../movement/post_ticket_stock.rs`: `an_inbound_ticket_goes_to_the_harvest_whose_period_contains_its_brasilia_date`, `an_inbound_ticket_outside_every_harvest_goes_in_without_one`, `checks_the_product_its_unit_the_owner_and_the_harvest_in_this_order`, `the_same_event_twice_writes_once`.
- `weighing/.../discount_alias/update.rs`: `marks_a_code_as_moisture_and_unmarks_it_with_an_audit_record`.
- `drying/src/infra/http/*tests*.rs`: `reports_the_cost_per_sack_of_the_period_against_the_fee`, `without_grain_or_fee_the_report_answers_nulls`.
- Scale app: `desktop/scale-app/crates/*/tests`, fixtures in `desktop/scale-app/tests/fixtures`.

**Known gaps.**
- No receipt-time fee and no impurity concept. B10 needs the producer balance split by receipt (Q-F3), which contradicts the "one balance, never split by ticket" principle in `finance/docs/stock-and-pricing.md`.
- `measured_value` ambiguity: several codes can be marked moisture. #84 handles this with `ticket_moisture_ambiguous`; B10 will need the same rule.
- A ticket without a Producer participant waits in `AwaitingLinks` forever.
- B16 (WhatsApp alert for tickets refused by stock), B17 (outbound ticket without producer), B18 ("sem safra" warning): decided 2026-11-27, **SPEC ONLY**.

---

### Flow 3 — Ownership: third-party deposited stock vs own stock; producer balances

**Model (as built).**
- Ownership is the `owner_id` of a balance line in `inventory.stock_balances`: a partner = third party's or sócio's grain; `NULL` = the company's own stock. The key is per product and per harvest (`NULL` harvest = sem safra), unique with `NULLS NOT DISTINCT` (`inventory/docs/stock-balances.md`).
- A producer's grain is **one balance, never split by ticket** (`finance/docs/stock-and-pricing.md`).
- Ownership changes only through movements:
  - `Transfer` purpose `Purchase` (producer → own stock, from `finance` `PurchaseRegistered`; `RegisterPurchaseTransferUseCase`);
  - `Transfer` purpose `Sale` (own stock → producer, the grain he buys to withdraw more than he has, priced at lousa + `withdrawal_markup_per_sack`);
  - `Transfer` purpose `Correction` (between owners, no money);
  - transfers between companies;
  - `Exit` (withdrawal or sale);
  - `Adjustment`, `Loss`, `Reversal` (`inventory/docs/movements.md`, `transfers-and-reversals.md`).
- "Casa" vs "terceiros": `finance.settings_shareholders` (`shareholder_ids`, up to 50). Sócios' grain counts as the house's in the harvest position (`OwnerGroup::House` / `ThirdParty`) and in the receiving capacity (`finance/docs/harvest-position.md`, `receiving-capacity.md`).
- Partner contracts (contrato de sócio, ADR 0019): a sócio sells his own grain in his name. Separate aggregate, never counted in company figures (`finance/docs/partner-contracts.md`; `withdrawal/partner_contract_link.rs`).
- Farm ↔ cerealista: a farm reads its balance at the cerealista through a company link (`GET /stock-balances/at-grain-merchants`, #61).

**Negative balances.**
- **IMPLEMENTED** (ADR 0013 + Amendment 1, ADR 0031). A partner's balance of any product may go below zero. `inventory/src/enterprise/stock_policy.rs::negative_policy`:
  - ticket exits and purchase transfers always allowed;
  - manual exit, manual `Correction` origin and manual decrease adjustment need `confirm_negative_balance`;
  - the company's own stock never goes negative (own-stock exits beyond balance are `Rejected insufficient_stock` and become the sobra técnica at harvest closing).
- The DB safety net is `CHECK (quantity >= 0 OR (owner_id IS NOT NULL AND value = 0))`.
- Facts: `TicketStockPosted.negative_balance` stored on `weighing.ticket_stock.negative_balance_grams`; purchase `register` returns `negative_balance_unconfirmed` without confirmation (`finance/docs/purchases-sales-withdrawals.md`).
- The rollout migrations `20261104120000` / `20261115120000` reposted tickets refused under the old rule (`RepostDueTicketsUseCase`).
- User decisions: negative balances are normal practice (2026-11-04, 2026-11-15, 2026-11-17 q7). The home alert card was removed (2026-11-26).

**Derived.** Harvest position: `house_total`, `third_party_total`, `owing_total` (negatives), `silo_total` (net) (`finance/src/application/usecases/harvest_position.rs`). Receiving capacity values third-party grain at the lousa and ignores negative balances (`stock-and-pricing.md` note).

**Status.** **IMPLEMENTED.** Storage fee (taxa de armazenagem, #24): **IDEA**, explicitly "do not build" (`inventory/CLAUDE.md` Pending 1). Technical loss on third-party grain: deferred with the storage fee (B23).

**Tests.**
- `inventory/src/enterprise/stock_policy.rs`: `a_ticket_exit_and_a_purchase_take_a_partner_below_zero_always`, `a_manual_exit_a_correction_and_a_decrease_adjustment_of_a_partner_need_the_confirmation`, `the_company_stock_never_goes_negative`, `the_reversal_of_a_manual_increase_of_a_partner_needs_the_confirmation`.
- `inventory/.../post_ticket_stock.rs`: `a_producers_exit_without_enough_anywhere_goes_negative_on_the_latest_harvest_he_has`, `an_own_stock_exit_without_enough_anywhere_is_rejected_with_insufficient_stock`, `a_producers_exit_of_a_product_outside_grain_beyond_the_balance_goes_negative`.
- `inventory/.../register_purchase_transfer.rs`: `moves_the_bought_grain_from_the_producer_to_the_company_in_the_same_harvest`, `a_purchase_beyond_the_producers_balance_leaves_him_negative`, `a_purchase_from_an_already_negative_producer_takes_him_further_below_zero`.
- `finance/.../harvest_position.rs`: `lists_each_owner_of_the_house_then_the_third_parties_with_the_totals`, `a_negative_balance_enters_the_owners_as_owing_and_the_silo_is_net`, `partner_contracts_change_no_company_figure`.
- `finance/.../receiving_capacity.rs`: `a_partner_taken_off_the_shareholders_counts_as_a_third_party`, `third_party_grain_of_every_harvest_and_sem_safra_counts_summed_then_valued_once`.
- `finance/.../settings/update.rs`: `the_owner_sets_the_shareholders_answered_with_their_names_by_name`.

**Known gaps.**
- Ownership is per balance, not per lot or receipt. B10 (fee locked per receipt) and B13 (FIFO by safra) both push toward lot-level tracking that does not exist.
- A negative balance has value 0. The receiving capacity ignores what producers owe.
- The service clients' grain (#84) is a third party's balance excluded from capacity only on the in-flight branch (Flow 4).
- Inventory Pending 2 (other company's ids in movement responses) was decided on 2026-11-27 (A5/#92) but is **SPEC ONLY**.

---

### Flow 4 — Purchase contracts, sale contracts, service contracts, fixações

**Aggregate.** `Contract` (`finance/src/enterprise/entities/contract.rs`; `finance/docs/contracts.md`).
- `kind` Purchase/Sale, one `partner_id`, `product_id` (Grain only), required `harvest_id`, `quantity` (g).
- `pricing`: `Fixed(price_per_sack)` or `ToBeFixed`. `premium` (adicional, ToBeFixed purchase only, **≥ 0**).
- `payment_modality`: Term / OnFixation / OnDelivery; delivery period; number `NNN/AAAA` per kind and year (#43); broker (`docs/brokerage.md`); `quality_items` (sale); `additional_buyer_ids` (sale); barter part (sale, ADR 0003).
- Tables: `finance.contracts`, `finance.contract_buyers`, `finance.fixations`, `finance.contract_links`, brokerage and barter tables, `finance.contract_attachments`.

**Purchase contract flow (IMPLEMENTED).** `POST /purchases` with `contract: {contract_id, board_price_id?}` (`RegisterPurchaseUseCase`, `finance/src/application/usecases/purchase/register.rs`).
- Fixed contract: the contract price.
- ToBeFixed contract: **each purchase is the fixação**, priced at the lousa in effect plus the contract `premium`. Purchase contracts have no `Fixation` rows (`fixation_not_allowed`).
- Then the payable (net of withholdings), the commission, and `PurchaseRegistered` → `inventory` purchase transfer.
- Harvest must match (`contract_harvest_mismatch`). `delivered` and `fixed` are computed.
- Purchase above contract quantity: warning and continue (decision 2026-11-10 Q7).

**Sale contract flow (IMPLEMENTED).** An outbound ticket from own stock → `Exit` → `finance` creates a `Pending` `Sale` (buyer = ticket's Customer). `sale update` sets a typed price or the contract.
- Fixed: one item at the contract price.
- ToBeFixed: `Fixation`s (buyer's price, typed, `fixation/register.rs`) price sale items oldest-first. Each fixation has its own receivable, which grows with later deliveries.
- `ContractLink` (purchase × sale coverage, margin) is planning only.
- Contracts totals (ADR 0011).

**Several buyers (sale).**
- **PARTIAL.** Slice 1 is built: `additional_buyer_ids` with a **principal buyer** (`partner_id`), Fixed only, ≤ 9, no barter.
- This **contradicts the user decision of 2026-11-10 ~04:05**: there is no principal buyer, all CNPJs are equal, a multi-buyer contract may be ToBeFixed, and each fixação names its CNPJ. The 2026-11-10 "todas como recomendado" (Q-D) adds: the fixation of X prices the oldest unpriced loads.
- `contracts.md` still documents the principal model, and slice 2 (choosing the NF-e recipient, receivable following the CNPJ) is not built.
- Also decided on 2026-11-10: customer credit (CR-1..9), "Grupo" filter (G-2). → **SPEC ONLY**.

**Fixações outside the lousa price.**
- Production: a purchase-contract fixação is always lousa + contract premium. A spot purchase is lousa + typed adicional, and a negative adicional is refused (`Purchase` entity `purchase.rs` line ~96, test `a_negative_premium_is_invalid`; `Contract::new` "O adicional não pode ser negativo.").
- **Decided 2026-11-27 (B14, B15), not built:**
  - negative adicional only with a new permission (`purchase_negative_premium:create`, proposed);
  - a typed fixação price on a purchase contract only with `fixation_typed_price:create` plus a mandatory reason, audited with the replaced lousa price; the default stays the lousa.
  - → **SPEC ONLY** (backlog #97; `finance/docs/stock-and-pricing.md` on `origin/agent/po-rules`).
- Sale-contract fixações already take a typed price (the buyer's): **IMPLEMENTED**.

**Service contracts (limpeza/secagem, #84).** **IN PROGRESS — branches `origin/agent/s84f` (S1-F finance, QA, review and security approved at 018ce40a) and `origin/agent/c84a` (S1-A app wiring, d9659d25, gates pending); integration branch `origin/port/cameras-service-contracts`.** Not in production.
- Design: ADR 0034; spec `docs/product/features/service-contracts.md`; rules `finance/docs/service-contracts.md` (on those branches).
- Own aggregate `ServiceContract` with `ServiceLine`s:
  - `Cleaning`/`Drying`; pricing `PerSack` / `PerTon` / `PerSackPerMoisturePoint {price, base_moisture}`;
  - prices typed by the user (S1, no defaults);
  - "No moisture table (S2)".
- `ServiceTicketLink`: inbound, posted tickets of the client; a ticket links to one contract at most.
- `ServiceStatement` (medição): frozen bill → one receivable (`TitleOrigin` service statement).
- `waives_withdrawal_fee` + `waives_withdrawal_fee_until` (≤ 1 year after `delivery_until`). Applied when the withdrawal is created in `ApplyMovementUseCase`.
- Excluded from the receiving capacity (Q-3).
- No ownership change: no purchase, sale or movement.
- Migrations `finance/migrations/20261125100000_add_service_contracts`, `..100100_add_withdrawal_service_waiver`, `..100200_add_service_statement_title_origin`, `..100300_validate_service_contract_constraints`.
- NFS-e: #86 **IDEA** (high priority).

**Tests.**
- `finance/.../contract/register.rs`: `registers_a_contract_for_one_harvest`, `a_contract_without_a_harvest_or_of_another_crop_is_refused`, `a_fixed_contract_is_not_paid_on_fixation_and_a_term_needs_one_due_rule`, `a_contract_without_a_number_takes_the_next_of_its_kind_and_year`, `a_typed_number_taken_at_the_same_time_is_refused_and_nothing_is_renu…`.
- `finance/.../contract/buyers_tests.rs`: `registers_a_sale_contract_with_additional_buyers_and_audits_them`, `registering_refuses_buyers_on_a_purchase_a_to_be_fixed_or_a_barter_contract`, `a_buyer_with_a_sale_of_the_contract_cannot_be_removed`, `a_sale_of_any_buyer_of_the_contract_is_allocated_and_owes_its_own_buyer`.
- `finance/.../purchase/register.rs`: `a_fixation_of_a_purchase_contract_takes_the_lousa_in_effect_at_that_moment`, `a_contract_of_another_harvest_is_refused`, `due_dates_follow_the_contract_modality`, `the_value_of_a_fixation_rounds_half_up_to_the_cent_with_the_premium`.
- `finance/.../fixation/register.rs`: `a_fixation_prices_what_was_delivered_and_a_later_delivery_raises_its_receivable`, `the_oldest_sale_takes_the_fixation_first_and_the_rest_waits`, `a_purchase_contract_or_a_fixed_one_takes_no_fixation`, `fixations_never_pass_the_contract_quantity`.
- In-flight: `finance/src/infra/database/service_contract_tests.rs`, `finance/src/infra/http/qa_service_tests.rs`; `movement/apply.rs` on c84a: `a_withdrawal_up_to_the_waiver_end_is_waived_even_after_the_period_and_without_a_fee`, `a_withdrawal_the_day_after_the_waiver_end_pays_the_fee`, `a_closed_contract_still_waives_a_removed_one_never_and_the_oldest_is_named`, `turning_the_waiver_off_leaves_existing_withdrawals_as_they_are`.

**Known gaps.**
1. The multi-buyer model in production (principal, Fixed only) diverges from the 2026-11-10 decision.
2. Negative adicional and typed purchase fixação are refused today (B14/B15 pending build).
3. #84 S2 ("no moisture table") and B10 (moisture/impurity table for the withdrawal fee) are two different fee mechanisms on the same grain. The #98 spec's Q-F5 proposes that service-linked tickets are billed only by statements, but this is unanswered.
4. A sale above contract quantity is marked, with no tolerance (decision Q8); moving a priced sale to another contract is not supported.
5. Barter short closing is not built (`contracts.md`).

---

### Flow 5 — Retirada / withdrawal

**Trigger.** An outbound ticket whose Producer participant is a partner (balance exit), or a manual `Exit` from a partner balance (`POST /movements`, with `confirm_negative_balance` when it crosses zero).

**Steps (as built).**
1. `inventory` posts the `Exit`. For a ticket without a chosen harvest the harvest is picked by `PostTicketStockUseCase` (`inventory/docs/tickets-and-purchases.md`, ADR 0013 D2):
   - (a) the **most recent** harvest of the crop started on or before the ticket date where the owner has enough;
   - (b) sem safra with enough;
   - (c) the most recent with balance > 0;
   - (d) sem safra > 0;
   - (e) the most recent started harvest;
   - (f) sem safra.
   - A user may choose the harvest (`weighing` `repost {harvest_id}`; "the frontend suggests the most recent harvest").
2. `finance` `ApplyMovementUseCase` step 4 (`finance/src/application/usecases/movement/apply.rs`): an `Exit` from a producer creates a `Withdrawal` with `fee_per_sack = Settings.drying_cleaning_fee_per_sack`. Without a fee set it waits `Pending`; setting the fee later values the pending withdrawals (`settings/update.rs`).
3. Priced with value > 0 → a receivable from the producer ("Taxa de secagem e limpeza de {produto} em {data}", category `DryingCleaningFee`, due on the withdrawal date).
4. `withdrawal update` changes `fee_per_sack` while the receivable has no settlement (for example to leave out grain he bought). `withdrawal cancel` removes the charge. A reversal of the movement cancels or reverts it.
5. Withdrawing more than the balance: the balance goes negative. The difference is settled by a `Sale` transfer at lousa + markup (R$ 10,00/saca default) or a `Correction` from another partner.
6. Partner-contract link on a withdrawal (sócio sales, ADR 0019).

**Tables.** `inventory.movements`/`movement_lines`/`stock_balances`; `finance.withdrawals`, `finance.withdrawal_charges`, `finance.titles`/`installments`; inbox and audit.

**"Oldest safra first?"**
- **Production does the opposite: newest harvest with enough balance first**, and a harvest can be chosen manually.
- **Decided 2026-11-27 (B13):** FIFO by safra, oldest first, continuing to the next harvest (one ticket may span several harvests), no manual selection.
- → **SPEC ONLY**: `docs/product/features/outbound-fifo-by-harvest.md` (#99) on `origin/agent/po-rules`, replaces ADR 0013 D2, blocked by Q-H1..Q-H4.

**"Fee charged at withdrawal?"**
- Yes, already in production, but as one flat company rate read at withdrawal time, editable per withdrawal.
- B10 changes this to the rate locked at receipt per moisture/impurity → **SPEC ONLY** (#98).
- #84 waiver: **IN PROGRESS — origin/agent/c84a**.

**Status.** Withdrawal with flat fee: **IMPLEMENTED**. FIFO: **SPEC ONLY**. Variable fee: **SPEC ONLY**.

**Tests.**
- `finance/.../movement/apply.rs`: `an_exit_from_a_producer_is_a_withdrawal_charged_by_the_fee`, `without_a_fee_the_withdrawal_waits`, `a_sale_transfer_to_a_producer_takes_the_lousa_of_its_moment_plus_the_markup`, `reversing_a_withdrawal_removes_its_receivable_unless_it_was_settled`, `a_withdrawal_waiting_for_its_fee_is_canceled_by_the_reversal_with_no_title`.
- `finance/.../withdrawal/update.rs`: `setting_the_fee_values_it_and_creates_then_updates_the_receivable`, `a_receivable_with_a_settlement_keeps_the_fee`.
- `withdrawal/cancel.rs`: `a_withdrawal_not_charged_is_canceled_with_its_receivable`.
- `settings/update.rs`: `setting_the_fee_values_the_pending_withdrawals`.
- `inventory/.../post_ticket_stock.rs`: `an_outbound_ticket_comes_out_of_the_latest_started_harvest_with_enough`, `an_outbound_ticket_ignores_harvests_that_start_after_its_date`, `a_producers_exit_falls_back_to_sem_safra_he_has_then_the_latest_started_harvest`, `the_harvest_a_user_chose_wins_and_an_exit_carries_the_buyer`.
- `withdrawal/partner_contract_link.rs`: `links_a_withdrawal_that_was_not_linked_and_audits_it`.

**Known gaps.**
- The harvest order contradicts B13. The current tests assert "latest started harvest" and will have to be rewritten.
- The fee is charged on every saca withdrawn, wet or dry (`drying-cost.md`). Under B10, grain bought by the cerealista must pay no fee, and grain withdrawn beyond receipts needs a rule (Q-F4).
- The fee rate at withdrawal is the current setting, not the one in force at receipt. A setting change re-prices nothing past, but applies to old deposits withdrawn later.
- One ticket = one harvest today. FIFO spanning harvests needs multi-line exits and multi-harvest withdrawals in `finance`.

---

### Flow 6 — Preço da lousa (daily price per grain)

**Trigger.** A member with `board_price:create` posts a price (`POST /board-prices`, `RegisterBoardPriceUseCase`, `finance/src/application/usecases/board_price/register.rs`).

**Steps (as built).**
- `BoardPrice` (`finance/docs/board-price-and-settings.md`) is a per-product history, not per day:
  - `effective_at` defaults to now, never in the future;
  - unique `(company_id, product_id, effective_at)`;
  - `price_per_sack` > 0, cents per 60 kg;
  - several entries per day are allowed;
  - entries are immutable (no update route); delete only if unused (`board_price_in_use`).
- The lousa in effect at a moment = the latest `effective_at` ≤ moment (`BoardPriceRepository::in_effect_at`).
- For a date-only operation (purchase `purchased_on`), `choose_board_price` (`finance/src/application/usecases/commercial.rs`) takes the entry in effect at **end of that date in Brasília** (`calendar::end_of`), unless the request names another entry in effect at some moment of that date (`board_price_not_in_effect`).
- No entry → `board_price_missing`.
- Users: spot purchases (lousa + adicional), ToBeFixed purchase contracts (lousa + premium), and sales to a producer (lousa at `occurred_at` + markup). Registering a lousa entry prices sales to producers that waited for one.
- Every priced item keeps `board_price_id` and a copy of the price, so later entries never re-price.
- Not per harvest (an optional harvest is noted as a possible additive column).
- Grain-merchant feature (screens; `company-kinds.md`).
- Tables: `finance.board_prices`, `finance.purchase_spot_prices`, `purchase_items.board_price_id`, `sale_items.board_price_id`.

**Backdated purchase (B12).**
- **Decided 2026-11-27**: a backdated purchase takes the business time (`purchased_at`, date and time) and the lousa of that moment.
- Production uses the end-of-day entry by default. The user can still pick an earlier entry of that day by hand.
- → **SPEC ONLY** (backlog #96; `stock-and-pricing.md` on `origin/agent/po-rules`). Old purchases keep their date and price.

**Status.** **IMPLEMENTED** (lousa history and pricing). B12: **SPEC ONLY**. Lousa per harvest: **IDEA**.

**Tests.**
- `finance/.../board_price/register.rs`: `posts_a_lousa_entry_for_a_grain`, `the_lousa_changes_several_times_a_day_but_never_twice_at_the_same_moment`, `rejects_the_future_and_a_product_outside_grain`, `prices_the_sales_to_producers_that_waited_for_a_lousa_at_their_moment`.
- `purchase/register.rs`: `a_spot_purchase_takes_the_lousa_of_the_day_plus_the_premium_in_two_installments`, `a_later_lousa_entry_does_not_change_a_priced_purchase`, `the_named_entry_must_be_in_effect_on_that_date`, `without_a_lousa_in_effect_it_is_refused`.
- `receiving_capacity.rs`: `a_product_without_a_lousa_stops_the_figure_but_not_the_parts`.

**Known gaps.**
- End-of-day default vs B12.
- No per-harvest lousa (old and new crop at different prices).
- A lousa entry can be posted retroactively (any past `effective_at`). Combined with "latest at or before", a late entry for a past moment changes which entry a later-registered backdated purchase defaults to. This is not audited as a correction. UNKNOWN whether intended.

---

### Flow 7 — Funrural withholding (1,63%) and its competence month

**Production (as built, #26 slices 1–3; `finance/docs/withholdings.md`).**
- `WithholdingTax` registry: name, rate in hundredths of a percent (`163`), `withheld_by_default`, `active`, `payee_id` (for example the Receita Federal as partner), `due_day`.
- `ProducerWithholding` overrides per producer ("na nota" withheld / "na folha" not withheld).
- `PurchaseWithholding` copies name and rate per purchase.
- `MonthlyWithholding` is one payable per tax and month (`TitleOrigin::MonthlyWithholding`, category `WithheldTax`, "Funrural retido em mm/aaaa", due on `due_day` of the next month).

Steps:
1. Purchase register or update chooses the taxes (`withholding::choose_taxes`): the request list, or the producer's settings or defaults.
2. Amount = gross × rate / 10 000, half-up per tax.
3. The producer payable = net.
4. Each amount is added to the `MonthlyWithholding` of **`first_of_month(purchased_on)`** (`finance/src/application/usecases/withholding.rs::month_changes`).
5. Undo: `Canceled`, or `Reverted` when the month was already paid.

**"Only on purchases with an NF?"**
- **No.** Production withholds according to the producer setting or tax default whether or not any NF exists. Nothing reads fiscal or document data for the decision ("Nothing else decides it: not the producer's document (CPF or CNPJ), and not a contract", `withholdings.md`).
- No decision or spec found that restricts Funrural to purchases with an NF (**NOT FOUND** as a rule; see open questions).
- Decision 2026-10-26: "Funrural withheld: grain merchant only" is applied as a screen restriction only (`finance/docs/company-kinds.md`). The backend serves both kinds, and the competence spec lists `Farm, GrainMerchant`.

**Competence by NF.** **IN PROGRESS — branch `origin/agent/whf1`** (slices K + F1, rebuilt after the lost 2026-11-19 version). ADR 0028 rebuilt is on `origin/agent/w190-adr0028`. Spec `docs/product/features/withholding-competence-by-nf.md`.
- Board (w192): QA approved, Code Reviewer approved, a delta pending, integrates after #84 S1-F for migration order.
- User decisions: 2026-11-18 spec; 2026-11-25 F-1..F-10.

| Aspect | Production (`origin/main`) | whf1 (in progress) |
|---|---|---|
| Month of the withheld amount | `purchased_on` month | `competence` stored per purchase, with `competence_source` |
| Resolution order | n/a | (a) `issued_on` of active received fiscal invoices linked to the purchase or its payable → `fiscal_invoice`; (b) AAMM of a valid NF-e access key of a linked nota fiscal document (typed or a 44-digit run in the file name) → `access_key`; (c) typed issue date of a keyless document → `document`; (d) `purchased_on`. The decision's "NF issue date, fallback purchase date" is refined by F-3 (key before typed date) |
| Several NFs | n/a | earliest month plus warning `notes_in_different_months` (Q-1 a) |
| Plausibility | n/a | note month between purchase month − 12 and the current month (F-9); otherwise ignored (`out_of_range`) |
| Paid months | `withholding_month_settled` on purchase updates | moves into or out of a paid month are held as `competence_pending` (`held_entering_settled`, `held_leaving_settled`, `emptying_settled_month`, `held_installments`); never emptied even when forced (F-2/F-8) |
| History | n/a | owner-only `POST /purchase-withholdings/recompute-competence`: dry run → apply with `plan_digest`; forced apply with a note; "pago a mais" derived, payable keeps the paid amount (F-7); production run only after the user's "pode aplicar" |
| Deploy | — | migrations `finance/migrations/20261126100000_add_purchases_competence`, `..100100_fill_purchases_competence` (all rows = `purchased_on`, source `purchased_on`), `..100200_add_fiscal_notes_issued_on`, `..100300_add_purchases_competence_pending_index`; startup replay only marks `awaiting_recompute`, no money moves (F-1); `NOT NULL` in N+1 (F-6); forward-fix only after the first move; no-overlap deploy |
| List period | `purchased_on` | `period=competence` default (F-5) |
| Events | — | `FiscalNoteChanged` (with `issued_on`), new `WithholdingCompetenceStale` (`shared_kernel/src/events/{fiscal,finance}.rs`) |

**Tests.**
- Production, `finance/.../purchase/register.rs`: `the_funrural_is_withheld_by_default_and_the_producer_payable_is_the_net`, `the_month_payable_to_the_government_is_created_due_on_the_tax_day_of_the_next_month`, `the_month_payable_grows_with_each_purchase_and_the_next_month_starts_its_own`, `a_producer_on_payroll_has_nothing_withheld_unless_the_request_names_the_tax`, `a_later_rate_keeps_the_purchase_copy_and_applies_to_the_next_purchase`, `each_amount_rounds_half_up_to_the_cent`, `installments_must_add_up_to_the_net_value`.
- Production, `movement/apply.rs`: `reversing_a_purchase_cancels_its_withholdings_and_takes_them_off_its_month`, `reversing_a_purchase_whose_payable_has_a_settlement_keeps_its_withholdings_in_the_month`.
- Production, `harvest_position.rs`: `a_purchase_with_the_funrural_withheld_counts_at_its_gross_price`.
- whf1, `finance/src/enterprise/value_objects/competence.rs`: `a_fiscal_invoice_issued_in_october_wins`, `a_key_in_the_file_name_counts_when_none_is_typed`, `only_a_maximal_run_of_exactly_44_ascii_digits_is_a_key`, `invoices_in_different_months_take_the_earliest_with_the_warning_text`, `the_bounds_are_twelve_months_back_and_the_current_month`, `without_any_note_the_purchase_month_counts`.
- whf1, `finance/src/infra/database/competence_tests.rs`: `a_fiscal_invoice_of_october_moves_a_september_purchase_in_the_same_transaction`, `a_paid_september_holds_the_move_as_pending_and_moves_nothing`, `a_replayed_note_marks_awaiting_recompute_without_moving_money`, `the_recompute_plans_without_writing_then_applies_with_the_same_digest`, `a_forced_apply_never_empties_a_paid_month_and_applies_the_rest`, `the_fill_copies_the_purchase_month_and_changes_no_version_or_amount`, `the_competence_down_migration_refuses_while_a_month_moved`, `a_link_racing_a_purchase_update_never_deadlocks_and_keeps_the_months_consistent`.
- whf1, `qa_competence_tests.rs`: `ac_2a_the_key_month_wins_over_a_typed_september_date`, `ac_9_a_link_into_a_paid_october_is_held_entering_and_moves_nothing`, `ac_18_a_forced_apply_never_empties_a_paid_month_and_applies_the_rest`.

**Known gaps.**
- Production puts Funrural in the purchase month, so the DARF diverges from the accountant. Real case per spec: September withheld R$ 197,21 below what was paid.
- whf1 is not integrated. The first version was lost unpushed (memory note; spec "Provenance").
- No screen for recompute (slice 4c **IDEA**). The owner uses the API.
- Q-7 (ignored key's typed date) is built on its default.
- The "NF-only" question is open.
- A purchase whose NF has not been issued yet stays in the purchase month until a link or recompute.
- The upper plausibility bound moves with the clock, but nothing re-resolves at month turn.

---

## Open questions for the product owner

**party**
1. Several CNPJs per entity: where does the group live (party), and when is S5 scheduled? The user asked twice (2026-11-03, 2026-11-10) and it does not exist.
2. Title-case names: was a rule requested? No spec or decision was found. Confirm whether names should be normalized (and whether existing names are migrated).
3. Legacy migration of partners or opening balances from the previous system: is there a planned import beyond the assistant's 100-item preview? Who validates duplicates without a document?
4. B11: what counts as an "open account" (any open title? only grain-related?), and does the guard also block `remove` or only `purge`?

**weighing / drying (receipt)**
5. B10 / #98 Q-F1..Q-F7, especially Q-F3: fee per receipt requires splitting a producer's balance by receipt, which contradicts the current single-balance model.
6. Impurity: the scale has no impurity mark today. Which discount code carries impurity at each scale, and what if several do?
7. #84 S2 ("no moisture table") vs B10 (moisture/impurity table): confirm that service-linked tickets never use the table (Q-F5) and that the two fees can never apply to the same saca.

**inventory (ownership, withdrawals)**
8. B13 / #99 Q-H1..Q-H4: the position of sem safra, the remainder beyond every harvest, the own stock, and existing tickets. Should the manual harvest choice on repost for outbound tickets be removed entirely?
9. Should the receiving capacity count what negative-balance producers owe?

**finance (contracts, lousa, withdrawals)**
10. Sale contract with several buyers: production keeps a principal buyer and Fixed-only, while the 2026-11-10 decision removed the principal and allows ToBeFixed with a CNPJ per fixação. Confirm the migration of existing contracts and the slice order.
11. B14 / B15: confirm permission names, whether the owner bypasses, and whether a negative adicional also applies to ToBeFixed contract premiums (today `Contract` refuses `premium < 0`).
12. B12: the time zone and field for `purchased_at`. Should the lousa's retroactive posting (past `effective_at`) be restricted or audited as a correction?
13. Withdrawal fee: under B10, which rate applies to grain received before the table existed (Q-F4)? Should `withdrawal update` of `fee_per_sack` survive?

**finance (Funrural)**
14. Is Funrural withheld only on purchases backed by a producer NF? Production withholds regardless of NF, and no rule was found either way.
15. Funrural for farms: the 2026-10-26 decision says grain merchant only, but the backend serves both kinds and the competence spec lists Farm. Confirm.
16. Competence Q-7 (a document whose key is ignored never uses its typed date): confirm the default.
17. The recompute screen (slice 4c): is it needed before the first production recompute, or is the API enough?


## Flows 8–13

Scope of this part: Financeiro (8), document attachments (9), NF-e import as history (10), Fazenda insumos stock (11), field applications per talhão (12), cost per talhão / safra / machine (13).

**Sources and conventions**

- Production lineage: `origin/main` = `build/first-round` at `ed520ad6`, read in the worktree `/home/dev/projects/scvc-system.wt/dossier`. Paths below are relative to the repository root.
- In-flight branches were read with `git show` / `git diff origin/main...<ref>` and never checked out. Anything from them is labelled **IN PROGRESS — branch X**.
- User decisions come from `docs/delivery/decisions.md` on `origin/agent/w192` (cited as "decisions.md, <date>").
- Status labels: **IMPLEMENTED** (code + tests), **PARTIAL**, **SPEC ONLY**, **IDEA**, **NOT STARTED**, **NOT FOUND** (searched, nothing in code, docs or decisions).
- "Tests" means test functions that exist in the tree (`#[tokio::test]` / `#[sqlx::test]`). Nothing was run for this dossier: no build, no tests, no database.
- Money is integer cents (`i64`). Grain is in grams. Areas are in m². Sacas are 60 kg (`crates/finance/CLAUDE.md`, `crates/farming/CLAUDE.md`).

---

### Flow 8 — Financeiro: payables/receivables, parcelas, baixas, accounts, opening balance, cards, sócio withdrawals

**Module:** `backend/crates/finance`. Canonical rules: `crates/finance/docs/accounts-and-transactions.md`, `crates/finance/docs/titles-and-settlements.md`, ADR 0022 (finance entry correction), ADR 0025 (shared company accounts and the card account kind), ADR 0003 (barter offset).

#### 8.1 Accounts (banco / caixa / cartão)

- **Trigger:** `POST /accounts`, `PATCH /accounts/{id}`, `DELETE`, purge, and `POST /accounts/{id}/transfer`.
- **Steps:**
  - `application/usecases/account/register.rs` creates an `Account` (`enterprise/entities/account.rs`). `kind` is one of `AccountKind::{Bank, Cash, Card}`. Bank details are required for `Bank` only. The account takes an `opening_balance` (may be negative) and an `opening_on` date.
  - `transfer.rs` (`TransferBetweenAccountsUseCase`) writes two `Transaction`s, one `Out` and one `In`. Both have origin `Transfer` and share one `transfer_id`.
- **Tables written:**
  - `finance.accounts`
  - `finance.bank_accounts` (1:1, bank accounts only)
  - `finance.transactions`
- **Derived results:**
  - The balance is never stored. It is `opening_balance + Σ live transactions`, computed in `get` and `list`.
  - Each transaction carries `balance_after`.
  - A card account counts in the receiving capacity "Caixa" (`application/usecases/receiving_capacity.rs`; user decision U-2 (a), 2026-11-11).
- **Status:** IMPLEMENTED.
- **Tests:**
  - `crates/finance/src/application/usecases/account/{update,list,transfer}.rs` (inline tests)
  - `crates/finance/src/infra/http/card_account_qa_tests.rs`
  - `crates/finance/src/infra/database/card_account_migration_tests.rs`
- **Known gaps:**
  - A card is "an ordinary account: no bill, closing or due day (#47)". Paying the card bill is a transfer from a bank account (accounts-and-transactions.md, `AccountKind`).
  - The migration `20261111170000_allow_card_accounts` is forward-fix only once a card exists.

#### 8.2 Editing the opening balance after transactions exist

- **Trigger:** `PATCH /accounts/{id}` with `opening_balance` and/or `opening_on`.
- **Steps** (`application/usecases/account/update.rs`; ADR 0022 S3):
  - Before the account's first transaction (`has_transactions`), `kind`, `opening_balance` and `opening_on` are all editable.
  - After it:
    - `kind` is locked (`account_has_transactions`, field `kind`).
    - `opening_balance` and `opening_on` are editable by the **owner only** (403 for anyone else).
    - `opening_balance` takes any value. No transaction row is rewritten; every balance simply follows.
    - `opening_on` may move up to, but not past, the first live transaction's date.
  - `write_account` takes `FOR UPDATE` on the account. A new or moved transaction re-checks `opening_on` under `FOR SHARE`.
  - The audit record is `finance.account.update` with before/after.
- **Tables written:** `finance.accounts` only.
- **Derived results:** every balance and every `balance_after` shifts by the delta.
- **Status:** IMPLEMENTED.
- **Tests:**
  - `account/update.rs`: `ac_25_the_owner_corrects_the_opening_balance_and_every_balance_follows`, `ac_26_the_opening_date_moves_up_to_the_first_live_transaction_and_the_kind_stays`, `ac_27_only_the_owner_corrects_the_opening_once_there_are_transactions`, `ac_17_a_card_keeps_its_kind_once_it_has_an_entry`
  - `crates/finance/src/infra/database/account_opening_tests.rs`: `the_database_keeps_the_kind_and_no_live_row_before_the_opening`, `an_opening_date_racing_a_new_transaction_never_leaves_a_row_before_it`
- **User decisions:**
  - decisions.md 2026-11-09 Q-A (a); 2026-11-13 ~04:10, which confirms owner-only.
  - The real case behind the feature: an opening balance of R$ 945k on an account that held R$ 395 (decisions.md 2026-11-09).
- **Known gaps:**
  - Open with the user since 2026-11-13 ~21:10: whether "somente o Dono" for correcting transactions means "owner by default, grantable" (as built: permissions `transaction:update` and `settlement:update`) or "owner only, never grantable".
  - Period close does not exist (decision 5a, 2026-11-09). Any past balance can change at any time.

#### 8.3 Manual transactions (lançamentos) and their correction

- **Trigger:**
  - `POST /transactions`: a manual `In` or `Out`, with a category and, for an `Out`, an optional `planting_id`.
  - `PATCH /transactions/{id}` with `version` (ADR 0022 S1).
  - `DELETE`.
- **Steps:** `application/usecases/transaction/{register,update,remove}.rs`.
  - In/Out direction never switches.
  - A transaction that belongs to a settlement is refused (`transaction_from_settlement`); it is corrected through its settlement.
  - A transfer is corrected from either side, and both rows change in one commit.
- **Tables written:** `finance.transactions`, which has a `version` column.
- **Status:** IMPLEMENTED.
- **Tests:**
  - `transaction/update.rs`: `ac_1_…` through `ac_7_…`, e.g. `ac_5_a_transfer_is_corrected_from_its_in_side_both_rows_in_one_commit`
  - `crates/finance/src/infra/database/transaction_correction_tests.rs`
  - `crates/finance/src/infra/database/correction_tests.rs`

#### 8.4 Contas a pagar / a receber (titles) and parcelas (installments)

- **Trigger:**
  - Manual: `POST /titles` (`application/usecases/title/register.rs`).
  - Generated, by an operation: grain purchase, sale, fixation, grain withdrawal (drying/cleaning fee), freight, input purchase, brokerage, monthly withholding, employee payment. Origins are listed in `TitleOrigin`, titles-and-settlements.md.
  - From an NF-e's duplicatas: see Flow 10.
- **Steps:**
  - A `Title` aggregate (`enterprise/entities/title.rs`) is saved together with its `Installment`s and a `version`.
  - `partner_id` is optional only on a manual payable ("Sem favorecido"). The database enforces this with `titles_partner_check`.
  - The category must match the kind (`category_kind_mismatch`).
  - An operation generates at most one title: unique `(origin, origin_id)` among live titles.
  - Update: the description, the category, and a manual payable's plantio can change at any time. Installments change only while no settlement exists.
  - A generated title's total is fixed (`title_total_fixed`). It is corrected at the source operation.
- **Tables written:**
  - `finance.titles`
  - `finance.installments`, primary key `(title_id, number)`. `company_id` is filled by `unit_of_work.rs` `insert_installments` (ADR 0020).
- **Derived results:**
  - `amount`, `settled_amount`, `open_amount`, `status`, `overdue` (Brasília today), `next_due_on`.
  - `GET /titles` `meta.totals`: `open_amount` and `overdue_amount`.
- **Status:** IMPLEMENTED.
- **Tests:**
  - `title/register.rs`, e.g. `registers_a_manual_payable_with_its_installments`, `a_manual_payable_is_saved_without_a_payee`, `a_receivable_without_a_partner_is_refused`
  - `title/update.rs`
  - `crates/finance/src/infra/database/tests.rs`
- **IN PROGRESS — branch `origin/agent/c84a` / `origin/agent/s84f`:** service contracts (#84) add a new generated title origin. The migration is `crates/finance/migrations/20261125100200_add_service_statement_title_origin.up.sql` (backlog #84; `crates/finance/docs/service-contracts.md` on those branches).

#### 8.5 Settlements (baixas), estorno and correction

- **Trigger:**
  - `POST /settlements` (`settlement/register.rs`)
  - `DELETE /settlements/{id}` (estorno, `settlement/remove.rs`)
  - `PATCH /settlements/{id}` (`settlement/update.rs`, ADR 0022 S2)
- **Steps:**
  - A settlement of one installment carries `amount`, `interest` (juros e multa), `discount`, `settled_on` and `account_id`.
  - `Title::settle` refuses an amount above what the installment still owes (`settlement_exceeds_installment`).
  - Registering creates one `Transaction` (origin `Settlement`) of `amount + interest − discount`: `Out` for a payable, `In` for a receivable. The settlement, the title and the transaction are saved in one commit, under the title's version.
  - Estorno soft-removes the settlement and its transaction.
  - Correction re-derives the transaction (`Transaction::follow_settlement`).
  - Settlement kinds:
    - `Payment { account_id }`: the normal case.
    - `Offset`: barter compensation. No account, no transaction (ADR 0003).
    - `Intercompany { payment_id }`: paid with another company's offered account (ADR 0025; `application/usecases/intercompany/`).
- **Tables written:**
  - `finance.settlements`
  - `finance.transactions`
  - `finance.titles` (the version bump)
  - `finance.offsets` (barter only)
  - `finance.intercompany_payments` and the inter-company titles (ADR 0025)
- **Status:** IMPLEMENTED.
- **Tests:**
  - `settlement/register.rs`: `settles_a_payable_and_takes_the_money_out_of_the_account`, `ac_16_settles_a_payable_on_a_card_and_its_balance_goes_negative`, `never_more_than_the_installment_owes`
  - `settlement/update.rs`: `ac_12_…`, `ac_14_never_more_than_the_installment_owes_without_this_settlement`, `ac_18_a_barter_offset_is_never_corrected`
  - `settlement/remove.rs`: `the_estorno_reopens_the_installment_and_removes_the_transaction`
  - `application/usecases/intercompany/tests.rs`
  - `app/src/router/tests/qa_78_s1a.rs`, `qa_78_s1b.rs`
- **Known gaps:**
  - No bulk-settlement screen. Bulk settlement goes through the assistant (preview, up to 100 per batch; decisions.md 2026-11-09 Q-B (a)).
  - The real case behind correction: 175 settlements had been imported with the NF-e date instead of the PIX date (decisions.md 2026-11-09).
  - Still open (ADR 0025 U-5): whether the two companies settle the inter-company amount between them later.

#### 8.6 The virtual account "Sicredi - Marco Filho"

- **Search performed:**
  - `grep -i "sicredi.{0,5}marco"`, "conta virtual" and "virtual account" over the production tree (code, migrations, docs, frontend design docs) and over every in-flight branch listed above (`git grep`).
  - `decisions.md` on `origin/agent/w192`.
- **Result:** **NOT FOUND.**
  - "Sicredi" appears only as an account name in test fixtures, e.g. `account/update.rs` ("Sicredi PJ", 94_500_000) and `receiving_capacity.rs` tests.
  - "Marco Filho" appears only as a **partner whose grain balance** is being corrected (`docs/product/features/manual-movement-reversal.md` AC-6, decisions.md 2026-11-19). That is stock, not money.
- **Inference (not verified):** if such an account exists, it is production **data**, a row in `finance.accounts`, and there is no production access for this review.
- **Closest documented concept:** "Money that isn't the company's (Cartão and Conta Marquinho, Cartão Marco …): assumption, to revisit with the user (not answered): a label only, the company owes nobody" in `docs/product/features/purchase-requests-and-quotes.md` § Expenses, backlog #47 (**IDEA**).
- **Status:** NOT FOUND in code. Meaning and treatment are unknown.

#### 8.7 Partner withdrawals of money (retirada de sócio / pró-labore)

- **Search performed:** "retirada de sócio", "pró-labore", "partner withdrawal" across code, docs and branches.
- **Result:** **NOT FOUND** as a concept.
- **Easily confused with:**
  - In `finance`, "withdrawal" (`Withdrawal`, `/withdrawals`) means a **grain** pickup (retirada de grão) with its drying/cleaning fee receivable (`crates/finance/docs/purchases-sales-withdrawals.md`).
  - Sócios exist only as `Settings.shareholder_ids`, whose grain counts as the house's (`crates/finance/docs/board-price-and-settings.md`), and as partner contracts (ADR 0019: a sócio's grain sale; his grain withdrawals linked to it, "no company finance").
- **How it can be recorded today:** as a manual `Out` transaction with a user-created expense category.
- **Consequence:** it then counts as an **expense** in the category report (`category/report.rs`) and in the sócios' expense report (`GET /finance/reports/expenses`, `crates/finance/docs/expense-report.md`). Neither report has an exclusion for equity withdrawals. Their only exclusions are payroll, `grain_purchase`, `withheld_tax` and the inter-company categories.
- **Status:** NOT STARTED / no spec.

#### 8.8 Card purchases (company, amount, installments)

- **Built:**
  - A card is an account (`AccountKind::Card`, ADR 0025 S2).
  - A payable settled from the card account lowers the card's balance (`ac_16_settles_a_payable_on_a_card_and_its_balance_goes_negative`).
  - A card of company A can pay company B's payable through an inter-company payment, with an inter-company receivable/payable (ADR 0025 S1-B, `docs/product/features/shared-company-accounts.md`).
- **Not built:**
  - A card registry with closing and due days.
  - The bank as payee.
  - A card purchase's installments generated as a payable to the bank on the bills' due dates.
  - The bill.
  - All of this is user-decided but unspecified: `purchase-requests-and-quotes.md` § Expenses, backlog #47, status **idea**.
- **Workaround today:** a manual payable with N installments (payee optional) and a category, settled from the card account.
- **Status:** PARTIAL. The card as an account is implemented; card installments and bills are IDEA.

---

### Flow 9 — Document attachments (NF, boleto, notinha/cupom, comprovante) and how they become queryable

**Module:** `crates/finance` (`documents_router`, mounted in `app/src/router.rs`). Canonical rules: `crates/finance/docs/documents.md`, ADR 0016 with Amendments 1–6, spec `docs/product/features/document-attachments.md` (AC-1..AC-60).

- **Trigger:**
  - `POST /documents` (multipart: `type`, typed fields, `links` to 1–50 titles or settlements, `file` last, `Idempotency-Key`)
  - `POST /documents/{id}/replace`
  - `POST /documents/xml-preview`
  - `POST /documents/{id}/links`, `DELETE /documents/{id}/links/{link_id}`
  - Assistant: an upload link and the attach page (`backend/mcp/src/attach.rs`, ADR 0023). Through the assistant, `finance_document_link` is `write_s`, while create, replace and unlink are `closed` (`backend/assistant-operations.txt`).
- **Steps** (`application/usecases/document/{upload,create,link,fields,replace,preview,read,summary,purge}.rs`; `infra/database/document_repository.rs`):
  1. Checks before the body is read:
     - permissions (Decision 8)
     - targets alive
     - the settlement not reversed (`settlement_reversed`)
     - at most 10 visible documents per target (`attachment_limit`)
  2. The file streams to the bucket. The type is read from the magic bytes. Size and SHA-256 are counted.
     - Limits: photo 10 MB, PDF 20 MB, NF-e XML 1 MB.
     - A JPEG/PNG still carrying EXIF/XMP is refused (`photo_has_metadata`).
  3. An NF-e XML is parsed and its signature verified by the shared kernel (`shared_kernel::nfe::read_verified` via `documents::nfe::KernelNfeReader`).
     - An unverified XML needs `confirm_unverified_signature`.
     - All fields read from the XML are locked (`field_read_from_file`).
  4. One transaction:
     - lock the target titles in id order
     - write the idempotency row
     - re-check targets and limits
     - write the document, version, typed satellite, links and audit
  5. Same bytes or same `transaction_id` elsewhere: 409 `possible_duplicate`. Same access key: link to the existing note (one record per key).
- **Typed fields per type** (satellite tables, each with `source` `manual` / `xml` / `digitable_line` / `extracted`):

  | Type | Table | Fields |
  |---|---|---|
  | nota fiscal | `document_invoices` | access key (mod-11), number, series, issuer/recipient CPF/CNPJ, issue date, total, `fiscal_invoice_id`, signature verdict, `content_digest` |
  | boleto | `document_boletos` | digitable line (47/48), with the due date and amount derived from it, beneficiary |
  | comprovante / recibo | `document_payment_proofs` | paid_on, amount, bank, `transaction_id` |
  | cupom / notinha | `document_receipts` | date, amount, establishment, NFC-e key |

- **Tables written** (all in schema `finance`):
  - `documents`, `document_versions`, `document_links` (append-only), the four satellites above, `document_idempotency`
  - `fiscal_notes`: a projection fed by `FiscalNoteChanged` (`infra/events/fiscal_note_changed.rs`, `ProjectFiscalNoteUseCase`)
  - `categories.is_payroll`
- **How documents become queryable:**
  - **Search:** `GET /documents?type=&from=&to=&title_id=&settlement_id=&q=&duplicate=`.
    - `q` searches only the **original file name and the description**, case- and accent-insensitive (`original_name_search LIKE`, `document_repository.rs` ~L1172).
    - `from`/`to` filter on the document date (`r.document_date`).
    - There is **no search by amount, issuer, CNPJ, access key or boleto line** in the list.
  - **Lookup:** `GET /documents/duplicates?sha256=&access_key=&transaction_id=` finds by key, hash or bank transaction id.
  - **Derived indicators on titles** (computed views, never stored): `titles_missing_receipt` ("sem comprovante"), `titles_missing_invoice` ("sem nota fiscal"), `titles_receipt_mismatch` ("divergência"). They are exposed as `GET /titles?receipt=with|without&invoice=with|without&mismatch=true` and on each title and settlement (`indicators`, `documents_count`, `receipt_missing`).
  - **OCR:** **NOT STARTED.**
    - The `source` value `extracted` exists in `enterprise/entities/document.rs`, but nothing writes it.
    - OCR is "phase 2, design for it" (decisions.md 2026-11-05; invoice-import AC-10/AC-26).
    - A scanned PDF or photo is stored with **manually typed** fields only.
  - **Export:** an async ZIP with files plus `documentos.csv`, `documentos_vinculos.csv` and `documentos_versoes.csv`.
- **Retention and payroll restriction:**
  - Fiscal types are kept 5 years (`shared_kernel::retention::FISCAL_DOCUMENT_YEARS`).
  - Type `outro` is purged when its last link goes.
  - The daily job `purge_expired_documents` runs at 03:00 Brasília.
  - Documents on payroll titles are hidden without `payroll:read`.
- **Status:** IMPLEMENTED. OCR and value/issuer search are NOT STARTED.
- **Tests:**
  - `crates/finance/src/infra/database/document_tests.rs` (69 `sqlx::test`), e.g. `one_pix_links_five_settlements_in_one_request_and_the_file_is_stored_once`, `the_receipt_and_invoice_filters_follow_the_documents_at_once`, `the_list_searches_the_original_name_without_accents_or_separators`, `attaching_or_linking_a_document_never_moves_stock`, `the_job_purges_outro_at_once_and_the_others_after_retention`
  - `crates/finance/src/infra/http/document_tests.rs`
  - `crates/finance/src/infra/database/document_explain_tests.rs`
  - `app/src/router/tests/documents_app_integration.rs`, `qa_documents_app.rs`, `qa_s2_small_upload.rs`
- **Known gaps:**
  - Documents link only to titles and settlements. They do not link to input purchases, field applications or stock movements directly; an input purchase is reachable through its generated payable.
  - The 7 MB upload failure of 2026-11-18 (proxy timeout) is not yet addressed in code. **IN PROGRESS — branches `origin/agent/w190` / `origin/port/cameras-service-contracts`:** ADR 0029 (chunked, resumable upload) is accepted (decisions.md 2026-11-26 night) and spec #81 is on `origin/agent/w198`. **No code on any of the listed branches** (`git diff --name-only` shows docs only).

---

### Flow 10 — NF-e import as history (must never move stock by itself)

**Module:** `crates/fiscal`. Canonical rules: `crates/fiscal/docs/import.md`, ADR 0018 (Decision 9 double payable, Decision 10 stock invariant), spec `docs/product/features/invoice-import.md` (AC-8, AC-18, AC-24, AC-25).

- **Trigger:**
  - Screen `/fiscal/importar`: `POST /invoice-imports`, then `POST /invoice-imports/{id}/files` (XML, PDF/DANFE or zip), then `POST /invoice-imports/{id}/confirm`.
  - Assistant: `fiscal_invoice_import_confirm` (`write_s`).
  - Integration keys (`invoice_import:create`).
- **Steps** (`crates/fiscal/src/application/usecases/import/{create,upload,analysis,confirm,jobs}.rs`):
  - Files are staged in a batch (24 h). They are analysed:
    - signature
    - "not this company" (AC-3)
    - already imported / removed key
    - homologation
    - a CT-e is refused
  - On confirm, each XML is re-analysed and kept as an `Invoice` (direction received, or issued elsewhere) with its details and duplicatas.
  - A PDF without an XML is kept as "Sem XML", with typed fields.
  - Jobs: `expand_invoice_import_zips`, `expire_invoice_imports`, `publish_fiscal_note_snapshots`. `purge_expired_fiscal_notes` is **off** until the accountant confirms U-1.
- **Tables written** (schema `fiscal` only):
  - `invoice_imports`, `invoice_import_files`, `invoice_import_idempotency`
  - `invoices`, `received_invoice_details`, `invoice_duplicatas`
  - invoice files, `pending_object_deletions`
  - Outbox events only: `ActionPerformed`, `FiscalNoteChanged`.
- **Verification that import cannot move stock or create payables (code read):**
  - `crates/fiscal/Cargo.toml` depends only on `shared_kernel` among internal crates.
  - Its ports `finance_directory.rs`, `ticket_directory.rs` and `product_catalog.rs` are **read** methods only: `sales`, `operation_ids`, `matching_operations`, `title_by_fiscal_invoice`, `payroll_titles`, `find`.
  - `grep` finds no `inventory.` or `finance.titles` / `transactions` / `installments` SQL in `crates/fiscal/src`.
  - The only fiscal business event is `FiscalNoteChanged` (`crates/shared_kernel/src/events/fiscal.rs`). Its only subscriber is `finance` (`crates/finance/src/infra/events/fiscal_note_changed.rs`), which upserts the read projection `finance.fiscal_notes`.
  - `inventory` subscribes exactly to `TicketStockRequested`, `TicketStockReversalRequested`, `PurchaseRegistered`, `InputPurchaseRegistered`, `FieldApplicationStockRequested`, `FieldApplicationReversalRequested`, `HarvestClosed` and `CompanyPurged` (`crates/inventory/src/infra/events/*.rs`). No fiscal event is among them.
  - Linking a note to an operation (`PATCH /invoices/{id}`, `fiscal.invoice_operations`) writes only fiscal rows. It never creates or changes a purchase or input purchase, so no stock event is re-published (ADR 0018 Decision 10 table).
  - **Conclusion: in the production code, importing, restoring or linking an NF-e cannot create an inventory movement or a payable.**
- **The one confirmed exception, for payables:**
  - "Criar conta a pagar/receber a partir das duplicatas": `GET /fiscal-notes/{invoice_id}/title-draft`, then `POST /titles/from-fiscal-note` (`crates/finance/src/application/usecases/title/from_fiscal_note.rs`, `TitleDraftFromFiscalNoteUseCase` / `CreateTitleFromFiscalNoteUseCase`; `crates/finance/docs/titles-from-fiscal-notes.md`).
  - It is never automatic. It needs the member's confirmation with `draft_sha256`.
  - It creates a **manual** title with `fiscal_invoice_id`. There is one live title per note (`titles_fiscal_invoice_key`).
  - Double-payable guards:
    - `invoice_operation_has_title`: a note linked to a purchase / sale / input purchase / freight cannot produce a duplicata payable.
    - `invoice_has_title`: fiscal refuses to link a note to an operation once a title exists from its duplicatas (`crates/fiscal/src/application/usecases/invoice/update.rs`).
    - Both sides serialize on `pg_advisory_xact_lock('nfe-title:'||invoice_id)`.
- **Derived results:**
  - "Sem operação" on notes.
  - "Sem nota fiscal" is false for a title whose note is active in `finance.fiscal_notes`.
  - The "attached_to" hint in the batch.
- **Status:** IMPLEMENTED.
- **Tests:**
  - `crates/fiscal/src/application/usecases/import/tests.rs` (44 `sqlx::test`): `import_and_restore_publish_no_stock_event` (the outbox holds only `ActionPerformed` / `FiscalNoteChanged`)
  - `crates/finance/src/infra/database/document_tests.rs`: `attaching_or_linking_a_document_never_moves_stock`
  - `title/from_fiscal_note.rs`: `a_note_without_duplicatas_or_with_an_operation_makes_no_title`, `a_second_confirm_answers_the_existing_title_and_creates_none`, `a_changed_draft_is_refused`, …
  - `crates/finance/src/infra/http/title_from_fiscal_note_tests.rs`, `crates/finance/src/infra/database/fiscal_note_title_tests.rs`
  - `app/src/adapters/finance_operation_directory.rs`: `operation_ids_of_titles_are_refused_until_integrated`, `matching_operations_answer_no_suggestion`
- **Known gaps:**
  - ADR 0018 Decision 10 lists four pinning tests. **Not found by name** in the tree:
    - `app` integration `an_old_imported_note_linked_to_a_purchase_leaves_stock_balances_unchanged`
    - `app` wiring `inventory_consumes_only_its_known_inputs`
    - finance `creating_a_title_from_a_fiscal_note_publishes_no_stock_event`
  - Only the fiscal outbox test (named `import_and_restore_…` rather than `import_link_and_restore_…`) and the documents test exist. The invariant therefore holds by construction, but nothing would catch a future `inventory` subscriber to `FiscalNoteChanged`.
  - Link suggestions are disabled: the adapter `matching_operations` returns `Vec::new()`.
  - Linking a note to a manual title is fail-closed: `operation_ids(Title)` answers 500 `internal` "until S5" (`crates/fiscal/docs/import.md`).
  - A double payable across **two different notes** is not guarded: for example, a duplicata payable from note A plus an input purchase linked to note B for the same goods. See Flow 12.

---

### Flow 11 — Fazenda insumos stock: receiving, conferência, entry into stock (seeds in bags)

**Modules:** `crates/finance` (input purchase), `crates/inventory` (entries, average cost), `crates/procurement` (purchase requests, upstream).

- **Trigger:** `POST /input-purchases` (screen `/financeiro/compras-de-insumos`; assistant `finance_input_purchase_register`).
- **Steps:**
  1. `crates/finance/src/application/usecases/input_purchase/register.rs` validates the request:
     - supplier (partner)
     - items with `product_id` outside `Grain` (`product_is_grain`), `quantity` in the product's smallest unit (g, ml, units) and `cost` (the item total, cents)
     - an expense category
     - either installments (whose sum must equal the items' total, `installments_total_mismatch`) or `paid_from` (account + date)
  2. It then saves, in one transaction:
     - the `InputPurchase`
     - its **generated payable** (origin `InputPurchase`, described "Compra de insumos (NF n) em dd/mm/aaaa")
     - a settlement if it was paid
     - the `InputPurchaseRegistered` event
  3. `crates/inventory/src/application/usecases/movement/register_input_purchase_entries.rs` (`RegisterInputPurchaseEntriesUseCase`) writes one `Entry` per item in the company's own stock (`owner_id` None) with its cost. This updates the **average cost** (`crates/inventory/docs/stock-balances.md`).
  4. A typed-wrong purchase is undone by reversing its entries in `inventory` (all or none). `finance` then cancels it and removes the payable, or marks it `Reverted` if it has settlements.
  5. Optional upstream: a `procurement` purchase request can be named (`purchase_request_id`). `PurchaseRequestExpenseChanged` then tells procurement the expense was recorded.
- **Tables written:**
  - `finance.input_purchases`, `finance.input_purchase_items`, `finance.titles`, `finance.installments`
  - optionally `finance.settlements` and `finance.transactions`
  - `inventory.movements`, movement lines, `inventory.stock_balances`
- **Status:** IMPLEMENTED for "purchase = immediate entry into stock".
- **Tests:**
  - `input_purchase/register.rs`: `registers_the_purchase_its_payable_and_the_event_for_the_stock`, `a_purchase_already_paid_is_settled_from_the_account`, `grain_is_not_an_input_and_the_category_is_an_expense`
  - `register_input_purchase_entries.rs`: `registers_one_entry_per_item_in_the_company_stock_even_for_a_removed_product`, `the_same_event_twice_registers_once`, …
- **Receiving / conferência:** **NOT FOUND.**
  - There is no "goods received" or "conferido" step between buying and entering stock.
  - `procurement` ends at "Comprado" plus the expense link (`crates/procurement/CLAUDE.md` statuses).
  - The input purchase writes stock at once, dated by the event.
  - A grep for "conferência" / "recebimento de insumos" over the code and every branch finds only the staff face check.
- **Seeds counted in bags (sacas ÷ 25):** **NOT FOUND.**
  - A `Seed` product may be measured in `Kilogram` or `Unit` (`crates/inventory/docs/products-and-harvests.md`). Quantities are integers in grams or units.
  - No bag-to-unit conversion exists in the backend or frontend (`grep` over `frontend/src/features/{finance,farming,inventory}`).
  - `procurement`'s `PurchaseUnit::Bag` ("Saco") is a label on a request's decimal quantity, unrelated to stock.
  - The user flagged seeds as an open question: "they leave through planting" (decisions.md 2026-11-19 ~13:20, Q-6).
- **Known gaps:**
  - There is no rejection event for input purchases. A bad item makes the event retry until it fails for good (`crates/inventory/docs/tickets-and-purchases.md`).
  - Opening stock typed at R$ 0 costs R$ 0 when applied ("Sem custo no estoque").

---

### Flow 12 — Fazenda applications per talhão; Integrada "Simples Remessa de Futura Entrega"

**Modules:** `crates/farming` (applications), `crates/inventory` (exits). Canonical rules: `crates/farming/docs/applications.md`, `crates/inventory/docs/tickets-and-purchases.md` § Field applications. Screens: `/lavoura/aplicacoes`.

- **Trigger:** `POST /field-applications`. The body carries:
  - `planting_id` (a talhão in a safra)
  - dates
  - `applied_area_m2`
  - optional `area_per_pump_m2` ("Q/bomba")
  - `operation` (Plantio / Adubação / Pulverização / Abastecimento / Outra)
  - items: product, `dose_per_area` with `dose_area_unit`, `quantity`
- **Steps:**
  1. `crates/farming/src/application/usecases/application/register.rs` pre-checks the farm's own balance (`StockDirectory.quantity`; `insufficient_stock` otherwise). It saves the application as `Requested` and publishes `FieldApplicationStockRequested`.
  2. `crates/inventory/src/application/usecases/movement/post_field_application_stock.rs` writes one `Exit` per item:
     - origin `FieldApplication(id)`
     - own stock
     - `used_in_harvest_id` = the plantio's safra
     - cost = the current **average cost**
     - all items or none
     It answers `FieldApplicationStockPosted` (or `…Rejected`).
  3. `apply_stock_result.rs` stores each item's `movement_id` and `cost` and sets the status to `Posted`.
  4. Cancel (`cancel.rs`) moves a posted application to `ReversalRequested`. `reverse_field_application_stock.rs` returns each product at the cost it left with, and the application becomes `Canceled`. A rejected application can be resent (`resend.rs`).
  5. Computed values:
     - suggested quantity = dose × area
     - `dose_per_pump` and `pumps` when Q/bomba is set
- **Tables written:**
  - `farming.applications`, `farming.application_items`
  - `inventory.movements`, movement lines, `inventory.stock_balances`
  - inbox/outbox rows
- **Derived results:**
  - The cost per application: the sum of the item `cost`s.
  - It flows into the plantio cost (Flow 13) and into `GET /harvests/{id}/costs`.
- **Status:** IMPLEMENTED.
- **Tests:**
  - `crates/farming/src/infra/http/application_tests.rs`: `an_application_asks_the_stock_is_posted_counts_in_the_cost_and_is_canceled`, `a_shortage_answers_422_and_writes_nothing_and_a_rejected_one_is_resent_or_canceled`, `a_grain_a_product_twice_or_a_future_date_is_invalid`, `a_planting_with_an_application_is_in_use_and_members_need_the_permissions`
  - `crates/farming/src/enterprise/entities/application.rs` (11 unit tests)
  - `post_field_application_stock.rs`: `takes_each_item_out_of_the_own_stock_at_its_average_cost_used_in_the_harvest`, `one_item_short_takes_nothing_and_rejects_naming_that_product`, `the_same_event_twice_is_a_duplicate`
- **"Ficha de aplicação" (the printed sheet):**
  - Production has no printable sheet.
  - **SPEC ONLY:** backlog #87, printable forms. Its first template is the Ficha de Aplicação (request `inbox-copy-readonly/specs/ficha-aplicacao/request.md`).
  - Spec v5 and ADR 0035 were approved by the user on 2026-11-26 night (decisions.md; spec on `agent/fa-po`, ADR on `agent/fa-arch`; these branches are not in this dossier's branch list and were not read).
  - The request explicitly leaves "posting the application into stock/cost" out of scope. The issued sheet is **not** an application.
- **Production data hazard** (`docs/product/features/manual-movement-reversal.md` lines 20, 169; `docs/delivery/log/2026-11-19-manual-reversal.md`):
  - The farm previously took agrochemicals out with **manual exits** ("Uso na Soja 2026/27", origin `manual`, `used_in_harvest_id` set).
  - Recording field applications for the same products would double-count both the stock and the safra cost.
  - The plan: reverse those manual exits first, which needs the manual reversal feature (in `ed520ad6`), and only on the user's "pode aplicar".
  - A company setting "Defensivos só saem do estoque por aplicação" is deferred (Q-5).
- **Integrada "Simples Remessa de Futura Entrega" as compra de insumos:**
  - **Search:** "integrada", "futura entrega", "remessa", "venda futura" over code, docs, decisions and every listed branch.
  - **Result: NOT FOUND** as a concept. The only "remessa" hit is a shareholder-contracts AC-18 note about the accountant.
  - What the code would do today:
    - The farm registers an **input purchase** for the delivered goods. This generates its **own payable** and stock entries.
    - The supplier's two notes (the venda-futura NF with duplicatas, and the remessa NF) can be imported as history. Neither creates anything.
    - If the member also clicks "Criar conta a pagar a partir das duplicatas" on the venda-futura note while the input purchase is linked to the remessa note, `invoice_operation_has_title` does **not** fire, because it is checked per note. A **double payable is possible**.
    - The guard works only when the **same** note is both linked to the input purchase and the source of duplicatas.
  - Separately, barter (#60, ADR 0003) covers inputs paid in sacas through a sale contract (`crates/finance/docs/contracts.md` § Barter). This is a different mechanism.
  - **Status:** NOT FOUND. No exclusion of the venda-futura NF exists.
- **Known gaps:**
  - One application per plantio. Splitting one expense across several talhões is backlog #51 (IDEA).
  - Applications are immutable: a mistake means cancel and re-register.

---

### Flow 13 — Cost per talhão / per safra / per machine: what can be answered today

| Question | Endpoint / report (production) | Code | Status |
|---|---|---|---|
| Cost of one talhão in one safra (plantio): applications + expenses, per ha / alq. paulista / alq. mineiro, productivity, cost per saca | `GET /plantings/{id}/costs`; screen `/lavoura/plantios/[id]`; assistant `farming_planting_costs` | `crates/farming/src/application/usecases/planting_costs.rs` (`PlantingCostsUseCase`), `figures.rs`; expenses via `finance::find_planting_expenses` (`crates/finance/docs/planting-expenses.md`) | IMPLEMENTED. Tests: `planting_costs.rs` `sums_the_posted_applications_newest_first_and_the_expenses_per_area`, `a_total_that_does_not_fit_is_refused`; `application_tests.rs` |
| All talhões of a safra compared, with safra totals | `GET /farming/reports/harvest?harvest_id=`; screen `/lavoura/comparacao`; assistant `farming_harvest_comparison` | `crates/farming/src/application/usecases/harvest_comparison.rs` | IMPLEMENTED. Test: `compares_every_plantio_of_the_safra_by_propriedade_and_talhao_with_the_totals` |
| Inputs consumed by a safra (all exits with `used_in_harvest_id`, manual exits included), per product | `GET /harvests/{id}/costs`; screen `/estoque/safras/[id]/custos`; assistant `inventory_harvest_costs` | `crates/inventory/src/application/usecases/harvest/costs.rs` | IMPLEMENTED. Test: `sums_the_exits_used_in_the_harvest_per_product_minus_their_reversals` |
| Expenses by category / for the sócios over a period | `GET /finance/reports/categories?from=&to=`, `GET /finance/reports/expenses?from=&to=` | `category/report.rs`, `expense_report/mod.rs` | IMPLEMENTED (company-wide, not per talhão) |
| Payroll employer cost per cost center (kinds `machine`, `silo`, `field`, `administrative`) | **No HTTP route.** `/payroll/cost-centers` CRUD and `/payroll/allocations` exist; `EmployerCostsUseCase` is exported in `crates/payroll/src/lib.rs` and used only in tests (`crates/payroll/src/infra/http/qa_p4_tests.rs`) | `crates/payroll/src/application/usecases/costs/mod.rs`; `CostCenterKind::Machine` in `enterprise/value_objects/kinds.rs` | PARTIAL (computed, not exposed) |
| Cost per machine (fuel, maintenance, hours) | none | No machine entity. `AllocationOrigin::MachineHours` exists only as an enum value. Fueling is a `FieldOperation::Fueling` on a **plantio**, not on a machine | NOT STARTED (decisions.md 2026-11-05 payroll U-8: "ready to link to a future machines register") |

- **How a plantio's cost is computed** (`crates/farming/docs/costs-and-yield.md`):
  - `total` = Σ cost of the `Posted` applications' items + Σ the manual payables and manual `Out` lançamentos that carry `planting_id`, at their full amount, paid or not.
  - Nothing is stored; everything is recomputed on read in `i128` with half-up rounding.
  - `cost_per_sack` = `total × 60 000 / final_grams` from the plantio's colheitas (`farming.harvest_records`).
- **What is not in the talhão cost:**
  - Farm overhead (salaries, energy). Explicitly excluded; backlog "a share of the farm's general expenses", Pending in `crates/farming/CLAUDE.md`.
  - Payroll allocated to a `field` cost center. The user decided "talhão share goes to the planting of the season covering the month" (decisions.md 2026-11-05, U-9), but `farming` reads only applications and finance expenses. `payroll` reaches `farming` only through `FarmingDirectory::find_field`, a name lookup.
  - Generated payables. An input purchase's or freight's payable cannot carry `planting_id`, because only manual payables can. Inputs reach a talhão only through stock and applications.
  - Expenses split across talhões (#51, IDEA).
- **IN PROGRESS — branch `origin/agent/w190` / `origin/agent/w198`:**
  - The custom dashboard (#80, ADR 0030) catalog has no cost or farming measure in S1.
  - A farm's position measures were explicitly deferred (U-2, decisions.md 2026-11-26 afternoon).
  - No code on these branches.

---

## Open questions for the product owner

**finance**

1. What is "Sicredi - Marco Filho"? An account of which company, a sócio's personal account used for company payments, or a label for "money that isn't the company's" (#47 assumption, never answered)? How should its balance count in Caixa / receiving capacity?
2. Retirada de sócio (money): should it be a distinct concept, for example a transaction kind or a system category excluded from the expense and category reports as equity, or stay a manual `Out` with a user category, as today?
3. Card purchases in installments: confirm the #47 decisions (card registry, payable to the bank per bill due date, bill paid at once) and the priority. Today a card is only an account.
4. "Somente o Dono" for correcting transactions and settlements: owner by default but grantable (as built), or never grantable? Open since 2026-11-13.
5. Inter-company settlements (ADR 0025 U-5): do the companies settle the amounts between them later?

**finance documents (attachments)**

6. Is search by amount, issuer/CNPJ, access key or boleto line needed in `GET /documents`? Today it searches the file name and description only.
7. OCR / extraction (phase 2): when, and for which types first (comprovante PIX, boleto, cupom)?

**fiscal (NF-e import)**

8. ADR 0018 Decision 10 names three pinning tests that are not in the tree, including `inventory_consumes_only_its_known_inputs`. Should they be added before more fiscal or event work? (For the team, but it guards a user rule.)
9. When do the link suggestion and note↔manual-title linking (S5 part 2) ship? Both are disabled today.
10. Retention U-1 (5 years from issue vs. from 1 January of the following year): the accountant's answer is pending, and the purge job is off.

**inventory / finance (insumos)**

11. Should receiving and conferência of insumos be a step of its own (ordered → received → checked → in stock), or is "input purchase = entry" enough?
12. Seeds: should they be bought and stocked in bags (sacas) and converted with a fixed factor? Is that 25 kg per bag, per product or per cultivar, or the seed count? Should seeds leave stock only through planting applications (Q-6 note, 2026-11-19)?
13. The setting "Defensivos só saem do estoque por aplicação" (Q-5): when? And the production clean-up of the manual "Uso na Soja 2026/27" exits before field applications are recorded: when will "pode aplicar" be given?

**farming**

14. Integrada "Simples Remessa de Futura Entrega": how should the pair of notes (venda futura with duplicatas + remessa) be recorded so that only one payable exists? Options: register the input purchase only and forbid the duplicata payable on the venda-futura note, or link both notes to the input purchase. Should the system enforce this across notes?
15. Should the printed Ficha de Aplicação (#87) later become the source of a field application (the request leaves it out of scope)? Must the issued sheet number be stored on the application?
16. Should payroll allocated to `field` cost centers reach the plantio cost (decision U-9 of 2026-11-05)? It is not wired today.

**payroll / cost reporting**

17. Expose employer cost per cost center (`EmployerCostsUseCase`) as a route and screen? Which permission: `payroll_summary:read`?
18. Cost per machine: is a machines register (fuel, maintenance, hours, operator) wanted, and in which slice? Today there is no entity and fueling is booked against a plantio.


## Flows 14–19

Scope of this part: harvest history and harvest close (14), payroll and employer charges (15), recurring bills (16), customizable PDF templates (17), tools/assets registry (18), and future integrations (cameras, GPS) (19).

**Sources and conventions**

- Production lineage: `origin/main` = `build/first-round` at `ed520ad6`, read from the worktree `scvc-system.wt/dossier`. Paths without a branch prefix are on this lineage.
- In-flight work, not in production, is read with `git show <ref>:<path>` and labelled **IN PROGRESS — branch X**.
- User decisions log: `docs/delivery/decisions.md` on `origin/agent/w192`, cited as "decisions.md (w192)".
- Status vocabulary:
  - **IMPLEMENTED**: code and tests on the production lineage.
  - **PARTIAL**: some of the specified behavior is in code.
  - **SPEC ONLY**: an accepted spec or ADR, no code.
  - **IDEA**: a backlog line only.
  - **NOT STARTED**: nothing found.
- "Tests" lists test files and test function names that exist. Nothing was run: no builds or tests were executed for this dossier.

---

### Flow 14. Harvest history (safras, colheitas, harvest close)

**What "from Milho 2026 onward" refers to: NOT FOUND.** No spec, ADR, backlog line or decision names "Milho 2026" as the start of a harvest history, a cut-over date, or an import boundary. I searched the docs, decisions.md (w192) and the backlog. "Milho 2026" appears only as a test fixture name, for example:

- `backend/crates/inventory/src/application/usecases/harvest/list.rs`
- `backend/crates/inventory/src/infra/database/harvest_repository.rs`
- `backend/crates/farming/src/infra/http/tests.rs` (lines 393, 462)

The flow below describes what the system keeps per safra. Any requirement to start the history at Milho 2026 is a product-owner question (see the end of this file).

The flow has three parts that build on each other: the safra catalog (14a), the farm's colheitas and cost/yield figures (14b), and the grain merchant's position and close (14c).

#### 14a. Safra (harvest) catalog — `inventory`

- **Trigger:** an owner or a member with `harvest:create` registers a safra, e.g. "Soja 2025/26", 2025-09-01..2026-04-30.
- **Steps:**
  - The register, update and list usecases live under `backend/crates/inventory/src/application/usecases/harvest/` (`register.rs`, `update.rs`, `list.rs`).
  - The rules are in `backend/crates/inventory/docs/products-and-harvests.md` § Harvest:
    - `crop` cannot change.
    - The `season` (`HarvestSeason`: `first` verão, `second` safrinha, `third`) is optional.
    - `remove` is blocked while any balance of the safra is not zero (`harvest_has_stock`).
    - `purge` only works for a safra that no movement ever used (`harvest_in_use`).
  - Grain balances are kept per safra:
    - An inbound ticket goes to the safra of the product's crop whose period contains the second weighing's date (Brasília time).
    - When safras overlap, the one with the latest `starts_on` wins.
    - When no safra contains the date, the ticket's grain goes in as "sem safra".
- **Tables:**
  - `inventory.harvests`, with a unique `(company_id, name)` among those not removed.
  - The `btree_gist` exclusion constraint `harvests_no_overlap_per_season`, added by migration `backend/crates/inventory/migrations/20261026120000_add_harvest_season.up.sql`.
- **Derived:** `HarvestCostsUseCase` (`GET /harvests/{id}/costs`) gives the non-grain inputs used in the safra (exits and losses with `used_in_harvest_id`, net of reversals).
- **Status:** IMPLEMENTED.
- **Tests:**
  - Usecase tests in `harvest/register.rs`, `harvest/list.rs`, `harvest/update.rs`.
  - Repository tests in `backend/crates/inventory/src/infra/database/harvest_repository.rs`, e.g. the season and overlap cases built on "Milho 2026" fixtures.
- **Frontend:** `frontend/src/app/(app)/estoque/safras/` (list, `nova`, `[id]`).

#### 14b. Colheita records and the safra comparison — `farming` (Farm only)

- **Trigger:** a farm member with `field_harvest:create` types a load from the cerealista's ticket: plantio, date, peso líquido, peso final, destination partner and ticket code.
- **Steps:**
  - Entity `HarvestRecord` in `backend/crates/farming/src/enterprise/entities/harvest_record.rs`. Its rules are in `backend/crates/farming/docs/harvest-records.md`:
    - `net_grams` is greater than 0 and at most 100 t.
    - `final_grams` is greater than 0 and at most `net_grams`.
    - The date is not in the future (Brasília).
    - Register is refused when the plantio's talhão is removed (`field_removed`).
    - `planting_id` is immutable.
  - Routes: `/harvest-records`, in `backend/crates/farming/src/infra/http/harvest_record.rs`.
  - A colheita **never moves the stock**: the farm's grain sits at the cerealista, which is another company (`harvest-records.md`, intro).
- **Tables:**
  - `farming.harvest_records`, created by migration `backend/crates/farming/migrations/20261027180000_create_farming_harvest_records.up.sql`.
  - It carries `CHECK (final_grams > 0 AND final_grams <= net_grams)`.
  - A plantio is a talhão in one safra: `farming.plantings`, created by `20261026130000_create_farming_tables.up.sql`. It references the `inventory` safra by plain UUID, read through the port `backend/crates/farming/src/application/ports/harvest_catalog.rs`.
- **Derived (nothing stored).** Defined in `backend/crates/farming/docs/costs-and-yield.md` and computed in `backend/crates/farming/src/application/usecases/figures.rs`:
  - `PlantingCostsUseCase` (`planting_costs.rs`, `GET /plantings/{id}/costs`) gives, per plantio:
    - the cost: posted applications plus `finance` expenses linked to the plantio;
    - the sacas (the final weight in sacas of 60 kg);
    - sc/ha and sc/alqueire;
    - the cost per saca.
  - `HarvestComparisonUseCase` (`harvest_comparison.rs`, `GET /farming/reports/harvest?harvest_id=`) gives one row per plantio of **one** safra, plus totals. The totals' cost per saca counts only plantios with a colheita (user decision 2026-10-27 (2), decisions.md (w192) line 139).
- **Status:** IMPLEMENTED (backlog #39 slice 4).
- **Tests:**
  - `backend/crates/farming/src/infra/http/harvest_record_tests.rs`:
    - `talhao_a_yields_14_520_sacas_60_per_ha_and_costs_45_reais_per_saca`
    - `a_final_above_the_net_a_zero_weight_or_a_future_date_answers_422`
    - `the_comparison_lists_every_plantio_with_its_figures_and_the_safras_totals`
    - `colheitas_need_field_harvest_permissions_and_stay_in_their_company`
    - `a_load_over_100_tonnes_answers_422_on_register_and_update_and_exactly_100_is_accepted`
    - `totals_that_do_not_fit_answer_422_planting_cost_overflow_on_both_reports`
  - `harvest_comparison.rs`: `compares_every_plantio_of_the_safra_by_propriedade_and_talhao_with_the_totals`.
  - `planting_costs.rs`: `sums_the_posted_applications_newest_first_and_the_expenses_per_area`.
- **Frontend:** `frontend/src/app/(app)/lavoura/colheitas/` and `lavoura/comparacao/`.
- **Known gaps:**
  - There is **no multi-safra history report**: the comparison takes exactly one `harvest_id`. A safra-over-safra view (e.g. Milho 2026 vs Milho 2027) does not exist.
  - Colheitas are typed by hand. Reading them from the cerealista's tickets is backlog #50 (**IDEA**).
  - Labor is not in the plantio cost (see 15, ADR 0017 Decision 10 not built). The farm's general expenses are not shared across talhões (farming `CLAUDE.md`, Pending).

#### 14c. Harvest position and "Fechar safra" — `finance` + `inventory` + `weighing` (grain merchant)

- **Trigger:** the owner, or a member with `harvest_closing:create`, opens "Fechar safra" for a safra.
- **Steps:**
  1. **Preview.** `harvest_closing/preview.rs`, `GET /harvest-closings/preview?harvest_id=`, takes the live position (`harvest_position.rs`, `GET /finance/reports/harvest-position`). It proposes the sobra técnica: the company's own-stock outbound tickets that the stock refused for lack of balance, minus the company's own balance left in the safra. The proposal comes from the `TicketDirectory.refused_own_stock_exits` port.
  2. **Close.** `harvest_closing/close.rs`, `POST /harvest-closings`, keeps a snapshot of the figures and publishes `HarvestClosed`.
  3. **Sobra into the stock.** `inventory` subscribes (`backend/crates/inventory/src/infra/events/harvest_closed.rs`). It registers one adjustment increase per product with origin `harvest_closing` (`movement/register_harvest_surplus.rs`) and publishes `HarvestSurplusRecorded` or `HarvestSurplusRejected`.
  4. **Tickets reposted.** `weighing` reposts the refused tickets on `HarvestSurplusRecorded` (`backend/crates/weighing/src/infra/events/harvest_surplus_recorded.rs`). They become ordinary sales.
  5. **Closing marked.** `finance` marks the closing's sobra as recorded or refused (`backend/crates/finance/src/infra/events/harvest_surplus_recorded.rs`, `harvest_surplus_rejected.rs`, usecase `apply_surplus_result.rs`).
  6. **Reopen (slice 2).** `harvest_closing/reopen.rs`, `POST /harvest-closings/{id}/reopen`. Only the owner can reopen, with a reason of 3–500 characters. The sobra stays recorded and is carried into the next closing.
- **Tables:**
  - `finance.harvest_closings`, `finance.harvest_closing_products`, `finance.harvest_closing_owners`, `finance.harvest_closing_tickets`, all created by `backend/crates/finance/migrations/20261026160044_add_harvest_closings.up.sql`.
  - `inventory.movements`, whose origin CHECK was widened with `harvest_closing` by `backend/crates/inventory/migrations/20261026150000_add_harvest_closing_origin.up.sql`.
- **Derived:**
  - The position is never stored.
  - The closing is a picture taken at that moment: later movements do not change it.
  - Totals: comprado, vendido, average prices, ganho por saca, resultado bruto, sobra × price, resultado total. Spec: `docs/product/features/harvest-close.md`, AC-1..AC-23.
- **Status:** IMPLEMENTED, both slices: `reopen.rs` and the reopen route exist.
- **Tests:**
  - `backend/crates/finance/src/application/usecases/harvest_closing/tests.rs` (29 tests), e.g.:
    - `the_preview_proposes_the_refused_loads_with_their_buyer_and_the_lousa`
    - `the_closing_keeps_the_figures_of_the_harvest_and_its_sobra`
    - `the_sheet_of_the_user_comes_out_to_the_cent` (AC-3)
    - `the_company_balance_left_in_the_harvest_comes_off_the_sobra` (AC-5)
    - `a_left_out_ticket_stays_out_of_the_sobra_and_of_the_stock` (AC-6)
    - `a_sobra_the_stock_refuses_stays_in_the_closing_with_its_cause` (AC-9)
  - `register_harvest_surplus.rs`:
    - `registers_one_adjustment_increase_per_product_in_the_company_stock_of_the_harvest`
    - `a_redelivered_event_writes_nothing`
    - `only_the_system_registers_a_surplus`
- **Frontend:** `frontend/src/app/(app)/comercial/fechamentos-de-safra/` and `comercial/posicao-da-safra/`.
- **Farm side:** a read-only "harvest position" is composed on screen from farming's comparison (produced) and the farm's sale contracts, with no backend route of its own (`backend/crates/finance/docs/harvest-position.md` § The farm's harvest position).
- **Known gaps:**
  - The closing is not printable (out of scope in harvest-close.md).
  - A load refused after the closing is recorded by hand (AC-10).
  - The sobra's fiscal documentation is waiting on the accountant (harvest-close.md, Decisions).
  - A farm has no "close" of its own safra.

---

### Flow 15. Payroll and employer charges (folha e encargos), Fazenda vs Cerealista

Design: ADR 0017 (`docs/adr/0017-payroll-and-employer-charges.md`, accepted 2026-11-05) with Amendments 1–5 and Erratum 1. Spec: `docs/product/features/payroll.md`. Module rules: `backend/crates/payroll/CLAUDE.md`. The system **records the accountant's (Contábil Gelamo) numbers and never recalculates the payroll**.

#### 15a. Employment record and scheduled salary — `staff` + `finance`

- **Trigger:** a manager registers an employee: the partner must have type Funcionário, the kind is Registrado / PJ / Diarista, and a fixed salary is optional.
- **Steps:**
  - `staff` keeps the record (`backend/crates/staff/docs/employees.md`).
  - A daily job and reconcile (`backend/crates/staff/src/application/usecases/salary/launches.rs`, rules in `backend/crates/staff/docs/salary.md`) decide which salary months to launch.
  - The decision travels to `finance` by event. `finance` creates an `EmployeePayment` of kind `Salary` and a generated payable described `Salário mm/aaaa` (`backend/crates/finance/docs/employee-payments.md`, `RegisterScheduledSalaryUseCase`).
  - The due date is the 5th business day.
- **Tables:**
  - `staff.employees`, `staff.employee_salaries`, `staff.salary_launches`, `staff.employee_salary_history`, created by migrations `backend/crates/staff/migrations/20261017220000_*`, `20261105120000_add_employee_salaries`, `20261114140000_add_salary_raise`.
  - `finance.employee_payments` and `finance.titles`.
- **Status:** IMPLEMENTED (backlog #74, ADR 0015).
- **Tests:**
  - `backend/crates/staff/src/application/usecases/salary/tests/qa_s1_guard.rs`
  - `backend/crates/staff/src/enterprise/services/salary_raise.rs`
  - `backend/app/src/router/tests/qa_74_s1_salary_guard.rs`
  - `backend/crates/finance/src/infra/database/salary_amount_tests.rs`
- **Frontend:** `frontend/src/app/(app)/funcionarios/`, `financeiro/pagamentos-a-funcionarios/`.

#### 15b. Payroll run, charges, provisions, cost — `payroll`

- **Trigger:** a member with `payroll:create` (plus `payroll:read`) records the accountant's monthly run, either through the manual form or a CSV/XLSX import (dry run, then commit), and attaches the accountant's PDF.
- **Steps:**
  1. **Defaults.** `EnsurePayrollDefaultsUseCase` (`backend/crates/payroll/src/application/usecases/defaults/ensure.rs`) runs lazily before every payroll handler. It seeds a charge profile **by company kind**, the farm's October/2026 rubrics, and a cost center "Administrativo".
  2. **Record.** `run/record.rs` writes the run. A correction is version n+1 (`run/correct.rs`); a reversal is a version with no lines (`POST /payroll/runs/{id}/reverse`).
  3. **Guides.** DCTFWeb and FGTS Digital guides are `finance` payables linked through `payroll.guide_titles` (`POST /payroll/guides`).
  4. **Derived reads:**
     - `GET /payroll/charges`: estimated vs actual, divergence above R$ 1,00;
     - `GET /payroll/provisions`: 4/36 vacation, 1/12 13th, plus charges;
     - `GET /payroll/reconciliation`: the run vs `finance` salary payments.
- **Fazenda vs Cerealista rules (two employers):**
  - Seeds come from `ChargeProfile::seed` → `farm_default()` / `grain_merchant_default()` in `backend/crates/payroll/src/enterprise/entities/charge_profile.rs`.
  - The charges arithmetic is in `backend/crates/payroll/src/enterprise/services/charges.rs`.

| | Fazenda (`CompanyKind::Farm`) | Cerealista (`CompanyKind::GrainMerchant`) |
|---|---|---|
| Employer | individual rural producer, FPAS 604 | company, Lucro Real, FPAS 515 (to confirm) |
| Employer INSS | 0 (`inss_substitution = 'funrural'`: Funrural on sales replaces it) | 20% |
| RAT × FAP | 0 | RAT to confirm by CNAE ("RAT/FAP a confirmar"), FAP 1,0000 |
| Terceiros | 2,7% (salário-educação 2,5 + INCRA 0,2) | 5,8% (FPAS 515 breakdown) |
| FGTS | 8% | 8% |
| Rubric seed | the farm's October/2026 codes (`farm_october_2026`) | **none** (`ensure.rs` line 59: `GrainMerchant => Vec::new()`) |

- Every seeded profile is `pending_confirmation` ("confirmar com contador") until the accountant confirms it.
- Rates are effective-dated (`valid_from`; `valid_to` is derived).
- **Tables:**
  - Created by `backend/crates/payroll/migrations/20261106100000..100400`:
    - configuration: `payroll.charge_profiles`, `payroll.charge_profile_third_parties`, `payroll.rubrics`, `payroll.cost_centers`, `payroll.revenue_codes`;
    - files: `payroll.documents`;
    - imports: `payroll.import_mappings`, `payroll.imports`;
    - runs: `payroll.runs`, `payroll.run_versions`, `payroll.run_documents`, `payroll.run_employees`, `payroll.run_rubric_lines`;
    - guides: `payroll.guides`, `payroll.guide_titles`, `payroll.guide_lines`;
    - allocations and provisions: `payroll.allocations`, `payroll.allocation_shares`, `payroll.provision_openings`;
    - events: `payroll.inbox`.
  - Derived views: `payroll.run_totals`, `run_version_totals`, `run_employee_totals`, `current_run_versions`, `provision_bases`.
  - Append-only guard triggers protect the history (`20261106100300_harden_payroll_guards`).
- **Status:** PARTIAL. Slices P1–P4 and the frontend are on the lineage: `frontend/src/app/(app)/folha/` (runs, `nova`, `importar`, `encargos`, `provisoes`, `configuracoes`). These are **not** built:
  - **P5**, the finance "Ajustar conta ao líquido": the `payroll_adjustment` origin appears only in `backend/crates/finance/src/infra/database/salary_amount_tests.rs`. No migration widens the origin CHECK.
  - **P6**:
    - farming's `labor_total` is absent: no reference anywhere in `backend/crates/farming/src`;
    - no `/payroll/reports/*` route exists (the cost-center report and the cross-company compare of A3-M5). The route list in `backend/crates/payroll/src/infra/http/mod.rs` has none;
    - the employer cost is computed in `enterprise/services/cost.rs` and `usecases/costs/`, but has no route.
  - **P8**, the staff cost-center field: `count_with_cost_center` returns a hard-coded `Ok(0)` in `backend/app/src/adapters/staff_payroll_employee_directory.rs`.
- **Tests (payroll crate, about 200 test functions):**
  - `backend/crates/payroll/src/infra/database/october_tests.rs`:
    - `the_october_run_derives_the_accountant_s_totals_and_bases`
    - `the_farm_profile_estimates_terceiros_within_the_tolerance_and_no_inss_or_rat`
    - `the_grain_merchant_profile_on_the_same_base`
    - `a_new_rate_from_november_never_changes_october`
  - `charge_profile.rs`:
    - `the_farm_seed_pays_only_terceiros_and_fgts_on_payroll`
    - `the_grain_merchant_seed_pays_inss_rat_terceiros_and_fgts`
    - `the_funrural_substitution_requires_zero_inss_and_rat`
  - `charges.rs`:
    - `rounds_fgts_per_employee_by_the_profile_mode`
    - `substitution_zeroes_the_employer_inss`
  - Other files:
    - `guard_tests.rs` (append-only)
    - `qa_tests.rs`, `qa_http_tests.rs`, `qa_p4_tests.rs`, `qa_p4d1_tests.rs`
    - `figures_tests.rs`
    - fixture `backend/crates/payroll/tests/fixtures/farm_2026_10.rs`
    - `backend/app/src/router/tests/qa_payroll_pa1.rs`
- **Pending (module doc):** the DCTFWeb/DARF and FGTS Digital revenue codes are seeded empty, and the farm's code for the 13th advance is still unknown. Both wait on the accountant (board, w192).

#### 15c. Employees moving between companies

- **Implemented model:**
  - A partner (`party`) and an employee record (`staff`) belong to exactly one company. A partner of another company answers 404 (`backend/crates/staff/docs/employees.md` § Errors; employee-pay AC-3).
  - A rehire in the same company is a new record after `terminated_on` (`employees.md` § Rehire). Payroll treats a rehire as new lines (ADR 0017 Decision 1).
- **There is no transfer operation.** Moving someone from Fazenda to Cerealista means:
  - terminating the record in one company;
  - registering a new partner and employee in the other;
  - recording a new salary there.
- Nothing links the two records, so tenure, the provision balances (`payroll.provision_openings` are per company) and the salary history do not carry over. **NOT FOUND:** any spec or decision on intercompany transfers, shared employees, or splitting one person's cost between the two employers.
- **Status:** NOT STARTED as a feature. The current behavior follows from company isolation.

#### 15d. "Paulo César Arica" salary kept off Cerealista accounts

- **NOT FOUND.** No match for "Arica" or "Paulo César" in any of these places:
  - code, seeds or migrations on the production lineage;
  - docs or `inbox-copy-readonly/`;
  - decisions.md (w192);
  - branches `origin/agent/w192`, `fa-po`, `fa-arch`, `port/cameras-service-contracts`.
- No person-specific rule exists. If the requirement exists, it is data only: register him as an employee of the Fazenda's company only, and pay his salary from Fazenda accounts.
- **What the system does and does not enforce:**
  - A salary payable launched in the Fazenda's company never appears in the Cerealista's titles or category report. Finance is scoped per company, and payroll's cross-company compare is not built (15b).
  - **Gap 1, intercompany payments.** Nothing stops paying that salary from a Cerealista account through intercompany payments (ADR 0025, `backend/crates/finance/docs/intercompany-payments.md`). The Fazenda's payable can be settled with an account the Cerealista offered. That writes, in the Cerealista:
    - an `Out` transaction on its account, whose description is the Fazenda title's description (`Salário mm/aaaa`, amount visible);
    - an `intercompany_receivable` title.
  - **Gap 2, no category filter.** No rule excludes payroll-category titles (`is_payroll`) from intercompany payment.
  - **Gap 3, wrong registration.** Nothing prevents registering the same person as an employee of the Cerealista.

---

### Flow 16. Recurring bills (e.g. Procer Automação)

- **NOT FOUND:**
  - "Procer" appears only inside an ICP-Brasil CA file name (`backend/crates/fiscal/certs/icp-brasil/acs/README.md`, "procerti").
  - No recurring-payable entity, template, schedule, job or spec exists on the production lineage, in the inspected branches, or in the backlog.
- **What exists that is recurring:**
  - **Scheduled salary (#74, ADR 0015).** This is the only automatic recurring payable. The `staff` daily launcher creates monthly `Salário` payables for Registrado and PJ employees (15a). A PJ supplier could be forced into this as a "PJ employee", but that misuses the model: the partner must have type Funcionário, and the payable lands in employee payments.
  - **Monthly withholding.** `TitleOrigin::MonthlyWithholding(id)` is a generated monthly tax payable for withheld Funrural (`backend/crates/finance/docs/titles-and-settlements.md`). It is not a user bill.
  - **Manual titles with several installments.** `register` takes `installments: Vec<Installment>`, so a 12-month fixed contract can be typed once as 12 installments. That is a workaround with no recurrence rule.
  - **Task routines** (`backend/crates/tasks/docs/routines.md`, `Recurrence`) recur, but they are checklists, not money.
- **Status:** NOT STARTED.
- **Tests:** none.
- **Known gaps:** no "conta recorrente" (fixed monthly supplier bill with amount, day, category, end date); no reminder or alert for recurring bills; no adjustment of the amount over time.

---

### Flow 17. Customizable PDF templates (printable forms, #87)

**IN PROGRESS — branches `origin/agent/fa-po` (spec v5, 4c10e4b3), `origin/agent/fa-arch` (ADR 0035 rev 7 + Amendment 1, 9c6c2013), `origin/agent/ux87` (screens, 95241a4f).** All three are merged into `origin/port/cameras-service-contracts` as docs only. **No code on any branch**: no `backend/crates/printable_forms` exists on any remote branch.

- **Request:** `inbox/specs/ficha-aplicacao/request.md` (2026-11-26), originally a fixed "Ficha de Aplicação" template. The user then changed the scope to a **user-built template builder** with no pre-built template (spec D-1, D-25). The Ficha de Aplicação becomes the acceptance test, recreated by hand (D-12, AC-45, ±2 pt tolerance D-24).
- **Trigger:**
  - a member with `printable_form_template:manage` builds or publishes a template;
  - a member with `printable_form:issue` fills and issues it;
  - `printable_form:read` lists forms and reprints them (ADR 0035 D12).
- **Steps (planned):**
  1. **Builder.** A block list (no drag-and-drop):
     - blocks: header with logo, field rows on a 1–3 column grid, section titles and notes, table, text box, 1–4 signature lines;
     - field types: text, number, number with unit, date, time, time range, fixed list, system list;
     - system lists: talhões (Farm only), current employees, insumos (D-8, D-9).
  2. **Preview.** A live A4 preview (Typst renders the SVG). Publishing is refused when the template passes one page, or a fixed list does not fit (D-6, D-29, D-30).
  3. **Versions.** Publishing freezes a version. Editing a published template creates a draft of version n+1 (D-7).
  4. **Fill and issue.** In one transaction:
     - take a gap-free number per company + template (`Nº 0001`);
     - render the PDF;
     - store it in file storage at `printable_forms/<company_id>/<file_id>` with its SHA-256.
     A computed column is a column × a numeric header field, with unit normalization (L. BOMBA = dose × Q/Bomba). Precision: ml/g 0,1; L/kg/un 3 decimals (D-15).
  5. **Reprint, duplicate, blank.** A reprint serves the stored PDF, never re-renders it (D-3). Duplicate gives "Duplicado da Nº {n}" (D-5, D-17). The blank print shows `Nº ____` (D-4).
  6. **Company logo.** A new setting in `party`, changed by the owner or `company:update` (D-23, D-27, D-32; ADR 0035 D14).
- **Tables (planned, ADR 0035 D5, schema `printable_forms`):**
  - `printable_forms.templates`, `printable_forms.template_versions` (definition as JSONB, `layout_revision` pinned), `printable_forms.issued_forms` (`field_values` JSONB, `template_name` at issue, `file_id`/`file_sha256`, `request_id` unique for idempotency), `printable_forms.form_counters`, `printable_forms.logos`.
  - Guard triggers refuse `UPDATE`/`DELETE` on published versions and issued forms, except during the company purge (`printable_forms.forbid_change`).
- **Engine:** Typst 0.15 embedded as `shared_kernel::typeset`, behind a feature, with DejaVu fonts embedded and no system fonts; determinism is protected by a golden test (D1, D9). The alternatives were rejected: Gotenberg/Chromium, low-level PDF crates.
- **Module boundary (D6):** a new crate `printable_forms` with `COMPANY_KINDS = [Farm, GrainMerchant]`. It reads through ports implemented in `app`:
  - `FieldDirectory` (new `farming::search_fields` / `find_fields`);
  - `EmployeeDirectory` (new `staff::find_current_employee_partner_ids` plus `party::search_partner_names`);
  - `InputCatalog` (new `inventory::search_input_products`);
  - `CompanyLogoSource` (new `party::find_company_logo`).
  It publishes no events and consumes `CompanyPurged`.
- **Status:** SPEC ONLY.
  - The ADR is accepted (user approval 2026-11-26, decisions.md (w192) line 491).
  - The spec v5 is "ready for the user's approval". The board (w192) lists the "user approval of spec and ADR" as the blocker, which disagrees with the ADR's "accepted".
  - Screens: on `origin/agent/ux87`, the user approved Q-D1..Q-D7 (2026-11-27). The approval of the new texts in `frontend/docs/design/screens/printable_forms/texts.md` is pending.
- **Tests:** none (no code). Planned tests: L. BOMBA vectors (spec § Computed values), numbering, the one-page guarantee, the golden PDF (ADR D9).
- **Known gaps / out of scope (D-13):**
  - no conditional fields or formulas beyond column × header field;
  - no link from an issued form to the lançamento da aplicação. Only a future public query `printable_forms::find_issued_form` is planned (ADR D5 "Link point");
  - no digital signature;
  - no MCP assistant;
  - no standard templates.
  - Engine upgrades require re-checking every published definition (`check-printable-templates` subcommand, D1).

---

### Flow 18. Tools/assets registry (ferramentas, máquinas)

- **NOT FOUND as an entity.** There is no machine, implement, tool or fixed-asset registry on the production lineage or in the inspected branches. ADR 0017 states it: "There is no machine entity at all" (Decision 8; Context, "Missing").
- **What exists:**
  - **Tools as a stock category.** `inventory` has `ProductCategory::Parts` ("Peças e manutenção") with sub-item `PartType::Tool` ("Ferramentas", stored `tool`) (`backend/crates/inventory/docs/product-categories.md` line 236). A tool can therefore be a **stock product** with a quantity and an average cost: a consumable, not a tracked asset with identity, location, custodian or maintenance.
  - **Machines as named cost centers.** `payroll.cost_centers.kind` allows `'machine'` and `'silo'` (migration `backend/crates/payroll/migrations/20261106100000_create_payroll_config.up.sql`). These are named cost centers with no reference ("Colheitadeira JD S680"). ADR 0017 A1-8 plans a `machine_id` column "when a machines module exists", linked by an explicit "Vincular à máquina" action. The cost-per-machine report (`GET /payroll/reports/cost-centers`) is not built (15b, P6).
  - **Machines in free text.** `tasks` observations have a `Severe` level whose example is "a machine stopped" (`backend/crates/tasks/docs/observations.md`). This is free text only.
- **Status:** NOT STARTED. No backlog line found.
- **Tests:** only `payroll.cost_centers` tests, which cover the `machine` kind as a label.
- **Known gaps:**
  - no asset identity (serial, plate, chassis);
  - no fuel or hours per machine, even though `FieldOperation` has "abastecimento" for applications in `farming`;
  - no maintenance history;
  - no custody of tools by employee;
  - no depreciation.

---

### Flow 19. Future integrations: cameras, GPS

#### 19a. Live security cameras (#85) — module `monitoring`

**IN PROGRESS:**

- branch `origin/port/cameras-service-contracts` (d8cdc9a0): S1-M monitoring crate merged, S1-G license gate merged;
- branch `origin/agent/c85a` (180fedc7): S1-A `app` wiring;
- branch `origin/agent/c85i` (0087f765): S1-I media server deploy.

Nothing is deployed (board, w192).

- **Trigger:**
  - a member with `camera:create` registers a camera and gets its RTMP push URL **once**;
  - the camera pushes RTMP to a separate media VPS (MediaMTX);
  - a member with `camera:watch` asks for a viewer token and watches live.
- **Steps (code on the branches):**
  1. **Register.** `backend/crates/monitoring/src/application/usecases/camera/register.rs` generates a publish secret and stores only its hash. `rotate_key.rs` replaces it.
  2. **Media authorization.** The media server calls the internal `POST /internal/media/auth`, served only on an internal listener over Tailscale, to authorize every publish and read (`usecases/media/authorize.rs`).
  3. **Viewer token.** `issue_viewer_token.rs` (`POST /cameras/{id}/viewer-tokens`) issues a short-lived token (15-minute live session).
  4. **Stream status.** The watcher job (`usecases/stream_event/watch.rs`; `backend/app/src/jobs/stream_watch.rs` on c85a/c85i) records `publish_started` / `stopped` / `rejected` and derives Online/Offline.
  5. **Retention.** `prune.rs` and `backend/app/src/jobs/stream_event_cleanup.rs` keep events 90 days and erase the IP (Q-S1).
  6. **Company lifecycle.** `company/remove_cameras.rs` and `purge.rs` act on `CompanyRemoved` / `CompanyPurged`.
- **Tables:** `monitoring.cameras` (`publish_secret_hash`, `retention_days` 1–30), `monitoring.camera_stream_events`, `monitoring.inbox`, created by migration `backend/crates/monitoring/migrations/20261125120000_create_monitoring_tables.up.sql`.
- **Infrastructure (c85i):** `deploy/media/docker-compose.yml`, `deploy/media/Caddyfile`, `deploy/media/env.example`, and host units under `deploy/media/host/`.
- **Design:**
  - Spec: `docs/product/features/live-cameras.md`.
  - ADR 0033: `docs/adr/0033-live-cameras-media.md`.
  - Module doc: `backend/crates/monitoring/CLAUDE.md` on c85a/c85i (absent on the port branch).
- **Status:** PARTIAL (slice 1 code, gated, not integrated into the deploy branch). Slice 2 (recording, playback, disk estimate) and slice 3 (offline alerts by WhatsApp) are SPEC ONLY. AI detection is groundwork only: "No detection tables, enums, routes, or placeholders" (AC-46).
- **Tests:**
  - About 209 test functions in `backend/crates/monitoring` on the port branch, e.g.:
    - `stream_event/watch.rs` (21)
    - `infra/database/camera_repository.rs` (11)
    - `infra/gateways/mediamtx.rs` (10)
    - `enterprise/value_objects/publish_secret.rs` (6)
    - `infra/http/tests.rs` (12)
  - `backend/app/src/router/tests/cameras_wiring.rs` (8) on c85a.
- **Pending (module doc on c85i):**
  - Q-D1 (disk notice);
  - Q-P13 (unlocking the encrypted disk);
  - the A9/Q7 field tests (URL form, H.265 vs H.264);
  - "no consent screen" waits for the company lawyer (B6).

#### 19b. GPS

- **NOT STARTED.** The only mentions:
  - spec decision A2 in `live-cameras.md`: "Module `monitoring` ... the camera as its first entity, room for GPS trackers later";
  - the c85i `monitoring/CLAUDE.md` intro and Pending: "GPS trackers ... later, not pending".
- No entity, table, route, backlog line or spec for GPS exists.
- The other GPS hits are privacy rules that **strip** GPS from uploaded photos: `backend/crates/shared_kernel/docs/file-storage.md` line 69, `docs/adr/0016-document-attachments.md` lines 409, 999.

---

## Open questions for the product owner

**farming / inventory (harvest history)**

1. What does "harvest history from Milho 2026 onward" mean?
   - (a) Colheitas are recorded only from Milho 2026, and earlier safras are never typed?
   - (b) A multi-safra comparison report starting at Milho 2026?
   - (c) A data cut-over for an import?
   None of these is specified.
2. Is a safra-over-safra report needed (the same talhão across safras, crop by crop), given that `GET /farming/reports/harvest` takes one safra only?
3. Should a farm have its own "close" of a safra (a frozen produced / sold / cost per saca), as the grain merchant has with `harvest_closings`?
4. Does backlog #50 (colheita read from the cerealista's tickets) replace manual typing for the history, and from which safra?

**payroll / staff**

5. Transfers between Fazenda and Cerealista: should the system link the two employment records (same person, two employers), carry tenure and provision balances, or split one person's cost between companies? Today a move is a termination plus a new registration.
6. "Paulo César Arica": confirm the rule, e.g. "his salary is always a Fazenda expense and must never be paid from or shown in Cerealista accounts". If it is a rule, should intercompany payments (ADR 0025) refuse payroll-category titles, or titles of named employees?
7. The Cerealista gets no rubric seed (`ensure.rs`). Will the Cerealista's accountant codes be provided, and are the Cerealista's FPAS 515 / RAT / FAP values confirmed?
8. Priority and order of the unbuilt payroll slices:
   - P5, "Ajustar conta ao líquido";
   - P6, labor in the plantio cost, the cost-center report and the Fazenda × Cerealista compare;
   - P8, the employee cost-center field.
9. The revenue codes (DCTFWeb/DARF, FGTS Digital) and the farm's 13th-advance code are still waiting on the accountant: who follows up, and by when?

**finance (recurring bills)**

10. Recurring payables ("contas recorrentes", e.g. Procer Automação): which fields are needed (supplier, amount fixed or variable, due day, category, plantio or cost center, start and end, adjustment index)? Should it launch ahead (like #74's two open months) or remind only?
11. Should a recurring bill be able to target a machine cost center, once machines exist?

**printable_forms**

12. The board (w192) still lists "user approval of spec and ADR" as the blocker, while ADR 0035 says accepted. Confirm that spec v5 is approved, and approve the texts in `texts.md` so DBA slice 1 can start.
13. After this delivery: which standard template first (the Ficha de Aplicação), and when should issued forms link to the lançamento da aplicação?

**assets (tools/machines)**

14. Is a machines / implements / tools registry wanted? Minimum fields: identity, type, plate/serial, location, custodian, hours/fuel, maintenance. Should it link `payroll.cost_centers` (`machine_id`) and farming applications (abastecimento)?
15. Tools today can only be stock products (`PartType::Tool`). Should tools be tracked individually (custody per employee), or stay consumables?

**monitoring (cameras, GPS)**

16. GPS trackers: which devices, which use (machine location, hours, fuel, theft), and should they live in `monitoring` as A2 anticipates?
17. The camera slice 1 go-live depends on the field tests (A9, Q7) and the lawyer's view on consent (B6). Who owns these, and when do they happen?
18. Q-D1 (a disk notice to the person registering a camera) and Q-P13 (unlocking the encrypted recordings disk after a reboot, manual or automatic) are needed before slice 2.
