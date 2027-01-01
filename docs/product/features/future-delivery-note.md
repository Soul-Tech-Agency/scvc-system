# Future delivery: one sale, several notes, one debt (backlog #109)

**Status:** its three slices in code (2026-12-30 and 2026-12-31), not verified, the first for the big release; no question for the owner, two for the accountant · **Track:** Full (money); slice 3 Normal · **Modules:** `fiscal`, `finance`, `shared_kernel`, `app`, frontend (`fiscal`) · **Company kinds:** farm and grain merchant · **Input:** user, 2026-11-26 (directive 4.1) and 2026-12-29 (FIS-50) · **Rules:** [Titles from fiscal notes](../../../backend/crates/finance/docs/titles-from-fiscal-notes.md), [Invoices](../../../backend/crates/fiscal/docs/invoices.md)

All names and figures here are invented. "Note" is the nota fiscal and "bill" the conta a pagar or a receber.

## Problem

Fornecedor Exemplo sells 10.000 kg of fertilizer for R$ 50.000,00 and delivers it in five trips. He issues one note for the whole value (the **invoice note**, CFOP 5.922) and one with each trip (the **trip notes**, CFOP 5.116 or 5.117), R$ 10.000,00 each. Six notes add up to R$ 100.000,00, and the debt is R$ 50.000,00.

From the big release on, "Criar conta a pagar a partir das duplicatas" makes a bill from an imported note, and to it these six are ordinary notes.

## Can something be counted twice?

| | Twice? | Why |
|---|---|---|
| **Bill** | **Yes, with no warning** | (a) The invoice note makes the bill; then the purchase is registered, for the stock, and makes its own: registering a purchase never looks at the bills. (b) The purchase or the bill exists, and a trip note brings a duplicata: the warning of an equal bill looks for the same value, and R$ 10.000,00 isn't R$ 50.000,00. Only a note already linked to the purchase is refused |
| Stock | Not by a note. By a person, yes | No note moves the stock, and grain enters only by ticket. Who registers one purchase of inputs from each note doubles the stock and the bill (AC-12) |
| Contract | No | It counts its purchases and sales, never the notes |
| Funrural | Not the amount | It is computed on each purchase. The month is the one of the oldest note linked to the purchase: question 1 for the accountant |

In production nothing needs repair: there the button doesn't work yet, so no bill was made from a note.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| One debt | "Nota futura de R$ 50.000,00 e remessas do mesmo produto: só uma dívida de R$ 50.000,00." | FIS-50, "Concordo" |
| Which notes | recognized by the CFOP: 5.922 and 6.922; 5.116 and 5.117 | 2026-11-26 |
| The invoice note | makes no bill from its duplicatas, and the screen says why | 2026-11-26 |
| The trip note | linked to its invoice note | both |

**Reading taken:** neither kind makes a bill; the purchase or the sale does. If the invoice note made it, the purchase registered later for the stock would make another one.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- One item with these codes is enough: the duplicatas belong to the whole note. The codes of sales to another state (6.116 and 6.117) count too.
- A complementary note (`finNFe` 2) is neither of the two, whatever its codes: it charges something more than the sale, so it makes its bill.
- The bill typed by hand in "Contas a pagar" is untouched. It is the way for what isn't stock, such as a machine.
- Nothing is linked by itself.
- **What is left to deliver isn't counted from the notes.** It already has its place: "Falta receber" on a purchase of inputs ([farm-input-receipt](farm-input-receipt.md), #107, once its switch is on; until then the purchase enters the stock whole) and "Falta entregar" on a grain contract. A second count, from the notes, would disagree with the scale.

## User stories

- **US-1** As who pays the bills, I want one debt for one purchase, however many notes the supplier sends, so that nobody pays twice.
- **US-2** As the clerk, I want to be told why a note makes no bill and what to do instead.
- **US-3** As the clerk, I want to see which sale a trip note belongs to, so that I link it to the right purchase.

## Acceptance criteria

**N** = note 1234 of Fornecedor Exemplo, 10/11/2026, R$ 50.000,00, CFOP 5.922, one duplicata due 10/02/2027. **T** = note 1301, 15/01/2027, R$ 10.000,00, CFOP 5.117, one duplicata.

### Neither note makes a bill (slice 1)

