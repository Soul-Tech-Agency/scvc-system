# Taxes withheld on purchases (Funrural and others)

A grain merchant's feature on the screens: see `docs/company-kinds.md`.

The company withholds some taxes from what it pays a producer for his grain (the Funrural, when the producer contributes on the sale: "retenção na nota") and pays them to the government itself, once a month (the DARF). When the producer contributes on his payroll ("na folha"), the company withholds nothing, of any part: he pays it himself. Spec: `docs/product/features/purchase-tax-withholding.md` and, for the competence month, `docs/product/features/withholding-competence-by-nf.md`, for the guide's due date, `docs/product/features/funrural-due-date.md`, and, for more than one guide in a month and what leaves one by reversal, `docs/product/features/withholding-guides-history.md` (at the repository root).

## Entities

### WithholdingTax

A tax the company withholds, in its registry.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required (e.g., `Funrural`); unique within the company among taxes not removed |
| rate | `i32` | hundredths of a percent (1,63% is `163`); from 1 to 10_000; the API takes and answers a decimal string with up to 2 places (`"1.63"`) |
| withheld_by_default | `bool` | whether a producer without a setting of his own has it withheld |
| active | `bool` | an inactive tax is never added to a purchase, on `register` or `update`; purchases that already have it keep it, also through an update (see Changing them) |
| payee_id | `Uuid` | who the company pays it to: a partner of the company (`PartnerDirectory`), e.g., the Receita Federal registered as a partner |
| due_day | `i16` | from 1 to 31: the day of the month after the competence month the month's payable is due (e.g., 20: competence 11/2026 is due on 20/12/2026; see The due date) |
| due_day_adjustment | `DueDayAdjustment` | what happens when that day is not a business day: `previous_business_day` (default, also for the taxes that exist at the release) or `none` (user, 2026-11-27: a setting, not hard-coded, until the accountant confirms the rule) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### ProducerWithholding

A producer's own setting for a tax, set by hand, overriding the tax's `withheld_by_default` (e.g., the Funrural not withheld for a producer who contributes on his payroll). There is no year: it holds until changed.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| producer_id | `Uuid` | a partner of the company (`PartnerDirectory`); no type is required |
| tax_id | `Uuid` | a tax of the company, not removed |
| withheld | `bool` | |

Without a setting, the tax's `withheld_by_default` holds. Nothing else decides it: not the producer's document (CPF or CNPJ), and not a contract.

**Open with the accountant (A1, 2026-11-27; finance Pending 1):** when the Funrural is not withheld. The accountant confirms whether a producer who opted for payroll ("na folha", nothing of the 1.63% withheld) still has the SENAR withheld by the buyer; whether a legal-entity producer (CNPJ) never has withholding; and other cases (court order, export). PO recommendation if the SENAR stays due: register "SENAR" as a second tax in the existing registry, with no new work. Nothing changes until the answer: the setting above stays by hand.

### PurchaseWithholding

A tax withheld on one purchase. Exists only inside a `Purchase` (see Purchase in `docs/purchases-sales-withdrawals.md`).

