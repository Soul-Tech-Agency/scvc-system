# Withholding competence by NF (Funrural), #26 slice 4

**Status:** specified (rebuilt 2026-11-25; the user's decisions are ready, three team decisions and two details wait for the user, see Open questions) · **Modules:** `finance` (writes), `fiscal` (its received invoices and `FiscalNoteChanged`, read through finance's `fiscal_notes` projection), `mcp` (excluded) · **Company kinds:** `Farm`, `GrainMerchant` (as #26) · **Parent:** [purchase-tax-withholding](purchase-tax-withholding.md) (slices 1 to 3) · **Architecture:** ADR 0028 (being rewritten in parallel)

Rules: [finance, Competence](../../../backend/crates/finance/docs/withholdings.md#competence), [MonthlyWithholding](../../../backend/crates/finance/docs/withholdings.md#monthlywithholding), [The payable to the government](../../../backend/crates/finance/docs/withholdings.md#the-payable-to-the-government), [Changing them](../../../backend/crates/finance/docs/withholdings.md#changing-them), [Undoing](../../../backend/crates/finance/docs/withholdings.md#undoing), [Documents](../../../backend/crates/finance/docs/documents.md), [fiscal invoices](../../../backend/crates/fiscal/docs/invoices.md), [Audit](../../../backend/crates/finance/docs/integration.md#audit).

## Provenance

The first version (spec `build/po-withholding-competence` @ 49b7a4c3, ADR 0028 with Amendments 1 and 2, the code at 8bf0d96d, every gate approved on 2026-11-19) was never pushed and is lost; the user said on 2026-11-25 "não tenho mais acesso, pode refazer". This spec is rebuilt only from what survived: [decisions.md](../../delivery/decisions.md) (2026-11-18 ~14:10, ~15:20; 2026-11-19 ~04:35, ~07:20), the [board](../../delivery/board.md) rows of 2026-11-18 14:25 to 2026-11-19 13:58, and the [delivery log](../../delivery/log/2026-11-19-withholding-competence.md). Each rule below says who decided it.

| Mark | Meaning |
|---|---|
| **U** | decided by the user (2026-11-18 ~14:10 spec, ~15:20 decision) |
| **T?** | decided by the lost team while the user slept; built and approved, but waits for the user's confirmation (Q-1, Q-2) |
| **A1?** | ADR 0028 Amendment 1 (team, 2026-11-18 15:45), never confirmed by the user (Q-3) |
| **?** | the record is silent: an open question, not a rule |

## Problem

The financial clerk pays the Funrural withheld on grain purchases once a month (the DARF), and the accountant declares it by the month the producer's NF was issued. Today `finance` puts each purchase's withheld amount in the month of the purchase's date (`purchased_on`), so a purchase of late September whose NF was issued in October lands in September's payable, and the system's month doesn't match the accountant's DARF. Most producers' NFs are attached as PDFs whose issue date nobody typed; only 3 invoices are imported in `fiscal`. Real case (company data, 2026-11): after the competences are fixed, 10/2026 is R$ 18.766,60 and 09/2026 is R$ 25.679,94, of which R$ 197,21 was paid above what September owes.

## Decisions

| # | Topic | Decision | By |
|---|---|---|---|
| D-1 | Competence | a purchase's withholdings count in the month of its competence, not of `purchased_on` | U |
| D-2 | Resolution order | (a) `issued_on` of a received fiscal invoice linked to the purchase; (b) the YYMM of a valid NF-e access key (44 digits) of a nota fiscal document linked to the purchase's producer payable: its typed `access_key`, or a 44-digit key in the original file name; (c) `purchased_on`. `competence_source` says which one (`access_key` added for (b)) | U (Change 1, ~15:20) |
| D-3 | A document's typed issue date | Amendment 1 put it between (a) and (b) ("fiscal issued_on > document issued_on > validated access key > purchased_on") | A1? (Q-3) |
| D-4 | Several NFs in different months | the earliest month, with a warning | U (Q-1 a) |
| D-5 | Which date | the NF's issue date, never the date it was typed, uploaded, or imported | U (Q-2) |
| D-6 | Third source | the finance documents (nota fiscal attached to the payable) are a source | U (C-1) |
| D-7 | A link that would move a paid month | the link is never refused: the move is held and the competence shows as pending | U (C-2) |
| D-8 | Guards | paid months are guarded both ways (a withholding leaving or entering a paid month), only on competence moves; a new purchase or a pricing still grows a paid month as today (purchase-tax-withholding AC-23) | U (spec ~14:10, C-3) |
| D-9 | Forced move | only the owner, with a note kept in the audit; a forced move may leave a month's payable below what was paid on it ("pago a mais"), which is left as it is: no refund, no move to another month | U (spec, Q-3, C-4) |
| D-10 | Overpaid | only on the monthly withheld-tax payables, and only through the owner's forced move | U (C-4) |
| D-11 | Recompute | `POST /purchase-withholdings/recompute-competence`, owner only, dry run first, then apply; the assistant cannot run it | U (spec, C-5) |
| D-12 | Production | the recompute runs on production data only after the user's explicit "pode aplicar" on the dry-run result; the two NFs of one producer may be linked before the dry run | U (~15:20 notes) |
| D-13 | Deploy | no competence moves on deploy: the replay of fiscal snapshots at startup never recomputes; only the owner's recompute sweeps history | T? (Q-1) |
| D-14 | A paid month emptied | a move that would leave an already paid month's payable with no withholding is refused, even forced (`withholding_month_emptied`); the dry run shows it as `emptying_settled_month` | T? (Q-2) |
| D-15 | Guard granularity | the leaving guard is checked per month on the sum of everything leaving it in the run, not per purchase (without it the reference totals are unreachable) | team, to meet the user's reference totals (Change 2); found by the lost Code Review and QA |

The 20/11/2026 DARF was paid with the accountant's figure, independently of this feature (user, ~15:20).

## Slices

| Slice | Delivers | State |
|---|---|---|
| 4a | stored competence with its source; new and changed purchases and NF links resolve it live (unpaid months only); held moves shown as pending; the purchase and the withheld list show it | ready; Q-1, Q-3, Q-4, Q-5 are built on the default each states until answered |
| 4b | owner's recompute: dry run, apply, forced apply with note; reference totals | ready; Q-2 is built on its default until answered |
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

- **AC-1** (U) Given the Funrural at 1,63% due on day 20, and a priced purchase of 28/09/2026 withholding R$ 489,00, linked in `fiscal` to a received invoice issued on 02/10/2026, then the purchase's competence is 10/2026 with source `fiscal_invoice`, the R$ 489,00 count in `Funrural retido em 10/2026` (due 20/11/2026), and nothing in 09/2026 (R-1, R-3).
- **AC-2** (U) Given a purchase without a fiscal invoice whose producer payable has a nota fiscal document (a PDF with no issue date) whose access key holds AAMM `2610`, then its competence is 10/2026 with source `access_key`; the same when the key isn't typed and the document's original file name holds that 44-digit key (R-1).
- **AC-3** (U) Given a 44-digit sequence that isn't a valid NF-e access key (check digit, or not model 55), then it is ignored and the next source is used; the recompute's dry run lists it among the ignored keys (R-1, R-2).
- **AC-4** (U) Given a purchase of 28/09/2026 with no linked NF of any source, then its competence is 09/2026 with source `purchased_on`, as today (R-1).
- **AC-5** (U) Given a purchase linked to two received invoices issued on 28/09/2026 and 03/10/2026, then its competence is 09/2026 and it carries the warning "Esta compra tem notas fiscais de meses diferentes (09/2026 e 10/2026). A competência usa a mais antiga." (proposed text); the earliest is taken among the notes of the first source that gives a month (R-1).
- **AC-6** (U) Given an NF issued on 30/09/2026 and imported or attached on 05/10/2026, then the competence is 09/2026: the issue date counts, never the upload or import date (R-1).
- **AC-7** (U) Given a priced purchase in 09/2026 whose September and October payables have no settlement, when a clerk links it to a received invoice issued in October (or attaches to its payable a nota fiscal with an October key, or removes the only October note), then its withholdings move in that transaction: September's payable shrinks by the amount (removed when it reaches 0 with no settlement) and October's grows, or is created with the tax's current payee and due day (R-1, R-3).
- **AC-8** (U) Given September's Funrural payable paid in full, when a clerk links a September purchase to an October note, then the link is accepted, the purchase's withholdings stay in September, and the purchase shows competence pending for 10/2026 ("Competência pendente: a nota é de 10/2026, mas 09/2026 já foi pago. Só o dono pode mover."; proposed text) (R-1).
- **AC-9** (U, threshold: Q-4) Given October's Funrural payable already paid, when a September purchase is linked to an October note, then the move is held the same way: competence stays 09/2026, pending 10/2026 (R-1).
- **AC-10** (U) Given September's payable paid in full, when a new purchase is registered whose NF is of September, or a September purchase is priced later, then September's payable grows as in purchase-tax-withholding AC-23: the guards apply only to moves (R-1).
- **AC-11** (U) Given a purchase registered unpriced and linked to an October note, when it is priced, then its amounts go to the October payable (R-1).
- **AC-12** (existing rule, now by competence) Given a purchase whose competence is 10/2026, when it is canceled, or its taxes change, then the 10/2026 payable shrinks or grows by the rules of Changing them and Undoing; a `Reverted` withholding never moves ([Undoing](../../../backend/crates/finance/docs/withholdings.md#undoing)).
- **AC-13** A purchase carries `competence` (the month), `competence_source` (`fiscal_invoice`, `access_key`, `purchased_on`), `competence_pending` (the resolved month while a move is held, else `null`) and `competence_warnings`; the screens show the source as "Nota fiscal no sistema", "Chave de acesso da nota anexada" and "Data da compra" (proposed texts); each row of `GET /purchase-withholdings` adds `competence` and `competence_source` (R-1, [Routes](../../../backend/crates/finance/docs/withholdings.md#routes)).
- **AC-14** (T?, Q-1) Given the release reaches production, then no withholding changes month and no payable changes: every existing purchase's competence is the month its withholdings are in now (its `purchased_on`), with source `purchased_on`; the startup replay of the fiscal snapshots never recomputes; only the owner's recompute moves history ([production data](../../../backend/docs/production-data.md)).

### Slice 4b: the owner's recompute

- **AC-15** (U) Given an owner, when he calls `POST /purchase-withholdings/recompute-competence` as a dry run, then nothing is written and the answer lists, per purchase whose resolved competence differs from the stored one: the current and the resolved month, the source, the warnings, the ignored keys, the amounts per tax and the outcome (moves; held because the month left would fall below what was paid on it; held because the month entered is paid; `emptying_settled_month`); and per tax and month: the payable's total before and after, what was paid, and what would be paid above the total (R-2).
- **AC-16** (U) Given that dry run, when the owner applies it without force, then every move not held is applied in one transaction, all or nothing; held ones stay pending; a guarded month never falls below what was paid on it (R-2).
- **AC-17** (U) Given held moves out of a paid month, when the owner applies with force and a note (required: 422 `invalid` on `note`, "Informe o motivo para mover meses já pagos.", proposed), then they move; the month's payable total may fall below what was paid, shows the difference as paid above the total, and stays as it is; the note is in the audit record of the run (R-2, [Audit](../../../backend/crates/finance/docs/integration.md#audit)).
- **AC-18** (T?, Q-2) Given a paid month whose every withholding would leave, when the owner applies, even with force, then 422 `withholding_month_emptied` ("O {imposto} de {mm/aaaa} já foi pago e ficaria sem nenhuma retenção. Acerte com o contador antes de mover.", proposed) and nothing is written (R-2).
- **AC-19** (D-15, needed by the user's AC-20) The leaving guard of a month counts every withholding leaving it in the same run together: a month whose total stays at or above what was paid after all its moves is not held, even when one purchase alone would look like it.
- **AC-20** (U, reference) Given the company's data as of 2026-11-18 with the two NFs of one producer linked, when the owner runs the dry run and then applies with force, then the Funrural payable of 10/2026 totals R$ 18.766,60 and that of 09/2026 R$ 25.679,94, with R$ 197,21 paid above the total. Test fixtures rebuild these totals without producer names.
- **AC-21** (U) Given a member that is not the owner (whatever his permissions), or an integration key, then the route answers 403; the assistant has no operation for it, not even the dry run (R-2).
- **AC-22** (U) In production, the apply runs only after the user's explicit "pode aplicar" on that dry run's result (D-12; operational, not code).

## Out of scope

- The owner's screen (slice 4c), and suggestions of which NF to link to a purchase (the lost build kept `link_suggestions` empty).
- Refunding or compensating what was paid above a month's total: the accountant does it (D-9).
- Reading the competence of withholdings on sales (#41), or of anything but grain purchases.
- An audit flag for forced mode beyond the run's note (security Info from the lost review: backlog candidate).

## Open questions

| # | Question | Options | Recommendation | Blocks |
|---|---|---|---|---|
| Q-1 | Confirm D-13: on deploy no competence moves by itself; after deploy, a clerk's new link moves only between unpaid months; history moves only through the owner's dry run and "pode aplicar" | (a) confirm; (b) recompute automatically on deploy | (a): it follows the user's own "pode aplicar" rule | AC-14 (built on (a)) |
| Q-2 | Confirm D-14: emptying an already paid month is refused even forced | (a) refuse (`withholding_month_emptied`); (b) allow, keeping a payable of R$ 0,00 marked as paid above (needs a schema change to installments) | (a): doesn't affect the reference case; (b) can come later without losing data | AC-18 (built on (a)) |
| Q-3 | Amendment 1 added the document's typed issue date as a source between the fiscal invoice and the access key; the user's order had three sources | (a) four sources as Amendment 1 (what was built and reached the reference totals); (b) the user's three | (a): a typed date is as precise as the key and was validated on the reference flow | D-2/D-3 (built on (b), the user's order, until answered) |
| Q-4 | What makes a month "paid" for the guard on a move entering it | (a) its payable has any settlement; (b) only paid in full | (a): any DARF already paid means a move changes what was declared | AC-9 (built on (a)) |
| Q-5 | The withheld-amounts list (`GET /purchase-withholdings?from=&to=`) filters by `purchased_on`; should the period follow the competence | (a) by competence (matches the DARF); (b) keep `purchased_on`, competence only as a column | (a) | AC-13 (kept as today, (b), until answered) |

## Notes for the team

- "Linked" means: for (a), a received invoice in `fiscal` with operation `Purchase(id)`, active (`fiscal_notes`); for (b), a nota fiscal document with a visible link to the purchase's producer payable (documents link to titles, not to purchases).
- `FiscalNoteChanged` carries no `issued_on` today (`shared_kernel/docs/events.md`) and its replay is not marked: ADR 0028 adds both (additive). Names of fields and enum values follow ADR 0028; this spec's names are the product's.
- The lost build stored the competence (migrations M-A to M-D, additive), with `NOT NULL` on the new column only in the following release (two-release rollout), and `force_shrink` on the month's payable for the forced move.
