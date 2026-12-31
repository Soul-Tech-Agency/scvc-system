# Withholding competence by NF (Funrural), #26 slice 4

**Status:** ready (rebuilt 2026-11-25, aligned with ADR 0028 Deltas 1 and 2; the user answered F-1 to F-10 on 2026-11-25; one detail, Q-7, is built on its default; Funrural L-2 folded in on 2026-11-27) · **Modules:** `finance` (writes), `fiscal` (its received invoices and `FiscalNoteChanged`, read through finance's `fiscal_notes` projection), `shared_kernel` (event fields), `mcp` (no route; previews of links show the move) · **Company kinds:** `Farm`, `GrainMerchant` (as #26) · **Parent:** [purchase-tax-withholding](purchase-tax-withholding.md) (slices 1 to 3) · **Architecture:** [ADR 0028](../../adr/0028-withholding-competence.md) with Deltas 1 and 2

Rules: [finance, Competence](../../../backend/crates/finance/docs/withholdings.md#competence), [MonthlyWithholding](../../../backend/crates/finance/docs/withholdings.md#monthlywithholding), [The payable to the government](../../../backend/crates/finance/docs/withholdings.md#the-payable-to-the-government), [Changing them](../../../backend/crates/finance/docs/withholdings.md#changing-them), [Undoing](../../../backend/crates/finance/docs/withholdings.md#undoing), [Documents](../../../backend/crates/finance/docs/documents.md), [fiscal invoices](../../../backend/crates/fiscal/docs/invoices.md), [Audit](../../../backend/crates/finance/docs/integration.md#audit).

## Provenance

The first version (spec `build/po-withholding-competence` @ 49b7a4c3, ADR 0028 with Amendments 1 and 2, the code at 8bf0d96d, every gate approved on 2026-11-19) was never pushed and is lost; the user said on 2026-11-25 "não tenho mais acesso, pode refazer". This spec is rebuilt from what survived: [decisions.md](../../delivery/decisions.md) (2026-11-18 ~14:10, ~15:20; 2026-11-19 ~04:35, ~07:20), the [board](../../delivery/board.md) rows of 2026-11-18 14:25 to 2026-11-19 13:58, and the [delivery log](../../delivery/log/2026-11-19-withholding-competence.md). It was then aligned with ADR 0028 Deltas 1 and 2 (2026-11-25, after Code Review, DBA and Security reviews), and the user's answers F-1 to F-10 (2026-11-25) were folded in. The user's decisions of 2026-11-26 (net withheld total, D-10, D-12, D-13) and 2026-11-27 (Funrural L-2: every purchase leaving a paid month is held, text "Mantida no mês já pago"; Q-8 answered (b): the leaving guard is all or nothing per month in every mode) followed. Each rule below says who decided it.

| Mark | Meaning |
|---|---|
| **U** | decided by the user on 2026-11-18 (~14:10 spec, ~15:20 decision) |
| **U2** | decided or confirmed by the user on 2026-11-25 (answers F-1 to F-10) |
| **ADR** | precision from ADR 0028 Deltas 1 and 2 (2026-11-25), within the user's decisions |

## Problem

The financial clerk pays the Funrural withheld on grain purchases once a month (the DARF), and the accountant declares it by the month the producer's NF was issued. Today `finance` puts each purchase's withheld amount in the month of the purchase's date (`purchased_on`). So a purchase of late September whose NF was issued in October lands in September's payable, and the system's month doesn't match the accountant's DARF. Most producers' NFs are attached as PDFs whose issue date nobody typed; only 3 invoices are imported in `fiscal`. Real case (company data, 2026-11): two September purchases (R$ 101,30 and R$ 83,10, R$ 184,40 in all) have October NFs, so the accountant's 10/2026 is R$ 17.424,50 against the system's R$ 17.240,10. But September (R$ 23.418,25) was already paid in full, with those two purchases' tax on its guide; moving them would leave September R$ 184,40 below what was paid. Since 2026-11-27 (user, L-2) they stay in September, shown as "Mantida no mês já pago" with 10/2026 pending (D-13, AC-20).

## Decisions

| # | Topic | Decision | By |
|---|---|---|---|
| D-1 | Competence | a purchase's withholdings count in the month of its competence, not of `purchased_on`; the competence is per purchase (all its taxes together) | U; ADR |
| D-2 | Resolution order | (a) the `issued_on` of the active received fiscal invoices linked to the purchase, or to its producer payable (`title_id`: the same NF reached through the account); (b) the AAMM of a valid NF-e access key of a nota fiscal document linked to the purchase's producer payable: its typed `access_key`, or a key in the original file name; (c) the typed issue date of such a document, only for a document without a key; (d) `purchased_on`. `competence_source` says which one: `fiscal_invoice`, `access_key`, `document`, `purchased_on` | U (Change 1); (c) and its place: U2 (F-3) |
| D-3 | Why the key comes before a typed date | the key comes from SEFAZ; a typing error in the date must not override it | U2 (F-3) |
| D-4 | Several NFs in different months | the earliest month, with a warning | U (Q-1 a) |
| D-5 | Which date | the NF's issue date, never the date it was typed, uploaded, or imported | U (Q-2) |
| D-6 | Third source | the finance documents (a nota fiscal attached to the payable) are a source | U (C-1) |
| D-7 | A link that would move a paid month | the link is never refused: the move is held and the competence shows as pending | U (C-2) |
| D-8 | Guards | paid months are guarded both ways (a withholding leaving or entering a paid month), only on competence moves; a new purchase or a pricing still grows a paid month as today (purchase-tax-withholding AC-23) | U (spec ~14:10, C-3) |
| D-9 | Paid month | a month is paid when its payable has a settled sum above 0, net of reversals (a month whose settlements were all reversed is not paid; funrural-due-date.md DD-9) | U2 (F-4) |
| D-10 | Forced move | only the owner, with a note kept in the audit; a forced move never leaves a paid month's net withheld total (reversals included) at 0 or below what was paid for it (see D-13) | U (spec, Q-3, C-4); U (2026-11-26) |
| D-11 | The payable after a forced move | the month's payable keeps the amount paid; the screens show the month's withheld total and the "pago a mais" beside it. Since D-13, a move never leaves a paid month below what was paid, so a move's "pago a mais" is always R$ 0,00 | U2 (F-7 a); U (2026-11-26) |
| D-12 | Overpaid | a competence move, forced or not, never creates one (D-13) | U (C-4); U (2026-11-26) |
| D-13 | A paid month emptied or left below what was paid | a month is judged by its net withheld total (reversals included); a move that would leave a paid month's net at 0 or less (`emptying_settled_month`) or below what was paid for it (`held_leaving_settled`) is never made, even forced; a forced apply makes every other move and leaves only those purchases pending. Every purchase leaving such a month is held, not the fewest that would keep it at what was paid, because their tax was already paid on that month's guide (rejected: holding a minimal subset). `held_leaving_settled` reads "Mantida no mês já pago" | U2 (F-2 confirmed, F-8); U (2026-11-26); U (2026-11-27, L-2) |
| D-14 | Recompute | `POST /purchase-withholdings/recompute-competence`, owner only, dry run first, then apply; the assistant cannot run it | U (spec, C-5) |
| D-15 | Production | the recompute runs on production data only after the user's explicit "pode aplicar" on the dry-run result; the two NFs of one producer may be linked before the dry run | U (~15:20 notes) |
| D-16 | Deploy | no money moves on deploy: the startup replay of fiscal snapshots only marks the purchases whose month would change (pending `awaiting_recompute`); only the owner's recompute moves history | U2 (F-1 confirmed); marking: ADR |
| D-17 | Guard granularity | the leaving guard is checked per month on the sum of everything leaving it, all or nothing: when the leavers together would leave a paid month's net at 0 or below what was paid, every one of them is held ("Mantida no mês já pago"); otherwise all of them move. The same in every mode (live, unforced and forced recompute; since 2026-12-28 only forced: without force nothing leaves a month with anything paid), and the result never depends on the order of checking (rejected: one pass that moves what fits) | team, to meet the user's reference totals (Change 2); all or nothing: U (2026-11-27, Q-8 b) |
| D-18 | Plausibility | a note's month counts only from the purchase's month − 12 to the current month (Brasília); outside that, the note is ignored (`out_of_range`) and the next source is used | U2 (F-9) |
| D-19 | The withheld-amounts list | its period filters by competence by default | U2 (F-5) |
| D-20 | `NOT NULL` | the competence becomes `NOT NULL` in release N+1 | U2 (F-6) |
| D-21 | Installments that block a move | outcome `held_installments` for a forced move out of a paid month whose installments can't be reduced, and, without force, for a move out of an unpaid month whose installments can't take it (out of a paid month without force it is `held_leaving_settled`); approved text, both cases: "As parcelas da conta de {mm/aaaa} não permitem mover sem ajuste. Acerte as parcelas e simule de novo." | ADR; text: U2 (F-10); unpaid months: U (2026-11-27) |

The 20/11/2026 DARF was paid with the accountant's figure, independently of this feature (user, ~15:20).

## Slices

| Slice | Delivers | State |
|---|---|---|
| 4a | stored competence with its source; new and changed purchases and NF links resolve it live (unpaid months only); held moves shown as pending; the purchase, the withheld list (by competence) and the export show it | ready (Q-7 built on its default) |
| 4b | owner's recompute: dry run, apply, forced apply with a note; reference totals | ready |
| 4c | the owner's screen for the dry run and the apply; the month's withheld total and "pago a mais" on the payable | idea: needs `ux-ui-designer`; until then the owner uses the API |

## User stories

- As a financial clerk, I want each purchase's Funrural counted in the month its NF was issued, so that the month's payable matches the DARF the accountant computes.
- As a financial clerk, I want the system to use the NF I attached as a PDF even when its issue date is empty, by reading the month in its access key, so that I don't retype every note.
- As a financial clerk, I want to see why a purchase is in a month (NF in fiscal, access key, typed date, or the purchase date) and when it has notes in different months, so that I can check it with the accountant.
- As an owner, I want a month already paid to the government never to change by itself, so that what I paid stays matched to what the system shows.
- As an owner, I want to simulate the correction of the past months before applying it, so that I see every move and the new totals per month first.
- As an owner, I want to force a move out of a paid month, with a note, so that the months match the accountant whenever the paid month stays at or above what was paid; a purchase whose tax was already paid on that month's guide stays there ("Mantida no mês já pago").

## Acceptance criteria

References: R-1 = [Competence](../../../backend/crates/finance/docs/withholdings.md#competence), R-2 = [Recompute](../../../backend/crates/finance/docs/withholdings.md#recompute), R-3 = [The payable to the government](../../../backend/crates/finance/docs/withholdings.md#the-payable-to-the-government).

### Slice 4a: live competence

- **AC-1** (U) Given the Funrural at 1,63% due on day 20, and a priced purchase of 28/09/2026 withholding R$ 489,00, linked in `fiscal` to a received invoice issued on 02/10/2026 (linked to the purchase, or to its producer payable), then the purchase's competence is 10/2026 with source `fiscal_invoice`, the R$ 489,00 count in `Funrural retido em 10/2026` (due 19/11/2026: 20/11/2026 is a holiday and the tax moves to the previous business day, [funrural-due-date](funrural-due-date.md) AC-4), and nothing counts in 09/2026 (R-1, R-3).
- **AC-2** (U) Given a purchase without a fiscal invoice whose producer payable has a nota fiscal document (a PDF with no issue date) whose access key holds AAMM `2610`, then its competence is 10/2026 with source `access_key`. The same holds when the key isn't typed and the document's original file name holds that key as a run of exactly 44 digits (43, 45 or 48 digits give nothing; two runs give two notes) (R-1).
- **AC-2a** (U2, F-3) Given a document with the key AAMM `2610` and a typed issue date of 28/09/2026, then the competence is 10/2026 from `access_key`: the typed date doesn't override the key (R-1).
- **AC-2b** (U2, F-3) Given a purchase without a fiscal invoice whose producer payable has a nota fiscal document with no key (none typed, none in its file name) and a typed issue date of 02/10/2026, then its competence is 10/2026 with source `document` (R-1).
- **AC-3** (U; ADR) Given a note that can't be used, then it is ignored and the next source is used. A note can't be used when its key has a wrong check digit, is not model 55, or has a month outside 01 to 12; when a file-name key differs from the typed one; or when its month is out of range as in AC-3a. The recompute's dry run lists it in `ignored_notes` with its reason (`check_digit`, `model`, `month`, `conflicts_with_typed_key`, `out_of_range`), naming the document or invoice, never the file name (R-1, R-2).
- **AC-3a** (U2, F-9) Given a purchase of 28/09/2026 and today 25/11/2026, when its note's month is 08/2025 or 12/2026, then the note is ignored with `out_of_range`; months 09/2025 to 11/2026 count. The bounds apply to fiscal dates, keys and typed dates alike. The upper bound moves with the clock: a 12/2026 note becomes valid in December. Nothing re-resolves on the turn of a month, though, so the purchase keeps its month until a later trigger or the owner's recompute (the dry run always uses today's bounds) (R-1).
- **AC-4** (U) Given a purchase of 28/09/2026 with no usable NF of any source, then its competence is 09/2026 with source `purchased_on`, as today (R-1).
- **AC-5** (U) Given a purchase linked to two received invoices issued on 28/09/2026 and 03/10/2026, then its competence is 09/2026 and it carries the warning `notes_in_different_months` with both months, shown as "Esta compra tem notas fiscais de meses diferentes (09/2026 e 10/2026). A competência usa a mais antiga." (proposed text). The earliest is taken among the notes of the first source that gives a month (R-1).
- **AC-6** (U) Given an NF issued on 30/09/2026 and imported or attached on 05/10/2026, then the competence is 09/2026: the issue date counts, never the upload or import date (R-1).
- **AC-6a** (ADR) Given a purchase whose winning source would be `fiscal_invoice`, but one of its active linked fiscal notes has no issue date known yet in finance, then its competence stays, nothing moves and no pending is stored; the dry run shows `issue_date_unknown` (R-1, R-2).
- **AC-7** (U) Given a priced purchase in 09/2026 whose September and October payables have no settlement, when a clerk links it to a received invoice issued in October (or attaches to its payable a nota fiscal with an October key, or removes the only October note), then its withholdings move in that transaction. September's payable shrinks by the amount (and is removed when it reaches 0 with no settlement); October's grows, or is created with the tax's current payee and due day (R-1, R-3).
- **AC-8** (U) Given September's Funrural payable with a settlement, when a clerk links a September purchase to an October note and the move would take September's withheld total below what was paid, then the link is accepted and the purchase's withholdings stay in September. The purchase shows competence pending for 10/2026 with reason `held_leaving_settled`, labeled "Mantida no mês já pago" (U, 2026-11-27), with the detail "A nota é de 10/2026, mas o imposto desta compra já foi pago na guia de 09/2026." (proposed text). Not even the owner's forced apply moves it while the move would leave September below what was paid (D-13) (R-1).
- **AC-9** (U; U2, F-4) Given October's Funrural payable with any settlement, when a September purchase is linked to an October note, then the move is held the same way: competence stays 09/2026, pending 10/2026, reason `held_entering_settled` (R-1).
- **AC-9a** (U) Given a pending purchase, when a later change resolves it back to its stored month, then the pending is cleared (`pending_cleared` in the dry run) (R-1).
- **AC-10** (U) Given September's payable paid in full, when a new purchase is registered whose NF is of September, or a September purchase is priced later, then September's payable grows as in purchase-tax-withholding AC-23: the guards apply only to moves (R-1).
- **AC-11** (U; ADR) Given a purchase registered unpriced and linked to an October note, when it is priced, then its competence is resolved again (10/2026, any pending cleared) and its amounts are written straight into the October payable. This is a growth, not a move: no guard applies (as AC-10) and nothing passes through September. `register` resolves the same way (in practice `purchased_on`). If a move of that purchase commits meanwhile, the pricing answers 409 `conflict` (R-1).
- **AC-12** (existing rule, now by competence) Given a purchase whose competence is 10/2026, when it is canceled, or its taxes change, then the 10/2026 payable shrinks or grows by the rules of Changing them and Undoing; a `Reverted` withholding never moves ([Undoing](../../../backend/crates/finance/docs/withholdings.md#undoing)).
- **AC-12a** (ADR) Given a canceled purchase, or one with nothing counted, when its notes change (also through the startup replay), then its competence and source are updated with no money moved and no pending (`competence_only` in the dry run). Canceling a pending purchase clears its pending and moves nothing (R-1).
- **AC-13** (U; U2, F-5) A purchase carries:
  - `competence` (the month);
  - `competence_source` (`fiscal_invoice`, `access_key`, `document`, `purchased_on`), shown as "Nota fiscal no sistema", "Chave de acesso da nota anexada", "Data de emissão digitada na nota anexada" and "Data da compra" (proposed texts);
  - `competence_pending` (the resolved month while a move is held, else `null`) and `competence_pending_reason` (`held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`, `held_installments`, `awaiting_recompute`); `held_leaving_settled` is shown as "Mantida no mês já pago" (U, 2026-11-27);
  - `competence_warnings` (each a code with its months).

  `GET /purchase-withholdings?from=&to=` filters by competence by default (`period=purchased_on` keeps the old filter), and each row adds `competence`, `competence_source` and `competence_pending`. The data export adds to `financeiro/compras.csv` the columns "Competência", "Origem da competência" and "Competência pendente" (R-1, [Routes](../../../backend/crates/finance/docs/withholdings.md#routes)).
- **AC-14** (U2, F-1) Given the release reaches production, then no withholding changes month and no payable changes. Every existing purchase's competence is the month its withholdings are in now (its `purchased_on`), with source `purchased_on`. The startup replay of the fiscal snapshots moves nothing:
  - a priced purchase with counted amounts whose fiscal note now gives another month gets `competence_pending` with reason `awaiting_recompute` (pending badge, version bump, audit record with `replay: true`);
  - a canceled or nothing-counted purchase gets `competence_only`;
  - an unknown issue date changes nothing.

  Only the owner's recompute moves history (see Rollout notes; [production data](../../../backend/docs/production-data.md)).

### Slice 4b: the owner's recompute

- **AC-15** (U; ADR) Given an owner, when he calls `POST /purchase-withholdings/recompute-competence` with `mode: dry_run`, then nothing is written. The answer lists, per purchase whose resolved month differs from the stored one or that has a pending: the current and the resolved month, the source, the warnings, the amounts per tax, and the outcome (`move`, `forced_move`, `held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`, `held_installments`, `pending_cleared`, `competence_only`, `issue_date_unknown`). It also answers:
  - `ignored_notes`;
  - per tax and month: the withheld total and the payable before and after, what was paid, and the overpaid amount after;
  - a `plan_digest`;
  - a summary counting moves, forced, held, emptying, `held_installments`, `competence_only`, `issue_date_unknown` and `pending_cleared` (R-2).
- **AC-16** (U; ADR) Given that dry run, when the owner applies it (`mode: apply` with its `plan_digest`) without force, then every `move` is applied in one transaction, all or nothing. Held ones stay pending, and a guarded month's withheld total never falls below what was paid for it. When the data changed since the dry run, the answer is 409 `recompute_plan_changed` ("Os dados mudaram desde a simulação. Simule de novo antes de aplicar.") and nothing is written (R-2).
- **AC-16a** (ADR) Given an apply running, when a clerk updates, prices or undoes a purchase inside its scope, then that request waits up to 10 s and may answer 409 `conflict`. A document link (or a fiscal note change) made meanwhile is never refused: it is saved, and its purchases' competence is resolved a little later, retried until the apply ends. If those retries ever give up, the purchases keep their month and the next dry run shows them (R-1, R-2).
- **AC-17** (U; U2, F-7) Given held moves out of a paid month, when the owner applies with `force: true` and a `note`, then they move (`forced_move`) only when the month's net withheld total (reversals and the moves into it included) stays at or above what was paid for it. When the moves out of a paid month, taken together, would leave it below what was paid, every purchase leaving it stays, pending with `held_leaving_settled` ("Mantida no mês já pago"), never only the ones that don't fit (AC-19); a move never creates a "pago a mais" (D-13, D-17; U, 2026-11-27). The note is in the run's audit record. The `note` is required: without it, 422 `invalid` on `note`, "Informe o motivo para mover meses já pagos." (proposed) (R-2, [Audit](../../../backend/crates/finance/docs/integration.md#audit)).
- **AC-17a** (ADR; unpaid months: U, 2026-11-27; text: U2, F-10) `held_installments` has two cases, both shown with the approved text "As parcelas da conta de {mm/aaaa} não permitem mover sem ajuste. Acerte as parcelas e simule de novo.":
  - with force: given a forced move out of a paid month whose payable's open installments can't be reduced cleanly (an installment that would reach 0 has a settlement, reversed ones included, or is the only one), then that month's moves are held with outcome and pending reason `held_installments`;
  - without force: given a move out of an unpaid month (no settlement) whose installments can't take the shrink, then it is held with `held_installments`. Out of a paid month without force, a move the last installment can't take is held with `held_leaving_settled` instead (AC-19).

  The rest of the run goes on; the owner fixes the installments by hand and runs again (R-2).
- **AC-18** (U2, F-2 and F-8) Given a paid month whose every withholding would leave, when the owner applies with force, then every other move of the plan is applied. Only the purchases that would empty that month stay where they are, pending with reason `emptying_settled_month`, shown as "O {imposto} de {mm/aaaa} já foi pago e ficaria sem nenhuma retenção. Acerte com o contador antes de mover." (proposed). Without force, those moves are held too (R-2).
- **AC-19** (D-17; U, 2026-11-27, Q-8 b; **since U, 2026-12-28, only for the forced recompute**: without force, every purchase leaving a month with anything paid is held, R$ 8,00 alone included, and the answer carries the difference in `held_difference`) The leaving guard of a paid month is all or nothing, in every mode (a live link, an unforced or a forced recompute). Given September's Funrural withheld total R$ 100,00 with R$ 90,00 paid, and two September purchases of R$ 8,00 and R$ 5,00 linked to October notes, when their moves are resolved, then both are held with `held_leaving_settled` ("Mantida no mês já pago"), because together they would leave September at R$ 87,00, below what was paid; neither moves, though R$ 8,00 alone would fit. Given instead only the R$ 8,00 purchase leaving, then it moves (R$ 92,00 ≥ R$ 90,00) when September's last installment can take it. When it can't, without force it is held with `held_leaving_settled` (September is paid); with force it moves, or is held with `held_installments` when the installments can't be reduced (AC-17a). The outcome is the same whatever order the purchases are checked in (R-1, R-2).
- **AC-20** (U, reference; U, 2026-11-27, L-2) Given the company's data as of 2026-11-18 with the two NFs of one producer linked: September's Funrural withheld total is R$ 23.418,25, paid in full, and two September purchases of R$ 101,30 and R$ 83,10 (R$ 184,40) are linked to October notes; October's withheld total is R$ 17.240,10 with no settlement. When the owner runs the dry run and then applies with force and a note, then:
  - both purchases are held with outcome and pending reason `held_leaving_settled`, shown as "Mantida no mês já pago": moving them would leave September R$ 184,40 below what was paid, and their tax was already paid on September's guide;
  - September stays at R$ 23.418,25 withheld, its payable at R$ 23.418,25 (= paid), "pago a mais" R$ 0,00, no change;
  - October stays at R$ 17.240,10, withheld and payable;
  - both purchases keep competence 09/2026 and show competence pending 10/2026;
  - no money moves (R-2; [Moves](../../../backend/crates/finance/docs/withholdings.md#moves)).

  The accountant's 10/2026 figure (R$ 17.424,50 = R$ 17.240,10 + R$ 184,40) is therefore not what the system shows for October; reconciling the two is outside this feature.

  Test fixtures rebuild these totals without producer names.
- **AC-21** (U) Given a member that is not the owner (whatever his permissions), an integration key, or an owner through the assistant, then the route answers 403. The assistant has no operation for it, not even the dry run. Its link and purchase-update previews show whether the link moves the withholding or leaves it pending ("Move o Funrural de 09/2026 para 10/2026", proposed) (R-2).
- **AC-22** (U) In production, the apply runs only after the user's explicit "pode aplicar" on that dry run's result (D-15; operational, not code).

## Out of scope

- The owner's screen (slice 4c), and suggestions of which NF to link to a purchase (`link_suggestions` stays an empty, reserved field).
- Refunding or compensating what was paid above a month's total: the accountant does it (D-10).
- Checking that a key's issuer is the producer or the company (rejected with F-9).
- Reading the competence of withholdings on sales (#41), or of anything but grain purchases.

## Open questions

| # | Question | Options | Recommendation | Blocks |
|---|---|---|---|---|
| Q-7 | F-3 lets a typed issue date count "only for notes without a key". Does a document whose key is present but ignored (wrong check digit, out of range) count as "without a key"? | (a) no: a document with any key never uses its typed date; (b) yes: when its key is ignored, its typed date may count | (a): a broken key is a sign the typing is unreliable, and it follows the reason of F-3 | AC-2b's edge case (built on (a)) |
## Rollout notes (tell the user before the deploy)

- **Deploy condition:** stop the old container, then start the new one, with no overlap (turn off EasyPanel's zero-downtime overlap for this deploy). Then no old process writes purchases while new links can move months. If an overlap still happens, the purchases the old process writes go to their `purchased_on` month, and the dry run shows any that need a move.
- **First restart after the release:** the replay of the fiscal notes marks, without moving any money, the priced purchases whose fiscal note gives another month. They show the "competência pendente" badge (reason `awaiting_recompute`), and each gets a version change and an audit record. This is expected, not an error: the owner's dry run lists them, and they move only after the user's "pode aplicar".
- **Release N is forward-fix only:** once a month has moved, going back to the old version is unsafe.
- **Release N+1:** the competence becomes `NOT NULL` (F-6), after a migration that proves no purchase lacks it.
- **The production recompute** runs only after the user's "pode aplicar" on the dry run (D-15).

## Notes for the team

- "Linked" means:
  - for (a), an active received invoice in `fiscal_notes` with operation `purchase` and the purchase's id, or with `title_id` = the purchase's producer payable;
  - for (b) and (c), a nota fiscal document with a visible link to the purchase's producer payable (documents link to titles, not to purchases).
- `FiscalNoteChanged` gains `issued_on` and `replay` (ADR 0028 D6, slice K). Finance gains a `WithholdingCompetenceStale` event: links and fiscal changes that meet a running apply (or a busy lock) are resolved by its subscriber, retried with backoff (Delta 2 §2).
- Register and pricing never move: they write into the resolved month. Moves happen only in the documents write, the two finance subscribers, and the route (Delta 2 §1).
- **Contract changes from the user's answers** (ADR 0028 to follow):
  - F-3 makes `document` a written source, third in the order;
  - F-5 makes `period=competence` the list's default;
  - F-7 picks option (a), so the payable never drops below what was paid, and no CHECK changes;
  - F-8 means a forced apply no longer answers 422 `withholding_month_emptied` for the whole call; that code is retired before release.
- Migrations M-A to M-D are additive; M-E (`NOT NULL`) goes in N+1. The route's scope is capped at 5.000 purchases (422 `recompute_too_large`); the body and answer are in the ADR's OpenAPI fragment.
