# ADR 0028: Withholding competence by NF (Funrural)

**Status:** **accepted** (2026-11-25; the user's answers F-1..F-10 are in Delta 5), with **Deltas 1 to 6** (end of this file): Deltas 1 to 4 (2026-11-25) answer the reviews of dad5944d, 36f78afb, 07791b59 and 48c28259; Delta 5 (2026-11-25) records the user's answers; **Delta 6 (2026-11-27)** records the user's L-2 decisions (a paid month is judged by its net withholding; a move never leaves it at 0 or below what was paid; all its leavers are held) and the H-1 fix (a purchase with a `Reverted` withholding never changes month). The later text wins: each delta over the ones before it, and all of them over D1–D11. D4 and D7 were edited in place where Delta 6 made them wrong; each such place says so. The payable model is option (a) of Delta 1 §3 (user F-7), `P = max(W, S)`; option (b) is rejected. Since Delta 6 a move never creates a "pago a mais". Rewritten from scratch. The first ADR 0028 (`docs/arch-withholding-competence` @ eab760ed, with Amendments 1 and 2, A2.2, A2.7 and A2.8), its migration plan and its code (8bf0d96d, every gate approved on 2026-11-19) were never pushed and are lost. The user said on 2026-11-25 to redo it.

**Sources:** only what survived.
- `docs/delivery/decisions.md`: the user's spec (2026-11-18 ~14:10), his decision (~15:20), and two team decisions that still wait for his confirmation (2026-11-19 ~04:35 and ~07:20).
- `docs/delivery/board.md`: the status rows from 2026-11-18 14:25 to 2026-11-19 13:58.
- `docs/delivery/log/2026-11-19-withholding-competence.md`.
- Where the record is silent, this ADR asks the user (section Q) and builds on the stated default.

**Spec:** `docs/product/features/withholding-competence-by-nf.md` (PO, `agent/wh-po` @ 9050d56e), with the rules in `backend/crates/finance/docs/withholdings.md` (sections Competence and Recompute). Names follow the spec: `competence`, `competence_source`, `competence_pending`, `competence_warnings`, `withholding_month_emptied`, `emptying_settled_month`, `held_leaving_settled`, `held_entering_settled`. The spec's open questions Q-1..Q-5 are not repeated here: this ADR builds on the same defaults (D12).

**Base:** `origin/build/first-round` (the production line), not the lost rel-10 line.

**Contract fragment:** `docs/adr/0028-withholding-competence.openapi.yaml`.

## Context

- Today a purchase's withheld amounts go to the `MonthlyWithholding` of the month of `purchased_on`. Nothing stores the month: it is computed again from `purchased_on` wherever it is needed:
  - `application/usecases/withholding.rs`: `changed`, `cancel` and `month_changes` take `purchased_on`.
  - `infra/database/purchase_withholding_repository.rs`: the list joins `m.month = date_trunc('month', p.purchased_on)`.
  - The `withholding_month_settled` message and the export `retencoes_das_compras.csv` also use it.
- The accountant declares the Funrural by the month the producer's NF was issued. The months don't match the DARF.
- How an NF reaches a purchase today:
  - **fiscal:** a received invoice is linked to the purchase through `fiscal.invoice_operations` (`operation = 'purchase'`). Finance sees it in its projection `finance.fiscal_notes` (`operation`, `operation_id`, `title_id`, `status`), fed by `FiscalNoteChanged`. **Neither the projection nor the event carries `issued_on`.** It is `NOT NULL` in `fiscal.invoices`.
  - **finance documents:** a `nota_fiscal` document is linked to **titles, never to purchases**. For a purchase, that is its producer payable (`titles.origin = 'purchase'`, `origin_id = purchase id`). The satellite `finance.document_invoices` has `access_key` (validated, 44 characters) and `issued_on`, which is usually empty for a PDF. `document_versions.original_name` often holds the key.
- **`FiscalNoteChanged` is published.** `fiscal/.../note_writes.rs::note_changed` is called by the invoice writes (`invoice_repository.rs`) and by the startup snapshot job (`note_maintenance.rs::publish_snapshots`, `app/docs/jobs.md`). Two docs are stale: `shared_kernel/docs/events.md` ("Not published yet") and `fiscal/docs/invoices.md` ("nothing writes it yet").
  - **Each snapshot replay bumps `fiscal.invoices.version`.** So finance's "upsert only when `source_version < version`" accepts every replayed row, after every startup. Finance cannot tell a replay from a real change, because the event has no marker.
- Installments: `CHECK (amount > 0)` and `CHECK (settled <= amount)` (`20261015200000_create_finance_tables`). `Title::can_shrink` works on the last installment only.

## D1. Data model and migrations (additive)

All the new state lives in `finance` and is stored, so a read never moves a month.

**`finance.purchases`, new columns:**

| Column | Type | Rule |
|---|---|---|
| `competence` | `DATE NULL` | the first day of the month, `CHECK (EXTRACT(DAY FROM competence) = 1)`. `NOT NULL` only in release N+1 (D11) |
| `competence_source` | `TEXT NULL` | `CHECK IN ('fiscal_invoice', 'document', 'access_key', 'purchased_on')`; `CHECK ((competence IS NULL) = (competence_source IS NULL))`. `document` is reserved for spec Q-3 (a) and written only if the user chooses it. Adding it now spares a later migration |
| `competence_pending` | `DATE NULL` | the resolved month while a move is held (D4). Day-1 CHECK |
| `competence_pending_reason` | `TEXT NULL` | `CHECK IN ('held_leaving_settled', 'held_entering_settled', 'emptying_settled_month')`; `CHECK ((competence_pending IS NULL) = (competence_pending_reason IS NULL))` |
| `competence_warnings` | `TEXT[] NOT NULL DEFAULT '{}'` | the codes of D2 (`notes_in_different_months`). Its texts are built at read time from the stored months |

- The competence is per purchase, not per withholding row. All of a purchase's taxes move together or not at all, so a purchase is never split across months.

**`finance.fiscal_notes`, new column:** `issued_on DATE NULL`. It is filled by the subscriber from the event (D6). Existing rows are filled by the next startup replay, which rewrites every row (see Context).

**Migrations** (finance, in order, each starting with `SET LOCAL lock_timeout = '5s'`):

| | Content |
|---|---|
| M-A | the five purchase columns with their CHECKs. The new columns are null or default on existing rows, so no existing row can break a CHECK |
| M-B | fills every existing purchase with `competence = date_trunc('month', purchased_on)::date` and `competence_source = 'purchased_on'`. A `DO` block then proves two things, or raises: no purchase is left with a null competence; and per `(company_id, tax_id, month)`, the sum of `withheld` + `reverted` amounts grouped by `competence` equals the sum grouped by `purchased_on`'s month. **This copies the month the code uses today and changes no meaning: nothing moves** (spec AC-14) |
| M-C | `ALTER TABLE finance.fiscal_notes ADD COLUMN issued_on DATE` |
| M-D | an index for the pending filter and the recompute scan: `purchases (company_id, competence_pending) WHERE competence_pending IS NOT NULL`. `purchases` is not on the large-table list, so a plain `CREATE INDEX` is fine. The DBA confirms or drops it |

- **No moves on deploy.** No migration resolves an NF month or moves an amount. Only D6 and D7 move amounts, and history moves only through the owner route, after the user's "pode aplicar".
- **Reading in release N:** every read and write uses `COALESCE(competence, date_trunc('month', purchased_on)::date)`. This covers rows written by the old container during the switch-over, after M-B ran. A purchase written with a null competence is filled on its next write.
- **Down files:** for development only. M-A's down refuses while any purchase has a competence different from its `purchased_on` month, because dropping it would lose moved months.

## D2. Resolution (pure, in `enterprise`)

`CompetenceResolver::resolve(purchased_on, fiscal: &[FiscalDate], keys: &[KeyCandidate]) -> Resolution { month, source, warnings, ignored_keys }`. It has no I/O. The application layer loads the inputs.

**Default order** (the user's decision of 2026-11-18 ~15:20). The first source that yields at least one month wins:

1. **`fiscal_invoice`:** the `issued_on` of every `finance.fiscal_notes` row with `direction = 'received'`, `status = 'active'` and either `operation = 'purchase' AND operation_id = P`, or `title_id` = P's producer payable. A row whose `issued_on` is still null (not replayed yet) does not count.
2. **`access_key`:** for every `nota_fiscal` document with a **visible** link (`docs/documents.md`) to P's producer payable, not purged:
   - first, `document_invoices.access_key`;
   - if that is null, a 44-digit sequence in the current version's `original_name`.
   - The month is the key's AAMM (positions 3 to 6), as `20AA-MM-01`.
   - A key counts only when `shared_kernel::nfe::AccessKey::parse_strict` accepts it (check digit) **and** the model is `55` **and** MM is 01 to 12. The kernel gains `AccessKey::year_month()`.
   - Anything else goes to `ignored_keys` with a reason: `check_digit`, `model`, `month`, or `conflicts_with_typed_key` (the file-name key differs from the typed key, and the typed key is used).
   - The same key reached through two documents counts once.
   - The original name is personal free text. It is read only to find the key, and never logged, audited or answered. `ignored_keys` answers the `document_id`, not the name.
3. **`purchased_on`:** its month.

- Spec Q-3 (a document's typed `issued_on`) is not built. If the user chooses (a), it becomes source 2 (`document`), before the keys, with no schema change.
- **Several notes** (user Q-1 a): the earliest month **within the winning source**, with the warning `notes_in_different_months` when the months differ (spec AC-5).
- **Issue date only** (user Q-2): never the import, upload or typing date.
- **An NF from fiscal and the same NF as a document** (same key, or `document_invoices.fiscal_invoice_id`): fiscal wins by the order above, so there is no double count.

## D3. Where it is applied

| Path | What happens |
|---|---|
| purchase `register` | `competence = resolve(...)`. It is in practice `purchased_on`, because nothing can link to a purchase before it exists. The month's amounts go to `competence` |
| purchase `update` (taxes changed, or priced later) | the amounts change in the stored `competence`. When the purchase has **no counted amount yet** (unpriced), the competence is resolved again first and stored, so spec AC-11 holds (an unpriced purchase linked to an October note is priced into October) |
| undo (cancel or reject, `withholding::cancel`) | uses the stored `competence` |
| `withholding_month_settled` | its message names the stored `competence` |
| `GET /purchases/{id}`, list | carry `competence`, `competence_source`, `competence_pending`, `competence_warnings` |
| `GET /purchase-withholdings` | joins `monthly_withholdings` on the stored competence. Each row adds `competence`, `competence_source` and `competence_pending`. See D9 for the period |
| export `retencoes_das_compras.csv` | adds the columns `competencia`, `origem_competencia` and `competencia_pendente` (additive) |
| `MonthlyWithholding::new` | takes the month, not `purchased_on` |

## D4. Moves between months and the guards

A **move** is a purchase whose resolved month `T` differs from its stored `competence` `M`.

- It moves only its **counted** amounts: `Withheld` amounts of a priced purchase, each tax on its own:
  - `−a` on `(tax, M)`;
  - `+a` on `(tax, T)`. `T`'s `MonthlyWithholding` and payable are created when missing, as in "The payable to the government", with the tax's current payee and due day.
- `Reverted` withholdings never move. A purchase with nothing counted (unpriced, or canceled) only updates `competence`; no money moves.
- **A purchase with a `Reverted` withholding never changes its `competence`** (Delta 6 §3, H-1), in any mode: its tax stays in the month that was paid with it.
- After a move, `competence = T`, `competence_source` is updated, and `competence_pending` is cleared.
- **The guards apply only to moves** (user C-3). A new purchase or a pricing still grows a paid month, as today.

**Leaving guard: all or none per month (rewritten by Delta 6 §1; user Q-6.1, 2026-11-27), in every mode (live, recompute, forced):**
- For each `(tax, M)`, take **all** the moves out of `M` of the run (or of the transaction, for a live trigger) together, with the admitted moves into `M`.
- **Paid month:** if the net `W` after all of them would end below what was paid (`S`), **every** move out of `M` is held (`held_leaving_settled`, or `emptying_settled_month` at a net of 0 or below; see below). Otherwise all of them pass. Force never changes this.
- **The last installment** (user, 2026-11-27): checked **after** the net rule, only for a month whose leavers that rule did not hold. The shrink checked is the one from the payable to the month's final net clamped at what was paid, `max(W + net, S)`, where `net` counts every admitted move into and out of `M`; not the month's gross outflow.
  - Without force, if `title.can_adjust` can't take that shrink, every move out of `M` is held: `held_leaving_settled` when `M` is paid (`S > 0`), `held_installments` when it isn't.
  - With force, `force_shrink` takes it (Delta 2 §4), or every forced move out of `M` is `held_installments`.
  - The text for `held_installments` is the approved one (F-10): "As parcelas da conta de {mm/aaaa} não permitem mover sem ajuste. Acerte as parcelas e simule de novo."
- The result never depends on the order in which purchases are checked. Example (user): withheld R$ 100, paid R$ 90, leavers R$ 8 and R$ 5: both are held, although R$ 8 alone would fit. Rejected: moving what fits.
- A held move also gives up its entry into `T`, which may break another month. So the evaluation repeats until nothing changes (a fixed point). It terminates, because holding only removes moves.

**Entering guard:** a move into a month whose payable has **any settlement** is held (`held_entering_settled`). This is spec Q-4, default (a).

**Emptying or below what was paid** (rewritten by Delta 6 §1; the user decided F-2/F-8 on 2026-11-25 and L-2 on 2026-11-26/27):
- A paid month is judged by its **net** withheld total `W` (`Withheld` and `Reverted`), after every admitted move into and out of it.
- If the net would end **at 0 or below**, every purchase leaving that month is `emptying_settled_month`.
- If it would end **above 0 but below what was paid** on its payable (`S`), every purchase leaving it is `held_leaving_settled`.
- Both are held, **forced or not**. A forced apply still applies every other move (F-8).
- So no move, forced or not, ever leaves a paid month's net below `S`.

**Held (live triggers, user C-2):**
- The triggering write (link, unlink, fiscal change) is **never refused**.
- The purchase keeps `M` and stores `competence_pending = T` with its reason, and the audit records it.
- The pending is cleared when a later resolution gives `M` again, or when the owner route moves it.

**Forced (owner route only, D7; rewritten by Delta 6 §2):**
- **Entering:** the move into a paid month is applied, and the payable of `T` is set to `max(W, S)` (Delta 4 §2). The new part is open, and owed.
- **Leaving:** force overrides only the last-installment limit (`can_adjust`). It never overrides the net rule above: a forced move still never leaves a paid month's net below `S`.
  - The payable is set to `max(W, S)`. When the last installment can't take the shrink, `Title::force_shrink` takes it from the open parts of every installment, last to first (Delta 2 §4), or the month's forced leavers are `held_installments`.
  - Because `W ≥ S` after the move, the open parts always cover the shrink, and the overpaid amount ("pago a mais", `max(0, S − W)`) is never created by a move. The schema's `settled <= amount` is unchanged.
- **The reference flow** (spec AC-20, rewritten by the PO for L-2):
  - 09/2026 was paid at R$ 23.418,25, which equals its withheld total. Two purchases resolve to 10/2026 (R$ 101,30 and R$ 83,10).
  - Before L-2, the forced apply moved both, leaving 09/2026 at R$ 23.233,85 with R$ 184,40 overpaid, and 10/2026 at R$ 17.424,50.
  - Since L-2, both are `held_leaving_settled` ("Mantida no mês já pago"), pending for 10/2026. 09/2026 stays at R$ 23.418,25 withheld, paid and payable, with nothing overpaid; 10/2026 stays at R$ 17.240,10.
  - Fixtures rebuild these totals with synthetic names (`competence_tests.rs`, the reference flow test of 2ab71595).

## D5. Locks and concurrency

**One lock order for every path that moves competence:**
1. the purchases, in id order;
2. their `monthly_withholdings` rows, in id order (`apply_months` today);
3. the month payables, `FOR UPDATE`.

**Per path:**
- **Live triggers in a document write:** the documents write locks the **purchases behind its purchase-payable targets** (id order) **before** it locks those titles. Today it locks the titles first. This change matches purchase update, which writes the purchase before its payable, and so avoids a deadlock between a link and a purchase update.
- **Live trigger in the fiscal subscriber:** after the projection upsert (under its existing `finance-nfe` advisory lock), it locks the purchases, then the months.
- **The owner route:**
  - `pg_advisory_xact_lock` on `finance-wh-competence:<company_id>`, then the purchases, then the months.
  - The live triggers take the same advisory lock right after their own locks and before the purchases. Neither path holds a purchase while waiting for it.
  - `register`, `update` and undo do **not** take it. They lock one purchase, then months. A route waiting on that purchase holds no month yet.
- **Guards are evaluated only under these locks** (lost security finding L-1). The dry run reads without locks and is advice only.
- **Apply plans again under the locks** and compares its `plan_digest` with the one the dry run returned. A difference answers 409 `recompute_plan_changed` and writes nothing.
- A lock wait over 5 s (`SET LOCAL lock_timeout`), or a deadlock the database breaks, answers 409 `conflict`.
- **The route's apply is one transaction, all or nothing** (lost security finding I-2, spec AC-16). The scope is capped at 5.000 purchases: more answers 422 `recompute_too_large`.

## D6. Triggers

**Live triggers** run in the same transaction as the triggering write, unforced (spec AC-7). They move only between months that the guards allow; otherwise they store a pending.

| Trigger | Purchases resolved again |
|---|---|
| a document created with a link, linked, unlinked (also the unlink that purges an `outro`), fields edited (`access_key`, `issued_on`), replaced (an XML read again) | those whose producer payable is among the targets, before and after |
| the purge job of a `nota_fiscal` document | those behind its last links |
| the fiscal projection: a `FiscalNoteChanged` that changes `status`, `operation` or `operation_id`, `title_id`, or `issued_on` of a row | the purchases of the old and new link |
| purchase `update` of an unpriced purchase | itself (D3) |

- **The fiscal subscriber's recompute** compares the projection row before and after the upsert. A version bump alone does not trigger it.

**Never a trigger:**
- the startup snapshot replay;
- a migration or a deploy;
- a tax's update;
- a read.

**`FiscalNoteChanged` (shared_kernel, additive; payloads only grow):**
- **`issued_on: Option<NaiveDate>`** with `#[serde(default)]`. It is filled by `note_changed` from `fiscal.invoices.issued_on`.
- **`replay: bool`** with `#[serde(default)]`. It is `true` only from `publish_snapshots`.
- **The finance subscriber** stores `issued_on` in every case (the snapshot fills the existing rows), and resolves competence only when `replay` is false. This implements the team decision of 2026-11-19 ~04:35, spec Q-1: "no automatic moves on deploy".
- **Old events** still in the outbox decode with `issued_on: None` and `replay: false`.
  - They are real changes. A null `issued_on` does not overwrite a stored one: the upsert keeps the stored value when the event's is `None`.
  - **A known limit:** fiscal received-invoice updates that change only `issued_on` must publish the event. The fiscal owner checks this in slice K.
- **The stale docs** are corrected in slice K:
  - `shared_kernel/docs/events.md`: drop "Not published yet", and add the fields and the replay rule.
  - `fiscal/docs/invoices.md`: drop "nothing writes it yet".

## D7. The owner route: dry run, then apply

`POST /purchase-withholdings/recompute-competence`. The contract is in the fragment.

**Body:**

| Field | Rule |
|---|---|
| `mode` | `dry_run` or `apply` |
| `from`, `to` | optional, both or neither: a window on `purchased_on`. Without them, the whole company |
| `purchase_ids` | optional: narrows the scope, at most 500 |
| `force` | boolean, default false |
| `note` | required when `force`. Trimmed, 1 to 200 characters, no control characters; otherwise 422 `invalid` on `note`, "Informe o motivo para mover meses já pagos." |
| `plan_digest` | required for `apply`; 422 `invalid` on `plan_digest`, "Simule antes de aplicar.", otherwise |

- `dry_run` with `force` shows the forced outcome, and returns the digest that `apply` with the same `force` must match.

**Scope:** purchases of the company not `Canceled`, with withholdings, in the window. Every one is resolved. Only those with `resolved ≠ competence`, or with a pending, are answered.

**Answer (both modes):**
- `plan_digest`: SHA-256 hex over the ordered plan. That is each purchase id, `M`, `T`, the amounts and the outcome; then each month's settled total and payable version; then `force`.
- `items[]`, one per purchase:
  - `purchase_id`, `purchased_on`, `producer_id`, `producer_name`;
  - `competence`, `resolved`, `source`, `warnings`;
  - `amounts[{tax_id, tax_name, amount}]`;
  - `outcome`: `move`, `forced_move`, `held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`, or `pending_cleared`.
- `months[]`, one per `(tax, month)` touched:
  - `withheld_before`, `withheld_after`;
  - `payable_id`, `payable_before`, `payable_after`;
  - `settled`, `overpaid_after`. Since Delta 6 a move never creates or raises `overpaid_after`; the field stays in the contract.
- `ignored_keys[{purchase_id, document_id, reason}]`.
- `link_suggestions: []`. The field is reserved; filling it is a follow-up, as in the lost build.
- `summary{moves, forced, held, emptying}`.

**Apply:**
- It plans again under the locks (D5), checks the digest, and then applies every `move`, plus every `forced_move` when `force`.
- Held items store or keep their pending.
- **`emptying_settled_month` and `held_leaving_settled` items are held, with or without `force`** (Delta 5 F-8, Delta 6 §1): they store their pending, and every other move still applies. The route no longer answers 422 `withholding_month_emptied`.
- **In production, apply runs only after the user's "pode aplicar"** on the dry run of the same scope. That is operational, not code.

**Who may call it** (user C-5, spec AC-21):
- `actor.require_owner()`, so a non-owner member or an integration key gets 403.
- A call through an assistant connection (`caller().assistant_connection_id().is_some()`) gets 403 too, even for an owner: "O recálculo da competência das retenções é feito só pelo dono, no sistema."
- `assistant-operations.txt` gets `finance_purchase_withholding_recompute_competence closed - -`.

**Errors (pt-BR texts provisional, to be aligned with the PO):**

| Code | Status | Message |
|---|---|---|
| `forbidden` | 403 | (kernel) not the owner, an integration key, or the assistant |
| `invalid` | 422 | `mode`, `from`/`to` (one without the other, or `from` > `to`), `purchase_ids` (over 500 or repeated), `note`, `plan_digest` |
| `recompute_too_large` | 422 | "Há compras demais para recalcular de uma vez ({n}). Informe um período menor." |
| `withholding_month_emptied` | — | No longer answered (Delta 5 F-8). Its text is the proposed one for the `emptying_settled_month` pending: "O {imposto} de {mm/aaaa} já foi pago e ficaria sem nenhuma retenção. Acerte com o contador antes de mover." |
| `recompute_plan_changed` | 409 | "Os dados mudaram desde a simulação. Simule de novo antes de aplicar." |
| `conflict` | 409 | (kernel) a lock wait or a concurrent change |

## D8. Audit

- **Each move or pending change** writes `ActionPerformed` `finance.purchase.competence_change` (entity `purchase`):
  - `before` and `after`: `competence`, `competence_source`, `competence_pending`, `competence_pending_reason`;
  - `withholding_months`: the existing `months_json`, with each month's deltas;
  - `trigger`: `document`, `fiscal_note`, `purchase_update` or `recompute`;
  - `forced`: a boolean. This closes the lost security review's optional Info "forced-mode audit flag";
  - `run_id` (route only).
  - Personal fields: the withholding names (as today) and `note`.
  - `subject_ids`: the producer and the payees.
- **Each apply** also writes one `finance.purchase_withholding.recompute_competence` (entity `company`). `after` holds the scope, `force`, `note` (personal), `plan_digest` and the summary counts.
- **The dry run writes nothing** (reads build no record).

## D9. The withheld-amounts list (spec Q-5)

- `GET /purchase-withholdings` keeps `from`/`to` on `purchased_on` by default (spec default (b)).
- It gains an optional `period=purchased_on|competence` (additive). With `competence`, the same `from`/`to` filter `COALESCE(competence, ...)`.
- If the user chooses (a), the **default** switches to `competence` in the same slice. That changes no field.
- `meta.totals` follows the rows.

## D10. Slices and file ownership

| Slice | Owner (role) | Owns | Content | Depends on |
|---|---|---|---|---|
| K | backend-dev #1 (fast tier) | `crates/shared_kernel/src/events/fiscal.rs`, `crates/shared_kernel/src/nfe/access_key.rs` (`year_month`), `crates/shared_kernel/docs/events.md`, `crates/fiscal/src/infra/database/note_writes.rs`, `note_maintenance.rs`, `invoice_repository.rs` (call sites only), `crates/fiscal/docs/invoices.md`, `import.md` | D6: `issued_on` and `replay` on the event; fiscal fills them; the stale docs fixed; round-trip tests (an old payload decodes) | this ADR |
| F1 | backend-dev #2 (top tier: money between months, locks) | `crates/finance/**` (migrations M-A to M-D, `enterprise` resolver and key reader, `title.rs` `force_shrink`, `withholding.rs`, purchase register, update and undo, documents write lock order and triggers, fiscal projection and subscriber, list and export, finance docs except the PO's rules) | D1 to D6, D8, D9: the live path, tests first (resolver unit tests; guards; cumulative leaving; lock order; old-event decode) | K merged (or K's struct as a stub) |
| F2 | backend-dev #2, after F1 | `crates/finance/src/infra/http/withholding.rs`, the recompute usecase, `backend/openapi.json` (regenerated), `backend/assistant-operations.txt`, `app/src` wiring if any | D7 and the route's audit; the reference flow (AC-20) as a database test | F1 |
| DBA | Database Architect (read-only) | none | reviews M-A to M-D (the M-B proof, the index, lock time on `purchases`) and the N+1 `NOT NULL` | F1 migrations written |
| QA | QA [Backend], Code Reviewer, QA [Security] (owner-only, the assistant closed, the note as personal data, the original name never leaking, lock order), Software Architect (deviations) | tests only | spec AC-1 to AC-22 | F1, F2 |
| 4c | ux-ui-designer, then frontend-dev | `frontend/**` | the dry-run and apply screen, the pending badge and source on the purchase | contract (this fragment); not started |

- K and F1 can start at once. They have disjoint files, and F1 compiles against K's struct.
- The PO's edits to `backend/crates/finance/docs/withholdings.md` (`agent/wh-po`) are merged into F1's branch first. F1 then edits only the technical parts (tables, routes, errors).

## D11. Rollout

- **Release N:** M-A to M-D, K, F1, F2. Nothing moves on deploy (D1, D6).
  - After the deploy, live triggers move new links between unpaid months.
  - History waits for the owner's dry run, then the user's "pode aplicar", then apply.
  - The user may link the two NFs of one producer before the dry run.
- **Release N+1:** M-E is a `DO` block that refills any null left, proves none remain, then `ALTER COLUMN competence SET NOT NULL, competence_source SET NOT NULL`. This is a narrowing over existing rows, so it needs the user's approval (`backend/docs/production-data.md`): Q-A1. The `COALESCE` reads are dropped then.
- **Rollback:** release N is **forward-fix only** (Delta 1 §9). The first NF linked to a purchase payable after the deploy may move a month, and the old code would then grow and shrink the wrong months. The release notes say so.

## Consequences

- (+) The month of each purchase's withholding is stored with its source. Reads are stable, and history changes only by the owner's audited, previewed action.
- (+) No schema relaxation of installments. A forced move never makes a payable smaller than what was paid; the overpaid amount is derived.
- (+) One lock order and one planner serve the live path and the route.
- (−) The documents write gains a lock on purchases and a resolution step: a small cost on every NF link to a purchase payable.
- (−) The fiscal projection depends on the next startup replay to learn the `issued_on` of existing notes. Until then, those purchases resolve from the key or from `purchased_on`. The dry run is run after a restart.
- (−) A rollback after the first move is unsafe (D11).

## Q. Questions for the user

All of them were answered on 2026-11-25 (Delta 5): Q-A1 = F-6, Q-A2 = F-7, Q-A3 = F-8, Q-A4 = F-9. None is open.

## Delta 1 (2026-11-25): answers to the reviews of dad5944d

The reviews: Code Review (CR-1..CR-15, changes requested), DBA (DB-1..DB-8, approved with conditions), QA [Security] (M-1, L-1..L-5, I-1..I-5, approve with changes). Every item is resolved below or answered. Item ids are given in brackets.

### 1. Lock order, timeouts and the busy case [CR-1, CR-10 = DB-1, CR-7, CR-11, DB-6]

**What locks today.**
- A purchase `register`/`update`/undo goes through the finance `UnitOfWork`. The contracts, categories and withholding taxes are locked `FOR SHARE`. The purchase is updated optimistically (`UPDATE … WHERE version`), which takes its row lock. Then the producer payable title is written. Then `apply_months` locks the month rows (id order) and each month's payable `FOR UPDATE`.
- The documents write takes its `finance-nfe:<company>:<key>` advisory lock after the titles. Its `lock_timeout` is 10 s.

**One global order** for every transaction that may move competence:

| # | Lock | When |
|---|---|---|
| 1 | `pg_advisory_xact_lock(hashtextextended('finance-wh-competence:<company_id>', 0))` | only when a target title is a purchase payable (document write), always in the fiscal subscriber (it has `company_id`), always in the route |
| 2 | `finance-nfe:<company>:<key>` advisory locks, keys sorted | as today, **moved before** the document row and the titles in the documents write |
| 3 | the document rows (`version`) | documents write |
| 4 | purchases, `ORDER BY id FOR UPDATE` | all |
| 5 | `monthly_withholdings` rows, id order (inserted first when missing, as `apply_months`) | all |
| 6 | **all titles in one `SELECT … WHERE id = ANY($1) ORDER BY id FOR UPDATE`**: the document targets plus the month payables the plan touches | documents write, subscriber, route |

- `register`/`update`/undo keep their order: purchase, then producer payable, then month rows, then month payables. They are compatible with the order above because the **purchase row is the gate**:
  - Another transaction can lock P's payable only after it holds P.
  - A transaction that locks a month payable as a document target holds no producer payable that `update` needs.
  - The CR rechecks this argument in F1.
- **`lock_timeout` is 10 s everywhere** on this path, the same as documents and salary months. D5's 5 s is replaced.

**The route vs live links (CR-7).** Live triggers in the **documents write** take lock 1 with `pg_try_advisory_xact_lock`.
- When it is busy (an apply is running), the document write completes **without** the competence step. In the same transaction it enqueues `WithholdingCompetenceStale { company_id, purchase_ids }`, a new kernel event that finance publishes and finance consumes.
- Finance's subscriber `finance.WithholdingCompetenceStale` resolves those purchases later. It takes lock 1 blocking, under the 10 s timeout, and the dispatcher retries it on failure.
- So a link is never refused, nor answered 409, because of an apply (user C-2).
- The fiscal subscriber takes lock 1 blocking. A timeout makes it fail, and the dispatcher retries it.

**The window that stays (DB-6):** during an apply, a purchase `update`/undo/pricing of a purchase **inside the apply's scope** waits on that purchase's row, up to 10 s, then answers 409 `conflict`. This is accepted and documented in `withholdings.md`. The route runs once, after "pode aplicar".

### 2. The seam: planner, port, transaction [CR-2]

**`enterprise`, pure, no I/O:**
- `competence::resolve` (D2, with §5 below);
- `competence::plan(inputs, force) -> Plan`: the guards of §4, the outcomes, and the month figures before and after;
- `Title::force_shrink` (§3 option a).

The inputs are plain structs:
- per purchase: id, `purchased_on`, status, the stored competence and pending, the counted amounts per tax;
- per `(tax, month)`: the withheld total, the payable's installments with amount and settled, its version.

**`application`:**
- `trait CompetenceMover` (`application/repositories/traits/competence_mover.rs`):
  - `dry_run(&self, PlanRequest) -> Result<Plan, RepositoryError>`;
  - `apply(&self, ApplyRequest) -> Result<Plan, RepositoryError>`.
  - `PlanRequest` holds the company, the scope and `force`.
  - `ApplyRequest` adds `plan_digest`, `note`, `run_id`, the actor's audit data and the `WithheldTax` category id.
- `Changes` gains `competence: Vec<CompetenceTrigger { company_id, purchase_ids, trigger, category_id }>`. The finance `UnitOfWork` runs them **inside its transaction**, after the writes that caused them and before `enqueue`.
- `competence_actions(actor, &Plan, trigger, run_id, forced) -> Vec<ActionPerformed>` is a pure application function. The infra calls it, so the audit shape is built in one place.
- The `WithheldTax` system category is resolved **before** the transaction, as `system_category` does today: it is idempotent. Its id is carried in the request. No category is created inside the competence step.
- A fake `CompetenceMover` in `application/repositories/fakes/` runs the same pure planner over in-memory state.

**`infra` (`infra/database/competence.rs`), one function `run_competence(tx, request)` for the triggers and the apply:**
1. Take locks 1 to 6.
2. Load the inputs set-based (`= ANY($1)`, batches of 500), always filtered by `company_id`.
3. Call `plan`.
4. Write:
   - The purchases with `UPDATE … SET competence…, version = version + 1 WHERE id = $1 AND company_id = $2 AND version = $3`. **Every competence write bumps `purchases.version`** (DB-2).
   - The month rows.
   - The titles (`adjust` / `force_shrink` / new).
   - The audit and the events.

**`write_purchase`** (the `Changed` path) also writes the competence columns from the entity. A `purchase update` read before a move commits then fails its version check with 409 `conflict`; it never writes back the old month. There is a database test for exactly this.

### 3. "Pago a mais": two options, not decided [CR-3, DB-4]

*Later: option (a) chosen (Delta 5 F-7); a forced leaving no longer creates `O` (Delta 6 §2).*

The spec marks D-9 as the user's ("pode deixar a conta abaixo do que foi pago"), and the schema forbids it today (`settled <= amount`). **The model is decided by the user's answer to Q-A2 (F-7 on the user page).** The recommendation stays (a). F1 builds the parts both options share first. The option-specific code (`force_shrink`, or the CHECK change) waits for the answer.

Notation, per `(tax, month)`:
- `W` is the withheld total (counted plus `Reverted` amounts);
- `S` is the settled total of its payable;
- `P` is the payable amount;
- `O` is the overpaid amount, `max(0, S − W)`.

Rules both options share:
- **No unforced change ever creates `O > 0`** (user D-10: overpaid only through the owner's forced move).
- An unforced shrink by `a` needs `W − a ≥ S` and the last-installment rule (`can_adjust`). Otherwise:
  - a tax change on a purchase is refused (`withholding_month_settled`);
  - a cancel makes the withholding `Reverted`, which stays in `W` (today's rule);
  - a move is held.
- In a month with `O > 0`, every shrink fails that test, so a cancel there is `Reverted`. This is correct, not wrong: the DARF was paid with it, as in any paid month.

**Option (a), recommended: the payable never drops below what was paid.**
- **Invariant:** `P = max(W, S)`. For a month never forced, `S ≤ W`, so `P = W`, as today.
- **Forced leaving:** `force_shrink(value) -> not_taken`.
  - Every remaining installment keeps `amount ≥ max(settled, 1)`.
  - It walks from the last installment backward. An installment with `settled = 0` and **no settlement row referencing it, soft-deleted ones included**, is removed whole.
  - The removed installments are always a **contiguous tail**, and the first installment is never removed.
  - An installment with a settlement shrinks down to its settled amount, and the walk **stops** there. It stops (never skips) at a fully settled installment.
  - What is left is the new `O`.
  - A title with no settlement never uses `force_shrink`; it uses `adjust`.
  - Unit tests cover each of these cases (DB-4).
- **Growth by `a`** (a later pricing, a tax change, an entering move): `W += a`; **the payable grows by `max(0, a − O)`**. So the overpaid amount absorbs the first part, with no double charge.
- **The reference figures:** 09/2026's payable stays at what was paid, and shows `W` = R$ 23.233,85 and `O` = R$ 184,40. Spec AC-20 must name "o total retido do mês" (PO change). *Superseded by Delta 6 §2: both purchases are held and 09/2026 keeps `W` = R$ 23.418,25, `O` = 0.*

**Option (b): the payable follows the withheld total.**
- **Invariant:** `P = W` always.
- **Schema:**
  - add `installments.overpaid_allowed BOOLEAN NOT NULL DEFAULT false`;
  - replace `installments_settled_amount_check` with `CHECK (settled <= amount OR overpaid_allowed)`. This widens the CHECK, so no existing row can break it.
  - Only a forced leaving sets the flag, and only on a monthly-withholding payable.
- **Code:** every reader of an installment's open amount takes `max(0, amount − settled)`. That covers the title status, the lists, the indicators, the expense report, the receiving capacity and the payment forms; the Code Reviewer lists them in F1. Settling more on an installment with `amount < settled` stays refused.
- **Forced leaving:** the payable shrinks to `W`: the last installments go down, and settled installments may go below their settled amount.
- **Growth by `a`:** `P += a`. The open amount `max(0, W + a − S)` is again `max(0, a − O)`, so no double charge.
- **Emptying** still needs `amount > 0`, so it stays refused, as spec Q-2 (a).

### 4. Guards and outcomes, made precise [CR-4, CR-5, CR-6, I-5]

- **Canceled purchases (CR-4):**
  - Live triggers and the route also resolve a `Canceled` purchase and store its competence and source. No money moves, and it never gets a pending. *Except one with a `Reverted` withholding, whose month never changes (Delta 6 §3).*
  - The outcome is `competence_only`. The route's scope includes canceled purchases.
  - **Cancelling a purchase clears its `competence_pending`** (I-5).
- **Unknown issue date (CR-5):**
  - If the winning source would be `fiscal_invoice` and any active linked fiscal row still has a null `issued_on`, the resolution is **unknown**: the purchase keeps `M`, nothing moves, and no pending is stored.
  - The dry-run outcome is `issue_date_unknown`. A restart's replay fills the date.
- **One deterministic pass (CR-6, replaces D4's fixed point and its monotonicity claim):**
  1. **Entering:** a move whose target month has a payable with any settlement is `held_entering_settled`, unless forced. This does not depend on amounts.
  2. **Leaving, per source month `M`:** take the remaining moves out of `M` in `(purchased_on, purchase id)` order. Keep a running net per tax. A purchase is admitted when, **for every tax**, the running net plus its amount passes:
     - `W_M + net ≥ S_M`;
     - and `can_adjust(net)` on the payable. `can_adjust` checks the **last installment only**, which is today's rule.
  3. A purchase that fails is `held_leaving_settled` and is **skipped, not a stop**: later, smaller ones may still pass. *Superseded by Delta 6 §1 (user Q-6.1): all or none per month, in every mode; steps 2 to 4 no longer apply.*
  4. **Inflows into `M` from other moves are not counted for `M`'s leaving guard.** This is conservative, and it makes one pass enough.
  5. A held purchase gives up its entry too. That only lowers a target's total, which the guards never use.
  6. **With `force`:** every leaving and entering move is admitted.
  7. **Emptying:** after the pass, a month with `S > 0` and final `W` = 0 (inflows included) marks its leaving items `emptying_settled_month`. With `force`, the apply answers 422 `withholding_month_emptied` (spec AC-18).
- **The outcome enum** in the fragment: `move`, `forced_move`, `held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`, `pending_cleared`, `competence_only`, `issue_date_unknown`.

### 5. Sources, plausibility, the replay [M-1, L-1, L-2, CR-13, CR-15, DB-5, I-2]

**Plausibility, product default (a), pending the user (Q-A4):**
- A month counts only when it is **not after the current month** (Brasília, the injected clock) and **not before `purchased_on`'s month − 12**.
- The same bounds apply to fiscal `issued_on`, the document keys, and the file-name keys.
- Outside them, the note is ignored with reason `out_of_range` (fiscal ones too: `ignored_keys` becomes `ignored_notes[{purchase_id, document_id | invoice_id, reason}]`), and the next source is used.
- **The issuer check is option (b) of the question, not built:**
  - A key would count only when `KeyParts::issuer_document().names(...)` matches the producer's or the company's document. Otherwise the reason is `issuer`.
  - Finance would read the producer's document through `PartnerDirectory`.
- The kernel already has `AccessKey::parts()` with `year` and `month`. D2's `year_month()` is dropped (CR-11).

**File-name keys (L-1, CR-15):**
- A key is a **maximal run of exactly 44 ASCII digits** (`b'0'..=b'9'`), bounded by non-digits or the ends of the name, found by a byte scan. There is no sliding window: 43, 45 and 48 digits give nothing, and fullwidth digits are not digits.
- Each distinct valid run is one note, so a name with two keys gives two notes.
- **Limitation:** a key with an alphanumeric CNPJ (NT 2025.001) is never found in a file name. A typed `access_key` supports it.
- Tests: 43, 44, 45 and 48 digits; two keys; fullwidth digits; a key at the start or the end of the name.
- F1 records the purpose in `finance/docs/documents.md` (I-5): the original name is read only to find the key, never logged.

**Notes on the producer payable (CR-13):** the fiscal source also counts fiscal notes with `title_id` = the producer payable (`operation = 'title'`). This is kept: it is the same NF reached through the account. The PO adds it to spec D-2 and to `withholdings.md` Resolving it.

**The projection (DB-5):**
- The subscriber reads the projection row `FOR UPDATE` before the upsert, to get the before and after.
- The upsert writes `issued_on = COALESCE(EXCLUDED.issued_on, fiscal_notes.issued_on)`.

**The replay (L-2, changes D6):** a replayed event (`replay = true`) still compares before and after.
- If the link fields or `issued_on` changed, and the resolved month now differs from the stored competence, the purchase stores `competence_pending` with the new reason **`awaiting_recompute`**. No money moves.
- The same applies to an event whose resolution is not unknown.
- So the first startup after the release marks, without moving anything, the fiscal-linked purchases whose month will change. The owner sees them, and the dry run lists them.
- M-A's CHECK on `competence_pending_reason` includes `awaiting_recompute`.

**Company isolation (I-2):** every resolver query filters on `company_id`. `purchase_ids` of another company, or that don't exist, answer 404 `not_found`, with no difference between the two cases.

### 6. Migrations [CR-8, CR-9 = DB-3, DB-2]

- **`competence_warnings` is `JSONB NOT NULL DEFAULT '[]'`** with `CHECK (jsonb_typeof(competence_warnings) = 'array')`. Each element is `{code, months: [date]}`, so the messages are rebuilt with their months (CR-8). This replaces `TEXT[]`.
- `competence_pending_reason` accepts `held_leaving_settled`, `held_entering_settled`, `emptying_settled_month` and `awaiting_recompute`.
- **M-B** fills every purchase with one `UPDATE`. It does **not** bump `version`, because it changes no meaning. In the same migration, a `DO` block raises when:
  - the `UPDATE`'s row count ≠ `count(*)` of the purchases with a null competence before it;
  - or `count(*) WHERE competence IS DISTINCT FROM date_trunc('month', purchased_on::timestamp)::date OR competence_source IS DISTINCT FROM 'purchased_on'` > 0.

  A `RAISE NOTICE` reports the number of purchases filled. If M-B hits `lock_timeout` (5 s, the migration rule), the startup fails and changes nothing; the deploy is retried at a quieter time.
- M-A's down still refuses while any competence differs from `purchased_on`'s month.

### 7. Route hardening [L-3, L-4, I-1, I-4, CR-12]

- **Audit (L-3, replaces D8's note placement):**
  - The **note** lives only in the run record, `finance.purchase_withholding.recompute_competence` `/after/note`, as a personal field.
  - The per-purchase `finance.purchase.competence_change` records carry `run_id` and `forced`, never the note.
  - `read_permission` is `purchase:read` on both actions. Purchase data and the run summary are no more sensitive than the purchase itself; the note is personal but not restricted.
- **Load (L-4):**
  - The route first counts the scope with one `count(*)`. Over 5.000, it answers 422 `recompute_too_large` before loading anything.
  - Loads are batched (500, `ANY`). `SET LOCAL statement_timeout = '60s'` on both modes.
  - The dry run runs in one `REPEATABLE READ READ ONLY` transaction, so its digest describes one snapshot.
  - F2 adds a database test that times an apply of 5.000 purchases (DB-6). If it is slow, the cap goes down before release, and the new number goes into `withholdings.md`.
- **`plan_digest` (I-1):** lowercase hex SHA-256 over canonical JSON (keys sorted, no whitespace, dates `YYYY-MM-DD`, amounts as integers) of:

  ```
  {v: 1, company_id, scope: {from, to, purchase_ids: sorted, deduplicated},
   force, items: sorted by purchase_id {purchase_id, competence, resolved, outcome, amounts sorted by tax_id},
   months: sorted by (tax_id, month) {tax_id, month, withheld_before, settled, payable_version}}
  ```

  The note is not in it.
- **Note (I-4):** the shared kernel has no free-text helper today. The note follows finance's text rule (`crates/finance/CLAUDE.md`: trimmed, at most 200 characters, no control characters), 1 to 200 characters after trimming.
- **403 (CR-12, security I-3):**
  - The assistant is stopped by the gate before the handler, with the kernel's `Forbidden("assistant")`.
  - The usecase repeats the check as defence in depth: `assistant_connection_id().is_some()` gives `Forbidden("assistant")`.
  - The owner check gives `Forbidden("owner")`.
  - The kernel's messages are used; the custom 403 text of D7 is dropped.

### 8. Contract and assistant [CR-11, CR-12, CR-14, L-5]

- **Export (CR-11, DB-7):** the competence columns go to `financeiro/compras.csv`, one row per purchase, with the headers **"Competência"**, **"Origem da competência"** and **"Competência pendente"**. `retencoes_das_compras.csv` gets nothing. This replaces D3's export row.
- **Reads in release N:** `competence` and `competence_source` are answered from `COALESCE(...)`, so they are never null. `competence_pending_reason` is in the purchase schema, nullable and required.
- **List rows** add `competence_pending`, beyond spec AC-13 (PO change).
- **The fragment is corrected:** a consistent dry-run example, the reason enum, the outcome enum, `ignored_notes`, the list's 200 schema, the kernel 403s.
- **CR-14:** F1, not F2, regenerates `openapi.json` and does the `app` wiring for the fiscal subscriber's new dependencies and the new `WithholdingCompetenceStale` subscriber. F2 regenerates `openapi.json` again for the route.
- **Assistant (L-5):** through `finance_document_link` (and a document create) or `finance_purchase_update`, the assistant can trigger live moves.
  - F2 extends those operations' preview enrichers: per purchase-payable target, they show the resolved competence and whether the link moves the withholding ("Move o Funrural de 09/2026 para 10/2026") or leaves it pending.
  - The preview resolves without locks, as advice. The apply decides under the locks.
  - The assistant still cannot force, and cannot call the route.

### 9. Rollback [CR-15]

- The window in which reverting the code is safe is **effectively zero**. The first NF linked to a purchase payable after the deploy can move a month (§1, D6). The first startup also stores `awaiting_recompute` pendings, which an old version would ignore without harm.
- **Release N is forward-fix only.** D11 is amended to say so.

### 10. Ownership updates

| Slice | Changes |
|---|---|
| K | adds the `WithholdingCompetenceStale` struct and its entry in `shared_kernel/docs/events.md` |
| F1 | adds `infra/database/competence.rs`, the `CompetenceMover` port and its fake, the documents-write lock reorder, the subscriber for `WithholdingCompetenceStale`, `openapi.json` and the app wiring |
| F2 | adds the MCP preview enrichers (L-5) and the 5.000-purchase timing test |
| Option-specific part of §3 | after the user answers Q-A2 |

### 11. Changes for the PO (spec and `withholdings.md`)

1. **AC-17, AC-20, and the Forced apply text** describe option (b). Write them neutral until Q-A2 is answered. Under (a), the reference is "total retido de 09/2026 = R$ 23.233,85, pago a mais R$ 184,40", and the payable keeps what was paid.
2. Spec D-2 and Resolving it: the fiscal source also counts notes linked to the producer payable (`title_id`).
3. Resolving it: the plausibility bounds and `out_of_range` (default (a), Q-A4); `ignored_notes` replaces `ignored_keys`; the file-name key definition (§5).
4. AC-13: list rows also carry `competence_pending`. The purchase also carries `competence_pending_reason` with `awaiting_recompute`. The export goes to `compras.csv` with the three headers.
5. Moves and Recompute:
   - the new outcomes `competence_only`, `issue_date_unknown`, `pending_cleared`, `forced_move`;
   - a canceled purchase's competence is updated, and a cancel clears the pending;
   - the unknown-date rule;
   - the replay stores `awaiting_recompute` without moving;
   - the single-pass guard, with inflows not counted;
   - the 409 window during an apply;
   - the `force: true` + `note` body.
6. The outcome names `held_leaving_settled` and `held_entering_settled` are unchanged (they match the spec).

### Q-A4. Question for the user (pt-BR; Security M-1)

**Q-A4. Datas de nota fora do esperado.**

Uma nota (no fiscal, digitada ou no nome do arquivo) pode trazer um mês estranho, por erro de digitação ou por um arquivo de outra compra. Proposta: o sistema só usa o mês da nota se ele estiver entre 12 meses antes do mês da compra e o mês atual. Fora disso, ignora a nota, mostra na simulação como "fora do período" e usa a próxima fonte (ou a data da compra).

- (a) Usar esses limites.
- (b) Usar os limites e, além disso, só aceitar a chave de acesso se o emitente da nota for o produtor da compra ou a própria empresa.
- (c) Sem limites.

**Recomendação: (a).** (b) protege mais, mas recusa notas emitidas por terceiros em nome do produtor (por exemplo, nota de entrada emitida pela empresa com outro CNPJ). Fica (a) até a sua resposta.

## Delta 2 (2026-11-25): answers to the Code Review re-check of 36f78afb

These are small edits, with no redesign. Item ids are given in brackets.

### 1. The `UnitOfWork` never moves competence [H-1, M-4, I-1]

- **`Changes.competence` is dropped** (this replaces Delta 1 §2's trigger list).
  - **The `UnitOfWork` never takes lock 1** and never plans a move.
  - Moves happen only in the documents write, in the two finance subscribers (`FiscalNoteChanged`, `WithholdingCompetenceStale`), and in the route.
- **Pricing an unpriced purchase** (spec AC-11):
  1. The use case resolves the competence **before** building `Changes`, through a read port `CompetenceReader::resolve(company_id, purchase_id) -> Resolution`. It reads without locks, with the same resolver and bounds.
  2. It sets `competence`, `competence_source` and the warnings on the entity, and clears any pending.
  3. It writes the amounts **directly into the resolved month** through `month_changes`.
  - **This is growth, not a move.** No guard applies (spec AC-10), and nothing is written into `M` first.
  - If a move commits in between, it bumps `purchases.version`. The optimistic write then fails, and the request answers 409 `conflict`.
- **Register** resolves the same way: in practice `purchased_on`.
- **Cancel** clears the pending through the entity (`Purchase::cancel_withholdings` sets `competence_pending = None`), inside the existing transaction. It takes no lock 1 and moves nothing.
- **M-4:**
  - F1 adds `SET LOCAL lock_timeout = '10s'` at the start of `PgUnitOfWork::apply` whenever `changes.purchases` or `changes.monthly_withholdings` is not empty.
  - SQLSTATE 55P03 maps to 409 `conflict` through `contention_is_conflict`.
  - There is a database test, and it is in F1's ownership.
- **I-1:** F1 checks that `UnitOfWork` writes `changes.titles` in id order, sorting them if it doesn't. The Code Reviewer verifies this.

### 2. Lock 1: shared and exclusive; subscribers never wait [M-5, L-4]

**Lock 1 has two modes:**
- **Shared** (`pg_try_advisory_xact_lock_shared`): the live paths, that is the documents write and both subscribers.
- **Exclusive** (`pg_advisory_xact_lock`, under the 10 s `lock_timeout`): the route's apply only.

Two document writes don't serialize on lock 1. They meet at the purchases, in id order.

**When the lock is busy:**
- **Documents write:** it saves without the competence step, and in the same transaction enqueues `WithholdingCompetenceStale` for the purchases it would have resolved.
- **`FiscalNoteChanged` subscriber:**
  - It writes the projection (DB-5) and commits.
  - If the change is relevant, it enqueues `WithholdingCompetenceStale` in that same transaction.
  - It never waits on lock 1.
- **`WithholdingCompetenceStale` subscriber:** it tries lock 1 shared. If that fails, it returns an error at once, and the outbox retries with its backoff.

**`WithholdingCompetenceStale` (L-4)** is a kernel event that finance publishes and finance consumes:

```rust
pub struct WithholdingCompetenceStale {
    pub company_id: Uuid,
    pub purchase_ids: Vec<Uuid>,
    pub cause: String,
    pub requested_by: Option<Uuid>,
    pub request_id: Option<Uuid>,
}
```

- `cause` is `document`, `fiscal_note` or `apply_busy`.
- `purchase_ids` holds at most 500, so a larger set is split.
- `requested_by` is the user behind the trigger, `None` for the system or an integration key. The subscriber's audit uses `Actor::system`, with `requested_by` in `after`.
- After 10 failed attempts, the dispatcher dead-letters it.
  - The affected purchases keep their stored month. **The dry run shows them**, because the route resolves everything in scope.
  - The recovery is to requeue the event, or simply to run the route.
- **The subscriber is idempotent:** resolving again gives the same result.

### 3. The documents write: re-reading targets, and where its checks go [M-1, M-2]

- **Lock 1's "When"** (replaces Delta 1 §1's row) covers every documents write whose visible targets, read before the transaction, include a purchase payable:
  - create with links;
  - link;
  - unlink, **the purging unlink of an `outro` included**;
  - field update;
  - replace;
  - the **daily purge job**, per document.
- **Re-read under the lock (M-1):** after locking the document row, the write re-reads the document's visible targets. If a purchase payable appears that the pre-read did not cover, that purchase is not resolved in this transaction. Lock 1 may not have been taken, and purchase locks after the document row would break the order. Instead, `WithholdingCompetenceStale` is enqueued for it in the same transaction. Nothing goes silently stale.
- **The split (M-2):** `run_competence` becomes two infra functions.
  - **`lock_and_plan(tx, request, extra_title_ids, pending_links) -> LockedPlan`:**
    - It takes locks 4 to 6: purchases; month rows; and **all** titles in one id-ordered `FOR UPDATE`, which includes `extra_title_ids` (the document's own target titles).
    - It resolves with `pending_links`: the links this transaction adds or removes, so the resolution sees the in-flight state.
    - It plans.
    - Locks 1 to 3 are the caller's.
  - **`write(tx, &LockedPlan)`:** purchases (with the version bump), month rows, titles, audit, events.
- **Order inside the documents write:**
  1. locks 1 and 2;
  2. the document row;
  3. `lock_and_plan`, which replaces the documents write's own title lock: its titles are in `extra_title_ids`;
  4. the documents' existing checks and inserts: idempotency row, targets alive, the 10-link limit, the document, version, satellite, links and their audit;
  5. `write(plan)`;
  6. `enqueue`.
- The route and the subscribers call `lock_and_plan`, then `write`, with nothing in between.
- **Tests:**
  - A database test runs a concurrent link and `purchase update` on the same purchase. Either both commit in some order, with the month consistent, or one gets 409. There is never a deadlock, and never a lost move.
  - A second test races the purge job against a link.

### 4. `force_shrink` over every installment [M-3]

**Option (a)** (replaces Delta 1 §3's `force_shrink`).

- **Invariant:** `P = max(W, S)`, the open amount is `max(0, W − S)`, and every installment keeps `amount ≥ max(settled, 1)`.
- **Shrinking by `v`:**
  1. Take `v` from the **open parts** (`amount − settled`) of **every** installment, last to first.
  2. An installment whose open part goes to 0:
     - with `settled > 0`: it stays at its settled amount;
     - with `settled = 0`: it is **removed**. That is allowed only when no settlement row references it (soft-deleted and reversed ones included) and it is not the title's only installment. Removal may leave a gap in the numbers: the remaining installments keep theirs, so settlement references stay valid.
  3. F1 tests that the title's read, settle, list and export work with a gap. If some consumer needs contiguous numbers, the CR names it, and step 4 applies to gapped titles too.
  4. **When the open parts can't be taken off cleanly** (an installment that would reach 0 cannot be removed), the forced leave of that month is **refused for that month only**. Its items are held with the new outcome and pending reason **`held_installments`**. The owner fixes the installments by hand and runs again. The rest of the apply goes on.
  5. Whatever is left after the open parts is the new overpaid amount `O`. *Since Delta 6 §2 nothing is ever left: a move keeps `W ≥ S`.*
- **DB-4 tests add:**
  - `[#1 = 100 open, #2 = 100 settled]` shrunk by 100: #1 is removed, and `P = 100 = S`;
  - the same, but #1 has a reversed settlement: `held_installments`;
  - an open part spread over three installments;
  - a single unsettled installment, emptied: `emptying_settled_month` does not apply, because nothing is paid, so the title is removed by `adjust` as today;
  - a fully settled title: `O` grows and no installment changes.

**Option (b), the mirror:**
1. Take `v` from the open parts first, with the same removal and refusal rules.
2. Only then lower settled installments below their settled amount, last to first, setting `overpaid_allowed`, never below 1 centavo.
- So no open amount ever remains on a month whose total is below what was paid.
- Invariant: `P = W` and the open amount is `max(0, W − S)`.

### 5. Migration and deploy [L-1, L-2]

- **M-B** starts with `LOCK TABLE finance.purchases IN SHARE ROW EXCLUSIVE MODE` under the migration's 5 s `lock_timeout`. No other writer can add or change a purchase between the `UPDATE` and the `DO` checks; the old container's writes wait a moment or fail with a conflict. The checks stay as in Delta 1 §6.
- **Deploy mode for release N (L-2): stop, then start.**
  - The old container must be stopped before the new one serves, so no old process writes purchases while live triggers can move months.
  - On EasyPanel, this means turning off the zero-downtime overlap for this deploy. The user does the deploy; the Maestro gives him this condition with the release.
  - If an overlap still happens:
    - Purchases the old process writes get a null competence. They are read through `COALESCE`, and M-E fills them.
    - What the old process writes always goes to the `purchased_on` month. That is wrong only for a purchase the new process already moved in the same seconds; the dry run shows such a purchase.

### 6. Replay, outcomes, the clock [L-3, L-5, I-2, I-3]

**Replay (L-3; rewords Delta 1 §5):** when a replayed `FiscalNoteChanged` changes a projection row, finance resolves the linked purchases again, without moving money:
- a priced purchase with counted amounts whose resolved month differs from its stored one gets `competence_pending = resolved` with reason `awaiting_recompute`;
- a `Canceled` purchase, or one with nothing counted, gets its competence and source updated directly (`competence_only`), with no pending;
- an unknown issue date changes nothing.

**The marks are visible (L-5):** each `awaiting_recompute` mark bumps the purchase's version, writes an audit record (`trigger: fiscal_note`, `replay: true`), and shows as the pending badge. The first restart after the release therefore produces a batch of these marks. The PO lists this so the user expects it.

**Summary counts (I-2):** `summary` gains `competence_only`, `issue_date_unknown`, `pending_cleared` and `held_installments`, next to `moves`, `forced`, `held` and `emptying`.

**The clock (I-3):**
- The upper bound ("not after the current month") moves with time. A note dated next month is `out_of_range` today and valid next month.
- Nothing triggers on the turn of a month, so such a purchase keeps its month until a later trigger or the route. The dry run always uses today's bounds.
- This is accepted and documented in `withholdings.md`.

### 7. Ownership updates

| Slice | Changes |
|---|---|
| K | the kernel struct of §2 (`WithholdingCompetenceStale`, with its fields) |
| F1 | `CompetenceReader` and its fake; the removal of `Changes.competence`; `lock_and_plan` and `write`; the documents-write reorder and re-read; the M-4 timeout; the I-1 check; the gap test |
| F2 | the outcome `held_installments` in the fragment; the extra summary counts |

### 8. Changes for the PO (in addition to Delta 1 §11)

1. Pricing an unpriced purchase writes straight into the resolved month (growth, not a move): AC-11 wording.
2. Cancelling a purchase clears its pending.
3. The new outcome and pending reason `held_installments`, and the text proposed for it: "As parcelas da conta de {mm/aaaa} não permitem mover sem ajuste. Acerte as parcelas e simule de novo."
4. Lock 1 and the `WithholdingCompetenceStale` retries: a link made during an apply is resolved a little later, never refused.
5. The first restart after the release marks `awaiting_recompute` on purchases whose fiscal note gives another month. They show as pending, no money moves, and the audit and version change. The user should be told before the deploy.
6. Deploy condition: stop, then start (no overlap).
7. The bounds' drift with the clock (I-3).
8. The summary counts of I-2.

**Migration note:** M-A's CHECK on `competence_pending_reason` also accepts `held_installments`. This adds to Delta 1 §6.

## Delta 3 (2026-11-25): answers to the Code Review re-check of 07791b59

These are small edits. Item ids are given in brackets.

### 1. The documents write plans after its own writes [H-1, I-1, I-3]

This replaces Delta 2 §3's order and drops `pending_links`.

**The lock-order table** (Delta 1 §1) gains a lock 0:

| # | Lock | When |
|---|---|---|
| 0 | `finance-version:<version_id>` advisory (existing, `document_repository.rs::lock_version`) | documents writes that touch a version, as today |
| 1–6 | as in Delta 1 §1 and Delta 2 §2 | unchanged |

**The documents write now runs in this order:**
1. Locks 0 to 3, as today plus lock 1 (shared, try).
2. **`lock(tx, request, extra_title_ids, candidate_months)`** takes locks 4 to 6:
   - the purchases;
   - the month rows of the stored month **and of every candidate month**;
   - all titles in one id-ordered `FOR UPDATE`. That covers the targets and the payables of those month rows.
3. The documents write's **own checks and inserts**: the document, version, satellite (key, fields), links and audit.
4. **`plan(tx)`** resolves **inside the transaction**, so it sees the rows just written: the new key, the typed fields, the original name, the new and removed links.
5. `write(tx, plan)`.
6. `enqueue`.

**Why `candidate_months`:**
- Month rows must be locked before titles: that is the order `apply_months` uses.
- The target month therefore has to be known before step 2. The documents write computes it from the request itself, with the same resolver over the existing sources plus the data it is about to write: the key typed or read from the XML, `issued_on`, and the file name.
- Step 4 is still the authority.
- If step 4 resolves a month that is not among the locked candidates, that purchase is not moved in this transaction. It gets `WithholdingCompetenceStale`, the next path resolves it, and nothing is lost. A test covers this fallback.

**Tests:** database tests for create, update and replace each move the month in the same transaction. For example, a nota fiscal with a 10/2026 key attached to the payable of a 09/2026 purchase moves the purchase to 10/2026 at commit.

**The reason, corrected (I-1; replaces Delta 2 §3's reason):** a purchase payable that appears in the re-read after the document row lock may **join the plan when lock 1 is held**. The purchases (lock 4) come after the document row, so no order is broken. Only a missing lock 1 forbids it; in that case `WithholdingCompetenceStale` is enqueued.

**The purge job and the purging unlink of an `outro` (I-2)** never change a competence:
- An `outro` is never a source.
- The purge job acts only on documents with no visible link.

They are removed from lock 1's "When". This is harmless either way.

### 2. Replay through the Stale event [M-1]

- `WithholdingCompetenceStale` gains `#[serde(default)] pub replay: bool`. Slice K adds it.
- The fiscal subscriber sets it to `true` when the triggering `FiscalNoteChanged` was a replay.
- The Stale subscriber applies the replay rules of Delta 2 §6 to such events: `awaiting_recompute`, or `competence_only`, with **no money moved**.

### 3. Option (a): growth under the month-row lock [M-2]

- `apply_months` (purchase register, update and pricing) computes the month's figures **under the month-row lock**:
  - `W`: the `withheld` + `reverted` amounts of the tax, by stored competence, with `COALESCE(competence, month of purchased_on)` in release N;
  - `S`: the payable's settled total.
- **It grows the payable by `max(0, a − O)`**, where `O = max(0, S − W)`.
- An entering move in `write(plan)` uses the same function.
- **Database tests:** a growth into a month with `O > 0`, by an amount below `O` and by an amount above it, both through `apply_months` and through an entering move.
- Shrinks are already consistent (Delta 1 §3).

### 4. Planner order [L-1]

`plan` runs in this order:
1. **Entering:** `held_entering_settled`, unless forced.
2. **Leaving:** one pass per source month (Delta 1 §4), giving `held_leaving_settled`.
3. **Force-shrink feasibility**, only when `force` is set, per month losing money:
   - If `force_shrink` can't take the amount cleanly (Delta 2 §4), the month's leaving items become `held_installments`, and their entries are dropped.
   - **One pass is enough.** Dropping entries only lowers target months, and the leaving checks never count inflows.
4. **Emptying, last:** checked on the final `W`.
5. **The digest.**

In the summary, `held` counts `held_leaving_settled` + `held_entering_settled`. `held_installments` and `emptying` are counted on their own.

### 5. Changes for the PO (in addition to Delta 1 §11 and Delta 2 §8)

1. **The first restart after the release** may set the competence directly (`competence_only`, with an audit record and a version bump) on **unpriced** and **canceled** purchases whose fiscal note gives another month.
   - For an unpriced purchase, this decides the month its withholding goes into when it is priced later.
   - This goes into the user's notice before the deploy, next to the `awaiting_recompute` marks.
2. Attaching or editing a nota fiscal on a purchase payable moves the withholding **in that same save**, when the months allow it. Spec AC-7 already says so; this confirms that it works for create, update and replace.
3. A summary's `held` does not include `held_installments` or `emptying`.

## Delta 4 (2026-11-25): answers to the focused re-check of Delta 3

### 1. Candidate months are a union

This replaces Delta 3 §1's definition. `candidate_months` is the **union** of every month any source gives the purchase, before and after this write:
- the `issued_on` months of the fiscal notes;
- the key months and file-name key months of **every** visibly linked `nota_fiscal` document;
- this document's old and new values (key, `issued_on`, file name, links);
- the month of `purchased_on`.

The stored month is added after it is read under the purchase lock (lock 4).

**The key lock (lock 2) moves into step 1** in create, update and replace. Today it runs after the titles and document-row locks.

**Database tests:**
- updating a key from 09 to 10 moves the purchase in the same save;
- unlinking the only October note falls back to the next source and moves the purchase in the same save;
- linking an existing document uses its stored key and file name.

### 2. Option (a): the payable is set to a target

This replaces Delta 3 §3's delta rule. Under the month-row lock, the payable is adjusted by **`max(W_after, S) − P`**.
- `W_after` is read under that lock **after this transaction's own writes**. The `UnitOfWork` writes the purchase withholdings before `apply_months`, and `write(plan)` writes the competence before the month rows.
- `apply_months` and an entering move in `write(plan)` use the same function.

**Database test "growth below O":** with `W` = 100, `S` = 150 and a growth `a` = 30, the payable `P` stays 150 after the change.

### 3. Feasibility uses gross outflow

The force-shrink feasibility check of Delta 3 §4 uses each month's **gross outflow** (the sum of everything leaving it), not its net.

## Delta 5 (2026-11-25): the user's answers

The user's answers (`docs/delivery/decisions.md`, 2026-11-25, "Funrural withholding competence") replace every default and question above where they differ. **Status: accepted.**

| Answer | Effect on this ADR |
|---|---|
| **F-1** confirmed | Nothing moves on deploy. The startup replay only marks `awaiting_recompute` / `competence_only`, and moves no money (D6, Delta 2 §6, Delta 3 §2). |
| **F-2** confirmed | A move that would empty an already paid month is never applied, even forced. For how that case is handled now, see F-8. |
| **F-3 changed: four sources** | The order becomes: (1) `fiscal_invoice`, the fiscal invoice's `issued_on`; (2) `access_key`, the key's AAMM, typed or taken from the file name; (3) **`document`**, the **typed `issued_on` of an attached `nota_fiscal` document, only for a note with no key** (neither typed nor in the file name); (4) `purchased_on`. This uses the reserved `document` value of the `competence_source` CHECK (D1), so no migration is needed. The key wins over a typed date because it comes from SEFAZ. The same plausibility bounds (F-9), the several-notes rule (earliest within the winning source, with a warning) and `candidate_months` (Delta 4 §1, which now includes these dates) apply. The fragment's `CompetenceSource` gains `document`. |
| **F-4** confirmed | Any settlement on the month's payable makes the month paid for the entering guard (D4). |
| **F-5: list by competence** | `GET /purchase-withholdings` defaults to **`period=competence`**. `period=purchased_on` stays available (D9). |
| **F-6: NOT NULL approved** | M-E (the `NOT NULL` on `competence` and `competence_source`, after the proof that no purchase lacks them) goes into **release N+1**, not this one (D11). |
| **F-7: option (a)** | The payable keeps what was paid: `P = max(W, S)`, with `force_shrink` as in Delta 2 §4 and target-based growth as in Delta 4 §2. **Option (b) of Delta 1 §3 and Delta 2 §4 is rejected**: no `overpaid_allowed`, no CHECK change. |
| **F-8: apply the rest** | A forced apply whose plan holds `emptying_settled_month` **no longer answers 422**. It applies every other move and leaves those purchases pending, with reason `emptying_settled_month`. The code `withholding_month_emptied` is no longer answered by the route, and the fragment's 422 example for it is void. This replaces D7, Delta 1 §4 and Delta 3 §4 step 4. |
| **F-9: bounds (a)** | A note's month counts only when it is between 12 months before the purchase month and the current month (Delta 1 §5). The issuer check is not built. |
| **F-10** | The text for `held_installments` is approved: "As parcelas da conta de {mm/aaaa} não permitem mover sem ajuste. Acerte as parcelas e simule de novo." |

No question remains open.

## Delta 6 (2026-11-27): L-2, the Reverted fix, outcome labels

Sources: `docs/delivery/decisions.md`, "User answers (2026-11-26, America/Sao_Paulo)" item 4 (L-1, L-2) and "User answers (2026-11-27, America/Sao_Paulo), on the morning report's open list" item 5 (hold all, the pt-BR text); `backend/crates/finance/docs/withholdings.md` (Moves, Recompute), which is current. Built on `agent/whf1`: 94fdc83f, 0e533193, e1b85f2c, bfccfe82, c3a68408, 2ab71595.

### 1. A paid month is judged by its net (L-2)

This replaces D4 "Emptying", Delta 1 §4 step 7, and Delta 3 §4 step 4. D4 was edited in place to match.

- **The rule** (user, 2026-11-26): a paid month (any settlement on its payable, F-4) is judged by its **net** withheld total `W`: `Withheld` plus `Reverted`, after every admitted move into and out of it. No competence move, forced or not, may leave it with a net **at 0 or below**, or **below what was paid** on its guide (`S`).
- **Hold all** (user, 2026-11-27): when the net would break that rule, **every** purchase leaving that month is held, not the fewest that would keep it at `S`, because its tax was already paid on that month's guide. Rejected: a minimal subset.
- **Outcomes:**
  - net at 0 or below: `emptying_settled_month` (pending reason of the same name);
  - net above 0 but below `S`: `held_leaving_settled`. The text users read for it is **"Mantida no mês já pago"** (user, 2026-11-27). The internal identifier stays.
- **Planner step** (after the force-shrink feasibility, before the digest; extends Delta 3 §4):
  1. compute each month's net from the admitted moves, inflows included;
  2. for each paid month that breaks the rule, hold all its admitted leavers, with the outcome above (`emptying_settled_month` wins when a purchase with several taxes breaks the month of more than one);
  3. a held leaver gives up its entry too, which may break another paid month, so repeat until nothing changes. This terminates: each round only removes admitted moves.
- **Force** never overrides this step. With F-8, a forced apply still applies every other move, and the held items store their pending.
- **All or none, in every mode** (user Q-6.1, 2026-11-27; §5): live triggers, unforced and forced runs apply the same rule. The leaving pass of Delta 1 §4 steps 2 to 4 (admit in `(purchased_on, purchase id)` order while `W − out ≥ S`, skip the rest) is removed: a month's leavers are judged together, so the result never depends on the check order. The last-installment check runs after the net rule, on the shrink to `max(W + net, S)` (user, 2026-11-27; D4): without force, a month whose last installment can't take it holds all its leavers, `held_leaving_settled` when the month is paid and `held_installments` when it isn't; with force, `force_shrink` or `held_installments`. This also replaces the gross-outflow check of Delta 4 §3. Example: withheld R$ 100, paid R$ 90, leavers R$ 8 and R$ 5 → both held. Rejected: moving what fits. The code that still runs the ordered pass (as of 2ab71595) is changed by backend-dev to match.

### 2. Forced moves never create "pago a mais"

This replaces D4 "Forced" (edited in place), and the overpaid parts of Delta 1 §3 option (a) and Delta 2 §4 step 5 (annotated in place).

- Force overrides only the entering guard and the last-installment limit (`can_adjust`).
- The payable is still set to `max(W, S)` (F-7, Delta 4 §2). After any move `W ≥ S` in a paid month, so a shrink is always covered by the open parts (`P − S ≥ W_before − S ≥ shrink`). `force_shrink` either takes it (Delta 2 §4) or the month's forced leavers are `held_installments`.
- `O = max(0, S − W)` is never created or raised by a move. `months[].overpaid_after` stays in the contract: a month may still show `O > 0` if it already had it (the L-1 query below lists those), and an entering move into such a month lowers it.
- **The reference flow** (spec AC-20, rewritten by the PO): 09/2026 paid at R$ 23.418,25 equal to its `W`; two purchases (R$ 101,30 and R$ 83,10) resolve to 10/2026. Before: the forced apply moved both, leaving 09/2026 at `W` = R$ 23.233,85 with R$ 184,40 overpaid, and 10/2026 at R$ 17.424,50. Now: both are `held_leaving_settled`, pending for 10/2026; 09/2026 keeps `W` = `S` = `P` = R$ 23.418,25, `O` = 0; 10/2026 stays at R$ 17.240,10. Covered by the database test of 2ab71595.
- **L-1** (user, 2026-11-26): before the Funrural release, the read-only query `backend/crates/finance/docs/queries/l1-payable-vs-withheld.sql` (bfccfe82) runs in production inside `BEGIN READ ONLY … ROLLBACK` and lists the monthly payables that differ from `max(W, S)`. Its report goes to the user; nothing is written.

### 3. A purchase with a `Reverted` withholding never changes month (H-1)

Amends D4 and Delta 1 §4 (CR-4), annotated in place.

- Its `Reverted` amount stays in the month's `W` and was paid with that month's guide. Changing the purchase's `competence` would show that tax under another month while the money stays in the first one.
- So the planner leaves such a purchase unchanged in every mode (live, replay, recompute, forced): no outcome, no pending, no `competence_only`. It is not listed in the dry run (0e533193).
- When its resolved month equals its stored one, its source and warnings are still refreshed, as for any purchase (e1b85f2c).

### 4. Outcome labels: the frontend maps the codes (technical decision)

The recompute answer carries only codes (`outcome`, `competence_pending_reason`, `competence_source`). No outcome or reason has a pt-BR label in the backend. The route is owner only, not offered to the assistant, and has no screen yet.

- **Decision:** the API keeps returning codes only; **the frontend maps each code to its pt-BR text** when the screen is built (for example `held_leaving_settled` → "Mantida no mês já pago", `held_installments` → the F-10 text). No contract change now.
- **Why:** this is what the codebase already does for codes and statuses. The frontend keeps the pt-BR labels next to its feature (`features/fiscal/lib/labels.ts` `*_LABELS`, `features/finance/lib/withholdings.ts` `WITHHOLDING_TEXTS`, `lib/permissions.ts`), and the design-system decisions say so for catalog codes (Q2, Q16 in `frontend/docs/design/system/decisions-decided-1.md`: "the pt-BR labels stay in the frontend; a code with no label shows as the code"). The backend sends pt-BR only in error `message`s and in entity names, never as a label for a status code. The assistant, the only other client, has no operation for this route.
- Rejected: (b) a `label` field in the answer. It would be the only status label served by the API, it adds a contract change to a route nobody calls from a screen yet, and it would still not cover `competence_pending_reason` on the purchase reads unless added there too.
- The screen spec (designer) lists the texts; the PO keeps them in `withholdings.md` and the spec. A code without a text shows as the code.

### 5. Q-6.1 decided: all or none, in every mode

Asked as Q-6.1 here and Q-8 in the spec. **The user chose (a) on 2026-11-27** (`docs/delivery/decisions.md`, main @ 523867b7): if not every purchase leaving a paid month fits in its room above what was paid, none leaves, in every mode (live, unforced, forced); the result never depends on the check order. Example: withheld R$ 100, paid R$ 90, leavers R$ 8 and R$ 5 → both held.

Rejected: (b) the built behavior (unforced moves what fits, forced holds all); (c) move what fits, in date order, in both modes. §1 and D4 state the rule.

### 6. Changes for the PO and the fragment (in addition to the earlier deltas)

1. AC-20 matches §2's reference flow (the user asked for the before and after).
2. The pt-BR text "Mantida no mês já pago" for `held_leaving_settled`, and the texts of the other outcomes and reasons, are listed for the screen spec (§4).
3. The Leaving bullet of `withholdings.md` ("later, smaller ones may still pass") is replaced by all or none per month, in every mode (Q-6.1 (a)).
4. The fragment (`0028-withholding-competence.openapi.yaml`) no longer names `withholding_month_emptied` in the route description nor keeps its `emptied` example (void since F-8). The outcome and pending-reason enums need no change.

## Delta 7 (2026-12-28): a paid guide never changes without force

The user decided: "a guide already paid, in full or in part, is never changed or reversed automatically", keeping the payment, showing the difference, and creating no credit or offset. It replaces Delta 6's leaving rule (§1 and §5) for live triggers and the unforced recompute: every purchase leaving a month with anything paid is held. Undoing a purchase and taking a tax off one no longer shrink such a guide either: the amount stays on it as `Reverted`. The recompute's answer adds `held_difference` per tax and month. The forced recompute keeps Delta 6's rule until the user says otherwise. Canonical text: `backend/crates/finance/docs/withholdings.md`.
