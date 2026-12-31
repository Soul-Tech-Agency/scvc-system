# From the note to the purchase or the account payable (backlog #154, number proposed)

**Status:** slices 1 to 10 in code (2026-12-30 and 31): the account from the duplicatas, the purchase filled in from the note and tied to it, the partner registered from the note, the ticket tied to the note; slices 11 and 12 (the account of a note without duplicatas) can start · **Track:** Full (money, stock, migrations) · **Modules:** `finance`, `fiscal`, `shared_kernel`, `app` (adapters), frontend (`fiscal`, `finance`, `weighing`, `party`); the backends of `weighing` and `inventory` don't change · **Company kinds:** grain merchant (purchase, scale ticket, account payable) and farm (account payable only) · **Input:** user, 2026-12-29, FIS-44 ("Concordo, mas pode haver uma opção que o usuário consiga sim mexer nessas áreas") and FIS-48 ("Acho interessante ter essa associação com o ticket também, isso auxilia o usuário com valores “pré-preenchidos”") · **Rules:** [fiscal, Invoices](../../../backend/crates/fiscal/docs/invoices.md), [finance, Titles from a note](../../../backend/crates/finance/docs/titles-from-fiscal-notes.md), [finance, Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), [finance, Taxes withheld](../../../backend/crates/finance/docs/withholdings.md), [weighing, Tickets](../../../backend/crates/weighing/docs/tickets.md) · Related: [invoice-import](invoice-import.md), [ADR 0018](../../adr/0018-invoice-import.md)

All names and figures here are invented.

## Problem

An imported note stays "Sem operação" on purpose: importing writes only the note. To register the purchase, somebody types again what is already on the note and on the scale ticket, and must remember to link the note afterwards. Three things go wrong: a figure is mistyped; the same load becomes two purchases, or a purchase and an account; and a purchase whose note was never linked keeps its Funrural in the purchase's month instead of the note's.

| Who | What they need |
|---|---|
| The office clerk of a grain merchant | to check a purchase's figures instead of typing them |
| Who controls the accounts, in a grain merchant or a farm | the bill of a note registered once, never twice |
| The owner | nothing in the stock or in the accounts before a person confirms |

## What exists today

Read in the code on 2026-12-30, not run.

| Piece | State |
|---|---|
| Importing or linking a note | writes only the note and its link: no stock, purchase, or account ([AC-24, AC-34](invoice-import.md)). It stays so |
| "Criar conta a pagar a partir das duplicatas" ([AC-25](invoice-import.md)) | **built** (slice 1 mounted the routes that were missing). A note without duplicatas has no action at all |
| Linking a note by hand | "Editar" on the note (`invoice:update`): one operation per note, a purchase included |
| "Registrar compra" | already opens filled from the address (`produtor`, `produto`, `safra`, `contrato`), takes a price typed in place of the lousa, and asks "A compra tem nota do produtor?". The answer "Sim, a nota já está aqui" names no note |
| The purchase's account | a purchase creates its own account payable, for the net value; another one from the note would be the same debt twice |
| A partner from the note | the API answers the data (`GET /invoices/{id}/partner-draft`), but the partner form doesn't read `nota` nor `retorno`, so it opens empty, although [its spec](../../../frontend/docs/design/screens/party/partner-form.md) asks for it |
| Note and scale ticket | no tie. A purchase names no ticket either |
| The XML reader | number, date and hour, parties, total, duplicatas; not the items (product, quantity, price) nor the natureza da operação |

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| Import | keeps writing only the note; from it, the person may choose to start the purchase or the account payable | 2026-12-29, FIS-44 |
| Filled in, then confirmed | both open filled in, and nothing is written before the person confirms | the same |
| Scale ticket | a received note may be tied to a ticket, which brings its figures to the purchase | 2026-12-29, FIS-48 |
| Account from a note | only when asked and confirmed, once per note, refused when the linked operation already has one | 2026-12-29, FIS-49 |
| Inbound tickets | never create a purchase nor an account | 2026-12-29, BAL-18 |
| Price | whoever registers chooses it; the lousa is the reference, and a difference only warns | 2026-12-29, CVR-04, CVR-06, CVR-24 |
| Funrural | the note's month; it moves by itself and tells; a guide already paid never changes | 2026-12-28; 2026-12-29, FIS-P8 |
| A note of a closed month | goes into the current month, with a remark | 2026-12-29 |