| Field | Type | Rules |
|---|---|---|
| tax_id | `Uuid` | the tax |
| name | `String` | the tax's name, copied when chosen |
| rate | `i32` | the tax's rate, copied when chosen: a later change of the tax's rate never changes it |
| amount | `Option<i64>` | cents; `None` while the purchase is unpriced |
| status | `WithholdingStatus` | `Withheld` (it counts in its month's payable once priced), `Canceled` (it left its month's payable), or `Reverted` (its purchase was canceled after its month was paid with it: the amount stays in that payable; see Undoing) |
| guide_title_id | `Option<Uuid>` | the guide the amount is on, for a month with more than one (#155). `None`: the month's first one not removed. Written only for a guide that isn't the month's first; no month has one before the second guide is written |

### MonthlyWithholding

What the company owes the government for one tax in one month: the payable that the month's purchases grow.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| tax_id | `Uuid` | |
| month | `NaiveDate` | the first day of its purchases' competence month (see Competence); unique with `company_id` and `tax_id` |
| payee_id | `Uuid` | the tax's payee, copied when the month is created |
| due_on | `NaiveDate` | computed from the tax's `due_day` and `due_day_adjustment` when the month is created (see The due date), and again only when the tax's setting changes (see Changing the setting); the clerk may still move the payable's date by hand while it has no settlement |

### Value objects

- `WithholdingStatus`: `Withheld`, `Canceled`, or `Reverted`. Stored as `withheld` / `canceled` / `reverted`.
- `DueDayAdjustment`: `None` or `PreviousBusinessDay`. Stored as `none` / `previous_business_day`; the API takes and answers the same strings (names proposed, user 2026-11-27 decided the two options). Shown as "Manter o dia, mesmo sem expediente" and "Antecipar para o dia útil anterior" (proposed).

## Withholding on a purchase

- **Which taxes:** the purchase `register` request may name them (`withholding_tax_ids`, possibly empty); without it, the purchase takes the producer's: every active tax his `ProducerWithholding` says is withheld or, without a setting, whose `withheld_by_default` is true. A named tax inactive or removed is `DomainError::Rule` with code `withholding_tax_inactive`; one named twice is `invalid` on `withholding_tax_ids`. The names and rates are copied when they are chosen.
- **The base:** the purchase's gross value, the sum of its items' values (sacas × price per saca, the adicional included).
- **Each amount:** `gross × rate / 10_000`, computed in `i128` and rounded half up to the cent, for each tax on its own, never on another tax's amount. They are computed when the purchase is priced (at once, or later through `purchase update`), with the copied rates.
- **The net value:** the gross minus the amounts. The rates of one purchase together must stay below 100% (`invalid` on `withholding_tax_ids`, "Os impostos retidos somam 100% ou mais do valor da compra."). Rounding per tax can still make the amounts reach the gross on a tiny purchase, so the amounts, as rounded, must stay below the gross (`invalid` on `withholding_tax_ids`, "Os impostos retidos não podem somar o valor total da compra."), checked when the purchase is registered, when it is priced later, and when its taxes change. A purchase whose gross rounds to 0 withholds 0 and has no payable, as a purchase of value 0 without taxes.
- **The producer's payable** is the net value (see Titles in `docs/stock-and-pricing.md`); installments given with the purchase must add up to the net (`installments_total_mismatch`).
- **The purchase's value** stays the gross: the grain costs the company the gross, and the contract's margin is gross. The withheld amounts are the producer's contribution, which the company collects and pays.
- **The month's payable:** once the purchase is priced, each amount is added to its tax's `MonthlyWithholding` of the purchase's competence month, in the same transaction (see Competence and The payable to the government). Changing them and Undoing act on that month.

### The producer's note

A purchase answers whether it has the producer's note (`producer_note`; user, 2026-12-29): already here, still to come, or none. A new purchase of a company that withholds (it has an active tax) needs the answer, from the screens, the integration keys, and the assistant: without it, `invalid` on `producer_note` ("Diga se a compra tem nota do produtor."), even when the request names the taxes. Any other company may leave it unanswered, and a purchase registered before stays as it is. A retry of a purchase already saved without the answer still answers it.

- **`without_note`:** nothing is withheld, whatever the producer's setting or the tax's default: the payable is the gross and no month's payable changes, also when the request has no `withholding_tax_ids`. A tax named with it, or added later while the answer stands, is `invalid` on `withholding_tax_ids` ("Compra sem nota do produtor não tem imposto retido.").
- **`with_note` (already here) and `note_to_come` (still to come):** the taxes are chosen as above, so a producer on payroll still has nothing withheld.
- **Before `note_to_come` existed**, a note still to come was saved as `with_note`: those rows are never rewritten, so an old `with_note` reads "Tem nota" and doesn't say which of the two.
- **No answer (`null`):** as before the question existed. Purchases registered before it keep `null` and are never recalculated.
- **Changing the answer** follows Changing them: while `Pending`, or once `Priced` while the payable has no settlement (`title_has_settlements`), even when the taxes stay the same. `without_note` takes every tax off; `with_note` or `note_to_come` over `without_note` takes the producer's taxes unless the request names them; any other answer keeps the ones the purchase has. One opened from a received note takes only `with_note` (see `docs/purchases-sales-withdrawals.md`). An absent or `null` `producer_note` keeps the answer, also when the purchase is priced. Several installments still need `withholding_tax_ids` and new `installments`.
- **A note that arrives later** (user, 2026-12-29, G-7) changes neither the answer nor the taxes by itself: linking it only resolves the competence. On a live purchase answered `without_note`, the purchase's page then tells what the note would change, with the active taxes withheld for that producer today: computed at each reading, never stored.
  - **Producer not paid** (`offer`): the taxes are offered, with what they would take and his new net. Only changing the answer (Changing them) withholds them, in the guide of the note's month, as any new amount. A closed month that refuses it is told in its place.
  - **Anything settled on his payable**, one cent or a compensation included (`paid`): only a warning. The answer is refused as above, and nothing is charged, credited or written by itself until the accountant answers. Undoing every settlement brings the offer back.
  - Nothing is told when no tax would be withheld from him, on an undone purchase, or in a farm.
- **Waiting for the note** (user, 2026-12-29, FIS-19): a tax withheld, with an amount, of a `Priced` purchase with no note linked, whatever the answer, `null` included. Linked is what Resolving it reads (an active received invoice linked to the purchase or to the producer's bill, or a nota fiscal document linked to that bill and not purged), here whatever its key and its date. The purchase waits once in the guide of each of its taxes. It is read each time and never stored, writes nothing and never stops a payment.
- The audit record of the purchase (`finance.purchase.register`, `finance.purchase.update`) carries the answer, with who and when.

### Changing them

`purchase update` may set `withholding_tax_ids` while the purchase is `Pending`, or once `Priced` while its payable has no settlement (`title_has_settlements`). The list is the purchase's whole new set: a tax already on the purchase may stay in it even if it was deactivated since, keeping its copied name and rate; a tax newly added must be active (`withholding_tax_inactive`) and copies its current name and rate. The amounts are computed again; the producer's payable takes the new net (one installment keeps its due date; several need new `installments` in the same request, adding up to the new net: `installments_total_mismatch`); and each month's payable grows or shrinks by the difference. A change that would lower a month's payable below what was already paid on it is refused (`withholding_month_settled`): that month's tax was paid with this withholding, so the clerk settles it with the accountant first. When the month's payable is paid only in part and could take the shrink, the change goes through but that payable stays as it is (user, 2026-12-28, see The payable to the government): the tax taken off stays on the purchase as `Reverted`, no longer counted in its withheld value or net, and shows apart in the list of withheld amounts. Naming the tax again makes it `Withheld` again, on the same payable.

- **A reason** (user, 2026-12-29): a tax that leaves the purchase needs `withholding_reason`, at least 10 characters after trimming (5,000 being only a technical ceiling against abuse, not shown on the screen), kept on the purchase until a tax comes in: without it, `invalid` on `withholding_reason` ("Diga por que esta compra fica sem o imposto."). It holds at `register` too, when `withholding_tax_ids` leaves out a tax the producer would have withheld. Bringing the note back over `without_note` with a list that leaves out one of his taxes needs it as well. `without_note` is its own reason: it needs no text and tells nobody. A farm is asked for no reason. The owners are told in the bell (see The bell). The purchase's record keeps the names of the taxes left out too (`after.taxes_not_withheld`, personal), because the notice leaves the bell after 7 days (user, 2026-12-30).
- A tax left out of the new set leaves the purchase (it isn't kept as `Canceled`), so it no longer counts anywhere, unless its month's payable has something paid (above); `Canceled` is only for the withholdings of a canceled purchase (see Undoing).
- On a `Canceled` or `Reverted` purchase, `withholding_tax_ids` answers `purchase_not_pending`.
- `installments` without `withholding_tax_ids` is `invalid` on `installments` ("As parcelas só podem ser informadas junto com os impostos retidos."); a producer's payable of several installments with `withholding_tax_ids` but without `installments` answers `installments_total_mismatch`.

### Undoing

When a purchase is undone (see Applying a movement in `docs/stock-and-pricing.md`), its withholdings follow its producer's payable:

- **Canceled** (its payable reversed): each withholding becomes `Canceled` and its amount leaves its month's payable, which shrinks, or is removed when it reaches 0 without a settlement. If anything was already paid on the month's payable, in full or in part, it stays as it is (user, 2026-12-28; until then it shrank down to what was paid), and the withholding becomes `Reverted`: on the government's guide for a purchase that didn't happen. No credit or offset is created. The system never takes it off another month by itself; the list of withheld amounts shows it, so the accountant compensates it.
- **Reverted** (its payable already had settlements and stays): its withholdings stay `Withheld`, in their months' payables, as the producer's payable stays, for the user to settle both by hand.

## Competence

The month a purchase's withholdings count in: the month the producer's NF was issued, as the accountant declares it (user, 2026-11-18 and 2026-11-25; spec slice 4; ADR 0028). Stored on the purchase with its source, so a month never changes because a read changed; field and enum names follow ADR 0028.

| Field | Rules |
|---|---|
| competence | the first day of the month; per purchase, so all its taxes move together; set at `register`, resolved again while the purchase is unpriced, used when it is priced |
| competence_source | `fiscal_invoice`, `access_key`, `document`, or `purchased_on` (see Resolving it) |
| competence_pending | the resolved month while a move to it is not made (see Moves); `None` otherwise |
| competence_pending_reason | `held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`, `held_installments`, `held_period_closed`, or `awaiting_recompute`; set exactly when `competence_pending` is. `held_period_closed`, "Mês fechado" (*proposed*), is a move into or out of a closed month, in every mode, forced included; applied only when the owner runs the recompute after the reopen, never by the reopen itself (Q-30 (fech.)) (see Funrural in `docs/period-close.md`, which also refuses the register, pricing, tax change and undo of a purchase whose competence is a closed month) |
| competence_warnings | each a code with its months, e.g. `notes_in_different_months` (see Resolving it) |

### Resolving it

In this order; the first source that gives a month wins:

| # | Source | `competence_source` | Month |
|---|---|---|---|
| a | the received invoices active in `fiscal_notes` linked to the purchase (`operation = 'purchase'`, its id) or to its producer payable (`title_id`: the same NF reached through the account) | `fiscal_invoice` | of their `issued_on` |
| b | the nota fiscal documents, not purged, with a visible link to the purchase's producer payable (see `docs/documents.md`): the satellite's `access_key`; when it is empty, the keys in the current version's original file name | `access_key` | the key's AAMM (positions 3 to 6) |
| c | those documents' typed issue date (`document_invoices`), only for a document without a key: none typed and none in its file name (a document whose key is present but ignored doesn't use its date either: Pending Q-7, default) | `document` | of the typed issue date |
| d | the purchase | `purchased_on` | of `purchased_on` |

- The key comes before a typed date because it comes from SEFAZ: a typing error in the date must not override it (user, 2026-11-25).
- Only the issue date counts: never the date a note was typed, uploaded, or imported.
- **A key in a file name** is a maximal run of exactly 44 ASCII digits, bounded by non-digits or the ends of the name: 43, 45 or 48 digits give nothing, other digits (fullwidth) are not digits, and each distinct valid run is one note. A key with an alphanumeric CNPJ is found only when typed. The original name is personal free text: read only to find the key, never logged, audited, or answered.
- **A note counts** only when its key is valid (check digit, model 55, month 01 to 12; `shared_kernel::nfe::AccessKey`), a file-name key agrees with the typed one, and its month is plausible: not after the current month (Brasília, the injected clock) and not before `purchased_on`'s month − 12, for fiscal dates, keys, and typed dates alike (user, 2026-11-25); a typed date out of range is ignored with `out_of_range` too. The upper bound moves with the clock: a note of next month is `out_of_range` today and valid next month, but nothing re-resolves on the turn of a month, so such a purchase keeps its month until a later trigger or the recompute (whose dry run always uses today's bounds). Otherwise it is ignored, the next source is used, and the dry run lists it in `ignored_notes` (`purchase_id`, `document_id` or `invoice_id`, and the reason: `check_digit`, `model`, `month`, `conflicts_with_typed_key`, `out_of_range`). The same key through two documents, or an NF both in fiscal and as a document, counts once.
- **Unknown issue date:** when the winning source would be (a) and an active linked fiscal note still has no `issued_on` in `fiscal_notes`, the resolution is unknown: the purchase keeps its month, nothing moves, no pending is stored (dry-run outcome `issue_date_unknown`).
- Several notes of the winning source in different months: the earliest month wins, and the purchase carries the warning `notes_in_different_months` ("Esta compra tem notas fiscais de meses diferentes ({mm/aaaa} e {mm/aaaa}). A competência usa a mais antiga."; code and text proposed).
### When it is resolved

- **Register and pricing never move:** a purchase `register`, and the `update` that prices an unpriced purchase, resolve the competence first (without locks), store it with its source and warnings, clear any pending, and write the amounts straight into that month: a growth, so no guard applies (in practice `register` gives `purchased_on`). If a move of the purchase commits meanwhile, the write answers 409 `conflict`.
- **Moves happen only** in the documents write, in finance's `FiscalNoteChanged` and `WithholdingCompetenceStale` subscribers, and in the recompute, whenever a source changes: an invoice linked, unlinked, or whose status, link, or `issued_on` changed in `fiscal`; a nota fiscal document created with a link, linked, unlinked (the purging unlink of an `outro` included), edited, replaced, or purged by the daily job, on the producer's payable. Never on a tax's update, a migration, or a read.
- **The startup replay** of fiscal snapshots moves nothing (user, 2026-11-25): when it changes a projection row, a priced purchase with counted amounts whose resolved month now differs stores `competence_pending` with reason `awaiting_recompute` (its version bumps, an audit record with `replay: true` is written, and it shows as pending); a canceled purchase, or one with nothing counted, gets its competence and source updated (`competence_only`), no pending; an unknown issue date changes nothing. The first restart after the release makes a batch of these marks.
- **A purchase with a `Reverted` withholding** keeps its month and its source in every mode (a live trigger, the replay, the recompute, forced or not): its tax stays in the month that was paid with it (H-1). When the purchase is live and still has another tax `Withheld`, that one stays with it but in sight: `competence_pending` holds the resolved month with `held_leaving_settled` (`held_period_closed` or `awaiting_recompute` when those apply), and the recompute answers its `held_difference`.
- **A canceled purchase** has its competence and source updated, with no money moved and never a pending (`competence_only`); canceling a purchase clears its pending, in the cancel's transaction, moving nothing.
- **During an apply** (see Recompute), a document link or a fiscal change is never refused: it is saved, and `WithholdingCompetenceStale` (in the same transaction) has its purchases resolved a little later, retried with backoff; after 10 failed attempts the event is dead-lettered, the purchases keep their month, and the next dry run shows them. A purchase update, pricing, or undo inside the apply's scope waits up to 10 s and may answer 409 `conflict`.
- At the release that adds it, every existing purchase gets the month its withholdings are in (`purchased_on`) with source `purchased_on`; nothing moves; only the owner's recompute moves history.

### Moves

A purchase whose resolved month differs from its `competence` moves its `Withheld` amounts from the old month's payable to the new one's (created as in The payable to the government when missing; the old one removed at 0 without a settlement), in the transaction that resolved it. A `Reverted` withholding never moves. The guards apply only to moves; a new purchase or a pricing still grows a paid month (see The payable to the government):

The guards decide, per tax and month:

- **A paid month** is one whose payable has a settled amount above 0 (user, 2026-11-25; 2026-11-27, DD-9): what was paid on it is the sum of the settlements on its installments, net of reversals, so a month whose settlements were all reversed is not paid. Only a settlement makes a month paid: never the end of its competence month, nor its due date passing (user, 2026-11-27). A month past its due date with nothing settled is an unpaid (overdue) month, and moves out of and into it are not guarded.
- **A closed month** (user, Q-30 (fech.)): a move into or out of a closed month is held, `held_period_closed`, before every other guard, in every mode, forced included; the months are read under their keys, taken (shared) before any purchase or payable. The reopen moves nothing: the owner's recompute does. A purchase undone when its month was already closed keeps its withholdings `withheld` there, with `competence_pending` equal to `competence`; only the recompute after the reopen takes them out (`move` with `resolved` null, withholdings `canceled`), under the same guard of a guide already paid (`held_leaving_settled`, or `emptying_settled_month`). Forced, a tax whose guide was paid with it becomes `Reverted` and stays in that month (`PlanItem::reverted`), as in Undoing, so the notice of what was paid too much is kept; the purchase's other taxes become `Canceled`. Live triggers and replays leave it alone.
- **Entering:** a move into a paid month is held, `held_entering_settled`.
- **Leaving a paid month, without force** (user, 2026-12-28 and 2026-12-29; replaces the 2026-11-27 rule in the next bullet for the live triggers and the unforced recompute): "a guide already paid, in full or in part, is never changed or reversed automatically". Every purchase leaving a month with anything paid is held, `held_leaving_settled` (or `emptying_settled_month` when the net would end at 0 or less), even when what would be left still covers what was paid. The payment stays, the difference is shown, and no credit or offset is created.
- **Leaving, all or nothing per month** (user, 2026-11-27, Q-8), now only for the forced recompute; until 2026-12-28, in every mode (a live trigger, an unforced or a forced recompute): for each tax and month left, all the moves out of it are taken together, with the admitted moves into it. A paid month is judged by its net withheld total (`Withheld` and `Reverted`, after every move out of and into it): when that net would end at 0 or less, every purchase leaving it is `emptying_settled_month`; when it would end above 0 but below what was paid on its payable, every purchase leaving it is `held_leaving_settled`; otherwise all of them pass. Never only the ones that fit, and the result never depends on the order the purchases are checked in (rejected: one pass that moves what fits). Example: withheld R$ 100,00, paid R$ 90,00, leavers R$ 8,00 and R$ 5,00: both are held; R$ 8,00 alone moves, with force. Every purchase leaving such a month is held, not the fewest that would keep it at what was paid: their tax was already paid on that month's guide (user, 2026-11-27). The text users read for `held_leaving_settled` is "Mantida no mês já pago" (user, 2026-11-27). Force never changes this (user, 2026-11-26). Without force, when the month's payable can't take the resulting shrink (to `max(W, S)`) on its last installment, every move out of an unpaid month is held `held_installments` (the same reason and text as in Recompute: "As parcelas da conta de {mm/aaaa} não permitem mover sem ajuste. Acerte as parcelas e simule de novo."; user, 2026-11-27), since `held_leaving_settled` is only for paid months; with force, see Recompute (`held_installments`, checked only after the net rule, on the month's final net). A held purchase gives up its entry too, so the check repeats until nothing changes.
- **Told:** a move made by a live trigger tells who reads the payables, in the bell (see The bell); the recompute tells nobody, since the owner runs it.
- **Held:** the change of the source is never refused (the link stays); the purchase keeps its `competence`, and `competence_pending` holds the resolved month with its reason until a later resolution gives the stored month again (`pending_cleared`) or the owner's recompute moves it.
- No move, forced or not, ever leaves a paid month's net withheld total at 0 or below what was paid for it.

