# One customer with all its branches in the same sale contract (backlog #139)

**Status:** specified (2026-12-30); slices 1 to 9 can start; no new question for the owner (question 45 of the list of 2026-12-30 only holds slices 11 and 12) · **Track:** Full (notes, money) · **Modules:** `party`, `fiscal`, `finance` (small), frontend; later `printable_forms`, `weighing`, `inventory` · **Company kinds:** both, as sale contracts · **Input:** user, 2026-12-29 (CON-17) · **Design:** [ADR 0044](../../adr/0044-partner-fiscal-documents.md) (Revision 2 wins, except in the default marked below) · **Replaces:** slices 2 to 4 of [sale-contract-several-buyers](sale-contract-several-buyers.md) (#71) and the establishments of #124

All names and figures here are invented. 1 sc = 60 kg.

## Problem

Comprador Exemplo Ltda buys 6.000 sc of Milho in one contract, and each truck gets its note in the CNPJ of the branch that receives it. Today a customer has one CNPJ. So each branch is registered as another customer and added to the contract in "Outros compradores": the bills and the credit of one customer are split in three, and a company that has nothing to do with it can be added too.

## What each thing follows

| | Follows | Example |
|---|---|---|
| Contract: price, quantity, "Entregue", what is missing | the customer | 6.000 sc for all the branches together; none has a quantity of its own |
| Load, stock and sale | the customer (the scale's codes of the three branches are linked to it, as is already allowed) | the branch is the one of its note; until then, "Sem nota" |
| **Note** | **the branch**: CNPJ, inscrição estadual, address, and the tax rule of its state | Filial Sul, in another state, uses the rule for outside the state |
| **Bill** | **the customer**; it shows the branch of the load's note | 500 sc × R$ 70,00 = R$ 35.000,00, of Comprador Exemplo Ltda, "Nota 1203 · Filial Sul" |
| **Credit** | **the customer** | money left over from a load of Filial Norte pays the bill of one of Filial Sul |
| **Limit** | **the customer**: the contract's quantity, added up over all the branches. Above it, today's question: "Lançar acima do contrato?" | the system has no limit in money for a customer, and none is created |

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| One customer | "não vai mais ser vários compradores, e sim várias filiais que precisam estar em apenas uma entidade, era já pra estar assim" | CON-17 |
| When the branch is chosen | only when the note is issued; no quantity per branch, only how much each one got so far | 2026-11-03 |
| Which CNPJs | the same root (first 8 digits). None is the main one: with more than one, a person always chooses | 2026-12-14 |
| Where they are changed | only in "Documentos fiscais", on the customer's page | 2026-12-15 |
| Payment | through the CNPJ of the note | 2026-11-03 |
| Branches registered as customers | joined into one, with undo, each group only after his "pode aplicar" | 2026-12-14 |

**Reading taken for the bill.** "Apenas uma entidade" is the newer answer, so the bill belongs to the customer, and the CNPJ of the note is shown on it. This replaces AC-12 of #71, where the bill moved to the CNPJ of the note. A note canceled and issued to another branch then moves no money.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- Any branch of the customer may get a load of any of its contracts. A list of allowed branches per contract waits until he asks for one.
- "Outros compradores" goes on, only for branches of the same company, until those customers are joined (slice 11). ADR 0044 (D5, R2.5) closes it earlier, after a look at production; this way nothing waits for question 45, and a customer registered in three keeps its contract.
- Several CNPJs are for companies that aren't carriers. A producer's CPF with several inscrições stays as today. A carrier's CNPJ goes on the note too, and the ADR has no rule for choosing it: a carrier keeps one CNPJ per registration.

## What exists

| Piece | State |
|---|---|
| Several CNPJs on one customer: table, routes, same root, one CNPJ per company, no main one | in use, but the second CNPJ is refused by a switch (`SEVERAL_DOCUMENTS_OPEN`); there is no screen |
| The CNPJ each note went to, issued here or imported | already kept on every note (`recipient_document`) |
| Who reads the customer's single CNPJ, which becomes empty with the second one | it would show as "Cadastro incompleto", no note could be issued, and an imported note wouldn't find it: slices 2 and 3 |

## User stories

- **US-1** As the clerk who issues the notes, I want to choose the branch when I issue, so that one contract serves all of them.
- **US-2** As the trader, I want one customer, so that its contract, bills and credit are in one place.

## Acceptance criteria

**Contract 901/2026:** Comprador Exemplo Ltda, 6.000 sc of Milho at R$ 70,00. Its CNPJs: Matriz 11.222.333/0001-81, Filial Norte 11.222.333/0002-62, Filial Sul 11.222.333/0003-43, in another state. **L** is a load of 500 sc of 12/01/2027.

### The contract

- **AC-1** Given a buyer with another root being added in "Outros compradores", then it is refused: "Este comprador é de outra empresa. Faça um contrato para ele." Given one of the two without a CNPJ: "Informe o CNPJ dos compradores antes: o contrato aceita só filiais da mesma empresa." The same by the API and by the assistant.
- **AC-2** Given a contract that already has a buyer of another company, then nothing changes in it: it is delivered, billed and edited as today. Only adding another one is refused.

### The customer

- **AC-3** Given Comprador Exemplo Ltda with one CNPJ, then "Documentos fiscais" on its page lists it, and "Adicionar filial" asks for the unit's name, CNPJ, inscrição estadual and address, with today's refusals (another root, a CNPJ of another customer, two people adding the same one). The list is in the order of the names, and none is marked as the main one. It needs `partner:update`. "Novo parceiro" still asks for the first CNPJ; after that these fields are changed only here, and the customer's own form stops asking for them.
- **AC-4** Given its three CNPJs, then any of them finds the customer, in the search and in an imported note, and the list says "3 documentos", never "Cadastro incompleto". The same for a supplier. Given someone registered as a carrier: "Uma transportadora tem um CNPJ só. Cadastre a outra unidade separada.", and who has several can't become a carrier.
- **AC-5** Given a CNPJ with the root of a registered customer, typed in "Novo parceiro" or read from an imported note, then the system says "Este CNPJ é de uma filial de Comprador Exemplo Ltda." and offers "Adicionar como filial" before "Cadastrar separado".

### The note

- **AC-6** Given L, when "Emitir nota fiscal" is chosen, then the person chooses among the three, with nothing marked. Without a choice: "Escolha o CNPJ do comprador para esta nota." The note goes with the CNPJ, inscrição, address and tax rule of that branch. With one CNPJ nothing is asked, and it is shown.
- **AC-7** Given Filial Sul without an address, then today's refusal names it: "O cadastro da unidade Filial Sul está incompleto: falta o endereço. Complete-o antes de emitir a nota." ("unidade", because the name is typed, as in "Armazém Central"; *proposed*)
- **AC-8** Given the assistant, then it asks which one and never chooses. The preview shows the branch. If somebody changes the branch's data, or the person changes the branch, after the preview, then another preview is needed, as today.
- **AC-9** Given a note rejected and sent again, or one whose answer was lost, then it goes to the same branch, without asking. To change the branch, a new note is issued.
- **AC-10** Given a person who issues but can't see customers, then the dialog shows the names and CNPJs of the three, and nothing else of the customer. A CNPJ of another customer or of another company: 404. One used by a note still being sent can't be removed: "Este CNPJ está em uma nota que ainda está sendo enviada."

### Bill, credit and limit

- **AC-11** Given the note of L authorized to Filial Sul, then the bill is the same, R$ 35.000,00, same date, of Comprador Exemplo Ltda, with a new line: "Nota 1203 · Filial Sul · 11.222.333/0003-43". Given that note canceled and another issued to Filial Norte, then only this line changes. Who can't see notes doesn't see it; who can't see customers sees the CNPJ without the branch's name.
- **AC-12** Given 3.500 sc with a note to Filial Norte, 2.000 to Filial Sul and 500 without one, then the contract shows "Entregue 6.000 sc" and the three figures, which add up to it. A note from another system counts when it is imported and linked to the sale. A load divided between two contracts counts only its part in each.
- **AC-13** Given the 6.000 sc delivered, then putting one more load in the contract asks "Lançar acima do contrato?", whichever branch it goes to.
- **AC-14** Given R$ 35.000,00 already received for a load of Filial Norte that was undone, and kept as credit, then it pays the bill of a load of Filial Sul. (Works by itself: one customer. The credit is built and still off.)
- **AC-15** A contract "a fixar", with the lousa of the day, or with troca, which refuses "Outros compradores", has loads to several branches, because the buyer is one. Choosing the branch changes no date, stock or value: a closed month or harvest refuses only what it refuses today.
- **AC-16** Given "Imprimir contrato" of a customer with several CNPJs, then the CNPJ, inscrição and address print as a line to write on, as an empty value does today; from slice 9 on, the dialog asks the branch.

### Branches registered as customers today

- **AC-17** Given Filial Norte with two open bills, R$ 20.000,00, and Filial Sul with one, R$ 15.000,00, when the owner joins them to Comprador Exemplo Ltda, then the customer has the three, R$ 35.000,00, and every total is equal before and after. Undoing it gives each one its own back. The rest is ADR 0044, D7: preview, only the owner, never the assistant.
- **AC-18** Until then, the CNPJ of a branch registered as a customer is refused in "Adicionar filial", and its bills and credit stay its own.

## Data that exists and older versions

Slices 1 to 9 have no migration and change no record. If an older version comes back while a customer has several CNPJs, it shows "Cadastro incompleto" and refuses the note: it never sends one to the wrong branch. The switch opens in the same publication as slices 2 to 4, or later, never before.

## Notes for the Architect

- **Slice 1:** `contract/register.rs:334`, and `contract/update.rs:252`, which already separates the added ones.
- **Slice 2 (built):** `find_partners_by_document`, `find_employee_partners`, the farm's link and "Cadastro incompleto" look at every active CNPJ when the single one is empty; a document removed from an employee stays hidden from the assistant (`find_removed_employee_documents`); saving a customer whose documents changed meanwhile is a 409, and it gives the customer's address to the only CNPJ just when this edit changed the address. `find_fiscal_documents` gives slices 3 and 7 to 9 each branch with its own address. `find_partner_documents` is still the single one: it gives the root in slice 1's rule.
- **Slice 3 (built):** `prepare` (`fiscal/.../invoice/issuing.rs`) gets the chosen document, and the derived profile comes from it. The resend and the 5-minute check take it from the note's own `recipient_document`, so the two columns of ADR 0044 (3-B) can wait. A profile set by hand is the customer's, for all its branches; the preview shows the rule used. The customer's tax profile page still reads the single document (`partner_tax_profile/mod.rs:44`): with several, it suggests none.
- **Slice 5 (server built, off):** with `SEVERAL_DOCUMENTS_OPEN`, a second document only for who has a CNPJ and isn't a carrier, and who has several can't become one (`carrier_single_document`). The last sentence of AC-10 holds for another number too, on any of several, named or not (`document_in_use`); with one CNPJ, correcting it stays free, because a note not signed yet follows the registration. A note sent again, or left unsigned, goes to the corrected CNPJ of its branch (AC-9): the number of before stays as a removed document. When two branches had that number, the note isn't sent again: a new one is issued. Missing: the screens.
- **Slices 6 and 7** need no new route: the search finds by the first 8 digits, and `GET /invoices?operation=sale&operation_id=` answers the CNPJ. **Slice 8** needs a read by sale, imported notes included: `active_issued_invoices_for_sales` has only the ones issued here.
- In the same change: `sale-contract-several-buyers.md`, `contract-buyers.md`, `contracts.md` (Several buyers), `issuing.md`, `partners.md`. The choice in the dialog is drawn in `frontend/docs/design/screens/fiscal/issue-invoice-dialog.md`; "Documentos fiscais" has no screen design there yet.

## Slices (each at most a day, except 11)

| # | What goes live | Module | Migration | Depends on |
|---|---|---|---|---|
| 1 | A contract takes only branches of the same company (AC-1, AC-2) | `finance`, frontend | no | nothing |
| 2 | Any CNPJ finds the customer, and several aren't "incompleto" (AC-4): built, 2026-12-31 | `party`, `app` | no | nothing |
| 3 | The note to the chosen branch, in the API (AC-6 to AC-10): built, 2026-12-31 | `fiscal`, `app`, `mcp` | no | 2 |
| 4 | The choice in "Emitir nota fiscal" (AC-6 to AC-9): built, 2026-12-31; with one CNPJ the dialog shows nothing new; after a rejection, "Emitir para outro CNPJ" on the sale | frontend | no | 3 |
| 5 | "Documentos fiscais", and the switch opens (AC-3, AC-4; AC-13 to AC-15, which are tests): server built, off, 2026-12-31 | `party`, frontend | no | 2 to 4 |
| 6 | "Adicionar como filial" in "Novo parceiro" and in the import (AC-5) | frontend | no | 5 |
| 7 | The branch on the bill and on the sale (AC-11) | frontend | no | 5 |
| 8 | The figures of each branch on the contract (AC-12) | `fiscal`, `finance`, frontend | no | 5 |
| 9 | The branch on the printed contract (AC-16) | `printable_forms`, frontend | no | 5 |
| 10 | The scale's code of a branch suggests it in the note (ADR 0044, 3-D) | `weighing`, `inventory`, `finance`, `fiscal` | three empty columns | 5 |
| 11 | Joining customers: preview, one part per module, undo, screen (3-E to 3-H; several days) (AC-17, AC-18) | all of these | yes | 5; question 45; "pode aplicar" for each group |
| 12 | "Outros compradores" takes no one else | `finance`, frontend | no | 11 |

**Slices 1 to 9 serve a customer whose branches aren't registered yet. The ones he has today, split in several, become one only with slice 11.** Slices 1 and 2 can run at the same time, and so can 6 to 9, except where they touch the same page.

**Out of scope:** quantity, price or limit per branch; saying which branch paid, on the receipt (decided, later: ADR 0044, D3); purchase contracts; dropping the old tables and columns, which needs his yes.