### Defaults of this spec (not user decisions; a "no" changes the text here)

- One purchase per note, one ticket per note, one note per ticket: for a note of three trucks the person types the total (list of 2026-12-30, item 19).
- What the note doesn't say for sure stays empty, with the note's own text beside the field. A product is never guessed by its name.
- A difference between the purchase and the note is shown, never corrected, never a refusal.
- A reversed purchase frees its note.
- The account of a note without duplicatas has one installment, of the note's total, and the person types the due date. Splitting it is editing the account, as today.
- The note's duplicatas don't become the purchase's installments: the producer is paid the net value.
- The account warns about what the partner already has registered for the note's amount up to 30 days before or after its date.

## User stories

- **US-1** As the clerk, I want to start the purchase from the producer's note, so that I check the figures instead of typing them.
- **US-2** As who controls the accounts, I want to start the account payable from any received note, with or without duplicatas, so that no bill is typed by hand.
- **US-3** As the clerk, I want to tie the note to the scale ticket of the load, so that the purchase brings what was weighed.
- **US-4** As the owner, I want a note to give at most one purchase or one account, so that I never pay twice.
- **US-5** As the owner, I want nothing saved before a person confirms, so that importing old notes changes nothing.
- **US-6** As who controls the taxes, I want the purchase to be born linked to its note, so that its Funrural goes to the note's month without anyone remembering it.

## Acceptance criteria

New pt-BR texts are proposed; the designer may adjust them. Examples:

- **N** = received NF-e 4821, issued on 28/10/2026 at 09:30 by João da Silva, a registered producer. One item: "MILHO EM GRAOS", NCM 1005.90.10, 30.000 KG at R$ 1,00. Total R$ 30.000,00. Natureza "VENDA DE PRODUCAO DO ESTABELECIMENTO". No duplicatas. That is 500,00 sc at R$ 60,00.
- **T** = inbound ticket 48213 of 28/10/2026: João da Silva, Milho, safra Milho 2026, final weight 29.700 kg (495,00 sc).
- **S** = received NF-e 733, issued on 20/10/2026 by Posto Estrada, a registered supplier: R$ 1.250,00 of diesel, no duplicatas.
- João's Funrural is withheld at 1,63%. The last lousa of Milho is R$ 58,00. Today is 30/10/2026 and no month is closed, unless the criterion says otherwise.

### Start the account payable

Rules: [Titles from a note](../../../backend/crates/finance/docs/titles-from-fiscal-notes.md).