- **AC-1** Given N, when "Criar conta a pagar a partir das duplicatas" is pressed, then the window has no form and says "Esta é uma nota de venda para entrega futura: a mercadoria vem depois, em outras notas. Para a dívida não entrar duas vezes, ela não vira conta aqui. Registre a compra de insumos (a conta nasce dela) ou, se for grão, o contrato. O que não é do estoque, lance em Contas a pagar."
- **AC-2** Given T, then it says "Esta nota é uma entrega de uma venda para entrega futura: o valor já faz parte dessa venda. Para a dívida não entrar duas vezes, ela não vira conta. Se a compra ainda não está no sistema, registre a compra."
- **AC-3** Given the company is who sells, then N says "Esta é uma nota de venda para entrega futura: a mercadoria sai depois, em outras notas. Para o valor não entrar duas vezes, ela não vira conta aqui. Registre a venda (a conta nasce dela) ou, se for grão, o contrato.", and T says "Esta nota é uma entrega de uma venda para entrega futura: o valor já faz parte dessa venda. Para o valor não entrar duas vezes, ela não vira conta. Se a venda ainda não está no sistema, registre a venda."
- **AC-4** Given an integration key, or a window opened before the update, then the bill is refused with the same text (422 `fiscal_note_future_delivery`), and nothing is saved.
- **AC-5** Given a note with three items and only one with 6.117, then it is a trip note. With 5.922 in any item, it is an invoice note.
- **AC-6** Given a note that already made its bill, then its page shows that bill, as today, and nothing changes in it.
- **AC-7** Given an ordinary sale (5.101, 5.102), or a note whose codes are missing or can't be read, then everything is as today, importing and opening included. Given the kept file can't be read, today's warning and confirmation stay.
- **AC-8** Given N imported months ago, then AC-1 holds without importing it again.

### The trip note shows its sale (slices 2 and 3)

