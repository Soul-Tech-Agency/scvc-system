# "Não lançar": a scale ticket whose sale was already typed by hand (backlog #150, number proposed)

**Status:** in code: slice 1 (R1), slices 2 and 3 (R2), slices 4 and 5 (R3, the third contracts release); slice 6 waits for #132 S4; decided by the user (2026-12-27) · **Track:** Full (stock, migration) · **Modules:** `weighing`, `inventory`, `app` (ports), `mcp`, frontend; `finance` doesn't change · **Company kinds:** as the tickets · **Rules:** [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#não-lançar) · Related: [manual-ticket](manual-ticket.md) (#132)

## Problem

The truck left while the scale app was out, and someone typed the sale by hand. Later the scale sends its ticket for the same load, which goes to the stock too: the grain leaves twice and the company has two sales. The user said yes to a "Não lançar" on the ticket (2026-12-27).

## What a hand-typed sale does to the stock today

**It already took the grain out.** There is no way to type a sale in `finance`: a sale is only born from grain that left the stock.

| What the person typed | Grain left the stock? | Can it cover a ticket? |
|---|---|---|
| A "Saída" of the company's own stock, `POST /movements` ([movements](../../../backend/crates/inventory/docs/movements.md)); `finance` creates the sale from it (`backend/crates/finance/src/application/usecases/movement/apply.rs`, `exit`) | **yes** | yes |
| A manual ticket, outbound, of the company's own stock (#132) | **yes**, once `Posted` | yes |
| A "Venda" transfer to a producer ([Transfer purposes](../../../backend/crates/inventory/docs/transfers-and-reversals.md#transfer-purposes)) | no truck left: the grain changed owner and is still in the silo | no |
| A conta a receber typed by hand | **no**: money only | no |

So the ticket is marked **against the exit that already took the grain**, never on the person's word alone. Without one, the ticket is the only exit there is and must be posted.

## User story

As who controls the stock, I want to say that a scale ticket's load was already typed by hand, so that the grain leaves once and the sale exists once.

## Acceptance criteria

Example: ticket 1234, outbound, Soja, company's own stock, 30.000 kg; a "Saída" typed by hand that day, Soja, 30.000 kg, buyer Ana.

- **AC-1 Who.** The owner or `ticket:update`, a user only; an integration key gets 403. It is the permission of "Desfazer o lançamento" and "Relançar no estoque".
- **AC-2 Which tickets.** An outbound scale ticket, not removed, of the company's own stock, with its product linked, that isn't a pesagem avulsa and is waiting, `Rejected` or `Reverted`. A ticket already `Posted` first has its posting undone, as today (its own sale is canceled then); the screen offers both steps in sequence, and "Não lançar" is saved only after the stock answers `Reverted`. If that answer is a refusal, the ticket stays `Posted`. While `Requested`, 422 as today's rule of a ticket in the stock.
- **AC-3 Choosing the exit.** The dialog lists the exits that can cover it: a manual "Saída" or a `Posted` manual ticket, not reversed, same product, company's own stock, nearest date first, with date, buyer, quantity, and what other tickets already use of it. One is required: "Escolha a saída já lançada desta carga." With none: "Não há saída lançada à mão para esta carga. Lance o ticket no estoque." The API checks the same, 422.
- **AC-4 One exit, several loads.** A hand-typed exit of 60.000 kg may cover two tickets of 30.000 kg. An exit with nothing left can't cover another ticket. Two tickets marked at once never both take the last of it.
- **AC-5 Different weights** (user, 2026-12-27). The stock keeps the weight of the hand-typed sale. Given the ticket's 30.000 kg against an exit of 29.500 kg, then the dialog shows "O ticket tem 500,00 kg a mais que a saída digitada. O estoque fica com o que foi digitado." and asks to confirm; without the confirmation the API refuses, 422, with the difference. It stays on the ticket. Nothing is adjusted by itself; who wants the scale's weight makes an "Ajuste" by hand. Equal weights ask nothing.
- **AC-6 Reason.** Required, at least 3 characters, with no visible limit (technical ceiling of 10.000; BAL-32, 2026-12-29).
- **AC-7 Result.** The ticket never goes to the stock: no movement, no sale. The hand-typed exit and its sale don't change.
- **AC-8 What the ticket shows.** "Não lançado: carga já lançada à mão", with a link to the exit or manual ticket, who, when, the reason and the difference. It has a filter of its own; it isn't shown as avulsa nor as refused. It stays in the list and counts as a weighing.
- **AC-9 Nothing posts it by itself.** Not the job of waiting tickets, the reposts, the reopening of a month, a resend or correction, nor a harvest closing, which leaves it out of the sobra técnica. It sends no alert. If the scale resends other weights, the difference is recomputed and shown.
- **AC-10 The exit can't vanish under it.** Given the mark, when someone reverses that "Saída" or undoes, corrects or removes that manual ticket, then 422 "Esta saída cobre o ticket 1234. Desfaça o «Não lançar» do ticket antes." At the same moment, only one of the two is saved. So the grain never comes back with the ticket still marked.
- **AC-11 Undo.** "Desfazer o não lançar": same permission, with a reason. The ticket goes through the normal check at once (waiting, or to the stock). The screen warns first: "O ticket vai tirar o grão do estoque. Se a saída digitada continuar, o grão sai duas vezes.", with a link to it.
- **AC-12 Deleted or removed.** Deleted **at the scale** (its deletion not returned): the mark stays and the exit stays covered by it, until AC-19 moves the exit or someone undoes the mark; undoing frees the exit and posts nothing, since a ticket deleted at the scale never goes to the stock. **Removed here**: the mark ends and the exit is free. In both, the hand-typed exit isn't touched.
- **AC-13 Possible duplicate** (#132 S4). While the ticket is marked, neither it nor the manual ticket that covers it shows "Possível duplicado" for that pair, and the filter leaves the pair out; undoing brings the mark back.
- **AC-14 Audit.** Marking and undoing each record who, when, before and after (the ticket's situation, the exit, both quantities, the difference); the reason is a personal field. The ticket's history shows both.
- **AC-15 Assistant.** Same permission, always through the preview, which names the ticket, the exit, both weights and the difference; it never chooses the exit by itself.
- **AC-16 Existing tickets.** The release changes none.

**Another ticket of the same truck** (user, 2026-12-27: it is not posted by itself, whether the marked one was deleted at the scale or not). Example: ticket 1234 is marked; the scale sends ticket 1240 for the same truck, because 1234 was deleted and typed again there, or because it is a second trip.

- **AC-17 Recognized, so it waits.** Given a ticket marked "Não lançar", deleted at the scale or not, when another scale ticket is about to go to the stock by itself and has the same tractor plate, the same direction and the second weighing on the same Brasília day, then it isn't posted: it waits for a person, with "Possível duplicado do ticket 1234, marcado «Não lançar». Confira antes de lançar." and a link to 1234. Only while 1234 is deleted at the scale (not returned nor "Mantido no sistema") it reads "…marcado «Não lançar» e excluído na balança. …", also when the deletion arrives later. With several matches, it names each. The comparison is #132's ([Duplicate check](../../../backend/crates/weighing/docs/manual-tickets.md)), with nothing added: not the weight, the buyer, nor the scale. It is made each time the ticket would go by itself: on arrival, once its links are complete, on a resend, a correction, or a change at the scale. It has a filter, and stays out of the sobra técnica.
- **AC-18 Not recognized.** Given a ticket without a plate, or with another plate, direction or day, then it goes to the stock as any other, and the grain may leave twice. **Posted before the mark:** given 1240 already posted (or on its way) when 1234 is marked, then it is not undone: both only show the warning. If it is the same load, the person undoes the posting ("Desfazer o lançamento") and marks it "Não lançar" (AC-2).
- **AC-19 The person marks it too.** Given 1240 waiting and 1234 **deleted at the scale**, when someone with AC-1's permission marks 1240 "Não lançar", then the dialog offers first the exit 1234 covers, as "Cobre o ticket 1234, excluído na balança", and its quantity counts as free. Choosing it moves the exit, in one save: 1240 is covered, and 1234's mark ends with "A saída passou para o ticket 1240" in the history of both. The difference is computed with 1240's weight (AC-5). Another exit may be chosen; 1234 then keeps its own. Given 1234 **still exists** at the scale, then its exit doesn't move (the API refuses, 422): the person marks 1240 against another exit typed by hand, or the same one while it has quantity left (AC-4), or posts it (AC-20).
- **AC-20 The person posts it.** Same permission, a user only: "Lançar mesmo assim", after "O grão desta carga já saiu pela venda digitada. Se for a mesma carga, ele sai duas vezes. Lance só se for outra carga.". It goes through the normal check and is audited with the ticket it was compared to. 1234 keeps its mark and its exit, and the warning leaves 1240. The comparison isn't made again for 1240, unless its plate, direction or day changes.
- **AC-21 Back at the scale.** Given 1234 back at the scale after its exit moved to 1240, then 1234 isn't posted by itself: it waits as in AC-17, naming 1240. Without the move, 1234 is still marked, 1240 stays as it is, and the warning no longer says "e excluído na balança".
- **AC-22 At the same moment.** Given 1240 about to be posted while 1234 is being marked, then either 1240 waits (the mark was saved first) or it is posted and both show the warning (the posting was saved first); never posted without the warning.

## Data (for the Architect)

Slice 1's backend chose `Skipped` with the data beside it: see [weighing, Não lançar](../../../backend/crates/weighing/docs/stock.md#não-lançar).

Additive: on the ticket, what covers it (movement or manual ticket), the reason, who, when. A new `stock_status` value would break the previous version when it reads the row; keeping `Skipped` with the new data beside it wouldn't, but every path that re-evaluates a `Skipped` ticket (resend, correction) must look at it. AC-10 crosses two modules: `inventory` asks through a port wired in `app`, as it does for closed harvests (ADR 0032); unlike there, AC-10 does not accept the race.

The comparison of AC-17 reads every marked ticket not removed here, without looking at its deletion; the deletion only changes the warning's text and allows AC-19's move. The warning on tickets already posted is computed when read, never stored. The wait of AC-17 (a suggestion, for the backend to confirm): `Rejected` with a `stock_rejection` code of its own. That column is free text, the version before already reads it, no job reposts it, the sobra only takes `insufficient_stock`, and `repost` and AC-2 already accept a `Rejected` ticket. So the wait needs no new `stock_status` and no migration. The plain `repost` of such a ticket needs AC-20's confirmation, so an integration key or an old screen never posts it unseen. AC-20's answer has to be remembered on the ticket: if that takes a column, its migration goes out in R1 or in a release before slice 3, since an older `api` doesn't start on a database with a migration it doesn't know.

## Slices

In the order they can be released, in three releases.

**R1: respect the mark before anyone can make it**

- **1. Data and reading.** Backend (`weighing`): the migration, reading the mark, and every path that sends a ticket to the stock (jobs, reposts, resend, correction, sobra) leaves a marked ticket alone (AC-9, AC-16); no route makes a mark. Screen: nothing. Live before: nothing, only the Architect's model. Without this release first, going back a version could post a marked ticket and take the grain out twice. If the Architect chooses a new `stock_status` value, this release only reads it.

**R2: mark and undo, in the API** (needs R1 live)

- **2. The exit can't vanish.** Backend (`inventory`, `weighing`, `app`): reversing a "Saída", or undoing, correcting or removing a manual ticket, is refused while it covers a ticket (AC-10); `weighing` reads the exits that can cover one. Screen: the refusal's message only. Built after 1.
- **3. Marking.** Backend (`weighing`): the routes to list the exits, mark, and undo, with the reason, the difference and the audit (AC-1 to AC-8, AC-11, AC-12, AC-14); and, before anyone can mark, another ticket of the same truck waiting for a person (AC-17 to AC-22). Screen: nothing. Built after 2; never released without it. If it passes one day of work, AC-17 to AC-22 are built first, in a branch of their own; the slice keeps its number.

**R3: on the screen** (needs R2 live)

- **4. Assistant.** Backend (`mcp`): the preview (AC-15). Screen: nothing. Built after 3; released only together with 5, or the assistant would hold tickets nobody can release.
- **5. The ticket's screen.** Backend: nothing. Screen: "Não lançar", choosing the exit, the difference to confirm, the mark, the filter, the link, and undoing; the waiting ticket's warning, "Não lançar" and "Lançar mesmo assim" (AC-17 to AC-20). Built after 3 and the designer.
- **6. Possible duplicate.** Backend (`weighing`): the pair loses the mark while covered (AC-13). Screen: nothing new. Live before: #132 S4; if S4 comes later, this goes with it and stops nothing else.

Until it exists: undo the ticket's posting ("Desfazer o lançamento") and leave it so, or reverse the hand-typed "Saída" and keep the ticket. The second keeps the scale's weight.

## Out of scope

Inbound tickets; a producer's own grain (his withdrawal); replacing the hand-typed exit by the ticket in one step ("Substituir", left out by the user in #132); saying that two tickets marked "Possível duplicado" are different loads.

## Open questions

None. Answered by the user, 2026-12-27: the stock keeps the hand-typed weight, with the difference confirmed (AC-5); any scale ticket with the plate, direction and day of a marked one, deleted at the scale or not, waits for a person, and a real second trip is released with "Lançar mesmo assim" (AC-17, AC-20).