- **AC-1** Given a note with two duplicatas of R$ 5.000,00, due on 15/11/2026 and 15/12/2026, when "Criar conta a pagar a partir das duplicatas" is confirmed, then one account of R$ 10.000,00 exists with those two installments, and confirming again answers the same account. It is AC-25 of the import, which slice 1 makes reachable.
- **AC-2** Given S, then the note offers "Criar conta a pagar a partir da nota". The preview shows the partner, "1 parcela de R$ 1.250,00, o total da nota.", the category, and "Vencimento", empty and required ("Informe o vencimento."). When it is confirmed with 10/11/2026, then one account of R$ 1.250,00, "NF-e 733 – Posto Estrada", due on 10/11/2026, exists and is tied to the note. When it is closed without confirming, nothing exists.
- **AC-3** Given a note received by the company whose duplicatas could not be read, an older one where they were never looked for, one without an XML, or a CT-e, then AC-2 applies to it too. The first keeps the line "As duplicatas desta nota não puderam ser lidas.".
- **AC-4** Given a note with duplicatas, then the due dates are theirs: a typed one is refused (422 `invalid` on `due_on`).
- **AC-5** The refusals and warnings are the ones that exist: partner not registered, note changed since the preview, account that looks repeated, closed month. And also:
  - an entry note (`tpNF` 0) makes no account, neither one the company issued nor one another company issued: the preview and the confirmation refuse it, and say to register the purchase or the sale when it is one (it may be a return);
  - given a purchase, sale, freight, or account of the same partner with the note's amount and a near date, then the preview lists it, with only the amount and the date for who may not read it, and creating the account asks for a confirmation;
  - given a producer's note, then the preview says that the account comes out without the Funrural and that a grain purchase is registered in "Compras";
  - given a note whose kept file can't be read any more, then the preview says so, and creating the account asks for a confirmation.

### What the note offers

Rules: [import, AC-24, AC-25, AC-34](invoice-import.md), [fiscal, Invoices](../../../backend/crates/fiscal/docs/invoices.md).

- **AC-6** Given N without a link, then its page offers "Registrar compra a partir da nota", "Criar conta a pagar a partir da nota", and "Ligar a uma compra já registrada" (the "Editar" that exists), so that a purchase typed before is linked instead of typed again. Opening any of them and leaving writes nothing.
- **AC-7** Then the purchase is **not** offered: in a farm; for a CT-e; when the company is the note's issuer; for a removed note; for a note already used (AC-41); to a person without the permissions of AC-38.

### What the note fills in the purchase