### Recompute

`POST /purchase-withholdings/recompute-competence`, owner only (a member who isn't the owner, whatever his permissions, an integration key, and an owner through the assistant: 403); not offered to the assistant, not even the dry run. The assistant's previews of a document link or a purchase update show whether it moves the withholding or leaves it pending; it can never force. Body: `mode` (`dry_run` or `apply`), optional `from` and `to` on `purchased_on` (both or neither), optional `purchase_ids` (up to 500), `force` (default false), `note`, and, for `apply`, the dry run's `plan_digest` (contract: ADR 0028).

- **Scope:** the company's purchases with withholdings in the window, canceled ones included; up to 5.000 (else 422 `recompute_too_large`). Every one is resolved; those whose resolved month differs from `competence`, or with a pending, are answered.
- **Dry run** (writes nothing): per purchase: the current and the resolved month, the source, the warnings, each tax's amount, and the outcome (`move`, `forced_move`, `held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`, `held_installments`, `held_period_closed`, `pending_cleared`, `competence_only`, `issue_date_unknown`); `ignored_notes`; per tax and month: the withheld total and the payable before and after, what was paid, the overpaid amount after, and `held_difference`, what the held purchases (closed months included) would change in it if they moved, only shown; the `plan_digest`; and a `summary` counting `moves`, `forced`, `held` (the closed months included), `emptying`, `held_installments`, `competence_only`, `issue_date_unknown` and `pending_cleared`. With `force: true` it shows the forced outcome.
- **Guide by guide** (#172, slice 3; `GuideFigures`): with `GUIDE_REVERSAL_ACTIVE` or `SECOND_GUIDE_ACTIVE` on, the answer also has `guides`, one line for each guide in force of those months, the ones that don't change included, and for the one that opens (`title_id` null): `original`, `reversed`, `paid` and `open`, before and after; `held`, what would leave it and stays; and `notice`, why that can't leave it even forced. More than what it still owes: "R$ 326,00 não cabem no que falta pagar desta guia (R$ 289,00). A guia não muda. Confira com o contador."; paid in full: "Esta guia já foi paga inteira. O imposto fica nela. Confira com o contador.". With both switches off, `guides` is absent. The `plan_digest` then covers them, so a payment on any guide shown, an older one too, asks for a new dry run.
- **Apply**: plans again under the locks; a plan that differs from the dry run's digest answers 409 `recompute_plan_changed`, writing nothing. Otherwise every `move` is applied in one transaction, all or nothing; held ones store or keep their pending.
- **Forced apply** (`force: true` with a `note`, required: `invalid` on `note`; trimmed, 1 to 10,000 characters, no control characters): also applies the held moves (`forced_move`): moves into a paid month, and moves out of one that keep its net at or above what was paid. No screen sends it yet; the owner keeps it, with a reason (user, 2026-12-29, FIS-P4), and its screen waits for #155 (#172, slices 3 to 5). A move never leaves a paid month's net below what was paid (user, 2026-11-26), so a move never creates an overpaid amount ("pago a mais"); the payable is still set to `P = max(W, S)` (user, 2026-11-25), and the overpaid amount after stays 0. The installments' rule `settled <= amount` is unchanged. The shrink takes the open parts of the installments, last to first; an installment whose open part reaches 0 stays at its settled amount, or is removed when nothing was settled on it, no settlement row (reversed included) references it, and it isn't the only one. When a month's installments can't take its final net shrink that way (checked after the net rule, with every admitted move into and out of the month), that month's forced moves are held with outcome and pending reason `held_installments` ("As parcelas da conta de {mm/aaaa} não permitem mover sem ajuste. Acerte as parcelas e simule de novo.", approved by the user); the rest of the apply goes on, and the owner fixes the installments by hand and runs again. The note goes only in the run's audit record.
- **The forced apply with the guides' switches on** (#172, slice 4): with `GUIDE_REVERSAL_ACTIVE`, what leaves the partly paid guide that receives is not a shrink but a reversal of today, by the owner, "Retenção saiu do mês: compra mudou de competência", never with his note: `original` and the payment stay, `reversed` grows, and the guide is never "Estornada", since it has a payment. With `SECOND_GUIDE_ACTIVE`, what enters a month already paid opens the next guide (see The guides of a month). The run's audit record then has the guides it changed, before and after (`guides`: the bill, the tax, the month, the number, `amount`, `reversed` and `settled`; no bill for the one it opened). With both off, nothing above changes in any answer, event or row.
- **A paid month emptied:** never emptied, even forced (user, 2026-11-25): a forced apply makes every other move and leaves only the purchases that would empty a paid month where they are, pending with reason `emptying_settled_month` ("O {imposto} de {mm/aaaa} já foi pago e ficaria sem nenhuma retenção. Acerte com o contador antes de mover.", proposed); without force they are held like the others.
- **On the screen** (the page of a month that isn't closed, and a purchase's page for that purchase alone; owner of a grain merchant only): "Simular recálculo" runs the dry run of the company, keeps the purchases whose `competence` or `resolved` is that month, and simulates again with their `purchase_ids`. A guide already paid, even in part, is never changed: the server holds the moves that would change it, in a direct call too, and the screen shows its `held_difference`. "Aplicar recálculo" asks for confirmation, naming the guides of other open months that also change, with their amounts, and sends exactly what was simulated. It never forces.
- **Who decides in production:** when we run it from outside (the console, a script, a deploy step), it runs only after the user's explicit "pode aplicar" on the dry run's result. The owner's own click on "Aplicar recálculo", after seeing the simulation, is the owner's decision and needs nothing more (FIS-15).
- **Deploy of the release that adds it:** stop the old process, then start the new one (no overlap), so no old process writes purchases while live triggers can move months.

## The payable to the government

- One payable per `MonthlyWithholding`, to its `payee_id`, in the system category `Impostos retidos` (`WithheldTax`, see `docs/categories-and-report.md`), so the report by category shows the taxes due and paid; with the month as its origin (`TitleOrigin::MonthlyWithholding(id)`), described `{tax name} retido em {mm/aaaa}` (e.g., `Funrural retido em 03/2026`).
- Its total is the sum of the month's `Withheld` and `Reverted` amounts of that tax. It is created with one installment, due on `due_on`; the user may split it, like any title, keeping its total. The first priced purchase of the month creates the `MonthlyWithholding` and its payable; each later one grows it, in its own transaction, even after the payable was paid (what is left is still owed, and overdue once the date passed). Once `SECOND_GUIDE_ACTIVE` is on, a guide with any payment no longer grows: what enters opens the next guide (see The guides of a month). It shrinks only as in Changing them and Undoing, and never once anything was paid on it (user, 2026-12-28), except by the owner's forced recompute.
- A growth or a shrink changes its last installment, as a fixation's receivable does. A shrink the last installment can't take (it would go to 0 or less while other installments remain, or below what was settled on it): a purchase update is refused (`withholding_month_settled`), and an undone purchase's withholding becomes `Reverted`. A payable with anything paid takes no shrink at all: the amount taken off stays on it as `Reverted` (see Changing them and Undoing).
- A change of the tax's payee applies to the months created from then on; an existing month keeps its own. A change of its due day or adjustment also recalculates its existing months (see Changing the setting).

### The due date

The guide of a competence month is due in the following month (user, 2026-11-27; spec `docs/product/features/funrural-due-date.md`). `due_on` is computed when the `MonthlyWithholding` is created, and again only as in Changing the setting, in this order:

| Step | Rule | Example (`due_day` 20) |
|---|---|---|
| 1 | the tax's `due_day` of the month after the competence month | competence 11/2026 → 20/12/2026 |
| 2 | a day that month doesn't have is its last day | `due_day` 31, competence 03/2027 → 30/04/2027 |
| 3 | with `previous_business_day`, a day that is not a business day becomes the nearest earlier business day; with `none`, it stays | 20/12/2026 is a Sunday → 18/12/2026 (Friday); with `none`, 20/12/2026 |
| 4 | a date never falls before the first day of the month after the competence month: when step 3 would reach the competence month, the nearest later business day after the step-2 day is used instead (user, 2026-11-27, DD-6) | `due_day` 1, competence 12/2026 → 01/01/2027 is a holiday, 31/12/2026 is in the competence month → 04/01/2027 (Monday) |

- **Business day:** Monday to Friday and not a banking holiday: the national holidays plus Carnival Monday and Tuesday and Corpus Christi (`shared_kernel::calendar::banking_holidays`, `BusinessWeek::MondayToFriday`; user, 2026-11-27, rejected: national holidays only). State and municipal holidays and 31/12 don't count (user, 2026-11-27, DD-10: unchanged unless the accountant asks).
- Examples with `previous_business_day`: competence 10/2026 → 20/11/2026 is Consciência Negra (Friday) → 19/11/2026; `due_day` 9, competence 01/2027 → 09/02/2027 is Carnival Tuesday, 08/02 Carnival Monday → 05/02/2027; `due_day` 31, competence 01/2027 → 28/02/2027 is a Sunday → 26/02/2027.
- The payable's single installment is created due on `due_on`. Growing or shrinking the payable never changes it; the clerk may move the installment's date by hand while it has no settlement (test `the_month_payable_due_date_moves_by_hand_while_unpaid_and_its_total_stays`).
- **The payable's own date** (shown on the withheld list, DD-8): the due date of its earliest installment still open, or of its last installment when all are settled. A date moved by hand is the payable's own date. In a month with several guides, a row shows the date of its own.

### Changing the setting

A tax `update` that changes `due_day` or `due_day_adjustment` also recalculates, in the same transaction, every existing month of that tax that can take it (user, 2026-11-27, DD-5):

- **Which months:** those whose live payable never had a settlement row, reversed ones included (DD-9; what a system reversal took is no payment and doesn't count, #155 R-1), and has a single installment. Months past their due date count too.
- **What changes:** the month's `due_on` and its installment's due date both become the date The due date gives with the new setting, overwriting a date the clerk moved by hand (DD-2). Nothing else changes: not the amount, the installments, the payee, or any other month.
- A month whose payable ever had a settlement row keeps its date. A month whose payable has several installments keeps its dates too (user, 2026-11-27, DD-11; rejected: shift every installment, move only the last). A month with no live payable (removed, e.g. emptied by a move) gets the computed `due_on`, counted in neither `months_recalculated` nor `months_kept`; its removed payable is left as it is.
- A month payable is a title like any other: each recalculated title gets its audit record (`finance.title.update`, the title before and after, with `after.cause` = `{ action: "finance.withholding_tax.update", withholding_tax_id }`; see Audit in `docs/integration.md`).
- The update answers, in `meta`, `months_recalculated` (the months whose dates it rewrote) and `months_kept` (the months it left because their payable ever had a settlement row or has several installments); a month already on the computed date counts in neither. A month with several guides counts once: in the first when any of its guides moved, in the second when none took the date nor was already on it.
- A payee change reaches only new months (above).
- **A payable for a month with none:** when a purchase gives a payable to an existing month that has no live one, the payable's installment and the month's `due_on` take the date The due date gives with the tax's current setting, read under the shared lock below.
- **At the same time as a new month or payable:** a month is created with the payee, due day, and adjustment read under a shared lock on the tax's row, and the tax update checks, under its row lock, that no month of the tax and no live month payable appeared since it read them (else 409 `conflict`, writing nothing). So no month is left on the old rule.
- **Two updates at the same time:** the update locks the tax's row and compares it with the copy it read; when another update changed it meanwhile, it answers 409 `conflict`, writing nothing (no version column).

### Existing months (operational, 2026-11-27)

At the release, the existing months whose due date differs from The due date (each tax's current `due_day`, `due_day_adjustment` = `previous_business_day`) are corrected by the finance clerk on screen, by moving each payable's date by hand; the system writes nothing for them (user, 2026-11-27, DD-4; rejected: a one-off command, a SQL data migration). The list is a read-only query run by the team (DEV-4: `BEGIN READ ONLY; … ROLLBACK;`, no writes), given to the user before anything is touched, in three parts:

| Part | Months | The clerk |
|---|---|---|
| to correct | the payable never had a settlement row (reversed included), has one installment, and its installment's date (moved by hand or not, DD-2) differs from the computed one | moves the installment to the new date |
| several installments | no settlement row, more than one installment (DD-3) | decides by hand; listed apart |
| ever settled | a settlement row exists, reversed or not (DD-9) | nothing by default; listed apart |

Each row: company, tax, competence, the installment's current date, the computed date; never a producer's data. The query applies the same calendar (the banking holidays of the years it covers); it lives in `docs/queries/e5-month-payables-due-date.sql`, with how to run it read-only (a read-only role or `default_transaction_read_only`); its output is internal data. The clerk's corrections start only after the user's "pode aplicar" on the list.

### The owners are told

A tax `update` that changes the payee, the due day, or the due day adjustment publishes `WithholdingTaxPaymentChanged`, in the same transaction, so `notification` tells the company's owners by e-mail and by WhatsApp: changing who receives the tax is a fraud risk, as with a partner's payment account. The event carries who changed it (`changed_by`, `None` for an integration key), the tax's name, the old and the new payee with their names (`PartnerDirectory.names`, read before the transaction; `None` for a partner it no longer finds), the old and the new due day, and the old and the new due day adjustment (fields added, user 2026-11-27, DD-7; an event stored before them reads as unchanged adjustment); never a document. An update that changes only the name, the rate, `withheld_by_default`, or `active` publishes nothing.

### The bell

`finance.withholding_notices` keeps one notice, written in the same transaction, for each of (user, 2026-12-29):

| Kind | When | Who sees it |
|---|---|---|
| `tax_removed` | a purchase loses, or is registered without, a tax it would withhold (one notice per purchase, its taxes together), with the reason | the owners, except the one who did it |
| `rate_changed` | a tax `update` changes the rate, with the old and the new one and the reason | the owners, except the one who did it |
| `tax_stopped` | a tax `update` turns the tax off, or `withheld_by_default` from `true` to `false`, with the reason | the owners, except the one who did it |
| `producer_stopped` | a producer withholdings `update` leaves the producer without a tax (one notice per update, its taxes together), with the reason | the owners, except the one who did it |
| `month_moved` | a note moved a purchase's withholdings to another month by itself | who reads the payables (`title:read`) |

The answer has the last 7 days, newest first, at most 100. A notice never changes; it leaves the bell with time, or with the company's data.

## The guides of a month (#155)

The month's payables are its guides, numbered in the order they were created, the removed ones left out. Today a month has one, still written in place (see The payable to the government); the reads and the writes already tell several apart, so that the releases that turn on a reversal on a guide or a second one can follow, and be turned off again (AC-48).

| Figure | What it is |
|---|---|
| original | everything that entered the guide: its bill's `amount` |
| reversed | what reversals took from it, never a payment |
| paid | its settlements in force, without the reversals |
| open | original less reversed and paid |
| in force | original less reversed |
| difference | the sum of its amounts `Reverted`: what left its purchases after a payment. Shown, never a credit nor an offset (G-3) |

- **An amount belongs to one guide**, the one it names (`guide_title_id`) or the month's first, unless it has parts on others (next item). The withheld list, the purchases waiting for a note, and the bill all ask the same rule (`own_guide!` in `infra/database/purchase_withholding_repository.rs`), so no row repeats and no count changes in a month with two.
- **An amount on two guides** (FIN-P7; written only with `SECOND_GUIDE_ACTIVE`): `amount` stays the purchase's whole, each row of `finance.purchase_withholding_parts` is what is on another guide of the month, and the rest is on its own guide. Every reader takes one line per guide (`withheld_pieces!` in `infra/database/figure_rules.rs`): the withheld list then has two rows with the same purchase and tax, told apart by the guide, and each guide's difference and waiting purchases count only what is on it. The parts share the row's status. What leaves is taken out of `amount` and of the parts in the same write, so nothing canceled is ever a part; an own guide with nothing left has no line. When the tax is taken off or the purchase undone, each value follows the rule of its guide: it leaves the one with nothing paid and stays, `Reverted`, on the one with a payment (a tax change is still refused, `withholding_month_settled`, when one of the guides owes less than its value). A smaller amount leaves the newest part first. Saving the purchase erases the parts it no longer has, and one whose parts passed the amount is a conflict; only `apply_months` adds to a part. An amount that enters a month whole has no parts. It changes month whole, out of each guide by that guide's rule, only while none of them has a payment; with one, it is held (`held_leaving_settled`), forced or not. A purchase undone while its month was closed leaves the same way in the recompute after the reopen; with a payment on one guide it waits for the forced one, which leaves there, `Reverted`, only what that guide has. In the recompute's figures the month then counts what leaves its other guides too (`PlanMonth.apart`). A part that comes to be on the row's own guide goes back into the row.
- **Its situation** is the bill's, everywhere (`Guide::status`): `open`, also after a reversal with nothing paid; `partial`; `settled`; `reversed` when reversals emptied it.
- **Which guide is written** (`receiving_guide`, `MonthGuide::delta_to`): a new amount goes to the newest guide in force (not reversed in full: `reversed_by_offset_id` empty) with nothing paid, else the newest in force grows (with `SECOND_GUIDE_ACTIVE`, the next one opens instead: see The second guide); with none in force the next one opens, "(guia n)". What a reversal took is no payment and isn't put back. An amount leaves only its own guide. A move between months, by a note or a recompute, takes an amount out of the guide it is on, the one that receives or an older one, by the rule of an amount on two guides (above): only while that guide has no payment. Whole on an older guide with a payment, it is held (`held_leaving_settled`), forced or not.
- The migration `20270309100000` only adds two empty columns: this one and `finance.offsets.purchase_id` (the purchase a guide's reversal is about, in `reversals` of `GET /titles/{id}`). Undoing it is refused once either has a value. Neither foreign key ties the company, so whoever writes them takes the id from what it read in the company, never from a request.
- **Two switches**, both off (`usecases/withholding.rs`): with `GUIDE_REVERSAL_ACTIVE` what leaves a guide is a reversal and its amount stays, instead of shrinking; with `SECOND_GUIDE_ACTIVE` a new purchase of a month whose guide has a payment opens another guide, instead of growing it. `GET /titles/{id}` of a guide says both (`guide_reversal_active`, `second_guide_active`), for the screen's text.
- **What leaves a guide with nothing paid** (part 8, `GUIDE_REVERSAL_ACTIVE`, off): when a purchase is undone or refused by the stock, or a tax change lowers its amount, the use case sends the reversal in `MonthlyWithholdingChange.exit` (`leave_by_reversal`), and `apply_months` writes it under the month's lock (`Title::leave_guide`): the guide keeps its amount, the open parcelas lose from the last to the first, the reason is "Retenção saiu do mês: compra desfeita" or "…: imposto da compra alterado", `purchase_id` names the purchase, and the date and the author are those of the reversal of the producer's bill (today and who saved it, in a tax change). The audit has `finance.title.reverse` on the guide. A guide paid meanwhile is a conflict, and the act is read again. With any payment nothing is written on it, as before. A guide that already has a reversal goes on losing by reversal with the switch off again (AC-48, `MonthGuide::loses_by_reversal`): shrunk in place, a split one whose last parcela was reversed would refuse it.
  - One reversal that takes the whole guide makes it "Estornada", and the next amount opens the next guide. **Emptied by several, it owes nothing and shows "Estornada", but isn't marked as such**: `finance.check_title_reversed()` and `finance.check_installment_reversed()` take only one reversal of the whole bill, so the month's next amount goes back to that guide. Widening the two waits for the user's yes, and `GUIDE_REVERSAL_ACTIVE` is only turned on after it.
- **A move between months** (part 9, the same switch, `infra/database/competence.rs`): what leaves an unpaid guide, by a note, a document or the recompute, is a reversal of today, by who saved it (nobody, when the note came in by itself), "Retenção saiu do mês: compra mudou de competência"; an undone purchase the recompute takes out of a reopened month has "…: compra desfeita". Its parcelas hold no move (`held_installments`) nor need force. Without reversals, what leaves an older guide is asked of its parcelas over the purchases that really go, again each time one is held. The reversals are written before what enters: a guide one of them takes whole receives nothing more, and what enters in the same save opens the next. A paid guide keeps the rules of Moves. Forced, what leaves the guide that receives, partly paid, is a reversal too (#172; `MonthGuide::moves_by_reversal`): all that leaves it fits in what it still owes, whatever enters it, or all of it stays; its parcelas hold nothing, and what was paid never changes.
- **The second guide** (part 10, `SECOND_GUIDE_ACTIVE`, off; user, 2026-12-29, G-4): what enters a month whose guides in force all have a payment, one cent included, opens the next guide ("Funrural retido em 11/2026 (guia 2)"), only with what enters, due by the setting of that day, so it may be born overdue. A purchase registered or priced, a tax added, the late note's offer and the owner's forced recompute do it alike; a note alone still never enters a paid month (`held_entering_settled`). The guide with the payment is not written, and no guide changes when a purchase of another one is undone, or when a payment is undone. In the recompute's figures the month counts whole: `withheld_after` and `payable_after` include the guide that opens, `payable_id` is the one with the payment, and what enters never makes up for what leaves the paid one.
  - **A purchase already on a guide of the month whose tax grows** (user, 2026-12-29, FIN-P7: "abrir uma guia nova com a diferença"): on a guide with nothing paid, that guide grows, even when a newer one is open. On one with a payment, or already "Estornada", or removed, only the difference goes to the guide that receives, or opens the next, as a part (`add_parts`); the paid one isn't written. Growing again adds to that part, or makes another when its guide was paid too. Today it happens only when a tax that stayed in part as `Reverted` is put back: no route changes the price of a priced purchase.
  - Two purchases at once open one guide: `apply_months` holds the month's row, so the second reads the guide the first opened and enters it. No unique index does it: `titles_origin_live_key` leaves the months' guides out (G-5; the swap of the index was approved by the user on 2026-12-30), and `titles_origin_seq_key` keeps their numbers apart.
- **What a guide with a reversal still accepts** (AC-20, whatever the switches): a reversal is no payment, so while it owes something and nothing was paid its dates change by hand (`Title::redate`) and by the tax's setting, with one parcela; its amounts and its split don't (`title_has_settlements`). `has_settlements` of `GET /titles` is `false` for it (`Title::counts_settled`). A guide reversals emptied counts neither in `months_recalculated` nor in `months_kept`.
- What reversals took from a guide is in no total to pay: the list of bills, the dashboard, the cash forecast and the category report count what is open, and the report shows it as `reversed` on the day of the reversal.

## Usecases

Only an owner grants `withholding_tax:create`, `withholding_tax:update`, and `withholding_tax:delete` to a member, and no integration key receives them; `withholding_tax:read` follows the common rule (`docs/routes-and-permissions.md`).

| Usecase | Who can | Rules |
|---|---|---|
| withholding tax register | owner or `withholding_tax:create` | see WithholdingTax |
| withholding tax get / list | owner or `withholding_tax:read` | `list` ordered by `name, id`; filter: `active` |
| withholding notices list | a signed-in member with `title:read`; no key and no assistant | see The bell |
| withholding tax update | owner or `withholding_tax:update` | a new rate needs `rate_reason`, under the same rule as `withholding_reason` (`invalid` on `rate_reason`, "Diga por que o percentual mudou."; user, 2026-12-29); turning it off, or `withheld_by_default` from `true` to `false`, needs `withholding_reason` (the same rule, "Diga por que o imposto deixa de ser retido."; user, 2026-12-29, FIS-P5), and turning either on needs none; the name, the rate, `withheld_by_default`, `active`, the payee, `due_day`, and `due_day_adjustment`; the new name and rate reach only purchases registered, and taxes newly added to a purchase by an update, from then on (a tax already on a purchase keeps its copied name and rate, see Changing them); the new payee, only months created from then on; a new day or adjustment, new months and the existing months that can take it (see Changing the setting); a new payee, day, or adjustment publishes `WithholdingTaxPaymentChanged` (see The owners are told) |
| withholding tax remove | owner or `withholding_tax:delete` | only a tax no purchase withheld (`withholding_tax_in_use`): one that was withheld is deactivated instead; needs `reason` (the same rule as `withholding_reason`: `invalid` on `reason`, "Diga por que o imposto está sendo removido."; user, 2026-12-30), kept in its record (`after.removal_reason`); also removes the producers' settings for it |
| producer withholdings get | owner or `withholding_tax:read` | each tax not removed, with the producer's setting (or none) and whether it is withheld for him |
| producer withholdings update | owner or `withholding_tax:update` | sets or clears (`null`) the producer's setting for each tax given; a new `false`, or a `null` that goes back to a tax not withheld by default, needs `withholding_reason`, one for the whole update (the same rule as a purchase's, "Diga por que este produtor fica sem o imposto."; user, 2026-12-29, FIS-P5); without it nothing is saved. Withholding again needs none |
| purchase withholdings list | owner or `purchase:read` | the withholdings `Withheld` or `Reverted` of priced purchases, in a period by competence (default) or by `purchased_on` (`period=purchased_on`); filters: `tax_id`, `producer_id`, `status` (only `withheld` or `reverted`; anything else is `invalid` on `status`, "Situação inválida.") |
| guides list | owner, or `purchase:read` with `title:read` | the guides of the competence months from the one of `from` to the one of `to`, whole whatever their purchases, by month, tax name and number; filter: `tax_id`; `to` before `from` is `invalid` on `to`. `meta` adds up what is listed: `in_force`, `paid`, `open`, `count`, and `reversed_count` |
| guides waiting list | owner or `purchase:read` | the months' payables with purchases waiting for the note (see The producer's note), the earliest due first; `guides=open` (default: something left to pay) or `paid`, anything else is `invalid` on `guides` ("Escolha as guias a pagar ou as já pagas."); `competence` takes one month |
| purchases waiting list | owner or `purchase:read` | the purchases that wait in one of them, the oldest first; a payable that isn't there, or is another company's, answers an empty list |
| withholding competence recompute | owner only | dry run, apply, or forced apply with a note (see Recompute); the assistant has no operation for it |

Choosing a purchase's taxes is part of `purchase register` (`purchase:create`) and `purchase update` (`purchase:update`). Months and their payables are never written through the API: purchases make them; their payables are paid and their due dates moved like any title.

- A purchase `update` whose `withholding_tax_ids` is the purchase's current set and that has no `installments` changes nothing: it writes nothing and answers 200, even when the producer's payable has a settlement.
- **A tax removed while a purchase withholds it:** a purchase `register` or `update` locks the taxes it withholds and refuses one removed meanwhile with 409 `conflict`, writing nothing; a tax `remove` locks the tax and answers 409 `conflict`, or 422 `withholding_tax_in_use`, when a purchase withheld it meanwhile. So a removed tax is never on a purchase.

## Routes

- `/withholding-taxes` (the standard routes; `DELETE` takes `{ reason }`). `GET` and `PATCH /producer-withholdings/{producer_id}`: the `PATCH` takes `taxes: [{ tax_id, withheld }]`, where `withheld` is `true`, `false`, or `null` (back to the tax's default), and `withholding_reason` (see Usecases); both answer `{ producer_id, producer_name, taxes: [{ tax_id, name, rate, active, withheld_by_default, setting, withheld }] }`, one per tax not removed, where `setting` is the producer's own (`true`, `false`, or `null` for none) and `withheld` whether a new purchase of his takes the tax (`false` for an inactive one). `GET /purchase-withholdings?from=&to=` (both required) answers one row per withholding, with `purchase_id`, `purchased_on`, `producer_id`, `producer_name`, `product_id`, `product_name`, `gross_value` (the purchase's), `tax_id`, `tax_name` (the name copied on the purchase), `rate` (copied, a decimal string), `amount`, `status`, and its month's payable as `title_id` and `title_status` (`null` while the month has none), ordered newest first: `purchased_on DESC`, then the purchase's `created_at DESC, id DESC`, then `tax_name`; its `meta` adds `totals`, one per tax: `tax_id`, `name` (the tax's current name in the registry, while each row keeps the name copied on its purchase), `amount` (the `Withheld` and `Reverted` ones), and `reverted`.
- `POST /purchases` takes `withholding_tax_ids` (optional) and `producer_note` (required in a company with an active tax; see The producer's note); `PATCH /purchases/{id}` takes `producer_note`, `withholding_tax_ids` and, with it, `installments`; both take `withholding_reason` (see Changing them), which a purchase answers. A purchase carries `withholdings` (`tax_id`, `name`, `rate`, `amount`, `status`), `gross_value`, `withheld_value` (the sum of its withholdings' amounts, whatever their status, so a canceled purchase still shows what it had withheld), and `net_value` (the last three `null` while unpriced), and `competence`, `competence_source`, `competence_pending`, `competence_pending_reason`, `competence_warnings` (see Competence); each row of `GET /purchase-withholdings` adds `competence`, `competence_source` and `competence_pending`; the list takes an optional `period=competence|purchased_on`, `competence` by default (user, 2026-11-25), where `from` and `to` filter the purchase's competence month.
- `POST /purchase-withholdings/recompute-competence`: the dry run, the apply, and the forced apply (`force: true` with `note`); body and answer in ADR 0028.
- `GET /purchase-withholdings/guides?from=&to=&tax_id=` (both dates required, no pages) answers per guide `title_id`, `description`, `tax_name`, `competence`, `number`, `due_on`, `original`, `reversed`, `paid`, `open`, `difference`, `status` and `overdue` (see The guides of a month). Each row of `GET /purchase-withholdings` tells its own guide in `title_id`, `title_number`, `title_status`, `title_difference` and `due_on`, and `GET /titles` and `/titles/{id}` give `difference_amount`, only on a guide.
- `GET /purchase-withholdings/waiting-for-note?guides=&competence=` (no pages) answers per payable `title_id`, `title_description`, `due_on`, `guide_paid`, `purchases_count` and `amount`; its `meta` adds `purchases_count` (each purchase once, also with two taxes) and `amount` of the rows, `months` of the chosen `guides`, and `paid_purchases_count`, whatever the filters. `GET /purchase-withholdings/waiting-for-note/purchases?title_id=` answers its purchases, in pages. `GET /titles/{id}` of such a payable adds `waiting_for_note { purchases_count, amount }` for whoever reads the bill, absent when nothing waits.
- `GET /purchases/{id}`, and no other route, adds `late_note { case, taxes: [{ name, rate }], withheld_total, current_net_value, new_net_value, closed_month }` (see A note that arrives later), absent when there is nothing to tell; the three amounts are `null` without a price.
- The routes of the taxes, the producers' settings, the withheld amounts, the guides, the purchases waiting for a note, the recompute, and the bell serve grain merchants only: a farm gets 404 (`docs/company-kinds.md`).
- **A farm withholds nothing** (`farm` in the purchase usecases, from the active company's kind): `POST /purchases` ignores the taxes, both the producer's and the ones named; `PATCH /purchases/{id}` keeps or takes off the ones withheld before and ignores any other. Neither asks a farm for the note answer or for a reason, and nobody is told. What a farm already withheld, its months, and their payables stay as they are, seen and paid as before.
- `GET /withholding-notices` answers The bell: `kind`, `purchase_id`, `producer_id`, `producer_name`, `tax_name`, `reason`, `previous_rate`, `rate`, `previous_month`, `month`, `changed_by_name`, `occurred_at`.
- Export: `financeiro/compras.csv` adds "Motivo do imposto tirado" and the columns "Competência", "Origem da competência" and "Competência pendente". `financeiro/retencoes_das_compras.csv` ends with "Id do título da guia", empty for an amount that names none: it is on its month's first guide. `financeiro/partes_das_retencoes.csv` has what an amount has on other guides: the purchase, the tax, the guide's title and the value there, already inside the purchase's "Valor retido".
- A tax carries `payee_name` (`PartnerDirectory.names`) and `due_day_adjustment`; `register` takes it optionally (default `previous_business_day`), `update` optionally.
- Each row of `GET /purchase-withholdings` adds `competence_pending_reason` (the code, next to `competence_pending`; the screen maps the label, ADR 0028 Delta 6 §4) and `due_on`, its month's payable's own date (see The due date: the earliest open installment, or the last one when all are settled; `null` while the month has none). The screen `/financeiro/impostos-retidos` shows each row's month as "Competência {mm/aaaa} · vence {dd/mm/aaaa}" (user, 2026-11-27), from `competence` and `due_on`, instead of the purchase's month.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `withholding_tax_name_in_use` | 409 | Já existe um imposto com este nome nesta companhia. | tax `register` or `update` with the name of another tax not removed |
| `withholding_tax_inactive` | 422 | O imposto {nome} está inativo e não é retido em novas compras. | a purchase `register` naming an inactive or removed tax, or a purchase `update` adding one the purchase didn't have |
| `withholding_tax_in_use` | 422 | Este imposto já foi retido em compras. Desative-o em vez de removê-lo. | tax `remove` of a tax some purchase withheld |
| `withholding_month_settled` | 422 | O {imposto} de {mm/aaaa} já foi pago ao governo com esta retenção. Acerte com o contador antes de mudar os impostos desta compra. | purchase `update` lowering a month's payable below what was already paid on it. With the amount on two guides, when either of them would go below it |
| `recompute_plan_changed` | 409 | Os dados mudaram desde a simulação. Simule de novo antes de aplicar. | competence recompute apply whose plan differs from the dry run's `plan_digest` |
| `recompute_too_large` | 422 | Há compras demais para recalcular de uma vez ({n}). Informe um período menor. | competence recompute over 5.000 purchases |

A forced recompute without a note is `invalid` on `note` ("Informe o motivo para mover meses já pagos.", proposed); an apply without `plan_digest` is `invalid` on `plan_digest` ("Simule antes de aplicar.").

A rate out of range or with more than 2 decimal places is `invalid` on `rate` ("Informe um percentual maior que 0 e até 100, com até 2 casas decimais."); a `due_day` outside 1 to 31 is `invalid` on `due_day` ("Informe um dia de vencimento de 1 a 31."); a `due_day_adjustment` other than `none` or `previous_business_day` is `invalid` on `due_day_adjustment` ("Escolha como ajustar o vencimento em dia sem expediente.", proposed).

## Tables

| Table | Description |
|---|---|
| `finance.withholding_taxes` | the registry; unique `(company_id, name)` among those not removed; `due_day_adjustment` is additive, `NOT NULL DEFAULT 'previous_business_day'`, text with a `CHECK` on the two values (a new column, so the `CHECK` narrows no existing row) |
| `finance.producer_withholdings` | the producers' settings; primary key `(company_id, producer_id, tax_id)` |
| `finance.purchase_withholdings` | each purchase's withholdings; primary key `(purchase_id, tax_id)`; `amount` is nullable, and so is `guide_title_id` (additive, migration `20270309100000`; foreign key to `finance.titles`, set to null when the bill is purged) |
| `finance.monthly_withholdings` | the months; unique `(company_id, tax_id, month)` |
| `finance.purchase_withholding_parts` | what a purchase's withheld amount has on a guide besides its own (migration `20270317100000`, a new empty table); primary key `(purchase_id, tax_id, guide_title_id)`, `amount` above 0; erased with the purchase or the guide's bill. Tied to the purchase, not to its withholding, which every save deletes and writes again. Its down is refused once it has a row |
| `finance.withholding_notices` | The bell; append only, erased with the company |

`finance.purchases.withholding_reason` is additive and nullable: the purchases that lost a tax before it have none. Going back from its migration is refused once a reason, a notice, or a `held_period_closed` exists.

The competence columns on `finance.purchases` and `finance.fiscal_notes.issued_on` are additive (ADR 0028, M-A to M-D); `NOT NULL` on `competence` and `competence_source` comes in the next release (M-E, after a check that no purchase lacks them; approved by the user on 2026-11-25, `backend/docs/production-data.md`). Release N is forward-fix only: a rollback after the first move is unsafe.
