# ADR 0028: Withholding competence by NF (Funrural)

**Status:** **proposed** (2026-11-25). Rewritten from scratch. The first ADR 0028 (`docs/arch-withholding-competence` @ eab760ed, with Amendments 1 and 2, A2.2, A2.7 and A2.8), its migration plan and its code (8bf0d96d, every gate approved on 2026-11-19) were never pushed and are lost. The user said on 2026-11-25 to redo it.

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
- After a move, `competence = T`, `competence_source` is updated, and `competence_pending` is cleared.
- **The guards apply only to moves** (user C-3). A new purchase or a pricing still grows a paid month, as today.

**Leaving guard (per month, cumulative; lost Code Review H1, spec AC-19):**
- For each `(tax, M)`, sum the **net** delta of every move of the run (or of the transaction, for a live trigger).
- The moves are allowed when `title.can_adjust(net)` holds. This is the existing rule: the last installment stays at or above what was settled on it, or the title empties with no settlement.
- Otherwise the leaving moves of `M` are taken in order `(purchased_on, purchase id)`. Each passes while the running total still passes. The rest are **held** (`held_leaving_settled`).
- A held move also gives up its entry into `T`. So the evaluation repeats until nothing changes (a fixed point). It is monotonic, because holding only removes deltas.

**Entering guard:** a move into a month whose payable has **any settlement** is held (`held_entering_settled`). This is spec Q-4, default (a).

**Emptying:**
- A move set that would leave a month whose payable has a settlement with **no counted amount** is `emptying_settled_month`.
- Without force, it is held like the others. With force, it is refused (D7), even for the owner.
- This is the team decision of 2026-11-19 ~07:20, spec Q-2. It still waits for the user.

**Held (live triggers, user C-2):**
- The triggering write (link, unlink, fiscal change) is **never refused**.
- The purchase keeps `M` and stores `competence_pending = T` with its reason, and the audit records it.
- The pending is cleared when a later resolution gives `M` again, or when the owner route moves it.

**Forced (owner route only, D7):**
- **Entering:** the payable of `T` grows its last installment. The new part is open, and owed.
- **Leaving:** `Title::force_shrink(value) -> overpaid` (new; finance's `title.rs`):
  - It takes `value` off the installments from the last one backward.
  - An installment with no settlement is removed whole. Only the tail is removed; the first installment is never removed.
  - An installment with a settlement shrinks down to what was settled on it.
  - It stops at installments that are fully settled.
  - It returns the part it could not take off.
- So **the payable never drops below what was paid on it.** The schema's `settled <= amount` makes that impossible, and this ADR does not relax it. The month's **withheld total** (the sum of its counted and reverted amounts) drops below the payable instead. The difference is the **overpaid** amount ("pago a mais"): `settled − withheld total`, when positive. It is derived and never stored, and it is shown in the dry run and the month's figures. It is left as it is (user Q-3): no refund title, no offset against another month (user C-4).
- **The reference flow** (log of 2026-11-19, spec AC-20):
  - After the forced apply, the withheld total of 09/2026 is R$ 25.679,94 with R$ 197,21 overpaid.
  - The withheld total of 10/2026 is R$ 18.766,60, with nothing held.
  - Fixtures rebuild these totals with synthetic names.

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
  - `settled`, `overpaid_after`.
- `ignored_keys[{purchase_id, document_id, reason}]`.
- `link_suggestions: []`. The field is reserved; filling it is a follow-up, as in the lost build.
- `summary{moves, forced, held, emptying}`.

**Apply:**
- It plans again under the locks (D5), checks the digest, and then applies every `move`, plus every `forced_move` when `force`.
- Held items store or keep their pending.
- **If the plan holds any `emptying_settled_month` and `force` is true**, the whole call answers 422 `withholding_month_emptied` and writes nothing (spec AC-18). The owner narrows the scope with `purchase_ids`, or settles it with the accountant.
  - Without `force`, emptying items are only held.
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
| `withholding_month_emptied` | 422 | "O {imposto} de {mm/aaaa} já foi pago e ficaria sem nenhuma retenção. Acerte com o contador antes de mover." |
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
- **Rollback:**
  - Before any move has happened in production, reverting the code is safe: the columns are ignored, and they equal `purchased_on`'s month.
  - **Once a live trigger or the route has moved anything, the old code would grow and shrink the wrong months.** From then on the only fix is a forward fix. The release notes say so.

## Consequences

- (+) The month of each purchase's withholding is stored with its source. Reads are stable, and history changes only by the owner's audited, previewed action.
- (+) No schema relaxation of installments. A forced move never makes a payable smaller than what was paid; the overpaid amount is derived.
- (+) One lock order and one planner serve the live path and the route.
- (−) The documents write gains a lock on purchases and a resolution step: a small cost on every NF link to a purchase payable.
- (−) The fiscal projection depends on the next startup replay to learn the `issued_on` of existing notes. Until then, those purchases resolve from the key or from `purchased_on`. The dry run is run after a restart.
- (−) A rollback after the first move is unsafe (D11).

## Q. Questions for the user (pt-BR, with the recommendation)

Spec Q-1..Q-5 (moves on deploy, emptying a paid month, the document's issue date, what counts as "paid", the list period) are asked by the PO and are not repeated here. The questions below are only the architecture's.

- **Q-A1. Tornar a competência obrigatória (`NOT NULL`) na versão seguinte.**
  - Na versão N a coluna nasce preenchida com o mês da data da compra, mas aceita vazio por segurança durante a troca de versão.
  - Na versão seguinte, ela passa a ser obrigatória. É uma restrição sobre dados que já existem em produção, por isso precisa da sua aprovação.
  - (a) Aprovar para a versão N+1, com a migração que prova antes que nenhuma compra está sem competência. (b) Deixar opcional para sempre.
  - **Recomendação: (a).**
- **Q-A2. "Pago a mais" sem mudar a conta.**
  - Num mês já pago, a mudança forçada não reduz a conta do DARF abaixo do que foi pago: o banco de dados não permite parcela menor que o já baixado.
  - A conta fica com o valor pago. O sistema mostra o total retido do mês (ex.: 09/2026 = R$ 25.679,94) e o "pago a mais" (R$ 197,21) ao lado.
  - (a) Assim. (b) Reduzir a conta ao total retido, o que exige mudar a regra das parcelas para essas contas.
  - **Recomendação: (a).** Os números que o senhor vê são os mesmos; só a conta do DARF mostra o valor efetivamente pago.
- **Q-A3. Recálculo forçado com um mês que ficaria vazio.**
  - Se a simulação tiver um mês pago que ficaria sem nenhuma retenção, o "aplicar com força" recusa tudo (nada é gravado). Para seguir, é preciso tirar essas compras da lista.
  - (a) Recusar tudo, como está. (b) Aplicar o resto e deixar só essas compras pendentes.
  - **Recomendação: (b)**, que é mais prático. Fica (a) até a sua resposta, porque é o que a especificação diz.
