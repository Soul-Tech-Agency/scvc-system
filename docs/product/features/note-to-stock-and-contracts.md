# From the received note to the stock and the contracts (backlog #184)

**Status:** slice 1 in code (screens only, no switch); slices 2 to 6 in code (the supplies go live with the next release, no switch); two questions, and neither holds the slices · **Track:** Full (money, stock, a migration); slice 1 Normal · **Modules:** `finance`, `fiscal`, `weighing`, `shared_kernel`, `app`, frontend (`finance`, `fiscal`); `inventory` and `weighing` don't change · **Company kinds:** farm and grain merchant (supplies); grain merchant (purchase contract) · **Input:** user, 2026-12-29, FIS-44 ("Concordo, mas pode haver uma opção que o usuário consiga sim mexer nessas áreas") · **Completes:** [note-to-purchase](note-to-purchase.md) (#154), whose Q-3 it answers · **Rules:** [fiscal, Invoices](../../../backend/crates/fiscal/docs/invoices.md), [finance, Input purchases](../../../backend/crates/finance/docs/input-purchases.md), [finance, Titles from a note](../../../backend/crates/finance/docs/titles-from-fiscal-notes.md), [finance, Contracts](../../../backend/crates/finance/docs/contracts.md), [inventory, Tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md)

All names and figures here are invented. "Note" is a received NF-e, "bill" the conta a pagar.

## Problem

The user agreed that importing a note writes only the note, and asked for an option to act on the stock, the contracts and the bills from it. For grain it exists. For supplies it doesn't: the clerk types again every item of the supplier's note, and has to remember to link the note afterwards. If he first makes the bill from the note and then registers the purchase, the debt is there twice.

## What already happens, and isn't written again here

| From a received note | Stock | Contract | Where |
|---|---|---|---|
| Importing, linking, tying to a ticket | nothing | nothing | #154, AC-29; it stays so |
| "Registrar compra" (grain) | one movement, from the producer's balance to the company's own stock | "Por um contrato" takes the sacas from an open contract | #154, AC-29 to AC-31, AC-37 (in code) |
| The load of a tied ticket | the ticket's own entry; the note adds none | none | #154, AC-21; #176 (in code) |
| The note of a sale, linked by its exit ticket | the ticket's exit | the one the sale has | #176, AC-9 |
| A bill from the duplicatas | nothing | nothing | #154, slice 1 (in code) |
| A supplier's note attached by hand to a "Compra de insumos" typed before | nothing more: the purchase already entered | — | exists |

**Missing:** (A) the stock of a supplier's note: "Compra de insumos" filled in from it; (B) the contract of a note for future delivery of grain: [future-delivery-note](future-delivery-note.md) (AC-1) tells the person to register the contract, and the form opens empty.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| Option | from the note the person may act on the purchase, the stock and the contracts; importing alone moves nothing | FIS-44 |
| Filled in | the fields come filled in, and nothing is written before the person confirms | FIS-44, FIS-48 |
| One bill | once per note, refused when its operation already has one | FIS-49 |
| One debt | the note of a future delivery and the notes of its trips are one debt | FIS-50 |

### Defaults of this spec (not user decisions; a "no" changes the text here)

- One purchase of supplies per note, as in grain.
- A product is never guessed by its name, and the category of the expense is never filled.
- A difference between the purchase and the note is shown and never corrected.
- A note tied to a scale ticket doesn't open a purchase of supplies: the ticket already puts that load in the stock (AC-12).
- A contract only comes from a note for future delivery (Q-1).

## User stories

- **US-1** As who types the supplies, in a farm or a grain merchant, I want "Compra de insumos" filled in from the supplier's note, so that I check the items instead of typing them.
- **US-2** As the owner, I want a note to enter the stock and the bills at most once.
- **US-3** As the clerk of a grain merchant, I want the contract of a future delivery filled in from its note, so that the loads have a contract to be taken from.

## Acceptance criteria

New pt-BR texts are proposed; the designer may adjust them.

