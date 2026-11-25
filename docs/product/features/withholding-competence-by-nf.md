# Withholding competence by NF (Funrural), #26 slice 4

**Status:** specified (rebuilt 2026-11-25, aligned with ADR 0028 Deltas 1 and 2; the user's decisions are ready; Q-1 to Q-6 and the architecture's Q-A1, Q-A2, Q-A4 wait for the user, each built on its stated default except Q-A2, see Open questions) · **Modules:** `finance` (writes), `fiscal` (its received invoices and `FiscalNoteChanged`, read through finance's `fiscal_notes` projection), `shared_kernel` (event fields), `mcp` (no route; previews of links show the move) · **Company kinds:** `Farm`, `GrainMerchant` (as #26) · **Parent:** [purchase-tax-withholding](purchase-tax-withholding.md) (slices 1 to 3) · **Architecture:** [ADR 0028](../../adr/0028-withholding-competence.md) with Delta 1

Rules: [finance, Competence](../../../backend/crates/finance/docs/withholdings.md#competence), [MonthlyWithholding](../../../backend/crates/finance/docs/withholdings.md#monthlywithholding), [The payable to the government](../../../backend/crates/finance/docs/withholdings.md#the-payable-to-the-government), [Changing them](../../../backend/crates/finance/docs/withholdings.md#changing-them), [Undoing](../../../backend/crates/finance/docs/withholdings.md#undoing), [Documents](../../../backend/crates/finance/docs/documents.md), [fiscal invoices](../../../backend/crates/fiscal/docs/invoices.md), [Audit](../../../backend/crates/finance/docs/integration.md#audit).

## Provenance

The first version (spec `build/po-withholding-competence` @ 49b7a4c3, ADR 0028 with Amendments 1 and 2, the code at 8bf0d96d, every gate approved on 2026-11-19) was never pushed and is lost; the user said on 2026-11-25 "não tenho mais acesso, pode refazer". This spec is rebuilt only from what survived: [decisions.md](../../delivery/decisions.md) (2026-11-18 ~14:10, ~15:20; 2026-11-19 ~04:35, ~07:20), the [board](../../delivery/board.md) rows of 2026-11-18 14:25 to 2026-11-19 13:58, and the [delivery log](../../delivery/log/2026-11-19-withholding-competence.md); then aligned with ADR 0028 Delta 1 (2026-11-25, after Code Review, DBA and Security reviews). Each rule below says who decided it.

| Mark | Meaning |
|---|---|
| **U** | decided by the user (2026-11-18 ~14:10 spec, ~15:20 decision) |
| **T?** | decided by the lost team while the user slept; built and approved, but waits for the user's confirmation (Q-1, Q-2) |
| **A1?** | ADR 0028 Amendment 1 (team, 2026-11-18 15:45), never confirmed by the user (Q-3) |
| **ADR** | precision from ADR 0028 Delta 1 (2026-11-25), within the user's decisions |
| **?** | the record is silent: an open question, not a rule |

## Problem

The financial clerk pays the Funrural withheld on grain purchases once a month (the DARF), and the accountant declares it by the month the producer's NF was issued. Today `finance` puts each purchase's withheld amount in the month of the purchase's date (`purchased_on`), so a purchase of late September whose NF was issued in October lands in September's payable, and the system's month doesn't match the accountant's DARF. Most producers' NFs are attached as PDFs whose issue date nobody typed; only 3 invoices are imported in `fiscal`. Real case (company data, 2026-11): after the competences are fixed, the withheld total of 10/2026 is R$ 18.766,60 and that of 09/2026 is R$ 25.679,94, R$ 197,21 less than what was already paid for September.

## Decisions

| # | Topic | Decision | By |
|---|---|---|---|
| D-1 | Competence | a purchase's withholdings count in the month of its competence, not of `purchased_on`; the competence is per purchase (all its taxes together) | U; ADR |
| D-2 | Resolution order | (a) `issued_on` of the active received fiscal invoices linked to the purchase, or to its producer payable (`title_id`: the same NF reached through the account); (b) the YYMM of a valid NF-e access key of a nota fiscal document linked to the purchase's producer payable: its typed `access_key`, or a key in the original file name; (c) `purchased_on`. `competence_source` says which one (`access_key` added for (b)) | U (Change 1, ~15:20); producer-payable notes in (a): ADR |
| D-3 | A document's typed issue date | Amendment 1 put it between (a) and (b) ("fiscal issued_on > document issued_on > validated access key > purchased_on") | A1? (Q-3) |
| D-4 | Several NFs in different months | the earliest month, with a warning | U (Q-1 a) |
| D-5 | Which date | the NF's issue date, never the date it was typed, uploaded, or imported | U (Q-2) |
| D-6 | Third source | the finance documents (nota fiscal attached to the payable) are a source | U (C-1) |
| D-7 | A link that would move a paid month | the link is never refused: the move is held and the competence shows as pending | U (C-2) |
| D-8 | Guards | paid months are guarded both ways (a withholding leaving or entering a paid month), only on competence moves; a new purchase or a pricing still grows a paid month as today (purchase-tax-withholding AC-23) | U (spec ~14:10, C-3) |
| D-9 | Forced move | only the owner, with a note kept in the audit; a forced move may leave a month's withheld total below what was paid for it ("pago a mais"), which is left as it is: no refund, no move to another month. How the month's payable shows it is Q-A2 | U (spec, Q-3, C-4); payable: Q-A2 |
| D-10 | Overpaid | only on the monthly withheld-tax payables, and only through the owner's forced move | U (C-4) |
| D-11 | Recompute | `POST /purchase-withholdings/recompute-competence`, owner only, dry run first, then apply; the assistant cannot run it | U (spec, C-5) |
| D-12 | Production | the recompute runs on production data only after the user's explicit "pode aplicar" on the dry-run result; the two NFs of one producer may be linked before the dry run | U (~15:20 notes) |
| D-13 | Deploy | no money moves on deploy: the startup replay of fiscal snapshots only marks the purchases whose month would change (pending `awaiting_recompute`); only the owner's recompute moves history | T? (Q-1); marking: ADR |
| D-14 | A paid month emptied | a move that would leave an already paid month with no withheld amount is refused, even forced (`withholding_month_emptied`); the dry run shows it as `emptying_settled_month` | T? (Q-2) |
| D-15 | Guard granularity | the leaving guard is checked per month on the sum of everything leaving it, in one pass; moves into that month are not counted for it | team, to meet the user's reference totals (Change 2); single pass: ADR |
| D-16 | Plausibility | a note's month counts only between the purchase month − 12 and the current month (Brasília); outside, it is ignored (`out_of_range`) and the next source is used | ADR (Security M-1); Q-A4, built on (a) |

The 20/11/2026 DARF was paid with the accountant's figure, independently of this feature (user, ~15:20).

## Slices

| Slice | Delivers | State |
|---|---|---|
| 4a | stored competence with its source; new and changed purchases and NF links resolve it live (unpaid months only); held moves shown as pending; the purchase, the withheld list and the export show it | ready; Q-1, Q-3, Q-4, Q-5, Q-A4 are built on the default each states until answered |
| 4b | owner's recompute: dry run, apply, forced apply with note; reference totals | ready except the forced leaving of a paid month, which waits for Q-A2; Q-2 and Q-6 are built on their defaults |
| 4c | the owner's screen for the dry run and the apply | idea: needs `ux-ui-designer`; until then the owner uses the API (the lost build had no frontend change) |

## User stories

- As a financial clerk, I want each purchase's Funrural counted in the month its NF was issued, so that the month's payable matches the DARF the accountant computes.
- As a financial clerk, I want the system to use the NF I attached as a PDF even when its issue date is empty, by reading the month in its access key, so that I don't retype every note.
- As a financial clerk, I want to see why a purchase is in a month (NF in fiscal, access key, or the purchase date) and when it has notes in different months, so that I can check it with the accountant.
- As an owner, I want a month already paid to the government never to change by itself, so that what I paid stays matched to what the system shows.
- As an owner, I want to simulate the correction of the past months before applying it, so that I see every move and the new totals per month first.
- As an owner, I want to force a move out of a paid month, with a note, so that the months match the accountant even when one was paid with too much, which then shows as paid above what it owes.

## Acceptance criteria

References: R-1 = [Competence](../../../backend/crates/finance/docs/withholdings.md#competence), R-2 = [Recompute](../../../backend/crates/finance/docs/withholdings.md#recompute), R-3 = [The payable to the government](../../../backend/crates/finance/docs/withholdings.md#the-payable-to-the-government).

### Slice 4a: live competence

- **AC-1** (U) Given the Funrural at 1,63% due on day 20, and a priced purchase of 28/09/2026 withholding R$ 489,00, linked in `fiscal` to a received invoice issued on 02/10/2026 (linked to the purchase, or to its producer payable), then the purchase's competence is 10/2026 with source `fiscal_invoice`, the R$ 489,00 count in `Funrural retido em 10/2026` (due 20/11/2026), and nothing in 09/2026 (R-1, R-3).
- **AC-2** (U) Given a purchase without a fiscal invoice whose producer payable has a nota fiscal document (a PDF with no issue date) whose access key holds AAMM `2610`, then its competence is 10/2026 with source `access_key`; the same when the key isn't typed and the document's original file name holds that key as a run of exactly 44 digits (43, 45 or 48 digits give nothing; two runs give two notes) (R-1).
- **AC-3** (U; ADR) Given a note that can't be used (a key with a wrong check digit, not model 55, a month outside 01 to 12, a file-name key different from the typed one, or a month out of range as in AC-3a), then it is ignored and the next source is used; the recompute's dry run lists it in `ignored_notes` with its reason (`check_digit`, `model`, `month`, `conflicts_with_typed_key`, `out_of_range`), naming the document or invoice, never the file name (R-1, R-2).
- **AC-3a** (ADR; Q-A4, default (a)) Given a purchase of 28/09/2026 and today 25/11/2026, when its note's month is 08/2025 or 12/2026, then the note is ignored with `out_of_range`; 09/2025 to 11/2026 count. The upper bound moves with the clock: a 12/2026 note becomes valid in December, but nothing re-resolves on the turn of a month, so the purchase keeps its month until a later trigger or the owner's recompute (the dry run always uses today's bounds) (R-1).
- **AC-4** (U) Given a purchase of 28/09/2026 with no usable NF of any source, then its competence is 09/2026 with source `purchased_on`, as today (R-1).
- **AC-5** (U) Given a purchase linked to two received invoices issued on 28/09/2026 and 03/10/2026, then its competence is 09/2026 and it carries the warning `notes_in_different_months` with both months, shown as "Esta compra tem notas fiscais de meses diferentes (09/2026 e 10/2026). A competência usa a mais antiga." (proposed text); the earliest is taken among the notes of the first source that gives a month (R-1).
- **AC-6** (U) Given an NF issued on 30/09/2026 and imported or attached on 05/10/2026, then the competence is 09/2026: the issue date counts, never the upload or import date (R-1).
- **AC-6a** (ADR) Given a purchase whose winning source would be `fiscal_invoice` but one of its active linked fiscal notes has no issue date known yet in finance, then its competence stays, nothing moves and no pending is stored; the dry run shows `issue_date_unknown` (R-1, R-2).
- **AC-7** (U) Given a priced purchase in 09/2026 whose September and October payables have no settlement, when a clerk links it to a received invoice issued in October (or attaches to its payable a nota fiscal with an October key, or removes the only October note), then its withholdings move in that transaction: September's payable shrinks by the amount (removed when it reaches 0 with no settlement) and October's grows, or is created with the tax's current payee and due day (R-1, R-3).
- **AC-8** (U) Given September's Funrural payable paid in full, when a clerk links a September purchase to an October note, then the link is accepted, the purchase's withholdings stay in September, and the purchase shows competence pending for 10/2026 with reason `held_leaving_settled` ("Competência pendente: a nota é de 10/2026, mas 09/2026 já foi pago. Só o dono pode mover."; proposed text) (R-1).
- **AC-9** (U, threshold: Q-4) Given October's Funrural payable already paid, when a September purchase is linked to an October note, then the move is held the same way: competence stays 09/2026, pending 10/2026, reason `held_entering_settled` (R-1).
- **AC-9a** (U) Given a pending purchase, when a later change resolves it back to its stored month, then the pending is cleared (`pending_cleared` in the dry run) (R-1).
- **AC-10** (U) Given September's payable paid in full, when a new purchase is registered whose NF is of September, or a September purchase is priced later, then September's payable grows as in purchase-tax-withholding AC-23: the guards apply only to moves (R-1).
- **AC-11** (U; ADR) Given a purchase registered unpriced and linked to an October note, when it is priced, then its competence is resolved again (10/2026, any pending cleared) and its amounts are written straight into the October payable: a growth, not a move, so no guard applies (as AC-10) and nothing passes through September; `register` resolves the same way (in practice `purchased_on`); if a move of that purchase commits meanwhile, the pricing answers 409 `conflict` (R-1).
- **AC-12** (existing rule, now by competence) Given a purchase whose competence is 10/2026, when it is canceled, or its taxes change, then the 10/2026 payable shrinks or grows by the rules of Changing them and Undoing; a `Reverted` withholding never moves ([Undoing](../../../backend/crates/finance/docs/withholdings.md#undoing)).
- **AC-12a** (ADR) Given a canceled purchase, or one with nothing counted, when its notes change (also through the startup replay), then its competence and source are updated with no money moved and no pending (`competence_only` in the dry run); canceling a pending purchase clears its pending, moving nothing (R-1).
- **AC-13** A purchase carries `competence` (the month), `competence_source` (`fiscal_invoice`, `access_key`, `purchased_on`), `competence_pending` (the resolved month while a move is held, else `null`), `competence_pending_reason` (`held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`, `held_installments`, `awaiting_recompute`) and `competence_warnings` (each a code with its months); the screens show the source as "Nota fiscal no sistema", "Chave de acesso da nota anexada" and "Data da compra" (proposed texts); each row of `GET /purchase-withholdings` adds `competence`, `competence_source` and `competence_pending`; the data export adds to `financeiro/compras.csv` the columns "Competência", "Origem da competência" and "Competência pendente" (R-1, [Routes](../../../backend/crates/finance/docs/withholdings.md#routes)).
- **AC-14** (T?, Q-1; ADR) Given the release reaches production, then no withholding changes month and no payable changes: every existing purchase's competence is the month its withholdings are in now (its `purchased_on`), with source `purchased_on`; the startup replay of the fiscal snapshots moves nothing: a priced purchase with counted amounts whose fiscal note now gives another month gets `competence_pending` with reason `awaiting_recompute` (pending badge, version bump, audit record with `replay: true`); a canceled or nothing-counted purchase gets `competence_only`; an unknown issue date changes nothing; only the owner's recompute moves history (see Rollout notes; [production data](../../../backend/docs/production-data.md)).

### Slice 4b: the owner's recompute

- **AC-15** (U; ADR) Given an owner, when he calls `POST /purchase-withholdings/recompute-competence` with `mode: dry_run`, then nothing is written and the answer lists, per purchase whose resolved month differs from the stored one or that has a pending: the current and the resolved month, the source, the warnings, the amounts per tax and the outcome (`move`, `forced_move`, `held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`, `held_installments`, `pending_cleared`, `competence_only`, `issue_date_unknown`); `ignored_notes`; per tax and month: the withheld total and the payable before and after, what was paid, and the overpaid amount after; a `plan_digest`; and a summary counting moves, forced, held, emptying, `held_installments`, `competence_only`, `issue_date_unknown` and `pending_cleared` (R-2).
- **AC-16** (U; ADR) Given that dry run, when the owner applies it (`mode: apply` with its `plan_digest`) without force, then every `move` is applied in one transaction, all or nothing; held ones stay pending; a guarded month's withheld total never falls below what was paid for it; when the data changed since the dry run, 409 `recompute_plan_changed` ("Os dados mudaram desde a simulação. Simule de novo antes de aplicar.") and nothing is written (R-2).
- **AC-16a** (ADR) Given an apply running, when a clerk updates, prices or undoes a purchase inside its scope, then that request waits up to 10 s and may answer 409 `conflict`; a document link (or a fiscal note change) made meanwhile is never refused: it is saved, and its purchases' competence is resolved a little later, retried until the apply ends; if those retries ever give up, the purchases keep their month and the next dry run shows them (R-1, R-2).
- **AC-17** (U; payable: Q-A2) Given held moves out of a paid month, when the owner applies with `force: true` and a `note` (required: 422 `invalid` on `note`, "Informe o motivo para mover meses já pagos.", proposed), then they move (`forced_move`); the month's withheld total may fall below what was paid for it, and the difference shows as overpaid ("pago a mais") and stays as it is; the note is in the run's audit record. Under Q-A2 (a), the month's payable keeps what was paid; under (b), it falls to the withheld total (R-2, [Audit](../../../backend/crates/finance/docs/integration.md#audit)).
- **AC-17a** (ADR; text: Q-6) Given a forced move out of a paid month whose payable's open installments can't be reduced cleanly (an installment that would reach 0 has a settlement, reversed ones included, or is the only one), then that month's moves are held with outcome and pending reason `held_installments`, shown as "As parcelas da conta de {mm/aaaa} não permitem mover sem ajuste. Acerte as parcelas e simule de novo." (proposed); the rest of the apply goes on; the owner fixes the installments by hand and runs again (R-2).
- **AC-18** (T?, Q-2) Given a paid month whose every withholding would leave, when the owner applies with force, then 422 `withholding_month_emptied` ("O {imposto} de {mm/aaaa} já foi pago e ficaria sem nenhuma retenção. Acerte com o contador antes de mover.", proposed) and nothing is written; without force, those moves are only held (R-2).
- **AC-19** (D-15) The leaving guard of a month counts every withholding leaving it together, in one pass ordered by purchase date and id: a purchase that would take the month's withheld total below what was paid is held and skipped, and later smaller ones may still pass; moves into that month are not counted for it.
- **AC-20** (U, reference) Given the company's data as of 2026-11-18 with the two NFs of one producer linked, when the owner runs the dry run and then applies with force, then the Funrural withheld total of 10/2026 is R$ 18.766,60 with nothing held, and that of 09/2026 is R$ 25.679,94 with R$ 197,21 overpaid ("total retido de 09/2026 = R$ 25.679,94, pago a mais R$ 197,21"); what September's payable shows follows Q-A2. Test fixtures rebuild these totals without producer names.
- **AC-21** (U) Given a member that is not the owner (whatever his permissions), an integration key, or an owner through the assistant, then the route answers 403; the assistant has no operation for it, not even the dry run; its link and purchase-update previews show whether the link moves the withholding or leaves it pending ("Move o Funrural de 09/2026 para 10/2026", proposed) (R-2).
- **AC-22** (U) In production, the apply runs only after the user's explicit "pode aplicar" on that dry run's result (D-12; operational, not code).

## Out of scope

- The owner's screen (slice 4c), and suggestions of which NF to link to a purchase (`link_suggestions` stays an empty, reserved field).
- Refunding or compensating what was paid above a month's total: the accountant does it (D-9).
- Checking that a key's issuer is the producer or the company (Q-A4 option (b)).
- Reading the competence of withholdings on sales (#41), or of anything but grain purchases.

## Open questions

| # | Question | Options | Recommendation | Blocks |
|---|---|---|---|---|
| Q-1 | Confirm D-13: on deploy no money moves; after deploy, a clerk's new link moves only between unpaid months; history moves only through the owner's dry run and "pode aplicar" | (a) confirm; (b) recompute automatically on deploy | (a): it follows the user's own "pode aplicar" rule | AC-14 (built on (a)) |
| Q-2 | Confirm D-14: emptying an already paid month is refused even forced (ADR Q-A3, withdrawn, was the same question) | (a) refuse (`withholding_month_emptied`); (b) allow, keeping a payable of R$ 0,00 marked as paid above (needs a schema change to installments) | (a): doesn't affect the reference case; (b) can come later without losing data | AC-18 (built on (a)) |
| Q-3 | Amendment 1 added the document's typed issue date as a source between the fiscal invoice and the access key; the user's order had three sources | (a) four sources as Amendment 1; (b) the user's three | (a): a typed date is as precise as the key and was validated on the reference flow | D-2/D-3 (built on (b), the user's order, until answered; the column value `document` is reserved) |
| Q-4 | What makes a month "paid" for the guard on a move entering it | (a) its payable has any settlement; (b) only paid in full | (a): any DARF already paid means a move changes what was declared | AC-9 (built on (a)) |
| Q-5 | The withheld-amounts list (`GET /purchase-withholdings?from=&to=`) filters by `purchased_on`; should the period follow the competence | (a) by competence by default (matches the DARF); (b) keep `purchased_on` by default, with `period=competence` as an option | (a) | AC-13 (built on (b) until answered) |
| Q-A1 | Make the competence `NOT NULL` in the release after this one (narrowing existing rows, needs the user's approval) | (a) approve for N+1, with a migration that proves no purchase lacks it; (b) optional forever | (a) | release N+1 only |
| Q-A2 | After a forced move out of a paid month, what the month's payable shows | (a) the payable keeps what was paid; the month's withheld total and the overpaid amount show beside it; (b) the payable falls to the withheld total (needs a change to the installments' rule `settled <= amount`) | (a): same figures for the user, no schema relaxation | AC-17, AC-20's payable figure; the forced leaving code |
| Q-6 | Approve the text shown when a paid month's installments block a forced move (`held_installments`): "As parcelas da conta de {mm/aaaa} não permitem mover sem ajuste. Acerte as parcelas e simule de novo." | (a) approve; (b) other wording | (a) | AC-17a's text only (built with it) |
| Q-A4 | Plausibility of a note's month | (a) only between the purchase month − 12 and the current month, else ignored as "fora do período"; (b) (a) plus the key's issuer must be the producer or the company; (c) no bounds | (a): (b) would refuse notes issued by third parties for the producer | AC-3a (built on (a)) |

## Rollout notes (tell the user before the deploy)

- **Deploy condition:** stop the old container, then start the new one, with no overlap (turn off EasyPanel's zero-downtime overlap for this deploy), so no old process writes purchases while new links can move months. If an overlap still happens, purchases the old process writes go to their `purchased_on` month and the dry run shows any that need a move.
- **First restart after the release:** the replay of the fiscal notes marks, without moving any money, the priced purchases whose fiscal note gives another month: they show the "competência pendente" badge (reason `awaiting_recompute`), and each gets a version change and an audit record. This is expected, not an error: the owner's dry run lists them, and they move only after the user's "pode aplicar".
- **Release N is forward-fix only:** once a month has moved, going back to the old version is unsafe.
- **The production recompute** runs only after the user's "pode aplicar" on the dry run (D-12).

## Notes for the team

- "Linked" means: for (a), an active received invoice in `fiscal_notes` with operation `purchase` and the purchase's id, or with `title_id` = the purchase's producer payable; for (b), a nota fiscal document with a visible link to the purchase's producer payable (documents link to titles, not to purchases).
- `FiscalNoteChanged` gains `issued_on` and `replay` (ADR 0028 D6, slice K), and finance a `WithholdingCompetenceStale` event: links and fiscal changes that meet a running apply (or a busy lock) are resolved by its subscriber, retried with backoff (Delta 2 §2).
- Register and pricing never move: they write into the resolved month; moves happen only in the documents write, the two finance subscribers, and the route (Delta 2 §1).
- Migrations M-A to M-D are additive; `NOT NULL` comes in N+1 (Q-A1). Release N is forward-fix only: a rollback after the first move is unsafe (Delta 1 §9).
- The route's scope is capped at 5.000 purchases (422 `recompute_too_large`); body and answer in the ADR's OpenAPI fragment.
