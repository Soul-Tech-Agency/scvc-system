# A partner's several CNPJs (filiais)

**Status:** specified (Q1 decided; follow-up questions open) · **Modules:** `party` (the partner's CNPJs), `finance` (purchases, sales, contracts, fixations, titles, settlements), `fiscal` (note recipient and received notes), `data_export`; `inventory` and `weighing` unchanged under the recommendations · **Company kinds:** `Farm`, `GrainMerchant`

Rules: [party, Partner](../../../backend/crates/party/CLAUDE.md#partner), [party, A partner's several CNPJs](../../../backend/crates/party/CLAUDE.md#a-partners-several-cnpjs), [finance, Title](../../../backend/crates/finance/CLAUDE.md#title), [Settlement](../../../backend/crates/finance/CLAUDE.md#settlement), [Contract](../../../backend/crates/finance/CLAUDE.md#contract), [Fixation](../../../backend/crates/finance/CLAUDE.md#fixation), [Purchase](../../../backend/crates/finance/CLAUDE.md#purchase), [Sale](../../../backend/crates/finance/CLAUDE.md#sale), [fiscal, Choosing a note's tax rule](../../../backend/crates/fiscal/CLAUDE.md#choosing-a-notes-tax-rule), [Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale), [Keeping a note issued elsewhere](../../../backend/crates/fiscal/CLAUDE.md#keeping-a-note-issued-elsewhere), [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners), [tax-reform-calculator](tax-reform-calculator.md).

## Problem

A producer or a buyer often works with more than one CNPJ (filiais, or a firm per farm or per family member). When the grain merchant pays for grain, or fixes the price of the saca, the payment and the note must go to the right CNPJ: the one the partner says sold the grain (and issues the producer's note), or the one the buyer says is buying (and receives our NF-e). Today a partner has exactly one document ([party, Partner](../../../backend/crates/party/CLAUDE.md#partner)), so the user registers the same person twice, which splits his stock, his contracts, and his history, and links scale codes to the wrong one.

## Decisions

- **Q1 (2026-11-21), decided: the entity with several CNPJs is the partner** (producer, buyer, any partner), not the user's own company. When paying for grain or fixing the saca's price, the user chooses which of the partner's CNPJs receives the payment and appears on the note. Written in [party, A partner's several CNPJs](../../../backend/crates/party/CLAUDE.md#a-partners-several-cnpjs).

Below, "estabelecimento" is the working name for one of the partner's CNPJs with its own data (Q14 names it).

## User stories

Written for the recommended answers; what changes under another answer is marked.

- **US-1** As an office clerk with `partner:update`, I want to register a partner's several CNPJs, each with its state registration, address, and legal name, with one marked as the main one, so that the same producer or buyer is one partner with one stock and one history.
- **US-2** As a buyer at the grain merchant, I want to choose which of the producer's CNPJs sells when I register or price a purchase, so that the payable, the payment, and the producer's note all name that CNPJ.
- **US-3** As a seller at the grain merchant, I want to choose which of the buyer's CNPJs buys when I register a sale or a fixation, so that the receivable and our NF-e go to that CNPJ, with its state registration, address, and tax profile.
- **US-4** As a financial clerk, I want every payable and receivable, and every settlement, to show the partner's CNPJ, so that I pay and charge the right one.
- **US-5** As a fiscal clerk, I want a warning when a producer's note I attach to a purchase was issued by another CNPJ than the purchase's, so that the papers match before the accountant sees them.
- **US-6** As an owner, I want the producer's grain to stay one balance whatever CNPJ each purchase names, so that his stock, withdrawals, and tickets don't split (under Q5 (b), the stock splits per CNPJ and every ticket must name one).
- **US-7** As a user of a system already in production, I want every existing partner to keep working with his current document as the main CNPJ, so that nothing registered before changes.

## Acceptance criteria

Texts in quotes are what the user reads; provisional until the user approves them (Q15).

### Registering (US-1, US-7), `party`

- **AC-1** Given a partner, when a user with `partner:update` adds a CNPJ with its state registration (digits or `ISENTO`, optional), address, and legal name (default: the partner's name), then the partner has one more estabelecimento ([party, A partner's several CNPJs](../../../backend/crates/party/CLAUDE.md#a-partners-several-cnpjs); Q2, Q3, Q13).
- **AC-2** Given a document already used by any estabelecimento of any partner of the company, when a user adds it, then 422 `document_in_use` "Já existe um parceiro com este CPF ou CNPJ." (the rule that today makes the document unique within the company, extended to every estabelecimento; Q4).
- **AC-3** Given a partner, then exactly one estabelecimento is the main one; it is the default wherever one is chosen (AC-6, AC-9), and the partner's list and search show and find every document of the partner ([party, Partner](../../../backend/crates/party/CLAUDE.md#partner), `search`).
- **AC-4** Given an estabelecimento used in an operation, when a user removes it, then it stays on the records that used it and can't be chosen again; the main one can't be removed until another is marked main ("Escolha outro CNPJ principal antes de remover este.") (Q11).
- **AC-5** Given the release that brings this feature, then every existing partner has one estabelecimento with the document, state registration, and address it has today, marked main, and every existing operation keeps meaning that document; no record changes value or status ([backend, Changing what is already in production](../../../backend/CLAUDE.md#changing-what-is-already-in-production); Q10).

### Purchases and payment (US-2, US-4), `finance`

- **AC-6** Given a purchase registered for a producer, then it carries one of his estabelecimentos, the main one when none is chosen; while the purchase is `Pending`, or `Priced` with a payable without settlements, the user can change it (Q6, Q7).
- **AC-7** Given a purchase under a purchase contract, then the contract's estabelecimento (if set) is the purchase's default, and the purchase may name another one of the same producer (Q7).
- **AC-8** Given a purchase's payable ([finance, Title](../../../backend/crates/finance/CLAUDE.md#title)), then it names the purchase's estabelecimento; changing the purchase's estabelecimento changes its title's in the same transaction; a title with settlements keeps its estabelecimento.
- **AC-9** Given a manual title, then the user picks the partner's estabelecimento (default: main); `title update` can change it while the title has no settlement.
- **AC-10** Given titles and settlements lists, then each row shows the estabelecimento's document and legal name, and the titles list filters by estabelecimento as well as by partner.
- **AC-11** Given the partner's bank data, then nothing changes in this slice: the system records which CNPJ is paid, not how (Q8).

### Sales and fixations (US-3, US-4), `finance`

- **AC-12** Given a sale, then it carries one of the buyer's estabelecimentos, the main one when none is chosen; while `Pending` the user can change it; its receivable names it, as AC-8.
- **AC-13** Given a fixation of a `ToBeFixed` sale contract ([finance, Fixation](../../../backend/crates/finance/CLAUDE.md#fixation)), then the user chooses the buyer's estabelecimento for it (default: the contract's, else the main one), and the fixation's receivable names it (Q6, Q7).
- **AC-14** Given a withdrawal's drying and cleaning fee, a freight, or an input purchase, then its title names the partner's main estabelecimento, editable as AC-9 (provisional, Q6).

### Notes (US-3, US-5), `fiscal`

- **AC-15** Given a note issued for a sale, then the recipient is the sale's estabelecimento: its document, legal name, state registration (and `indIEDest`), and address ([fiscal, Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale)); `recipient_incomplete` checks that estabelecimento's data.
- **AC-16** Given the note's tax rule, then the derived profile (CPF with numeric state registration: `RuralProducer`; CNPJ with numeric state registration: `Taxpayer`; otherwise `NonTaxpayer`) and the destination (in or out of the issuer's state) come from the estabelecimento ([fiscal, Choosing a note's tax rule](../../../backend/crates/fiscal/CLAUDE.md#choosing-a-notes-tax-rule)); a profile set for the partner applies to all his estabelecimentos (Q9).
- **AC-17** Given a producer's note (XML) attached to a purchase, when the note's issuer document differs from the purchase's estabelecimento, then the note is kept and the screen warns "Esta nota foi emitida por outro CPF/CNPJ que o da compra ({documento})." (Q12).
- **AC-18** Given the tax calculator ([tax-reform-calculator](tax-reform-calculator.md)), then the recipient's UF and municipality it receives are the estabelecimento's address; which address the calculation uses stays [fiscal Pending 6](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).

### Stock and scale (US-6), `inventory`, `weighing`

- **AC-19** Given purchases of the same producer naming different estabelecimentos, then his stock stays one balance per product and harvest: the owner is the partner ([inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners)); `inventory` and its events don't change (Q5).
- **AC-20** Given a scale code linked to a partner, then nothing changes: tickets name the partner, and a sale or withdrawal from a ticket starts with the partner's main estabelecimento (AC-12, AC-14).

### Audit, LGPD, export

- **AC-21** Adding, changing, or removing an estabelecimento records `ActionPerformed` on the partner, with the document, legal name (when a person), state registration, and address in `personal_fields` when they belong to a person (a CPF), and the partner in `subject_ids` ([backend, Audit](../../../backend/CLAUDE.md#audit)).
- **AC-22** Choosing or changing an operation's estabelecimento is part of that operation's `ActionPerformed` (before and after).
- **AC-23** The company's data export holds every estabelecimento of every partner (a new file next to `parceiros.csv`, [party, Public queries](../../../backend/crates/party/CLAUDE.md#public-queries), `export_company`).

## Out of scope

- The user's own company with several CNPJs: each of the user's CNPJs stays a company of its own, and stock moves between them as a transfer between companies of the same owner ([inventory, Transfer between companies](../../../backend/crates/inventory/CLAUDE.md#transfer-between-companies)).
- Paying through the system (Pix, bank files): settlements still only record a payment made elsewhere.
- Splitting one purchase, sale, or fixation between two CNPJs: register two.
- Producer's notes the system issues (the producer issues his own); notes of a sale a fixar (backlog #15).
- Grouping different partners as an economic group.

## Open questions

1. **(Decided 2026-11-21)** The partner, not the user's company. See Decisions.
2. **How are the partner's CNPJs registered?**
   - (a) One partner with a list of estabelecimentos, each with its document, state registration, address, and legal name; one is main; the partner keeps one name, phone, and types.
   - (b) Separate partners, linked as a group ("mesmo produtor").
   - (c) No registry: the user types the CNPJ on each purchase or fixation.
   - **Recommended: (a)**: one partner keeps one stock, one set of contracts, and one scale link (US-6), and each CNPJ keeps the data its note needs; (b) splits stock and contracts again; (c) loses the state registration and address the NF-e needs and invites typos.
3. **Which documents may be added?**
   - (a) Any CNPJ or CPF, with no link required between them (the producer's CPF and his firm's CNPJ, or a family member's).
   - (b) Only CNPJs with the same root as the main one (matriz and filiais).
   - **Recommended: (a)**: producers often sell under the CPF (produtor rural) and a CNPJ of their own, which share no root; the user said "vários CNPJs" without requiring filiais of one matriz.
4. **May the same CPF appear twice with different state registrations** (a producer with one CPF and one inscrição estadual per farm)?
   - (a) Yes: an estabelecimento is a document plus a state registration; uniqueness is per (document, state registration) within the company.
   - (b) No: one estabelecimento per document, unique within the company.
   - **Recommended: (a)**: in Brazil a rural producer has one IE per property, and the note names the IE of the farm the grain came from; under (b) the user can't tell farms apart on the note. AC-2 then reads "this document with this state registration".
5. **Is the stock per partner or per CNPJ?**
   - (a) Per partner: one balance whatever CNPJ each operation names.
   - (b) Per estabelecimento: each CNPJ has its own balance; every ticket, purchase, and withdrawal names one.
   - **Recommended: (a)**: the grain is the producer's, and the scale doesn't know which CNPJ will sell it; (b) changes `inventory`, `weighing` (a scale code per CNPJ), and the events, and a producer selling from one CNPJ grain that came in under another would be `insufficient_stock`.
6. **Where is the CNPJ chosen?**
   - (a) Purchases and sales, purchase and sale contracts (as default), and fixations; the other titles (withdrawal fee, freight, input purchase, manual) take the main one and can be edited.
   - (b) Only purchases and fixations, as the user said; everything else always the main one.
   - (c) Every title chooses on its own, with no default from the operation.
   - **Recommended: (a)**: the user named the payment for grain and the fixation, and sales carry the same note and receivable; other titles still get a sensible default and stay editable.
7. **Until when can the chosen CNPJ change?**
   - (a) While the title has no settlement and the operation has no note `Processing` or `Authorized`.
   - (b) Only before the operation is priced.
   - (c) Any time.
   - **Recommended: (a)**: it lets the office fix a mistake until money or a note exists; after that, the paid CNPJ and the note are facts.
8. **Bank data per CNPJ?** Today the system keeps no partner bank data at all.
   - (a) Not in this feature; the system records which CNPJ is paid.
   - (b) Optional bank account and Pix key per estabelecimento, shown when settling.
   - **Recommended: (a)** now and (b) as the next slice: it delivers the CNPJ on titles and notes at once; bank data of a CPF is personal data (LGPD) and needs its own rules (who sees it, masking), better decided on its own.
9. **Tax profile: per partner or per CNPJ?**
   - (a) A profile set by the user stays per partner and applies to every CNPJ; the derived one comes from each CNPJ's data.
   - (b) A profile can be set per CNPJ.
   - **Recommended: (a)** first: the derived profile already differs per CNPJ (CPF versus CNPJ, IE or not), which covers most cases; (b) only when the accountant asks, at the cost of a key change in `fiscal.partner_tax_profiles`.
10. **Existing records** (needs the user's approval only if anything narrows; here it only adds):
   - (a) Each partner's current data becomes his main estabelecimento, and past operations and titles are read as naming it.
   - (b) Past operations stay without a CNPJ ("não informado").
   - **Recommended: (a)**: past notes were issued to that document, so it is the truth; it only adds data, nothing changes value or status.
11. **Removing a CNPJ used before?**
   - (a) Soft remove: it stays on past records, can't be chosen again; the main one can't be removed.
   - (b) Blocked while any record uses it.
   - **Recommended: (a)**: producers close firms; history must keep the document the note was issued to.
12. **Producer's note from another CNPJ than the purchase's?**
   - (a) Keep it and warn (AC-17).
   - (b) Refuse it.
   - (c) No check.
   - **Recommended: (a)**: the user may have picked the wrong CNPJ on the purchase, and the note is the evidence; refusing would block filing a real note.
13. **Phone and contacts per CNPJ?**
   - (a) No: name for contact, phone, and types stay on the partner; each CNPJ has its legal name, state registration, and address.
   - (b) Phone per CNPJ too.
   - **Recommended: (a)**: the person the company talks to is the same; the note needs only legal name, document, IE, and address.
14. **The name users read.**
   - (a) "CNPJs e inscrições" on the partner screen, and "CNPJ/CPF da nota" on operations.
   - (b) "Estabelecimentos".
   - (c) "Filiais".
   - **Recommended: (a)**: it says what the user picks; "filial" is wrong for a CPF or an unrelated CNPJ, and "estabelecimento" is accountant's language.
15. **Screen texts.** Approve or rewrite the pt-BR texts in AC-2, AC-4, and AC-17. **Recommended:** approve; `ux-ui-designer` may adjust them and send changes back.
16. **Order in the backlog.**
   - (a) Right after contracts (#10), before fiscal goes to production (#11), so the first issued notes already go to the chosen CNPJ.
   - (b) After fiscal is in production.
   - **Recommended: (a)**: the registry and the purchase/title part only need #9 and #10, and the NF-e recipient changes before notes are issued in production, avoiding notes to the wrong CNPJ.

## Contradictions and impacts found

- **Fixation with a producer.** The user said "fixação da saca" for paying grain; in `finance` fixations exist only on `ToBeFixed` sale contracts, with buyers; a purchase contract's purchases are priced when each is registered ([finance, Fixation](../../../backend/crates/finance/CLAUDE.md#fixation), [Contract](../../../backend/crates/finance/CLAUDE.md#contract)). This spec covers both: the producer's CNPJ at the purchase (its pricing), the buyer's at the fixation. If the user means a fixation of a purchase contract a fixar, that is a change to #10's decided rules and needs its own decision.
- **One document per partner** ([party, Partner](../../../backend/crates/party/CLAUDE.md#partner)), read by `fiscal` through `find_partner_details` (document, state registration, address) and by the derived tax profile: both move to the operation's estabelecimento.
- **Partner bank data** doesn't exist in any module: "who receives the payment" can only be recorded (Q8).
- **Tax calculator #26:** the recipient's UF and municipality come from the chosen CNPJ's address; the place of the operation is still [fiscal Pending 6](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).