- **S** = NF-e 5120 of Fornecedor Exemplo (registered), 12/11/2026, total R$ 31.500,00. Item 1: "FERTILIZANTE 04-14-08", 10 TON at R$ 2.500,00 (R$ 25.000,00). Item 2: "OLEO DIESEL S10", 1.000 L at R$ 6,00 (R$ 6.000,00). Freight charged in the note: R$ 500,00. Two duplicatas of R$ 15.750,00, due 12/12/2026 and 12/01/2027.
- **F** = NF-e 880 of João, a producer, 10/11/2026, CFOP 5.922, 60.000 KG of corn at R$ 1,00 (1.000,00 sc at R$ 60,00).
- Today is 15/11/2026 and no month is closed, unless the criterion says otherwise.

### A. The purchase of supplies, filled in

- **AC-1** Given S without a link, then its page offers "Registrar compra de insumos a partir da nota", beside what it offers today. Opening it and leaving writes nothing. It isn't offered for a CT-e, a note the company issued, an entry note (`is_entry`; when its XML can't be read, the form refuses it), one tied to a scale ticket (AC-12), a removed note, one already used (AC-10), or to who lacks the permissions of AC-19.
- **AC-2** When it is opened, then "Registrar compra de insumos" says "Preenchido pela nota 5120. Confira antes de registrar: nada foi salvo ainda." and has:

| Field | Filled with |
|---|---|
| Fornecedor | the partner with the issuer's document; if not registered, empty, with "O emitente da nota não está cadastrado: Fornecedor Exemplo." and "Cadastrar parceiro" (`partner:create`), as in #154 |
| Data da compra | the note's day, 12/11/2026 |
| Nota | 5120, fixed |
| Categoria | empty |
| Itens | one line for each item, with "Na nota: FERTILIZANTE 04-14-08, 10 TON a R$ 2.500,00." under it |
| Frete | "Sem frete", to be chosen |
| Parcelas | the duplicatas: two of R$ 15.750,00 with their due dates; without duplicatas, one, as the form does today |
| O insumo já chegou? | only while the receipts are on (#107), with nothing marked, as today |

- **AC-3 Product.** Given exactly one product outside grain with the item's NCM, then it is chosen and may be changed. Given none, or more than one, or an item without NCM, then "Produto" is empty.
- **AC-4 Quantity.** Given a product in kilograms and an item in KG or TON, or in another unit whose kilograms the note brings, then the quantity is filled: 10.000 kg. Given a product in liters and an item in L, or in units and an item in UN, the same. Given anything else (40 SC of seed with no kilograms in the note), then it is empty: a saca of supplies is never read as 60 kg. Given the product isn't chosen yet, then it is filled when it is, by the same rule.
- **AC-5 Cost.** The item's total is quantity × unit price, rounded half up to the cent: R$ 25.000,00 and R$ 6.000,00.
- **AC-6 The difference.** Given AC-2, then the form says "O total da nota é R$ 31.500,00: R$ 500,00 a mais que esta compra. Confira frete, desconto e impostos." Given "Na mesma nota" with R$ 500,00, then the purchase is R$ 31.500,00 and the sentence leaves. The stock gets R$ 25.403,23 and R$ 6.096,77, by [today's rule of the freight](../../../backend/crates/finance/docs/input-purchases.md#input-purchases). Only parcelas that don't add up to the purchase are refused, as today (`installments_total_mismatch`).
- **AC-7** Given an item that isn't for the stock, then the person removes its line and the difference is shown. Given an item of grain, then the form says what it says today about grain.
- **AC-8** Given a note with no XML, or whose items can't be read, then supplier, date, number and parcelas come filled when the note has them, with one empty line of item and the note's total in sight.

### A. Registering: once in the stock, once in the bills

- **AC-9** Given AC-6, when it is registered, then there is one purchase, one bill of R$ 31.500,00 in two parcelas, and one entry for each item. With "Ainda não chegou", there is no entry until "Receber", as today. The note is linked to the purchase without anyone linking it, and until then the purchase says "Ligando a nota 5120…". A second send of the same form saves nothing more.
- **AC-10** Nothing is saved when the note:

| The note | Answer |
|---|---|
| has a purchase, of supplies or of grain, opened from it or linked by hand, still in force | 422 `invoice_has_purchase`, today's text, with "Ver a compra" for who may read it |
| made a bill, or is linked to one | 422 `invoice_has_title` or `invoice_linked_to_title`, today's texts |
| is linked to a sale or a freight | 422 `invoice_operation_has_title`, today's text |
| was removed, is of another company, or is of a payroll bill the person can't see | 404 |

- **AC-11** Given two people registering from S at once, or one registering while another makes its bill, opens its grain purchase or links it by hand, then the first to save wins and the other gets AC-10, with what was typed kept.
- **AC-12 The scale ticket.** Given S tied to ticket 48250, then the purchase isn't opened nor registered: 422, "Esta nota está ligada ao ticket 48250, que já dá entrada da carga no estoque. Para registrar a compra, tire o ticket do estoque (na página dele, “Desfazer lançamento”) e desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”).". Given S opened a purchase whose goods are in the stock, or was linked to one by hand, then tying a ticket to it is refused: "Esta nota já tem uma compra de insumos, que dá entrada no estoque.". Given S tied to a ticket, then linking it by hand to a purchase of supplies is refused with the ticket's text, "Para ligar a nota à compra de insumos" instead of "Para registrar a compra". Neither is refused when the ticket or the purchase puts nothing in the stock: undone, an exit, or a weighing that never goes there. A ticket not found refuses. What already has both stays, and either can be undone. Given an entry tied to S and out of the stock, while the purchase of S is in it, then nobody sends the ticket there: who reposts, corrects, approves or accepts a change of it reads "A nota 5120, ligada a este ticket, já tem uma compra de insumos, que dá entrada no estoque. Para o ticket entrar no estoque, desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”)."; when the scale or a job would send it, it is saved as refused, with that reason. Given S tied to a removed ticket, then the refusal asks only to untie the note. Given no tie, then a grain merchant's form says "Se esta carga passou na balança e o ticket já entrou no estoque, tire o ticket do estoque antes: senão ela entra duas vezes.".
- **AC-13 Typed before, without the note.** Given the same supplier has a purchase, or a bill typed by hand, of the note's total or of this purchase's total, up to 30 days before or after the note, then registering asks first: "Este parceiro já tem um registro com este valor, perto da data da nota. Confira antes de salvar.", with what was found for who may read it, and "Registrar mesmo assim". It is [today's comparison](../../../backend/crates/finance/docs/titles-from-fiscal-notes.md#what-the-draft-warns-about).
- **AC-14 Future delivery.** Given the note of the whole value (CFOP 5.922), then the form adds "A mercadoria desta nota vem depois, em outras notas." and, while the receipts are off, "Registrada agora, ela entra inteira no estoque.". Given the note of a trip whose sale's note is on a purchase in force, then it opens no purchase: "O valor desta nota já está na compra da nota 1234. Ligue esta nota à mesma compra.", with the "Vincular" of [#109](future-delivery-note.md) (AC-11): it is on the note's page, and the refusal says so to who may link, or whom to ask. That page doesn't suggest a purchase left `Reverted`; "Editar" links it. Given the sale's note isn't in the system, then it opens, with the text of #109 about a delivery. Given the note of the whole value, and the note of a trip that names it on a purchase in force, then the form says so on opening, and registering asks first, as AC-13: "Esta é a nota da venda inteira, e uma entrega dela já está em uma compra. Se você registrar a venda inteira, o valor dessa entrega entra duas vezes. Confira antes de salvar.", with that purchase, and its amount, for who may read it; to anyone else, only its kind and date. It doesn't advise linking the note to that purchase, as AC-13 does: the sale would be left in one delivery. It tells the two ways out instead: each delivery left by its own note, or the whole sale after the purchases of its deliveries are undone. It asks and doesn't refuse, because the sale may have been registered apart on purpose; a canceled purchase asks nothing, and one in force asks even after its note was removed. Given the notes can't be read at that moment, then nothing is saved and the system asks to try again. Given both registered at once, then the second to save gets the refusal or the question. A trip whose note doesn't name the sale's can't be known, so nothing is said.

### A. Undone, removed, or cancelled

- **AC-15** Given the purchase undone, by today's rules (the stock still has the goods, no payment, no closed month, a reason), then the note is free and may open another purchase or a bill. One left `Reverted`, undone with a payment on its bill, keeps its note.
- **AC-16** While the purchase opened from it is in force, S can't be linked to anything else nor unlinked by hand (`invoice_has_purchase`). A purchase that was linked by hand may still be changed in "Editar".
- **AC-17 Cancelled at the SEFAZ.** The system doesn't ask the SEFAZ about received notes, so nothing changes by itself: no stock, purchase or bill. Who learns of it undoes the purchase and removes the note. Given S with a purchase, when "Remover nota" is pressed, then the question adds "A compra desta nota continua valendo: o estoque e a conta não mudam. Se ela não vale mais, estorne a compra.", with "Ver a compra". Given that purchase left `Reverted`, then it says that the purchase was already undone and its bill still has a payment, and doesn't ask to undo it. Given S comes back later (imported or attached again), then it comes back linked to that purchase, while it is in force, and opens no other; a link made by hand is lost, and the question says so ("sem vínculo").

### A. Closed month, permissions, and the rest

- **AC-18** Given November closed after S arrived, then the purchase isn't opened, with today's text (`period_closed`). Given S was recorded in a later month ("Nota de 11/2026 lançada depois do fechamento."), then the form brings today's date and shows the note's. A date typed in a closed month is refused, as today.
- **AC-19** The owner, or:

| Action | Permissions |
|---|---|
| Open and register the purchase from the note | `input_purchase:create` and `invoice:read`; with a carrier, `freight:create` too, as today |
| See the note on the purchase | `invoice:read` |
| Open the contract from the note (B) | `contract:create`, `purchase:create` and `invoice:read` |

  Neither needs `invoice:update`. No permission is new. An integration key follows the same table; the new route is closed to the assistant.
- **AC-20** The purchase's audit names the note. The export says which note opened each purchase, and the company's purge deletes it. Given the release, then no stored note, purchase, bill or movement changes, and no old note is linked by the system.

### B. The contract of a future delivery of grain

- **AC-21** Given F, when its page is read by who has AC-19, then it offers "Abrir contrato com os dados da nota". "Cadastrar contrato" opens with Compra, João, Milho, 1.000,00 sc and the fixed price of R$ 60,00, each by the rules of #154 (AC-11 to AC-16), and says "Preenchido pela nota 880. Confira antes de salvar: nada foi salvo ainda.". Safra, delivery, payment and number are the form's own, as today.
- **AC-22** Saving it makes one contract, as any typed one: no stock, no purchase, no bill. The contract keeps no tie with the note, and removing the note doesn't change it. The sacas are taken from it only by each load's purchase ("Por um contrato"), never by a note.
- **AC-23** Given João already has an open contract of Milho, then the form says "João já tem contrato aberto de Milho: 004/2026, 1.000,00 sc. Confira se não é o mesmo.", up to 3, for who has `contract:read`. It never blocks.
- **AC-24** It isn't offered in a farm, for an ordinary note, for the note of a trip, for a note whose company is the issuer, nor for a note already used (#154, AC-41).

## Where a double count could come from

| Case | What stops it |
|---|---|
| The same note opened twice, or by two people | AC-10, AC-11 |
| The bill made from the note, then the purchase, or the other way round | AC-10, AC-11 |
| The load weighed and also bought | AC-12. A ticket nobody tied to the note isn't found by the system: only the sentence on the form |
| The purchase typed by hand before the note arrived | AC-13, which asks and doesn't refuse |
| The note of the whole value and the ones of each trip | AC-14 |
| The purchase undone and the note used again | AC-15: the first one's entries and bill were reversed |
| A contract opened from the note | AC-22: it moves nothing |

## Notes for the Architect

- **Migration: one, additive.** A new empty table in `finance`, with the same shape as `finance.purchase_fiscal_notes`: the input purchase, the company, the note, its number, `released_at`, and a unique index over the ones not released. It touches no table with rows and **replaces no database rule**, so nothing here needs the owner's yes. Without it, the note's link, which `fiscal` writes moments later from the event, would be the only trace, and two people could both register in between. Saving and then linking from the screen was already rejected in #154 for that reason.
- The two tables don't see each other: the lock `nfe-title:<invoice_id>` and the reading under it refuse a grain purchase and one of supplies on the same note. `purchase_using` and its readers (the bill from a note, `PATCH /invoices/{id}`, the draft of grain) learn the new table **in the same release** as the first write.
- `POST /input-purchases` gains an optional `fiscal_invoice_id`, read by the `NoteSource` of `purchase/from_note.rs`, without what is only the producer's. The note's month joins the months it checks.
- **The link** needs an event of its own, or another field in one that is always sent: `InputPurchaseRegistered` isn't sent when the goods are still to come, and is sent again at each receipt. `inventory` must not hear it as an entry.
- The draft is `GET /invoices/{id}/input-purchase-draft`, beside `purchase_draft.rs`. `NoteItem` has unit, quantity, price and kilograms; the note's freight, discount and taxes aren't read, so the form shows only the difference.
- To open or register a purchase, AC-12 asks `fiscal.invoice_tickets` only for the tie: it doesn't read where the ticket is. To tie or to link by hand, it also asks whether the ticket puts its load in the stock, under the lock `invoice-ticket:<ticket_id>`, which sending the ticket to the stock takes too: at the same instant, the first to save wins. The refusal brings `ticket_id` to who has `ticket:read`.
- AC-1's entry note: `GET /invoices/{id}` has `is_entry`, `null` when the note has no readable XML.
- B has no backend: `/comercial/contratos/novo` already takes `tipo`, `parceiro`, `produto` and `safra`; it gains the note, whose data is the `GET /invoices/{id}/purchase-draft` that exists. Hence `purchase:create` in AC-19.
- **Way back:** the version before ignores the table and sees the link as one made by hand, which it already refuses to use again. A purchase saved seconds before going back may have to be linked by hand.

## Slices (each at most a day)

| # | What | Owner | Migration | AC | Needs |
|---|---|---|---|---|---|
| 1 (in code) | "Abrir contrato com os dados da nota" | frontend `finance`, `fiscal` | no | 21 to 24 | nothing; **live alone** |
| 2 (in code) | The draft of a purchase of supplies from a note, read only | `fiscal` | no | 1, 3 to 5, 8, 10, 12, 14, 18, 19 | nothing |
| 3 | The purchase names its note (in code): the field, the lock, the refusals, the question of AC-13, the event; the bill and the grain purchase see it; undoing frees it; export and purge | **`finance`** (with `shared_kernel`) | **yes, additive** | 6, 9 to 11, 13 to 15, 18 to 20 | nothing; beside 2 |
| 4 (in code) | The note follows its purchase: the link from the event, no other link nor ticket while it is in force, the note that comes back | `fiscal` | no | 9, 12, 16, 17 | 2 (same owner), 3; **same release as 3** |
| 5 (in code) | "Registrar compra de insumos" filled in from the note | frontend `finance` | no | 2 to 8, 11 to 14, 18 | 2, 3, 4, the designer |
| 6 (in code) | The action and what became of the note, on its page; the note on the purchase; the question on removing | frontend `fiscal`, `finance` | no | 1, 9, 16, 17 | 5; **with it the supplies go live** |

Slice 3 is the tightest: if it doesn't fit, export and purge go to a slice of their own, in the same release. No slice waits for the receipts of #107: with them off, the purchase enters whole at its register, as today. Designer before slices 1 and 5: `finance/input-purchase-form.md`, `finance/contract-form.md`, `fiscal/invoice.md`.

## Out of scope

- Anything without a person; starting a sale or a freight from a note.
- Remembering which product each supplier's item is, so that the next note comes with it chosen: it needs a table, and may come once slices 2 to 6 are in use.
- Reading the note's freight, discount and taxes into the fields; comparing what was received with the note; several purchases from one note; a note together with a purchase request (`pedido`).
- A scale ticket of supplies tied to a receipt ([farm-input-receipt](farm-input-receipt.md), out of scope there too).

## Open questions (no slice waits for them)

- **Q-1. Should an ordinary note of grain also open a contract?** Example: João sends a note of 30.000 kg already delivered. That is a sale done, not a promise: the purchase registers it, and may take the sacas from his contract. (a) No, only the note for future delivery, as here. (b) Yes, in any producer's note: one more button, and a contract nobody will deliver if it is chosen by mistake. **Recommended: (a).**
- **Q-2. Should a note of grain with no ticket put the grain in the stock?** Example: João's load of 30.000 kg was weighed on another scale, and only the note arrived. (a) No: somebody types the "Ticket manual", with the weights of the paper, and one of the people in charge approves it, as today. (b) A button on the note opens the "Ticket manual" with the producer, the product and the note's number; the weights are typed and the approval stays. One more slice, and a second way for a truck to enter twice if the scale sends its ticket later. **Recommended: (a),** because the note gives only the net weight, which isn't the one of the scale.