- **AC-9** Given T's file names N, then T's page says "Entrega da nota 1234", with the link to N; when N isn't in the system, "Entrega da nota 1234, que não está no sistema.". When the file names no note, "Entrega de uma venda para entrega futura.". N's page says "Venda para entrega futura: a mercadoria vem em outras notas."; when the company is who sells, "Venda para entrega futura: a mercadoria sai em outras notas."; when it is neither, "Venda para entrega futura: a mercadoria é entregue em outras notas." (2026-12-31).
- **AC-10** Given a normal note (`finNFe` 1) of the same issuer that names N and has another code (6.107, a sale to who isn't a taxpayer in another state), then it is a trip note all the same, for AC-2 too. If N isn't in the system, or the note names more than 20 notes of that issuer, nothing tells it apart, and it is an ordinary note.
- **AC-11** Given N is linked to a purchase and T to nothing, then T's page, for who may link it, has "Sugestão de vínculo": "A nota 1234, desta mesma venda, já está em uma compra. Vincule esta nota à mesma compra.", with "Vincular" and "Escolher outro", as today. That the purchase already has a note doesn't stop it, and it comes before a suggestion by equal value ([note-operation-suggestion](note-operation-suggestion.md), #182). Before "Vincular" nothing is saved; after it only the link changes, by today's rules. A purchase that was canceled or undone, or that the person can't read, isn't suggested.
- **AC-12** Given N is on one purchase of inputs and T on another, then T's page warns "A nota 1234, desta mesma venda, está em outra compra de insumos. Confira se a compra não foi registrada duas vezes.". Grain isn't warned: each load has its own purchase.
- **AC-13** Given N is of another company, removed or purged, then for T it isn't in the system. Given N was cancelled at the SEFAZ, then the link stays and N's page shows it cancelled, as today.
- **AC-14** Given a complementary note (`finNFe` 2) of R$ 2.000,00 that names N, whatever its code, then its page shows no sale and it makes its bill, as an ordinary note. An adjustment (3) or a return (4) note that names N is no trip note by it either.

## Each case

| Case | What happens |
|---|---|
| Closed month or harvest | refusing and showing write nothing; linking follows today's rules |
| Two people at once | the refusal is checked again when the bill is saved, under today's lock. One bill per note, as today |
| Permissions | the same as today: `title:create` and `invoice:read` for the bill, `invoice:update` to link |
| The supplier has no invoice note (it is optional) and charges in each trip | the same refusal: one purchase, with the installments typed in it, or one purchase for each trip |
| The invoice note's date is due before the grain arrives | no bill waits in "Contas a pagar". What is paid before the loads is the contract's advance (#152, still off); until then, a bill typed by hand, as today |

## What issuing will need (locked today; no slice here)

- Two operations besides the sale in the tax rules, the invoice note and the trip note, with the codes and taxes the accountant fills in.
- The invoice note comes from the contract, not from a sale, and makes no bill: the sales of the loads make it. Each load's note names its key.
- **New rule in force:** by the [Ajuste SINIEF 49/2025](https://www.confaz.fazenda.gov.br/legislacao/ajustes/2025/AJ049_25), required from 01/01/2027, a payment before the delivery needs a note of its own (a "nota de débito", with CFOP 5.922 or 6.922), and the note of the goods names its key. So there may be one invoice note for each payment. Received ones carry the same code, so slice 1 covers them.

## For the accountant, not for the owner

1. **Compra de grão de produtor para entrega futura: o Funrural entra na guia do mês da nota do valor total ou na do mês de cada entrega?** Exemplo: nota de R$ 50.000,00 em 10/11/2026 e cinco entregas de R$ 10.000,00, de janeiro a março de 2027. Com 1,63%: R$ 815,00 na guia de novembro, ou R$ 163,00 por entrega, no mês de cada uma? Hoje o sistema usa a nota mais antiga ligada à compra.
2. **O Ajuste SINIEF 49/2025 (nota de débito para pagamento antes da entrega, desde 01/01/2027) vale para as nossas empresas? E quem emite quando somos nós que pagamos o produtor antes?** Exemplo: contrato de 1.000 sacas a R$ 130,00 (R$ 130.000,00), pago em 10/01/2027; o grão sai em março, em quatro cargas. São uma nota em janeiro e quatro em março, ou só as quatro?

## Data that exists and older versions

No migration, and nothing is rewritten. An older screen shows the server's text, since it already shows the reason of a refusal. Going back to the version before only brings the hole back.

## Notes for the Architect

- **Slice 1 (built):** the refusal comes right after `refuse_entry` (`title/from_fiscal_note.rs`), from the same reading of the kept file: `fiscal::find_note_reading`, the port's `reading()`, and `NfeData.future_delivery` in `shared_kernel`.
- `nfe::read` never refuses a note for the CFOP of its items: what is odd or missing is "not future delivery". Slice 2 of [note-to-purchase](note-to-purchase.md) (#154) reads the items in the same place. Its form (slice 7) shows the text of AC-1 or AC-2 above the fields.
- No screen in slice 1: `duplicatas-dialog.tsx:321` shows the server's text.
- **Slice 2 (built):** `GET /invoices/{id}/future-delivery` answers all that slice 3 shows (The notes of a sale for future delivery, in `backend/crates/fiscal/docs/import.md`). The key is in `ide/NFref/refNFe` and, in the notes of the new rule, also in `ide/gPagAntecipado/refNFe`. It is read on request, and not stored. AC-11 and AC-12 need only the kind and id of N's operation, which `fiscal` has: `finance` isn't touched, and gets AC-10 through `find_note_reading`.
- **Slice 3 (built):** `api/future-delivery.ts` and `components/received-note-notices.tsx`, in the frontend's `fiscal`; the drawing is in `frontend/docs/design/screens/fiscal/invoice.md`. The screen reads the purchase before suggesting it, since `fiscal` knows only its kind and id and the link doesn't refuse an undone one. The warning of AC-12 is the API's: a purchase undone since still counts as another.

## Slices (each at most a day; none has a migration)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | **Built.** Neither note makes a bill (AC-1 to AC-8) | `shared_kernel`, `fiscal`, `finance`, `app` | nothing; **for the big release**, which opens the hole |
| 2 | **Built.** The trip note finds its sale, the suggestion and the warning, in the API (AC-10 to AC-14, and what AC-9 shows) | `shared_kernel`, `fiscal` | 1 |
| 3 | **Built.** The same on the note's page (AC-9, AC-11, AC-12) | frontend `fiscal` | 2 |

**Out of scope:** the list of trip notes on the invoice note's page (it would need storing the key; the purchase's page already lists all its notes); quantities read from the notes; sales delivered to a third party ("venda à ordem"); returns; a warning, when a purchase is registered, that an equal bill exists.
