# The note, the scale ticket, and what they fill in (backlog #176, number proposed)

**Status:** slices 1 and 2 built (2026-12-30; AC-11, on the ticket's page, 2026-12-31), slices 3 and 4 built (2026-12-31), slice 5 in code (2026-12-31); no open question · **Track:** Full (a purchase), slices 2 and 4 Normal (screens) · **Modules:** frontend (`weighing`, `finance`, `fiscal`), `fiscal` · **Company kinds:** grain merchant (a farm has no scale ticket) · **Input:** user, 2026-12-29 (FIS-48: "Acho interessante ter essa associação com o ticket também, isso auxilia o usuário com valores “pré-preenchidos”"; FIS-44; BAL-18) · **Completes:** [note-to-purchase](note-to-purchase.md) (#154) · **Rules:** [fiscal, Invoices](../../../backend/crates/fiscal/docs/invoices.md), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md), [Registrar compra](../../../frontend/docs/design/screens/finance/purchase-form.md)

All names and figures here are invented. 1 sc = 60 kg.

## Problem

The producer, the grain and the weight are on the ticket, and the price is on the note. The clerk types all of it again to register the purchase. And to link the note of a sale he chooses among the 50 latest sales, a list that doesn't say which truck each one is.

## What exists, and isn't written again here

| Piece | State |
|---|---|
| The tie between a received note and an entry ticket, and the purchase opened from the note with the ticket's weight | written in #154 (AC-21 to AC-28, slices 9 and 10); the tie built in the API (slice 3), its two pages and the purchase not yet |
| The bill from the note's duplicatas, and the partner registered from a note | built (#154, slices 1 and 6); the bill of a note without duplicatas is written there (slices 11 and 12), not built |
| A note of a sale and its ticket | the sale of a load knows its ticket; the note only knows the sale, linked by hand in "Editar" |
| The ticket's page | "Registrar frete" opens with the ticket; there is no "Registrar compra", and no note is shown |

## What was missing

| # | Missing | Now |
|---|---|---|
| 1 | Which weight fills the purchase (Q-1 of #154, which held its slice 10) | the final weight of our scale, which the person may change: item 18 of the list of 2026-12-30, "vou seguir assim se você não disser nada" |
| 2 | One note for several loads (Q-2 of #154) | one load; the person types the total: item 19 of the same list |
| 3 | The tie waited for the whole line of the purchase | it goes live by itself: slices 3 and 4 |
| 4 | The purchase opened from the ticket, with or without a note | slice 1 |
| 5 | The note of a sale found by its ticket | slice 2 |

**Reading taken.** "Pré-preenchidos" are the fields of the purchase, the only document the person types from the note and the ticket. An entry ticket still never creates a purchase (BAL-18): the button opens a form, and nothing exists before "Registrar compra" is pressed.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- The ticket fills who, what, which harvest and how much. Never the price, the date, or the answer about the note: those belong to the deal, and the load may have come weeks before. A ticket and a purchase aren't tied to each other: what the producer already sold since that day is shown, never refused.
- For a sale, the tie is the link that already exists between the note and the sale: nothing new is stored.

## User stories

- **US-1** As the clerk, I want to open the purchase from the ticket, so that I check the weight instead of typing it.
- **US-2** As the clerk, I want to find the sale of a note by its ticket, and to see the note on the ticket, so that I don't link the wrong truck.

## Acceptance criteria

**T** = entry ticket 48213 of 28/10/2026: João, Milho, final weight 29.700 kg (495,00 sc), in the stock. **N** = his NF-e 4821, 30.000 kg at R$ 60,00 per saca. **V** = exit ticket 48301, 500,00 sc, sold to Comprador Exemplo. Today is 03/11/2026.

### The purchase from the ticket

- **AC-1** Given T, when "Registrar compra" is chosen in "Mais ações", then the form opens with João, Milho, the harvest where the grain entered the stock (when it isn't known, the one chosen on the ticket; else the one the form suggests today) and 495,00 sc, and says "Preenchido pelo ticket 48213, de 28/10/2026. Confira antes de registrar: nada foi salvo ainda." The date is today, the price is the lousa of the moment, and the note's question is unanswered, as in any purchase.
- **AC-2** Every field may be changed: João sells only 300,00 sc. Registering does what it does today: one purchase, one bill, one movement. The ticket doesn't change.
- **AC-3** Given João already sold Milho since 28/10/2026, then the form says "João já vendeu Milho desde 28/10/2026: 495,00 sc em 30/10/2026.", with "Ver a compra" (up to 3, for who has `purchase:read`). It never blocks; without grain left, the purchase is refused, as any purchase above the balance ([purchase-above-balance](purchase-above-balance.md)).
- **AC-4** The button needs the owner or `purchase:create`. It doesn't appear on an exit, an own-stock ticket, a pesagem avulsa, or a product that isn't grain. While the ticket is out of the stock it is off, with "Disponível quando o ticket estiver no estoque.". Given an address with a removed ticket or one of another company, the form opens empty, with "Ticket não encontrado.".
- **AC-5** Given October closed, then the purchase is of today and enters; a date of October typed by hand is refused, as today: "O mês 10/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês."

### The note of a purchase

- **AC-6** The tie of N and T works as AC-21 to AC-24, AC-27 and AC-28 of #154 say, before any purchase can start from a note: the note shows "Ticket 48213 · 28/10/2026 · 29.700 kg", and the ticket, "Nota 4821 · João · R$ 30.000,00".
- **AC-7** Once #154 opens purchases from a note, "Registrar compra" on T opens the one of N: 495,00 sc at R$ 60,00, R$ 29.700,00, with "Peso na nota: 30.000 kg. Peso final do ticket 48213: 29.700 kg, 300 kg a menos." If N already has a purchase, the menu says "Ver a compra" instead.
- **AC-8** Given a note of 90.000 kg for three trucks, then it is tied to one of them, the quantity opens with that one's 495,00 sc and both weights are shown; the person types 1.485,00 sc.

### The note of a sale

- **AC-9** Given NF-e 1203, which the company issued in another system and imported, when "Ligar a um ticket" is chosen, then the list has the exit tickets, the ones of its buyer first, with day, buyer and weight. Choosing V links the note to V's sale: "Nota 1203 ligada à venda do ticket 48301."
- **AC-10** Given a ticket whose grain left two harvests, and so has two sales, then the person chooses one: "Milho 2025, 300,00 sc" or "Milho 2026, 200,00 sc". Given an exit of a producer's own grain, then nothing is linked: "Este ticket não tem venda: a carga é de João."
- **AC-11** The page of V shows each note of its sale, issued here or imported: "Nota 1203 · Comprador Exemplo · R$ 30.000,00". It needs `sale:read` and `invoice:read`; without them the line isn't there. When the load is undone and its note still counts, the note stays, marked "venda desfeita".
- **AC-12** Linking needs the owner or `invoice:update`, and `ticket:read` and `sale:read`. The refusals are the ones of the link today: the month of the note closed, a note that already made a bill, a note issued here. Another company's note, ticket or sale: 404.

### History, export, assistant

- **AC-13** The tie (#154, AC-48) and the link of a sale's note are in the history with who, when, before and after. The export has the sale of each note, as today, and the ticket of each note with slice 3. The new routes are closed to the assistant, which can only read; an integration key follows the permissions above.

## Data that exists and older versions

No note, ticket, purchase or sale changes, and no old note is tied by the system. Slice 3 adds one table (#154, slice 9), which can go in any release: an older version doesn't read it. Nothing here has to go first.

## Notes for the Architect

- Slices 1 and 2 use routes that exist: `GET /tickets/{id}`, `GET /purchases` (producer, product, `from`), `GET /sales?ticket_id=`, `GET /invoices?operation=sale&operation_id=`, `PATCH /invoices/{id}`. The purchase's address gains `ticket`, as the freight's has.
- Changed in #154 (2026-12-31): Q-1 and Q-2 left the open questions, AC-25 says that the ticket's weight fills "Quantidade", AC-23 sends an exit ticket to the sale, and slice 10 became slices 4 and 5 below. Screen docs, with each screen: `weighing/ticket.md`, `finance/purchase-form.md`, `fiscal/invoice.md`.

## Slices (each at most a day)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | "Registrar compra" on the ticket (AC-1 to AC-5) | frontend `weighing`, `finance` | nothing |
| 2 | The note of a sale by its ticket, and the note on the exit ticket (AC-9 to AC-12) | frontend `fiscal`, `weighing` | nothing |
| 3 (in code) | The tie in the API: slice 9 of #154, unchanged (AC-6, AC-13) | `fiscal` | nothing |
| 4 (in code) | The tie on the two pages: first half of slice 10 of #154 (AC-6) | frontend `fiscal`, `weighing` | 3 |
| 5 (in code) | The purchase with the note's price and the ticket's weight: second half (AC-7, AC-8) | frontend `finance`, `weighing` | 4; slices 3 to 5 and 7 of #154 |

**Out of scope:** tying or suggesting anything without a person; a purchase tied to a ticket; several tickets in one note; choosing the ticket during the import; the note of a producer's exit (no operation for it in `fiscal`); the note for future delivery (FIS-50).
