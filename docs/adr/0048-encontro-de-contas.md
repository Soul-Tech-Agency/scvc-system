# ADR 0048: Encontro de contas (#126): one payable and one receivable of the same partner settled against each other, and how it fits #128 and #131

**Status:** **proposed (2026-12-15, America/Sao_Paulo)**, Software Architect (`arch-offset`). Track **Full** (money, permissions, an authorization rule on title authors, migrations, three modules). Reviews needed: Database Architect (D9, D3.4, D4.2), QA [Security] (D2.3, D4, D6, D8), Code Reviewer on each slice. Nothing here is built.
**Spec:** `docs/product/features/offset-settlement.md` on `agent/po-offset` @ `4cf2ef5c` (decisions Q-1..Q-18, the last three answered 2026-12-14; AC-1..AC-27 with AC-20a/b/c and AC-22a/b/c; no open question). Module rules on the same branch: `backend/crates/finance/docs/titles-and-settlements.md` § "Encontro de contas (#126)", `documents.md`, `expense-report.md`; `backend/crates/weighing/docs/stock.md`, `scales-and-import.md`; `backend/crates/inventory/docs/transfers-and-reversals.md`. **Backlog:** #126 (and #128, #131 for the fit).
**Builds on, and does not repeat:**
- **ADR 0042** (`docs/adr/0042-shared-no-bank-settlement-and-waiver.md`, on `main`, with revision R/R2 on `agent/adr0042r`): D1 (one no-bank mechanism, `SettlementKind::Offset` + `offsets.purpose`; `encontro` is one purpose), D2 (the rules every non-barter purpose follows), D3 (reports), D4.6 (the encontro's owner rule and the title author columns, user Q-D of 2026-12-11), D5 (the two-company pair), D9 (M1/M1a migrations, Q-A approved).
- **ADR 0042 amendment #140** (`docs/adr/0042-amendment-140-not-charged.md` on `agent/arch-alloc`, A1..A12): the names (`not_charged`, never `waiver`), A6 (who builds `generalize_offsets`: N1a), A11.1 (the shared content guard `finance.assert_offsets_checks_known()`), A11.2 (one "something is settled" predicate and the origin-path table), A11.3 (every reader of settlements), A11.4 (lock orders), A12.3 (who sees a reason). N1a and N1b1 are **built on branches** (`agent/n1a`, `agent/n1b1`), not yet on `main`.
- **ADR 0043** (`agent/arch-alloc`): §7.1 and A8 (a live encontro blocks ending a part; `received` counts it), §15 RAT-01 (a lançamento on an account closed for its date can't be used).
- **ADR 0045** (`agent/arch-close`): D1 period keys (step −1), D3 `PeriodTouch` and the unit-of-work check, D7.5 ("offset register and reversal: the key and `check_month` on the agreement date"; S2-A4 "offset hook, needs #126"), D9 `period_closed`.
- **ADR 0047** (`agent/arch-socio`, Revision 6): D3.2/D3.3 (a bill "por conta do sócio" settled by an encontro debits the sócio's ledger; its estorno posts the reversal), D4.1 (the `ledger` purpose, refused on the encontro routes), D4.5 (`settled_elsewhere`).
- ADR 0003 (barter offset), ADR 0016 (documents), ADR 0022 (settlement correction), ADR 0025 (inter-company, Delta 11 shared objects, lock order), ADR 0032 D3.4 (the `HarvestClosingDirectory` port pattern), ADR 0004 (assistant classes), ADR 0008 (ticket removed at the scale; review).

**Route contracts:** [0048-encontro-de-contas.openapi.yaml](0048-encontro-de-contas.openapi.yaml).
**Privacy:** no production names, ids or amounts. The spec's example (producer "João Pereira", R$ 49.185,00 against R$ 60.000,00) is synthetic and used as is.

## Context

Facts from `main` (`3c31c945`) and the branches named above:

1. **Settlements.** `SettlementKind` is `Payment { account_id }`, `Offset { offset_id }`, `Intercompany { payment_id }` (`crates/finance/src/enterprise/entities/settlement.rs`). `settlement_is_offset` already refuses a correction of an offset (`settlement.rs`, `usecases/settlement/update.rs`). `Title::has_settlements()` is read by 134 call sites in `finance` (edits, removal, revaluation, cancels), so any offset already blocks them. `DELETE /settlements/{id}` on a barter offset reverses the whole offset (`usecases/settlement/remove.rs` → `reverse_offset`).
2. **Offsets on `main`.** `finance.offsets` and `OffsetRecord` have `contract_id` and `sale_id` required, no purpose, no reason, no author (`enterprise/entities/offset.rs`). Only the barter writes it.
3. **Offsets on the N1 branches (not on `main`).** `agent/n1a` / `agent/n1b1` carry `20261215100000_generalize_offsets` (purpose `TEXT NOT NULL DEFAULT 'barter'`, `reason`, `created_by`, `reversed_by`, `reversal_reason`; `contract_id`/`sale_id` nullable; `offsets_purpose_check` already lists `encontro`; Q-A's `offsets_purpose_shape`, `offsets_reversal_shape`, `offsets_reversal_reason_check`), `validate_offsets`, `add_offsets_not_charged_reason`, the guard function `finance.assert_offsets_checks_known()` (it **raises on any CHECK name it does not know**), `OffsetPurpose`, and the route `POST /offsets/{id}/reverse { reason, version }` (owner-gated for `not_charged`). So #126 adds **no purpose value** and reuses that route.
4. **Title authors.** `finance.titles` stores `created_at` and no author; who created a title is only in the audit. ADR 0042 D4.6's M1a (`created_by_kind`, `created_by`) is **not built on any branch**.
5. **Documents.** `finance.document_links_type_target_check` (`20261105130000_add_documents`) allows `comprovante`, `recibo`, `outro` on a settlement; nobody else widens it on any open branch.
6. **Operations and stock movements.** `finance.sales.movement_id`, `finance.withdrawals.movement_id`, `finance.purchases.stock_movement_id` and the input purchase's entry movements tie a `finance` operation to its `inventory` movement. When a stock reversal reaches `finance` for an operation whose title has settlements, `finance` keeps the title and marks the operation `Reverted` (`usecases/movement/apply.rs`, `CommercialStatus::Reverted`): this is the race fallback AC-20c keeps.
7. **Upstream undo.** `weighing`'s `RevertTicketUseCase` (`usecases/ticket/revert.rs`) publishes `TicketStockReversalRequested`; `TicketSources` has no `finance` port today. `inventory`'s manual reversal (`usecases/movement/reverse.rs`) already reads `finance` through `HarvestClosingDirectory` (adapter `app/src/adapters/finance_harvest_closing_directory.rs` over `finance::find_harvests_with_closing_in_force`): the pattern for the new check. The scale's automatic reversal of 2026-12-03 (`scales-and-import.md`, "Linked") is specified, not built.
8. **Period close.** ADR 0045 (S1 not on `main`) gives `share_periods`, `PeriodTouch { company_id, month, account_id: None }` for a non-account write, and `period_closed`; its S2-A4 reserves "the offset hook (needs #126 merged)".
9. **Sócios.** `Settings.shareholder_ids` is on `main`; ADR 0047's `shareholder_bill_links` (S2) and ledger are not built.

## D1. Boundaries

| Concern | Module | Why |
|---|---|---|
| The encontro (offset row, its two settlements, reversal), its checks, labels, reports, export, documents, audit, the author columns of titles | `finance` | every row it touches is `finance`'s; one transaction per write, no event in between |
| "Does this movement's operation have a title with a live encontro?" | `finance` public query, read by `weighing` and `inventory` through **their own ports** | the boundary rule: ports only read, on their own connection (ADR 0045 D2) |
| Refusing a ticket revert / a manual stock reversal | `weighing` / `inventory` | the write being refused is theirs |
| Who is a sócio | `finance` `Settings.shareholder_ids` | read in the same transaction (own table) |
| Names of members and partners | `party` through the existing directories | — |

No new event. No event payload changes. Two new port methods (D6).

## D2. The encontro: shape and rules

### D2.1 What is written (one commit; AC-1, AC-3, AC-11)

- One `finance.offsets` row: `purpose = 'encontro'`, `amount`, `settled_on` (the agreement date), `reason`, `created_by` (the member), `contract_id`/`sale_id`/`allocation_id` NULL (Q-A's non-barter branch, as built by N1a).
- Two settlements of kind `offset` (`offset_id` = the row), **exactly one on a payable installment and one on a receivable installment**, each of `amount`, `settled_on` = the row's, interest = discount = 0, no account, no transaction.
- Each installment's `settled` grows by `amount`; each title's `version` +1.
- Nothing else in `finance`, except the sócio hook of D7.2 when it applies.

The domain gets one value, `Encontro` (`enterprise/entities/offset.rs` or a sibling): built from two `(Title, installment_number)` sides, the amount, the date and the reason, it runs every pure rule of D2.2 and returns the `PlannedOffset` (the row and the two settlements). **#131's `intercompany_offset` reuses this value** for each company's half (D8), so the one-installment-per-side shape is written once.

### D2.2 Checks, in this order, all before any write

`POST /offsets` with `purpose: "encontro"` (`finance_offset_register`):

1. **Caller.** `require_user`: an integration key or `System` gets **403 `forbidden`** (AC-22c). Then owner or `settlement:create` (403, body unread; AC-22).
2. **Body** (`deny_unknown_fields`; `invalid` with `field`):
   - `purpose` = `encontro` (any other value: `invalid`; `not_charged` has its own route, the pair has its own);
   - `amount` > 0 and ≤ the money cap (AC-5);
   - `settled_on` present ("Informe a data do acordo."), ≤ today in Brasília ("A data do acordo não pode ser depois de hoje.", proposed) (AC-6);
   - `reason`: trimmed (Unicode spaces included, the trim of #140 A11.1), 1..200 characters, no control or invisible character (the class N1a uses) ("Informe o motivo do encontro de contas."; AC-7);
   - no `interest`, `discount`, `fine`, `account_id` (AC-8: `deny_unknown_fields` refuses them).
3. **Titles found.** Both `title_id`s of the active company, not removed, and each `installment_number` exists: otherwise **404 `not_found`** (AC-4). A title the caller can't read (an employee's, ADR 0016's payroll restriction) answers the same 404.
4. **Kinds.** One `Payable` and one `Receivable`: else 422 `encontro_title_kinds` "Escolha uma conta a pagar e uma conta a receber." (AC-3).
5. **Exclusions** (each 422, nothing written):
   - origin `employee_payment`, `monthly_withholding`, or a payroll title (`finance.payroll_titles`): `encontro_title_excluded` "Esta conta não pode entrar em um encontro de contas." (AC-9);
   - an inter-company origin (`intercompany_receivable`/`intercompany_payable`): `offset_title_intercompany`, **with the spec's approved text** "As duas contas precisam ser do mesmo parceiro." (AC-2 names inter-company titles among the titles without a partner; the distinct code keeps ADR 0042 D5.6's refusal matrix testable);
   - a retired title (`title_reversed`, once ADR 0037 R2's pointer exists).
6. **Same partner.** Both titles have a `partner_id` and it is the same: else 422 `encontro_partner_mismatch` "As duas contas precisam ser do mesmo parceiro." (AC-2; a payable "Sem favorecido" too).
7. **Sócio** (Q-17, AC-25). The partner is in `Settings.shareholder_ids` now: 422 `encontro_shareholder` "Encontro de contas de sócio é feito na conta corrente do sócio." Read in the same transaction as the write (`finance`'s own table), so a partner made sócio in the same instant is either seen or the encontro precedes it, which the spec accepts ("recorded before the partner became a sócio stays").
8. **Owner rule** (D4; AC-22a). A non-owner is refused when the payable's author and timing say so.
9. **Period pre-check** (D5): `check_month(settled_on)`, for a clear message early.
10. **Lock and re-read** (D2.4): period key, titles `FOR UPDATE` in id order, both `version`s compared (409 `conflict`), open amounts re-read.
11. **Amount vs open** (AC-5): `amount` ≤ the open amount of **each** installment: 422 `settlement_exceeds_installment` "O valor passa do que falta pagar desta parcela." with `field` = `payable.installment_number` or `receivable.installment_number` (the side named).

Checks 1–8 read only immutable or own-company values and run without a lock; 10–11 run again under the locks (the authoritative ones).

### D2.3 Concurrency (AC-10)

- Lock order (amends nothing; it is ADR 0045's step −1 followed by ADR 0022 C4's finance order): `share_periods` on the month of `settled_on` (D5) → both titles `FOR UPDATE` **in id order** → (D7.2 only: nothing more to lock; the ledger insert takes its own period key, already taken because it is the same month) → insert the offset row → insert the two settlements → update installments and titles (`expect_one` with version).
- Two encontros, or an encontro and a payment, on the same installment: the second gets 409 `conflict` (version) or 422 `settlement_exceeds_installment` (open re-read under the lock); `installments.settled ≤ amount` always (existing CHECK).
- Against a reversal of the same encontro: the reversal locks the same titles first (D3.2), so they serialize.

### D2.4 What an encontro never touches

No account, transaction, statement, receipt indicator ("com/sem comprovante"), barter figure (`offset_value`, `remaining_value`, `Offset::plan`), receiving capacity "Caixa", withholding, competence, Funrural payable (AC-11, AC-12, AC-26). The purchase's payable is already the producer's net, so AC-12 needs no code: the encontro reads the title's open amount.

**RAT-01 (ADR 0043 §15) does not apply**: an encontro uses no lançamento and writes no transaction, so no account is involved. Its only period rule is the company's month close (Q-18, D5).

## D3. Reversal, correction, origin

### D3.1 What is reversed (AC-17; append-only)

`POST /offsets/{id}/reverse { reason, title_id, version }` (the route N1b1 built; `title_id` is new, **required for `encontro`**, optional otherwise; additive under `deny_unknown_fields`): the screen calls it from **either** settlement of the encontro; `title_id` is the title the member acted from, `version` its version.

- Who: owner or `settlement:delete`; `require_user` (an integration key 403, AC-22c). The `not_charged` owner-only rule of #140 is per purpose and doesn't apply to `encontro`. The ADR 0042 D4.6 owner rule does **not** apply to the reversal (it gives nothing away).
- `reason`: required, the same text rule as D2.2 (1..200, trimmed, no control character): `invalid` on `reason`, "Informe o motivo do estorno." (proposed).
- One commit: the offset row gets `deleted_at`, `reversed_by`, `reversal_reason`; **both** settlements get `deleted_at`; both installments' `settled` drop by `amount`; both titles `version` +1. Nothing is deleted. Both titles show the settlement as **"Estornado"** with who, when and the reason.
- A second reverse answers 404 (the row is re-read under the lock, `deleted_at IS NULL`).
- **Append-only, as the rest of the no-bank mechanism.** The reversal sets write-once marks on rows that move no money; no row is removed and no amount, date, title or reason is ever changed. The database enforces it (D9, `offsets_encontro_write_once`): on an `encontro` row and its settlements, the only `UPDATE` allowed sets the reversal marks once from NULL; every other `UPDATE`, and every `DELETE` outside the company purge bypass, raises. When the insert-only reversal table of ADR 0037 R2 §11 (#136, "approved in principle") is built, every no-bank purpose moves to it together, with no visible change (question Q-2 (encontro)).

### D3.2 Reversal checks and locks

Order: caller → body → offset of the company, `purpose = 'encontro'` (other purposes keep their own rules: `barter` through `DELETE /settlements/{id}`, `ledger` refused with `offset_is_shareholder_ledger`, the pair purposes with `offset_is_intercompany`, `reversal` with `reversal_is_final`) → `title_id` is one of its two titles (else `invalid` on `title_id`) → period pre-check on the month of the offset's `settled_on` (D5, Q-18) → lock: `share_periods` on that month (and, with D7.2, today's month) → both titles `FOR UPDATE` in id order → the offset `FOR UPDATE`, `deleted_at IS NULL` (else 404) → the acting title's `version` (409) → marks.

The other title is re-checked under its lock (not removed), never versioned by the client (as #140 A11.4 for the pair).

### D3.3 Other paths on an encontro's settlements

| Path | Answer |
|---|---|
| `DELETE /settlements/{id}` | 422 `offset_reason_required` "Estorne pelo botão Estornar, informando o motivo." (ADR 0042 D2.6, proposed) |
| `PATCH /settlements/{id}`, ADR 0022 correction | 422 `settlement_is_offset`, the purpose-neutral text the user approved: "Esta baixa é uma compensação e não pode ser editada. Estorne a compensação para refazê-la." (also for the barter, AC-18) |
| A comprovante or recibo on it | 422 `offset_has_no_payment` (as today) |
| Assistant `finance_settlement_update`/`_remove` | the same refusals at the preview |

### D3.4 The origin can't be undone under a live encontro (Q-6, AC-19, AC-20)

- Every guard on `has_settlements()` already blocks a title edit, removal and revaluation (AC-19); nothing to build.
- Every **origin path** of #140 A11.2's table (manual remove and purge, withdrawal cancel, service statement regenerate/cancel, shortfall charge cancel, sale cancel and part end, fixation release, purchase cancel/revert, input purchase cancel, freight remove, brokerage changes that lower a settled payable, ADR 0022 corrections lowering below settled) keeps its code (`title_has_settlements` or the built one) and, **when a blocking settlement is an `encontro`**, answers the text "Estorne o encontro de contas primeiro." (the user's). One predicate decides the text: `Title::live_offset_purposes()` (the purposes of the live offset settlements); `encontro` wins the text when present. One test per path (EC-9).
- Never an automatic reversal; never an encontro left without its origin.

### D3.5 Undo that starts outside `finance` (Q-16 (a), AC-20a, AC-20b): D6. The race (AC-20c): D6.4.

## D4. Who may record: the owner rule and the author of a title (AC-22a, AC-22b, AC-22c)

ADR 0042 D4.6 (user Q-D, 2026-12-11) is the design. This section fixes what was left open and reconciles it with the spec text.

### D4.1 The author columns (M1a)

- `finance.titles` gains `created_by_kind TEXT` (`user` | `system` | `integration`) and `created_by UUID` (only for `user`), nullable, **no backfill**: every existing title stays NULL = "Autor desconhecido" (user, 2026-12-11).
- Every title insert from then on sets them, in the repository's insert (never in `update`; a test proves `PATCH /titles/{id}` and every update path touch neither):
  - `user` + the member: a person's request, **whatever the origin** (a manual title, and a title generated by an operation the member registered: a purchase's payable, a withdrawal's fee, a commission's payable…); the assistant acting as the member is the member;
  - from an event: the event's actor as its envelope carries it (`actor_user_id` → `user`; an integration actor → `integration`); none → `system`;
  - `integration`: a request with an integration key;
  - `system`: a job or subscriber with no actor.
- One helper `TitleAuthor::from_actor(&Actor)` used by every title-creating use case; an architecture test lists the `Title::new*` constructors and fails when one takes no `TitleAuthor`.
- CHECKs in the same `ALTER TABLE` (they name only the new columns, NULL on every existing row: no approval needed, ADR 0042 D4.6): `titles_created_by_kind_check`, `titles_created_by_shape`.

### D4.2 The rule (check 8 of D2.2)

A caller who is **not an owner** is refused when the payable was created **at or after** the receivable (`titles.created_at`, the server's insert time; a tie counts as after) **and** the payable is
- the caller's own (`created_by_kind = 'user' AND created_by = caller`), or
- of unknown author (`created_by_kind IS NULL`).

`system`, `integration`, another member's payable, or any payable created before the receivable pass on `settlement:create`. An owner always passes. The receivable's author plays no part.

- **Answer: 403 `encontro_requires_owner`** (the spec, AC-22a, says 403 and "audited as any 403"; ADR 0042 D4.6's 422 is superseded here), `detail.cause` = `own_payable` | `unknown_author`; texts (both proposed, for the PO):
  - `own_payable`: "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da empresa." (the spec's);
  - `unknown_author`: "Não se sabe quem lançou esta conta a pagar (ela é anterior a este controle). Este encontro de contas precisa ser feito por um dono da empresa."
- The values read are immutable, so the check needs no lock. The assistant runs it at preview and again at apply, for the member it acts for.
- Residual (accepted by the user's decision, visible through the filter): two members acting together; a member raising, before the encontro, the amount of an older payable he created (an edit, audited).

### D4.3 The list and the filter "Encontros por autor" (AC-22b)

`GET /offsets?purpose=encontro` (`finance_offset_list`, `full_read`), owner or `settlement:read`, paginated as `http.md`, ordered `settled_on desc, created_at desc, id`:
- filters: `from`/`to` (on `settled_on`), `partner_id`, `created_by=<user_id>` (who recorded it), `payable_created_by=<user_id>`, `payable_author=same|different|unknown|system|integration`, `status=live|reversed|all` (default `all`);
- each line: `offset_id`, `settled_on`, `amount`, `reason`, `partner_id`/`partner_name`, both sides (`title_id`, `description`, `installment_number`), `created_by_name` and `created_at` (the encontro), `payable_created_by_kind`, `payable_created_by_name` (null unless `user`), `payable_created_at`, `reversed: { by_name, at, reason } | null`;
- `GET /offsets/export.csv` with the same parameters and columns (AC-22b: "in the CSV export too"), the module's existing CSV writer (`;`, UTF-8 BOM, as the other `finance` CSVs).
- Only member names are answered; a title the caller can't read is left out of the list.

## D5. Period close (Q-4, Q-18, AC-6, AC-17)

- Only the **company's month close** applies (an encontro has no account). Governing date: the offset's `settled_on` (ADR 0045 D1 "an offset's agreement date").
- **Create and reversal** both add `PeriodTouch { company_id, month: settled_on's month, account_id: None }` to `Changes.periods`; the unit of work takes the shared key first and refuses with `period_closed` (`scope = month`, `month`), the text ADR 0045 gives ("O mês {mm/aaaa} está fechado…"). Use case pre-check `check_month` for the early message and the assistant preview.
- **Backstop** (decision 6 of ADR 0045, as ADR 0047 D5 does for the ledger): a trigger on `finance.offsets` `BEFORE INSERT OR UPDATE OF deleted_at … WHEN (purpose = 'encontro')` takes the same shared key and raises `SC001` (`month:<yyyy-mm>`) when a live `month_closes` row exists for the month of `settled_on`; the purge bypass of ADR 0045 D3 applies.
- **Who builds it.** If ADR 0045's S1 (the `month_closes` table, `PeriodTouch`) is on `main` when E2 starts, E2/E3 add the touch and the trigger. If not, E2/E3 call `check_month` as a no-op and ADR 0045's S2-A4 ("offset hook, needs #126") adds the touch and the trigger; until then only "today or earlier" applies (AC-6's own wording).
- Writer catalog: `finance.offsets` (`encontro`) create and reverse go into `crates/finance/docs/period-close.md` with their refusal tests.

## D6. Undo started outside `finance` (Q-16 (a))

### D6.1 The `finance` query

`finance::find_movements_with_live_encontro(pool, company_id, movement_ids: &[Uuid]) -> Result<Vec<Uuid>, RepositoryError>`: the movement ids, among those asked, whose `finance` operation has a title with a live `encontro` settlement. One query (`= ANY($2)`), never one per row:
- operations: `sales.movement_id`, `withdrawals.movement_id`, `purchases.stock_movement_id`, and the input purchase's entry movements (the same mapping `inventory`'s reversal already sends `finance` for an input purchase);
- titles: those whose `origin`/`origin_id` is that operation, plus a sale's `sale_allocation` titles (ADR 0037) and a withdrawal's fee receivable;
- live: settlement `deleted_at IS NULL` and its offset `purpose = 'encontro'` and `deleted_at IS NULL`.
- Not included: freight and brokerage titles (a freight already makes a ticket linked; a broker's payable follows ADR 0037 R2's floor, which counts an encontro as settled).

### D6.2 The ports (one per consumer, ADR 0045 D2's rule)

```rust
// weighing::application::ports::encontro_directory, and the same trait in inventory
#[async_trait]
pub trait EncontroDirectory: Send + Sync {
    /// The movements, among `movement_ids`, whose finance operation has a title with a live encontro de contas.
    async fn with_live_encontro(&self, company_id: Uuid, movement_ids: &[Uuid]) -> Result<Vec<Uuid>, UseCaseError>;
}
```

`app` has one adapter `FinanceEncontroDirectory` implementing both, over D6.1. Fakes in each module's `ports/fakes/`.

### D6.3 Where it is called (AC-20a, AC-20b)

- **`weighing`**: `RevertTicketUseCase` (direct, and as the first step of a correction and of the review's "Estornar do estoque" / "Aplicar alteração", which go through it) asks for the ticket's `stock_movement_id` just before writing `ReversalRequested`; a hit → **422 `operation_has_encontro`** "Estorne o encontro de contas primeiro.", ticket and stock unchanged. `TicketSources` gains the port.
- **The scale's automatic reversal** (ADR 0008 as revised 2026-12-03, not built): whoever builds it adds "an operation whose title has a live encontro" to the **linked** test with the same port: nothing reversed, the ticket goes to review (AC-20b). Recorded in `scales-and-import.md` (already, by the PO).
- **`inventory`**: the manual reversal (`POST /movements/{id}/reverse`) of a `Purchase`/`Sale` transfer, an input purchase's entry, or a manual `Exit` from a producer's balance asks for the movement (all entries of an input purchase at once) just before the write, after the harvest-closing check; a hit → **422 `operation_has_encontro`** "Estorne o encontro de contas primeiro.", nothing written.
- **Race accepted** (as ADR 0032 D8 for the harvest closing, which the same check imitates): the read is not in the writer's transaction; an encontro committed in the same instant is not seen. That is AC-20c's case, below. The ports never take another module's lock (ADR 0045 D1's guarantee is for the period key only).

### D6.4 The race fallback and its review list (AC-20c)

- `finance`'s `apply` of the stock reversal keeps today's rule: the operation becomes `Reverted`, its title and the live encontro stay unchanged. Nothing new is written.
- **The review list is a read, no table:** `GET /offsets/encontro-reviews` (`finance_offset_encontro_review_list`, `full_read`; owner or `settlement:read`): the operations in status `Reverted` whose title still has a live encontro, each with the operation (kind, id, date), the title, the encontro (id, date, amount, reason) and the text "Operação desfeita no estoque com encontro de contas ativo: confira o encontro." (proposed). An item leaves the list when its encontro is reversed. Being derived, it can never drift, needs no migration and no resolution action; where the screen shows it is the designer's.
- A test drives the race: encontro committed after the port read and before the reversal event, many runs: the operation `Reverted`, title and encontro unchanged, the item listed.

## D7. Fit with #128 (sócio current account, ADR 0047)

### D7.1 Sócio titles are refused (Q-17)

D2.2 check 7. The candidates list (D10.1) leaves out the titles of a sócio. An encontro recorded before the partner became a sócio stays and is reversed by D3 (the sócio check is on create only). `POST /offsets/{id}/reverse` on a `ledger` offset keeps ADR 0047 D4.1's `offset_is_shareholder_ledger`. ADR 0047 D4.5's `settled_elsewhere` ("Quitado por outra baixa"), which names an encontro, can only meet a pre-sócio encontro: no change.

### D7.2 A bill "por conta do sócio" settled by an encontro (ADR 0047 D3.2/D3.3)

A bill paid on the sócio's behalf has a **third party** as payee (the fuel station), not the sócio, so it may enter an encontro with that third party. ADR 0047 D3.2 already decides the effect ("and an `encontro` offset of #126 once built"):
- **Create:** in the same commit, when the payable has a live `shareholder_bill_links` row with `charge = true`, one `on_behalf_payment` ledger debit of `amount`, `occurred_on = settled_on`, `settlement_id` = the payable side's settlement. Same month key (already held). Permission: the encontro's own (`settlement:create`).
- **Reversal:** in the same commit, the `reversal` of that entry dated today (ADR 0047 D3.3), so the reversal also takes today's month key; and, as D3.3 M-1, the caller needs `shareholder_account:post` too (owner always): otherwise 403, nothing written.
- **Who builds it:** whichever of #126 E2/E3 and #128 S2 lands second adds the hook and its tests (ADR 0047 D3.2 names it; one place: the `encontro` use cases call `ShareholderBillLedger::on_settlement_registered` / `on_settlement_reversed`, the functions S2 already writes for `payment` and `intercompany`).

### D7.3 Nothing else

The ledger's `title_settlement` (ADR 0047 D4.2) and the encontro never meet on the same title (sócio titles are refused here). S0's position reads open titles: an encontro'd title is not open, so nothing is counted twice.

## D8. Fit with #131 (between the Fazenda and the Cerealista)

- **One mechanism.** #131's "encontro entre companhias" (AC-7) is ADR 0042 D5's pair: two same-company offsets of `purpose = 'intercompany_offset'`, each **exactly this ADR's shape** (built with `Encontro`, D2.1), tied by one `finance.intercompany_settlements` row of `kind = 'offset'` (the table and the `kind` value are created by #140's N2a, which reserves `offset`).
- **What #126 leaves ready:** `Encontro` (one payable + one receivable installment, same amount, date, reason, no interest), the reason rule, the label/export/report branches by purpose, D3.4's origin text (the pair's: "Estorne o encontro entre companhias primeiro.", proposed), the author columns (the pair doesn't use the owner rule: its gate is "owner of both").
- **What stays #131's:** `intercompany_offset` added to `offsets_purpose_check` **by content** through `assert_offsets_checks_known()` (it already knows the value); the pair use case and lock order (ADR 0042 D5.4, #140 A11.4); both companies' month keys (ADR 0045 D7.5, `scope = intercompany`); no report change (inter-company categories stay out). It waits for #131 Q-1 and Q-6 (default: owner of both, ADR 0042) and for N2a/N2b.
- **The single-company encontro refuses inter-company titles** (D2.2 check 5; ADR 0042 D5.6's matrix keeps AC-33 closed). K-2 of #131 is answered: one mechanism, two entry points.
- **#71's customer credit (ADR 0024, kind `credit`, decided 2026-11-10, on no branch today)** — the user asked for one coherent model (spec "One model without a bank account"). The evaluation: every compensation of **two existing obligations** without money is an `offset` row with a purpose (barter, encontro, not charged, ledger, the pairs); a customer credit is **money already received** with no title to settle yet, applied later to a receivable, so it is not a compensation of two titles and stays ADR 0024's settlement kind `credit` in `settlements_kind_check`. No conflict and nothing to build now; note for ADR 0024's author: representing the credit as a payable to the customer ("Crédito do cliente") later settled by an encontro would remove the `credit` kind altogether; to be weighed when #71 S5 is designed.

## D9. Data model and migrations (additive only)

Versions assigned at build time, after every `finance` migration on `main` and on open branches (ADR 0025 Delta 11 rule 1); each starts with `SET LOCAL lock_timeout = '5s'`; each down refuses while a row it would lose exists. `finance.offsets` and `finance.document_links` are touched by content, through the shared guard.

| Slice | Migration | Content | Existing rows |
|---|---|---|---|
| E1 | `<v>_add_titles_created_by` | ADR 0042 D9's M1a as written: `created_by_kind`, `created_by`, `titles_created_by_kind_check`, `titles_created_by_shape`, in one `ALTER TABLE` (catalog only) | no change: new nullable columns, CHECKs naming only them. Down: refuses while any title has `created_by_kind` set |
| E2 | `<v>_add_offsets_encontro_rules` | (1) `CREATE OR REPLACE finance.assert_offsets_checks_known()` adding the known name and text of `offsets_encontro_reason_check` (by content: the function's previous body is compared in full first, the N1a text or its known successors; else raise); (2) `offsets_encontro_reason_check CHECK (purpose <> 'encontro' OR (reason !~ <N1a's invisible class> AND (reversal_reason IS NULL OR reversal_reason !~ <class>) AND length(<N1a's trim>(reason)) >= 1 AND (reversal_reason IS NULL OR length(<trim>(reversal_reason)) >= 1)))` `NOT VALID`; (3) the write-once trigger `finance.guard_encontro_offset()` (D3.1): on `offsets` `BEFORE UPDATE OR DELETE … WHEN (OLD.purpose = 'encontro')` and on `settlements` `BEFORE UPDATE OR DELETE … WHEN (OLD.offset_id IS NOT NULL)` (returns at once unless the offset is `encontro`); an `UPDATE` may only set `deleted_at` (and on the offset `reversed_by`, `reversal_reason`) from NULL, every other column unchanged; `DELETE` only under the company-purge setting, exactly as ADR 0042 D9.R's `guard_reversal` (`finance.purging_company` = company and `txid_current()`); (4) the deferred constraint trigger `finance.check_encontro_shape()` (`AFTER INSERT OR UPDATE ON finance.settlements DEFERRABLE INITIALLY DEFERRED … WHEN (NEW.offset_id IS NOT NULL)`): for an `encontro` offset touched, exactly two settlements, one on a payable and one on a receivable, both of the offset's `amount` and `settled_on`, both live or both reversed with the row | no change: the CHECK names only a purpose no row has; the guard function and triggers fire only on `encontro` rows. Down: refuses while any `encontro` row exists, then restores the function's previous body by content |
| E2 | `<v>_validate_offsets_encontro_rules` | the `DO` proof (`count(*) WHERE (<expr>) IS NOT TRUE` = 0), then `VALIDATE` | proof only |
| E3 (or ADR 0045 S2-A4) | `<v>_add_offsets_encontro_period_guard` | D5's backstop trigger on `finance.offsets` | none |
| E5 | `<v>_widen_document_links_offset_contract` | `document_links_type_target_check` replaced **by content** (compare the full text with `20261105130000`'s; else raise) by the same expression with `'contrato'` added to the settlement branch, `NOT VALID`, proven, validated in a second migration; plus `finance.guard_document_link_contract()` `BEFORE INSERT ON finance.document_links WHEN (NEW.target = 'settlement' AND NEW.doc_type = 'contrato')`: the settlement must be of kind `offset` whose offset has `purpose = 'encontro'`, else raise `SC002` (`contrato_only_on_encontro`) | widening: every existing link still passes. Down: refuses while a `contrato` link on a settlement exists, then restores the original text by content |

- **No new purpose value**, no change to `settlements_kind_check`, no new table. The race review (D6.4) is a read.
- **Q-A untouched**: the encontro relies on Q-A's CHECKs as N1a builds them; nothing here narrows an existing row. **No approval of the user is needed** for any migration above (all widenings or CHECKs/triggers naming only rows of a purpose no existing row has); the Database Architect confirms at review.
- **`installments.settled`** stays the stored sum (as #140 A11.10); an encontro moves it like any settlement.
- **Purge:** the company purge already deletes offsets and settlements; it sets `finance.purging_company` as its first statement (ADR 0042 D9.R) and so passes the new guards. The **partner's LGPD purge** anonymizes `offsets.reason` and `reversal_reason` of the encontros whose titles name that partner, as it does for free text on his titles (QA [Security] confirms the list; the write is allowed by the guard only under the purge bypass of ADR 0045 D3, the one used by the partner purge).
- **Deploy:** migrate first; forward-fix only after the first encontro.

## D10. Reads, screens' contract, reports, export, documents

### D10.1 Candidates (spec "How it works" 2)

`GET /titles/{id}/encontro-candidates` (`finance_offset_encontro_candidates`, `full_read`): owner or (`settlement:create` and `title:read`). For an open title of the company: the partner's open installments **of the other kind**, same company, not removed, open amount > 0, excluding every refusal of D2.2 (excluded origins, inter-company, payroll, a sócio's titles), each with `title_id`, `description`, `origin`, `installment_number`, `due_on`, `open_amount`, `version`, and `requires_owner` (true when D4.2 would refuse **this caller**; the screen warns before saving, the server still decides). 422 `encontro_shareholder` / `encontro_title_excluded` when the title itself can't enter (the screen hides the button with the title read's `can_encontro`).

### D10.2 Title and settlement answers (AC-14)

- Each settlement answers `kind`, `offset: { id, purpose, reason, counterpart: { title_id, kind, description, installment_number }, reversed: { by_name, at, reason } | null } | null`. A barter offset keeps `contract_id`, `sale_id` and the label "Compensado na troca".
- The title read gains `can_encontro` (the caller's permission and the title's eligibility, computed now).
- Screen line (the user's Q-10): "Encontro de contas · Compensado com a conta a receber "{descrição}", parcela {n}" (or "a conta a pagar"), link to the counterpart, "Motivo: {motivo}"; account column empty.
- **Who sees the reason** (#140 A12.3's rule): whoever can read the title (`title:read`, owner always). Never in logs or traces (spans carry ids and amounts).

### D10.3 Reports (AC-13, Q-7, Q-8)

- **Category report:** `done` includes `encontro` (already in ADR 0042 D3); new field **`encontro_done`** per category and in totals ("Pago por encontro de contas" on expense categories, "Recebido por encontro de contas" on income categories, part of `done`).
- **Expense report:** `paid` includes it on `settled_on`, under the partner in the suppliers; new field **`encontro_paid`** ("Pago por encontro de contas"), apart from `offset_paid` ("Pago em troca"), which becomes `purpose = 'barter'` only. Comparison periods use the same rule.
- **Receiving capacity:** "Caixa" unchanged; open-title figures fall by construction (AC-11).
- **Contract barter figures:** `purpose = 'barter'` only (ADR 0042 D3; AC-26).
- **ADR 0043 parts:** `received` counts a live encontro (#140 A8); a part with one can't end until it is reversed (D3.4).

### D10.4 Export (AC-16)

- `baixas.csv`: type "Encontro de contas", the offset id, account empty.
- `compensacoes.csv` (columns appended, existing order kept): `purpose` ("Compensação na troca" / "Encontro de contas" / …), `reason`, payable and receivable (title id, description, installment), `created_by`, `created_at`, "Conta a pagar lançada por" (name or "Autor desconhecido" / "Sistema" / "Integração"), "Conta a pagar lançada em", `reversed_by`, `reversed_at`, `reversal_reason`. Barter rows keep their values, new columns empty. `data_export/docs/contents-and-format.md` is updated by the integration task.

### D10.5 The agreement document (Q-9, AC-15)

Through ADR 0016's documents, unchanged limits (10 per target, PDF 20 MB, photo 10 MB): `doc_type = 'contrato'`, linked to **both** settlements of the encontro in one request (the existing upload with two `settlement` targets). The use case accepts `contrato` on a settlement only when it is an `encontro` offset's (else 422 `document_type_not_allowed`, as today), backed by D9's trigger. Comprovante and recibo stay refused (`offset_has_no_payment`); an offset never counts in "com/sem comprovante" (`NO_RECEIPT_KINDS`). Retention: 5 years from the document's date, as every `contrato`.

### D10.6 Audit (AC-21)

- `finance.offset.create` (encontro) and `finance.offset.reverse`: the offset row, both settlements and titles (ids, descriptions, installment numbers), amount, `settled_on`, `reason`, the payable's `created_by_kind`/`created_by`/`created_at`; on reverse, `before` = the snapshot, `after` = its marks, `reversal_reason`, who. `subject_ids` = the partner. `personal_fields`: `/reason`, `/reversal_reason`, `/titles/*/description`, `/partner_name`; `read_permission = title:read` (#140 A12.3's pattern). Reads write nothing. A 403 from D4.2 is audited as every 403.
- With D7.2, the ledger entry rides in the same record's `after`.

## D11. Assistant (AC-23)

- Classes (`backend/assistant-operations.txt`), from the integration task E-I: `finance_offset_encontro_candidates` and `finance_offset_list` and `finance_offset_encontro_review_list` `full_read`; `finance_offset_register` **`closed`** until E7; `finance_offset_reverse` stays `closed` (N1b1).
- **E7** (own slice): `finance_offset_register` becomes `write_s` with an enricher showing the partner, both titles and installments, the amount, the date, the reason, what stays open on each side and "O saldo das contas não muda."; the D4.2 check runs at preview and at apply for the member; `finance_offset_reverse` becomes `write_s` with an enricher showing the reason and both sides, **and** its use case refuses with 403 any assistant actor (`Actor.channel`, read only from the authenticated actor, #140 A12.7 L-2) on a purpose other than `encontro` (so `not_charged` reversals stay screen-only, #140 A12.4). A connection with read-only consent, a member without the permission, or a title of an employee: refused as every assistant write.

## D12. Errors (new or reused)

| Code | Status | pt-BR | When |
|---|---|---|---|
| `forbidden` | 403 | — | integration key / `System`; no permission (D2.2 1) |
| `encontro_requires_owner` | 403 | D4.2 (proposed) | the owner rule |
| `invalid` | 422 | the spec's texts | body (D2.2 2), reversal reason |
| `not_found` | 404 | — | title, installment, offset of another company or removed; second reverse |
| `encontro_title_kinds` | 422 | Escolha uma conta a pagar e uma conta a receber. | D2.2 4 |
| `encontro_title_excluded` | 422 | Esta conta não pode entrar em um encontro de contas. | D2.2 5 |
| `offset_title_intercompany` | 422 | As duas contas precisam ser do mesmo parceiro. | D2.2 5 |
| `encontro_partner_mismatch` | 422 | As duas contas precisam ser do mesmo parceiro. | D2.2 6 |
| `encontro_shareholder` | 422 | Encontro de contas de sócio é feito na conta corrente do sócio. | D2.2 7 |
| `settlement_exceeds_installment` | 422 | O valor passa do que falta pagar desta parcela. | D2.2 11, with `field` |
| `conflict` | 409 | — | version |
| `period_closed` | 422 | ADR 0045's | D5 |
| `offset_reason_required` | 422 | Estorne pelo botão Estornar, informando o motivo. (proposed) | D3.3 |
| `settlement_is_offset` | 422 | Esta baixa é uma compensação e não pode ser editada. Estorne a compensação para refazê-la. | D3.3 |
| `title_has_settlements` (or the path's code) | 422 | Estorne o encontro de contas primeiro. | D3.4 |
| `operation_has_encontro` | 422 | Estorne o encontro de contas primeiro. | D6.3 (`weighing`, `inventory`) |

## D13. Invariants (each a test)

| Id | Statement |
|---|---|
| EC-1 | A create writes exactly one `encontro` row and two settlements (one payable, one receivable installment), same amount and date, no transaction; each title's open amount falls by exactly `amount` (AC-1). |
| EC-2 | No account balance, statement, transaction, receipt indicator, barter figure or "Caixa" changes on create or reverse (before/after fingerprint; AC-11, AC-26). |
| EC-3 | Every refusal of D2.2, in order, writes nothing (no offset, settlement, audit other than a 403's). |
| EC-4 | Concurrency: two encontros, or an encontro and a payment, on the last open amount, many runs: one 409 or 422, `settled ≤ amount` always (AC-10). |
| EC-5 | Owner rule (ADR 0042 D4.6's test list, with 403): own payable after / tie / before; another member's; unknown author after / before; `system`; `integration`; generated payable of an operation the caller registered after the receivable; owner always passes; assistant preview and apply; integration key 403. |
| EC-6 | Author columns: each title-creating use case sets the right kind; no update path touches them; the migration leaves every existing title NULL. |
| EC-7 | Reverse: both settlements and the row marked, nothing deleted, both installments reopen by `amount`, reason required; a second reverse 404; a stale acting-title version 409; integration key 403; `DELETE`/`PATCH` refused (AC-17, AC-18). |
| EC-8 | The write-once trigger: any `UPDATE` of an `encontro` row or its settlements other than setting the reversal marks once, and any `DELETE` outside the company purge (session-level setting or another transaction's value included), raises; `TRUNCATE` is already refused by ADR 0042 D9.R. |
| EC-9 | Every origin path of D3.4 with a live encontro: refused with "Estorne o encontro de contas primeiro.", nothing written; after the reversal, the path works. |
| EC-10 | `weighing` revert (direct, correction, review actions) and `inventory` manual reversal (purchase, sale, input purchase entries, manual exit) with a live encontro: 422 `operation_has_encontro`, nothing written; without one, unchanged behaviour (fakes and an `app` adapter test over Postgres). |
| EC-11 | Race: the fallback (operation `Reverted`, title and encontro kept) and the item in `GET /offsets/encontro-reviews`; it leaves the list after the encontro is reversed. |
| EC-12 | Sócio: create refused on either side; candidates leave him out; an encontro made before he became a sócio is reversible. |
| EC-13 | Period: create and reverse in a closed month refused (`period_closed`), in an open one accepted; a direct insert of an `encontro` row dated in a closed month raises `SC001`; "Reabrir mês" opens it (once ADR 0045 is on `main`). |
| EC-14 | Reports: `done`/`encontro_done`, `paid`/`encontro_paid`, `offset_paid` barter only; a barter offset never in `encontro_*`; an encontro never in contract figures (AC-13, AC-26). |
| EC-15 | Documents: `contrato` on both settlements of an encontro accepted; on a payment's settlement or a barter offset's refused (use case and trigger); comprovante/recibo on an encontro refused; receipt indicators unchanged. |
| EC-16 | Export and list: the `baixas.csv` and `compensacoes.csv` columns; the five `payable_author` filters; a title the caller can't read is never in a candidate list, the encontro list, or an answer. |
| EC-17 | Audit: one record per create and reverse with the personal fields; the reason never in logs. |
| EC-18 | Migrations: over a database with barter and `not_charged` rows, rows unchanged, every CHECK valid; the guard function raises on an unknown text; up and down in both orders with N2a's and R2's widenings (the shared guard's every-order test of #140 NC-15 gains E2's migrations). |
| EC-19 | D7.2 (in the slice that lands second): an encontro on a bill with a live `charge = true` link debits the ledger; its reversal posts the reversal entry and needs `shareholder_account:post`. |

## D14. Slices (each ≤ 1 day), entry criteria, owners

`finance` has one owner at a time; the user's order: code only after this ADR is approved and after #123 is in production; #126 and #131 together right after #128 S0 (built). On the finance lane, E1–E5 come **after N1a and N1b1 are on `main`** (they build `generalize_offsets`, `OffsetPurpose` and the reverse route). The Maestro sequences them with #140 N1c/N2, ADR 0047's slices and ADR 0045's finance slices.

| # | Slice | Owner (`Owns:`) | Size | Depends on | Tier |
|---|---|---|---|---|---|
| E0-UX | dialog (candidates with open amount and due date, "Encontro de contas com {parceiro}", the confirmation, the warning from `requires_owner`), the attachment step after saving, the settlement line, the reversal dialog with its reason, the "Encontros por autor" list, where the race review list is shown | ux-ui-designer | ½ d | this ADR | fast |
| E0-R | design reviews: DBA (D9, D2.3, D3.2), QA [Security] (D2.2, D4, D6, D9's purge, D11), Code Reviewer | reviewers | ½ d | this ADR | top |
| **E1** | D4.1: M1a migration, `TitleAuthor`, every title insert sets it, the architecture test, EC-6 | backend-dev `finance` | 1 d | N1a on `main`; finance free | top |
| **E2** | D2 + D4.2: `Encontro`, `POST /offsets` (encontro), checks, locks, audit, E2's migrations (CHECK, write-once guard, shape trigger), period touch (if ADR 0045 S1 is on `main`), D7.2 hook (if #128 S2 is on `main`); EC-1..EC-5, EC-8, EC-12, EC-13 part, EC-17, EC-18 | backend-dev `finance` | 1 d | E1, N1b1 on `main` | top |
| **E3** | D3: reverse for `encontro` (`title_id`, reason), D3.3 refusals and texts, D3.4 origin texts on every path, D6.1 query, D6.4 review read; period backstop migration if ADR 0045 S1 is on `main`; EC-7, EC-9, EC-11, EC-13 | backend-dev `finance` | 1 d | E2 | top |
| **E4** | D10.1, D10.2, D4.3: candidates, settlement/title answer fields, `can_encontro`, list + filters + CSV; EC-16 | backend-dev `finance` | 1 d | E3 | fast-top (permissions in reads: top) |
| **E5** | D10.3–D10.5: reports, export, documents widening and trigger; EC-14, EC-15 | backend-dev `finance` | 1 d | E4 | top |
| **E6-W** | D6.2/D6.3 in `weighing`: port, fake, check in `RevertTicketUseCase`, 422; EC-10 | backend-dev `weighing` | ½ d | this ADR (builds on the fake; **parallel with E1–E5**) | fast |
| **E6-I** | D6.2/D6.3 in `inventory`: port, fake, check in the manual reversal; EC-10 | backend-dev `inventory` | ½ d | this ADR (**parallel**) | fast |
| **E-I** | Integration: `app` adapter `FinanceEncontroDirectory` (+ Postgres test), wiring both ports, `openapi.json`, `assistant-operations.txt` (D11 classes), `data_export` docs; whole-area validation | backend-dev (Integration) | ½ d | E5, E6-W, E6-I approved by backend-qa | fast |
| E-FE | the screens against the fragment with MSW | frontend-dev (`finance`) | 1 d | E0-UX; starts before E-I | fast |
| E-FA | Frontend integration: `schema.ts`, permission-driven visibility | frontend-dev (Integration) | 2 h | E-I, E-FE | fast |
| **E7** | D11's enrichers and the actor-channel rule on reverse; mcp tests | backend-dev `finance` + `mcp` | ½–1 d | E-I | top |
| (ADR 0045 S2-A4) | D5's touch and backstop, if ADR 0045 S1 was not on `main` at E2/E3 | ADR 0045's lane | — | #126 merged | top |
| (#128 S2) | D7.2, if #126 landed first | ADR 0047's lane | — | — | top |
| (#131 P-E) | D8: `intercompany_offset` pair on `Encontro` | backend-dev `finance` | 1 d | N2a, N2b, E2; #131 Q-1, Q-6 | top |

Every backend slice: `backend-qa` + Code Reviewer in parallel; QA [Security] on E2, E3, E4 and E7 (money, permissions, company isolation, the author rule); Database Architect on E1, E2, E5's migrations. **In parallel now:** E0-UX, E0-R, E6-W and E6-I (they need no `finance`).

**Rules for every code-writing agent** (from the server rules): `cargo check` while editing; `cargo test -p <crate> <filter>` only at the end, through the queue; own worktree and branch; Docker containers named `scvc-system-<agent>-<service>` on a free port, removed at the end.

## Consequences

- #126 adds no purpose, no settlement kind and no table: two columns on `titles`, one CHECK and three triggers on `offsets`/`settlements`, one widened documents CHECK and its trigger. Every later no-bank feature keeps the same shape.
- `weighing` and `inventory` gain one read port each, like ADR 0032's; the race left is the one the user accepted (AC-20c), made visible by a derived list.
- The owner rule lives on title authors from E1 on; titles created before E1 stay "Autor desconhecido" forever (user decision: no backfill), so the rule is strictest on old payables.
- The reversal is write-once marks, as for every other no-bank purpose; the insert-only table (#136) moves them all together later.

## Decisions taken in this ADR (Architect; the user or a reviewer may overturn any)

- D-A1: the owner-rule refusal is **403** (the spec) with two causes; ADR 0042 D4.6's 422 superseded.
- D-A2: an inter-company title is refused with its own code `offset_title_intercompany` but the user's approved text (AC-2).
- D-A3: the reversal carries `title_id` + that title's `version`; the other title is re-checked under its lock.
- D-A4: the race review is a derived read, not a table.
- D-A5: a tie on `created_at` counts as "after" (safe side).
- D-A6: `contrato` on a settlement is limited to `encontro` offsets by a trigger, not by the CHECK (a CHECK can't see another table).
- D-A7: #71's customer credit stays a separate settlement kind (D8); nothing changes now.

## Notes for the PO (spec alignment, no user decision)

- AC-22a: two texts (own payable / unknown author), both proposed (D4.2).
- AC-17: the route is `POST /offsets/{id}/reverse` from either settlement; `DELETE /settlements/{id}` stays the barter's.
- AC-13: field names `encontro_done` (category report) and `encontro_paid` (expense report).
- AC-20c: the review list is `GET /offsets/encontro-reviews` (the designer places it).
- New proposed texts: `offset_reason_required`, the pair's origin text (D8).
- `titles-and-settlements.md` Encontro section: link this ADR; `documents.md`: the trigger.

## Perguntas para o usuário (pt-BR; códigos com sufixo "(encontro)")

- **Q-1 (encontro): A data do acordo pode ser anterior à data de emissão de uma das duas contas?** Hoje a regra decidida é só "hoje ou antes, e fora de mês fechado". No "Não cobrar" (#140) a revisão de segurança pediu que a data nunca fosse antes da emissão da conta, para evitar baixas com data de antes da dívida existir. **Recomendação: não pode** — a data do acordo precisa ser igual ou depois da emissão das duas contas ("A data do acordo não pode ser antes da emissão das contas."). Opções: (a) não pode, como no "Não cobrar"; (b) pode, qualquer data até hoje (fora de mês fechado).
- **Q-2 (encontro): O estorno de um encontro de contas guarda tudo, mas "marca" o encontro como estornado (quem, quando, motivo) em vez de criar um registro novo de estorno.** É como já funciona o "Não cobrar" e a conta corrente de sócio: nada é apagado nem alterado — valor, data, contas e motivo nunca mudam; o banco de dados só aceita, uma única vez, a marca de estornado. Quando o estorno de baixas "só por inclusão" (#136) for construído, todos os tipos de compensação passam juntos para ele, sem mudança na tela. **Recomendação: aceitar assim agora.** Opções: (a) assim, e migrar tudo junto no #136; (b) construir já para o encontro um registro de estorno separado (só por inclusão), diferente do "Não cobrar" e da conta corrente do sócio, e mais 1 dia de trabalho.

Nothing else is open: Q-16 to Q-18 were answered by the user on 2026-12-14; #131's Q-1 and Q-6 stay with #131 and don't block #126.
