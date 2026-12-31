# Suggesting what a note belongs to (backlog #182, number proposed)

**Status:** its only slice built in code, not verified (2026-12-31); no question for the owner · **Track:** Full (one module reads another's records, by permission) · **Modules:** `app`, `fiscal`; no screen · **Company kinds:** farm and grain merchant · **Input:** user, 2026-12-29 (FIS, contradiction 10) and 2026-11-05 (AC-7 and AC-27) · **Completes:** [invoice-import](invoice-import.md) · **Design:** [ADR 0018](../../adr/0018-invoice-import.md), Decision 7

All names and figures here are invented. "Note" is the nota fiscal and "bill" the conta a pagar or a receber.

## Finish it or take it out?

**Finish it: less than a day.** The search, the rule, the line in the import, the alert "Sugestão de vínculo" on the note's page and their texts are built. One function, between the two modules, always answers "none". Taking everything out would be more work.

- There is no empty button on the screen: the alert only shows when there is a suggestion, so today nobody sees anything.
- "Ligar a um ticket" ([note-on-ticket](note-on-ticket.md), #176) doesn't replace it: it is for the sales whose note was issued elsewhere, and a person chooses the ticket. This one is for the notes the company receives (purchases, inputs, freights), and for the sales without a ticket.

He asked "O que você recomenda?", and the recommendation was "Sugerir pelo produtor, data e valor, e a pessoa confirma". It is also what he had answered in November: a suggestion only when exactly one matches, never applied without a confirmation.

**Default of this spec** (not a user decision): "date" is 30 days before or after the note, as in the warning of an equal bill.

## User story

- **US-1** As the clerk, I want the note to point to its purchase, so that I link it with one press instead of looking for it.

## Acceptance criteria

**N** = note 4821 of Fornecedor Exemplo, 10/10/2026, R$ 21.960,00. **C** = a purchase of inputs of 12/10/2026, from the same supplier, with the same value and without a note.

- **AC-1** Given N and C, then N's page shows "Sugestão de vínculo": "Compra de insumos · 12/10/2026: mesmo parceiro e mesmo valor.", with "Vincular" and "Escolher outro". The date shows once. Nothing is saved before "Vincular", which links by today's rules.
- **AC-2** Given the import, then the line reads "Sugestão: Compra de insumos, 12/10/2026 (mesmo parceiro e mesmo valor)." before, and has "Vincular" after. Each note is linked with its own press, never all at once.
- **AC-3** Then there is no suggestion when two match; when two notes of the same import match C, on either line; when the value differs by one centavo; when there are more than 30 days between them; when C already has a note or was undone; when N is linked, or already made a bill (the link would be refused).
- **AC-4** Given C is found and the person may not read the purchases of inputs, then nothing is suggested. The same for grain purchases, sales and freights. Two that match are two, also when the person may read only one of them.
- **AC-5** A bill is never suggested: a note can't be linked to one. A purchase of another company is never found. The answer to an integration key follows the same rules.
- **AC-6** Given the search fails or takes more than 3 seconds, then N's page and the import answer as usual, without a suggestion.

Linking N to a grain purchase may move the month of its Funrural, exactly as linking it by hand does today.

## Notes for the Architect

- `matching_operations` (`backend/app/src/adapters/finance_operation_directory.rs:125`) calls `finance::find_matching_operations`, which exists and is tested, with `titles: false`, and drops what is more than 30 days away. Asking for bills would let "Vincular" answer an error 500: line 24 of the same file doesn't know a bill.
- The label goes without the date ("Compra", "Compra de insumos", "Venda", "Frete"): the one from `finance` has it, and both screens add it again.
- The permission of AC-4 is checked in `fiscal`, after the rule of "exactly one", where the actor is known: `invoice/detail.rs:163` and `import/view.rs:219`. `Visibility` only knows bills and payroll.
- These tests expect "none" with the adapter empty, and stay right only where nothing matches: `finance_operation_directory.rs:300`, `fix_invoice_detail_matching.rs:306`, `qa_fix_invoice_detail.rs:390`, `485`, `487` and `577`. Update `fiscal/docs/import.md` and `integration.md`, which say that nothing is suggested yet.

## Slice

| # | What goes live | Module | Migration | Depends on |
|---|---|---|---|---|
| 1 | The suggestion on the note's page and in the import (AC-1 to AC-6) | `app`, `fiscal` | no | nothing |

No data changes, and an older screen already shows the suggestion. It fits any publication, after what the owner put first.

**Out of scope:** close values; a purchase with a note for each load (the delivery notes of one sale are in [future-delivery-note](future-delivery-note.md), #109); linking by itself.