Rules: [Registrar compra](../../../frontend/docs/design/screens/finance/purchase-form.md), [The producer's note](../../../backend/crates/finance/docs/withholdings.md#the-producers-note).

- **AC-8** Given N, and Milho as the only grain product with NCM 1005.90.10, when the purchase is started, then "Registrar compra" opens with:

| Field | Filled with |
|---|---|
| Produtor | João da Silva, the partner with the issuer's CPF or CNPJ |
| Produto | Milho, by the NCM |
| Safra | the one the form already suggests |
| Quantidade | 500,00 sc (30.000 kg) |
| Data da compra, Hora da compra | the note's, in Brasília's time: 28/10/2026, 09:30. Never after the note's own day: a note issued on 31/10 at 23:30 in -04:00, which is 01/11 at 00:30 in Brasília, opens on 31/10 at 23:59, so that the purchase stays in the note's month |
| Preço por saca | R$ 60,00 under "Pela lousa do dia", with the existing "R$ 2,00 por saca acima da lousa." |
| A compra tem nota do produtor? | "Sim, a nota já está aqui", fixed, with "Nota 4821" |
| Impostos retidos, Como pagar | as the form does today |

  The "Resumo" shows R$ 30.000,00 of value, R$ 489,00 of Funrural, and R$ 29.511,00 to pay the producer.
- **AC-9** Above the fields the form says "Preenchido pela nota 4821. Confira antes de registrar: nada foi salvo ainda." and shows the note's item, its natureza da operação, and its marks ("Sem XML", "Assinatura não verificada"). The natureza is only shown: "REMESSA PARA DEPOSITO" is not a sale, and the person decides.
- **AC-10** Every filled field may be changed, except the answer about the note. Given the price changed to R$ 59,00, then the value is R$ 29.500,00 and the form says "O total da nota é R$ 30.000,00: R$ 500,00 a mais que esta compra.". It never blocks. Given the producer changed to Maria Souza, then the form shows "Na nota: João da Silva." and accepts it, as linking by hand does today.
- **AC-11 Units.** Given the item in TON (30 at R$ 1.000,00) or in SC of 60 kg (500 at R$ 60,00), then the figures are AC-8's. Given any other unit (25 BAG at R$ 1.200,00), then quantity and price stay empty, with "Na nota: 25 BAG a R$ 1.200,00.".
- **AC-12 Rounding.** Given 30.000 KG at R$ 1,0333 and a total of R$ 30.999,00, then the price is R$ 62,00 (61,998 rounded half up), the value is R$ 31.000,00, and the form says "O total da nota é R$ 30.999,00: R$ 1,00 a menos que esta compra.". No cent is adjusted.
- **AC-13 Product.** Given no grain product, or more than one, with the item's NCM, then "Produto" stays empty, with "Na nota: MILHO EM GRAOS, NCM 1005.90.10.".
- **AC-14 Several items.** Given a note with two items, then the producer, the date, the hour, and the answer about the note are filled, both items are listed, and the person fills the rest.
- **AC-15 No XML, or items that can't be read.** Given a note kept with only its PDF, then the producer, the date, and the answer are filled, the number and the total are shown, and the hour is asked, as for any past date. Given an XML whose items can't be read, then the same, with the hour filled, and the form adds "Confira se é uma venda para você antes de registrar.": nobody can tell then if it is the entry note of another company, whose money is to receive.
- **AC-16 Unknown issuer.** Given João is not registered, then "Produtor" stays empty with "O emitente da nota não está cadastrado: João da Silva." and "Cadastrar parceiro" (`partner:create`). The partner form opens in another tab, filled from the note, so that what was typed in the purchase stays; saving it opens the purchase there with him chosen.

### Registering

Rules: [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase).

- **AC-17** Given AC-8, when "Registrar compra" is pressed, then one purchase exists, with everything a purchase has today, and the note is linked to it without anyone linking it. Until the link arrives, the purchase's page says "Ligando a nota 4821…", never "Nenhuma nota anexada a esta compra.".
- **AC-18** Given the answer was lost, when the form is sent again, then there is one purchase and "Este registro já tinha sido salvo. Nada foi duplicado.".
- **AC-19** Given "Definir depois", then the purchase is saved without a price and linked to the note; its account comes with the price, as today.
- **AC-20** "Cancelar" goes back to the note and saves nothing; "Registrar e adicionar outra" is not offered. Given the API called with the note and another answer about it (still to come, or none), then 422 `invalid` on `producer_note`; without an answer, it counts as already here.

### The scale ticket

Rules: [Tickets](../../../backend/crates/weighing/docs/tickets.md).

- **AC-21** Given N and T, when T is chosen in "Ligar a um ticket" on the note, then the note shows "Ticket 48213 · 28/10/2026 · 29.700 kg", and the ticket shows "Nota 4821 · João da Silva · R$ 30.000,00", each a link to the other. No stock, purchase, account, or tax changes.
- **AC-22** The list has the inbound tickets that were not removed, the producer's first, newest first, with the tickets page's search. None is suggested nor tied by itself. A farm has no scale tickets, so the action isn't offered there.
- **AC-23** Refused, 422: an outbound ticket ("Escolha um ticket de entrada."; the note of a sale is linked by its exit ticket, [note-on-ticket](note-on-ticket.md), AC-9 to AC-12); a ticket tied to another note ("Este ticket já está ligado à nota 4820."); a CT-e, or a note whose issuer is the company. A ticket removed at the scale meanwhile is a 404, as one of another company (AC-40), and the screen says "Escolha um ticket de entrada." too.
- **AC-24** The tie may be changed or undone ("Desligar do ticket") by the same people. A purchase already registered doesn't change. A note whose month is closed is refused, as its link is today (`period_closed`).
- **AC-25** Given N tied to T, when the purchase is started, then the product and the harvest chosen on the ticket come from it, the price, the date, and the hour come from the note, and both weights are shown: "Peso na nota: 30.000 kg. Peso final do ticket 48213: 29.700 kg, 300 kg a menos.". The ticket's final weight fills "Quantidade", and the person may change it (list of 2026-12-30, item 18).
- **AC-26** Given the ticket's producer is not the note's issuer, or its product is not the note's, then that field stays empty with both shown: "Na nota: João da Silva. No ticket: Maria Souza.".
- **AC-27** Given T corrected later, then the note shows T as it is now. Given T removed, then the tie stays, marked "Removido", and T fills nothing.
- **AC-28** Given N removed, then the tie ends with its link, and T may be tied to another note.

### Stock and money

Rules: [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase).

- **AC-29** Given N imported, tied to T, opened as a purchase, registered, and linked, then all of it makes exactly one stock movement: the purchase's transfer of the registered quantity from João's balance to the company's own stock. Importing, tying, opening the form, and linking make none.
- **AC-30** Then there is exactly one account payable, the purchase's, for the net value (R$ 29.511,00 in AC-8). The duplicatas of the note, if any, create nothing.
- **AC-31** Given João has less grain in that harvest than the purchase, then it is refused, as every purchase is ([purchase-above-balance](purchase-above-balance.md), AC-1 and AC-12): "O produtor tem 100,00 sc (6.000 kg) nesta safra. A compra não pode passar disso.".

### Funrural

Rules: [Competence](../../../backend/crates/finance/docs/withholdings.md#competence).

- **AC-32** Given today is 03/11/2026 and the person dates the purchase today, then its Funrural ends in October, the note's month: it moves by itself once the note is linked, and the bell tells it, as today. Given October's guide already paid, or October closed, then it stays in November and shows as pending, as today.

### Closed month

Rules: [fiscal](../../../backend/crates/fiscal/docs/period-close.md), [finance](../../../backend/crates/finance/docs/period-close.md).

- **AC-33** Given October closed and N arriving on 12/12/2026 (it is recorded in December, "Nota de 10/2026 lançada depois do fechamento."), when the purchase is started, then the form brings today's date and hour and shows the note's. The purchase, its movement, and its account are of December. Its Funrural stays in December, pending, while FEC-Q1 is open.
- **AC-34** Given N arrived in October and October was closed later, then the purchase can't be started: "O mês 10/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês." (`period_closed`), said when the form opens, before anything is typed, and again by the API. The account from the note has this refusal already.
- **AC-35** Given a purchase date typed in a closed month, then it is refused, as today. Given October closes between the registration and the link, then the link is still made.

### Closed harvest and contract

- **AC-36** Given the harvest is closed, then "A safra Milho 2026 está fechada. Reabra o fechamento da safra antes de registrar esta compra.", as today: nothing is saved, and what is on the form stays.
- **AC-37** Given João has an open contract at R$ 58,00, when "Por um contrato" is chosen, then the contract's price takes the place of the note's, the value is R$ 29.000,00, and the form says "O total da nota é R$ 30.000,00: R$ 1.000,00 a mais que esta compra.". Above what is left of the contract, the existing confirmation is asked.

### Who can, and another company

Rules: [finance, Routes and permissions](../../../backend/crates/finance/docs/routes-and-permissions.md), [import, AC-41](invoice-import.md).

- **AC-38** The owner, or:

| Action | Permissions |
|---|---|
| Open the purchase from the note and register it | `purchase:create` and `invoice:read` |
| Create the account from the note | `title:create` and `invoice:read`, as today |
| Tie and untie a ticket | `invoice:update` and `ticket:read` |
| See the ticket on the note, and have it fill the purchase | `ticket:read`; without it, the note alone fills the form |
| See the note on the ticket | `invoice:read` |

  Registering a purchase from the note doesn't need `invoice:update`. The note's price needs what a typed price needs ("Negociar preço", once it is enforced).
- **AC-39** Given a key or a member that only has `invoice_import:create`, then it starts nothing and ties nothing (403).
- **AC-40** Given a note, a ticket, or a purchase of another company, then 404. Given the same note imported in two companies of the same owner, then they are two notes, each used on its own.

### A note already used, and two people at once

Rules: [Titles from a note](../../../backend/crates/finance/docs/titles-from-fiscal-notes.md), [fiscal, Integration](../../../backend/crates/fiscal/docs/integration.md).

- **AC-41** Given a purchase that names a note, then nothing is saved when the note:

| The note | Answer |
|---|---|
| has a purchase, started from it or linked by hand, that is not `Canceled` | 422 `invoice_has_purchase` (new): "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra." |
| generated an account | 422 `invoice_has_title`: "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação." |
| is linked to an account | 422 `invoice_linked_to_title`: "Esta nota já está ligada a uma conta." |
| is linked to a sale, a freight, or a supplies' purchase | 422 `invoice_operation_has_title`: "Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta." |
| was removed, doesn't exist in the company, or is linked to a payroll account the person can't see | 404 `not_found` |

  The account from a note has these refusals already, except the first: for a note with a purchase it keeps answering `invoice_operation_has_title`, now also in the moment before the link arrives.
- **AC-42** Given N with such a purchase, then its page shows "Ver a compra" and offers neither action, and, when the purchase was started from it, N can't be linked to anything else nor unlinked by hand (`invoice_has_purchase`). A purchase N was linked to by hand is still changed or undone in "Editar", because it may be the wrong one (*proposed*).
- **AC-43** Given that purchase reversed ("Estornar compra", after any payment on its account is reversed, as today), then N offers both actions again, and what is started takes the old link's place; today a link to a reversed purchase still refuses the account. A purchase left `Reverted` (undone with a payment still on its account) keeps its note.
- **AC-44** Given two people registering a purchase from N at once, then one is saved, and the other gets `invoice_has_purchase`, "Ver a compra" (`purchase:read`), and keeps what was typed. The same when one registers the purchase while another creates the account from N or links N by hand: the first to save wins, and there are never two.

### The note cancelled at the SEFAZ later, or removed

Rules: [import, AC-36](invoice-import.md), [Competence](../../../backend/crates/finance/docs/withholdings.md#competence).

- **AC-45** The system doesn't ask the SEFAZ about received notes: given N cancelled there after the purchase, then nothing changes by itself, and no screen says that a received note is valid or cancelled. Whoever learns of it removes the note here.
- **AC-46** Given N with a purchase, when "Remover nota" is pressed, then the question adds "A compra desta nota continua valendo: o grão e a conta não mudam. Se ela não vale mais, estorne a compra.", with "Ver a compra". Confirmed, the purchase, its movement, and its account stay; only the month of its Funrural is worked out again without the note, held as in AC-32.
- **AC-47** Given N removed and imported or attached again, then it comes back without ticket and linked only to its purchase, the one opened from it or the one it was linked to by hand, while that purchase isn't canceled; any other link stays behind. So while its purchase lives, N comes back linked to it, isn't accepted with another operation (`invoice_has_purchase`), and never starts another. A note issued to replace N is another note, linked to the same purchase in "Editar". A purchase may have several notes, one for each load, so linking a second one by hand is never refused, only warned about: "Esta compra já tem a nota 4820. Se esta é de outra carga, pode ligar também.", under the purchase chosen in "Anexar nota" or "Editar".

### Audit, export, and what is already stored

Rules: [production data](../../../backend/docs/production-data.md).

- **AC-48** The purchase's audit record names the note; tying and untying are audited with who, when, before, and after. The company's export has the note each purchase was started from and the ticket of each note; the company purge deletes both.
- **AC-49** Given the release, then no stored note, purchase, account, or ticket changes, and the system links or ties no old note.

## Notes for the Architect

- **An ADR comes before slice 4.** ADR 0018, Decision 10, asks for one of its own before a note creates a purchase. The next free number is 0060. It settles the four points below.
- **Why `finance` must know the note.** Rejected: the screen registering the purchase and then linking the note (two people, or a lost connection in between, leave two purchases, or one without its note); and `fiscal` creating the purchase (the rules of price, stock, and tax would live in two modules). So `POST /purchases` takes one optional field, `fiscal_invoice_id`, and a purchase holds its note until it is `Canceled`: a nullable column on `finance.purchases` with a unique index only over purchases that name a note and are not `canceled`.
- **The lock** is the one the account and the note's link already share (`nfe-title:<invoice_id>`), and the note is read through the existing `FiscalNoteReader`. The note's month (`recorded_month`, else `issued_on`) joins the months the purchase checks, as in the account from a note.
- **The link is written by `fiscal`,** from `PurchaseRegistered` with the note as an optional field (payloads only grow). It checks the month no more (AC-35) and publishes only `FiscalNoteChanged`, like a link made by hand: `inventory` never hears of it, and the Funrural takes the path that exists.
- **The tie** is a table of `fiscal` whose key is the pair note and ticket, with one-to-one kept by the usecase under a lock, so that several, if it ever comes, drops nothing. Its foreign key to the note deletes in cascade, like the note's other tables; otherwise the purge of an older version would fail.
- **The draft** is `GET /invoices/{id}/purchase-draft`, a pure read of the stored XML like `partner-draft`. **The reader never refuses a note it accepts today** because of an item: the items come as unreadable, as the duplicatas do, and their number is bounded.
- **The assistant** gets nothing new: the new routes are `closed`. The new field of `POST /purchases` still enters its catalogue, which is close to its ceiling of 300,000 bytes: no description on it.
- **Way back:** an older version ignores the column and the table, and sees the link as one made by hand. A purchase saved right before going back may have to be linked by hand.

## Slices

Each is at most one day, in the order to build. "Useful" says what the user has once it is live.

| # | What | Owner | Migration | AC | Needs | Can run beside | Useful |
|---|---|---|---|---|---|---|---|
| 1 | Switch on the account from the duplicatas: the `FiscalNoteReader` adapter (`fiscal::find_note_for_title` and `party::find_partners_by_document` exist), the router mounted, the contract files | `app` (integration) | no | 1, 5 | nothing | 6, 9 | **an account from any note with duplicatas** |
| 2 (in code) | The reader gives the items and the natureza; `PurchaseRegistered` gains the optional note, empty until slice 4 | `shared_kernel` (integration) | no | 9, 11 to 15 | 1 (same owner) | 6, 9 | — |
| 3 (in code) | The purchase's draft from a note, read only | `fiscal` | no | 7 to 16, 33, 34 | 2 | 4, 6 | — |
| 4 (in code) | A purchase names its note: the field, the refusals, the months, the event; the account from a note looks at the note's purchase, not at an old link | **`finance`** | **yes, additive:** one nullable column and its partial unique index | 17 to 20, 29, 30, 34, 38 to 41, 43, 44, 48, 49 | 1, 2, the ADR | 3, 6, 9 | — |
| 5 (in code) | The note follows its purchase: the link from the event, no other link while the purchase lives; the note's page data shows its purchase, and its account also without duplicatas | `fiscal` | no | 17, 29, 32, 35, 42, 43, 47 | 4; after 3 (same owner) | 6, 11 | — |
| 6 (in code) | The partner form opens filled from the note and comes back to where it was called | frontend `party` | no | 16 | nothing | all | **"Cadastrar parceiro" works in the import too** |
| 7 (in code) | "Registrar compra" filled by the note, and the actions on the note's page | frontend `finance` and `fiscal` | no | 6 to 16, 18 to 20, 31, 33, 34, 36, 37, 44 | 3, 4, 5, 6, the designer | 9, 11 | **the purchase starts from the note** |
| 8 (in code) | After the purchase: the link arriving, the note already used or free again, the warning on removing | frontend `finance` and `fiscal` | no | 17, 42, 43, 46 | 7 (same folders) | 9, 11 | the note tells what became of it |
| 9 (in code) | The note's ticket: tie, untie, read, filter the notes by ticket, export | `fiscal` | **yes, additive:** one new table | 21 to 24, 27, 28, 38 to 40, 48, 49 | nothing; in line with 3 and 5 (same owner), so it may go first | 1, 2, 4, 6, 7, 8 | — |
| 10 | The ticket on the note, the note on the ticket, and the ticket filling the purchase: slices 4 and 5 of [note-on-ticket](note-on-ticket.md) | frontend `fiscal`, `weighing`, and `finance` | no | 21 to 28, 38 | 9; for the purchase, 8 too | 11 | **the purchase brings what was weighed** |
| 11 | The account of a note without duplicatas: `due_on` | **`finance`** | no | 2 to 5 | 4 (same owner) | 5, 7 to 10 | — |
| 12 | Its preview on the note's page | frontend `fiscal` | no | 2 to 4, 6 | 5, 11; after 10 (same folder) | — | **an account from any received note** |

- **Slice 7 is the tightest:** if it doesn't fit in a day, the actions on the note's page (AC-6, AC-7) go to slice 8. AC-45 says what the system doesn't do, so no slice builds it.
- **`finance` has two slices, 4 and 11,** and only one of them has a migration. Slice 11 can wait without holding the purchase.
- The longest line is 1, 2, 4, 5, 7, 8, 10, 12.
- **Designer** before slice 7, beside 1 to 6: `fiscal/import.md` section 11, `finance/purchase-form.md`, `finance/purchase.md`, `weighing/ticket.md`.
- Each backend slice ends with its integration step (`app` adapter, `openapi.json`, `schema.ts`), one at a time, and writes its rules in the same change: 1 in `fiscal/docs/import.md`; 2 in `shared_kernel/docs/nfe.md` and `events.md`; 3, 5, and 9 in `fiscal/docs/invoices.md`, `integration.md`, and `period-close.md`; 4 in `finance/docs/purchases-sales-withdrawals.md`, `titles-from-fiscal-notes.md`, `integration.md`, and `period-close.md`; 11 in `titles-from-fiscal-notes.md`.
- **A text that changes:** AC-25 of [invoice-import](invoice-import.md) says that a note without duplicatas doesn't show the action. The decision of 2026-12-29 is newer; slice 11 updates it.

## Out of scope

- Creating, linking, or tying anything without a person; suggesting which ticket or purchase a note belongs to. The suggestion of a link (AC-7, AC-27 of the import) and linking a note by hand to an account, which answers an error today, are the other parts of ADR 0018 S5 still missing; they are not in these slices.
- Starting a sale or a freight from a note; a supplies' purchase (Q-3); the company's own entry note (Q-4).
- Asking the SEFAZ whether a received note was cancelled.
- A note for future delivery and its remittances (#109).
- Several purchases from one note, or several items in one purchase.
- Tying a purchase directly to a ticket.
- Starting a purchase from a note through the assistant.

## Open questions

- **Q-1 and Q-2** (which weight fills the purchase, and one note for several loads) went to the user in the list of 2026-12-30, items 18 and 19, "vou seguir assim se você não disser nada": AC-25 and the defaults have what was followed.
- **Q-3. Notes of supplies also start "Compra de insumos"?** Until then, a farm starts only the account payable. (a) later, with the slice that receives and checks the supplies (FAZ-25), because a supplier's note has several products to match one by one; (b) now, with one more slice in `finance`. **Recommended: (a).**
- **Q-4. Entry notes that the company itself issued in another system and imported here also start a purchase?** (a) no, until the accountant answers which entry notes the company issues ([fiscal, Pending](../../../backend/crates/fiscal/docs/pending.md)); (b) yes, which needs the import to keep whether the note is of entry or exit. **Recommended: (a).**
