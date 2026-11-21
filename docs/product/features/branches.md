# A partner's several CNPJs (filiais)

**Status:** decided (Q1 on 2026-11-21; Q2–Q16 on 2026-11-22; follow-ups Q17–Q18 open) · **Modules:** `party` (the partner's CNPJs), `finance` (purchases, sales, contracts, fixations, titles, settlements), `fiscal` (note recipient and received notes), `data_export`; `inventory` and `weighing` unchanged (Q5) · **Company kinds:** `Farm`, `GrainMerchant`

Rules: [party, Partner](../../../backend/crates/party/CLAUDE.md#partner), [party, A partner's several CNPJs](../../../backend/crates/party/CLAUDE.md#a-partners-several-cnpjs), [finance, Title](../../../backend/crates/finance/CLAUDE.md#title), [Settlement](../../../backend/crates/finance/CLAUDE.md#settlement), [Contract](../../../backend/crates/finance/CLAUDE.md#contract), [Fixation](../../../backend/crates/finance/CLAUDE.md#fixation), [Purchase](../../../backend/crates/finance/CLAUDE.md#purchase), [Sale](../../../backend/crates/finance/CLAUDE.md#sale), [fiscal, Choosing a note's tax rule](../../../backend/crates/fiscal/CLAUDE.md#choosing-a-notes-tax-rule), [Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale), [Keeping a note issued elsewhere](../../../backend/crates/fiscal/CLAUDE.md#keeping-a-note-issued-elsewhere), [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners), [tax-reform-calculator](tax-reform-calculator.md).

## Problem

A producer or a buyer often works with more than one CNPJ (filiais, or a firm per farm or per family member). When the grain merchant pays for grain, or fixes the price of the saca, the payment and the note must go to the right CNPJ: the one the partner says sold the grain (and issues the producer's note), or the one the buyer says is buying (and receives our NF-e). Today a partner has exactly one document ([party, Partner](../../../backend/crates/party/CLAUDE.md#partner)), so the user registers the same person twice, which splits his stock, his contracts, and his history, and links scale codes to the wrong one.

## Decisions

- **Q1 (2026-11-21), decided: the entity with several CNPJs is the partner** (producer, buyer, any partner), not the user's own company. When paying for grain or fixing the saca's price, the user chooses which of the partner's CNPJs receives the payment and appears on the note. Written in [party, A partner's several CNPJs](../../../backend/crates/party/CLAUDE.md#a-partners-several-cnpjs).
- **2026-11-22**, decided by the user (Q2, Q4–Q16 with the recommended options; Q3 as below), written in [party, A partner's several CNPJs](../../../backend/crates/party/CLAUDE.md#a-partners-several-cnpjs):
  - **Q2:** one partner with a list of establishments, each with its document, state registration, address, and legal name; one is main; the partner keeps one name, phone, and types.
  - **Q3:** CNPJs of the same root (matriz and filiais) and the same CPF with different state registrations are allowed; CPFs of different people in one partner are not, nor any CPF and CNPJ mixed: every establishment has the same root (`Document::root()`). Rejected: any CNPJ or CPF mixed.
  - **Q4:** an establishment is a document plus a state registration; uniqueness per pair within the company (follow-up: Q17).
  - **Q5:** the stock is per partner, one balance whatever establishment each operation names; `inventory` and `weighing` don't change.
  - **Q6:** chosen on purchases and sales, purchase and sale contracts (as default), and fixations; the other titles (withdrawal fee, freight, input purchase, manual) take the main one and can be edited.
  - **Q7:** the chosen establishment can change while the title has no settlement and the operation has no note `Processing` or `Authorized`.
  - **Q8:** no bank data in this feature; the system records which establishment is paid. Bank data per establishment is a later slice with its own LGPD rules.
  - **Q9:** a tax profile set by the user stays per partner and applies to every establishment; the derived profile comes from each establishment's data.
  - **Q10:** each partner's current data becomes his main establishment, and past operations and titles are read as naming it (only adds data).
  - **Q11:** soft remove: an establishment used before stays on past records and can't be chosen again; the main one can't be removed.
  - **Q12:** a producer's note from another document than the purchase's is kept, with a warning (AC-17).
  - **Q13:** no phone or contacts per establishment.
  - **Q14:** users read "CNPJs e inscrições" on the partner screen and "CNPJ/CPF da nota" on operations.
  - **Q15:** the texts of AC-2, AC-4, and AC-17 are approved.
  - **Q16:** in the backlog right after contracts (#10), before fiscal goes to production (#11).

Below, "estabelecimento" is the working name for one of the partner's documents with its own data (`PartnerEstablishment` in code); users read "CNPJs e inscrições" and "CNPJ/CPF da nota" (Q14).

## User stories

Written for the decided answers.

- **US-1** As an office clerk with `partner:update`, I want to register a partner's several CNPJs, each with its state registration, address, and legal name, with one marked as the main one, so that the same producer or buyer is one partner with one stock and one history.
- **US-2** As a buyer at the grain merchant, I want to choose which of the producer's CNPJs sells when I register or price a purchase, so that the payable, the payment, and the producer's note all name that CNPJ.
- **US-3** As a seller at the grain merchant, I want to choose which of the buyer's CNPJs buys when I register a sale or a fixation, so that the receivable and our NF-e go to that CNPJ, with its state registration, address, and tax profile.
- **US-4** As a financial clerk, I want every payable and receivable, and every settlement, to show the partner's CNPJ, so that I pay and charge the right one.
- **US-5** As a fiscal clerk, I want a warning when a producer's note I attach to a purchase was issued by another CNPJ than the purchase's, so that the papers match before the accountant sees them.
- **US-6** As an owner, I want the producer's grain to stay one balance whatever CNPJ each purchase names, so that his stock, withdrawals, and tickets don't split (Q5).
- **US-7** As a user of a system already in production, I want every existing partner to keep working with his current document as the main CNPJ, so that nothing registered before changes.

## Acceptance criteria

Texts in quotes are what the user reads; approved (Q15), except the text of `document_root_mismatch` (Q18).

### Registering (US-1, US-7), `party`

- **AC-1** Given a partner, when a user with `partner:update` adds a CNPJ with its state registration (digits or `ISENTO`, optional), address, and legal name (default: the partner's name), then the partner has one more estabelecimento ([party, A partner's several CNPJs](../../../backend/crates/party/CLAUDE.md#a-partners-several-cnpjs); Q2, Q3, Q13). Its document has the same root as the partner's others (the same CPF, or a CNPJ with the same first 8 digits); otherwise 422 `document_root_mismatch` "Todos os CPF/CNPJ do parceiro precisam ser do mesmo CPF ou da mesma raiz de CNPJ." (Q3, text Q18).
- **AC-2** Given a document with a state registration already used by any estabelecimento not removed of any partner of the company (no state registration counts as one value), when a user adds it, then 422 `document_in_use` "Já existe um parceiro com este CPF ou CNPJ." (Q4); the same CPF with another state registration in the same partner is accepted; in another partner, Q17 (until decided, `document_in_use`).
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
- **AC-14** Given a withdrawal's drying and cleaning fee, a freight, or an input purchase, then its title names the partner's main estabelecimento, editable as AC-9 (Q6).

### Notes (US-3, US-5), `fiscal`

- **AC-15** Given a note issued for a sale, then the recipient is the sale's estabelecimento: its document, legal name, state registration (and `indIEDest`), and address ([fiscal, Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale)); `recipient_incomplete` checks that estabelecimento's data.
- **AC-16** Given the note's tax rule, then the derived profile (CPF with numeric state registration: `RuralProducer`; CNPJ with numeric state registration: `Taxpayer`; otherwise `NonTaxpayer`) and the destination (in or out of the issuer's state) come from the estabelecimento ([fiscal, Choosing a note's tax rule](../../../backend/crates/fiscal/CLAUDE.md#choosing-a-notes-tax-rule)); a profile set for the partner applies to all his estabelecimentos (Q9).
- **AC-17** Given a producer's note (XML) attached to a purchase, when the note's issuer document differs from the purchase's estabelecimento, then the note is kept and the screen warns "Esta nota foi emitida por outro CPF/CNPJ que o da compra ({documento})." (Q12).
- **AC-18** Given the tax calculator ([tax-reform-calculator](tax-reform-calculator.md)), then the recipient's UF and municipality it receives are the estabelecimento's address; which address the calculation uses stays [fiscal Pending 6](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).

### Stock and scale (US-6), `inventory`, `weighing`

- **AC-19** Given purchases of the same producer naming different estabelecimentos, then his stock stays one balance per product and harvest: the owner is the partner ([inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners)); `inventory` and its events don't change (Q5).
- **AC-20** Given a scale code linked to a partner, then nothing changes: tickets name the partner, and a sale or withdrawal from a ticket starts with the partner's main estabelecimento (AC-12, AC-14).

### Audit, LGPD, export

- **AC-21** Adding, changing, or removing an estabelecimento records `ActionPerformed` on the partner, with each estabelecimento's document and legal name in `personal_fields` (documents and partners' names are always personal data in [backend, Audit](../../../backend/CLAUDE.md#audit)), its state registration and address too when the document is a CPF, and the partner in `subject_ids` ([backend, Audit](../../../backend/CLAUDE.md#audit)).
- **AC-22** Choosing or changing an operation's estabelecimento is part of that operation's `ActionPerformed` (before and after).
- **AC-23** The company's data export holds every estabelecimento of every partner (a new file next to `parceiros.csv`, [party, Public queries](../../../backend/crates/party/CLAUDE.md#public-queries), `export_company`).

## Out of scope

- The user's own company with several CNPJs: each of the user's CNPJs stays a company of its own, and stock moves between them as a transfer between companies of the same owner ([inventory, Transfer between companies](../../../backend/crates/inventory/CLAUDE.md#transfer-between-companies)).
- Paying through the system (Pix, bank files): settlements still only record a payment made elsewhere.
- Splitting one purchase, sale, or fixation between two CNPJs: register two.
- Producer's notes the system issues (the producer issues his own); notes of a sale a fixar (backlog #15).
- Grouping different partners as an economic group.

## Open questions

Follow-ups from the 2026-11-22 decisions:

17. **The same document in two partners?** Q4 makes the establishment a document plus a state registration, unique per pair within the company. May a CPF (or CNPJ) already used by partner A be added to partner B with another state registration?
   - (a) No: a document belongs to one partner of the company; another state registration of it is added to that partner.
   - (b) Yes, as long as the pair differs.
   - **Recommended: (a)**: the point of the feature is one producer, one stock and one history; (b) brings back the duplicate the feature removes. Until decided, it is `document_in_use` ([party, Pending 2](../../../backend/crates/party/CLAUDE.md#pending-do-not-implement-until-defined)).
18. **Text of `document_root_mismatch`** (Q3): "Todos os CPF/CNPJ do parceiro precisam ser do mesmo CPF ou da mesma raiz de CNPJ." **Recommended:** approve.

## Contradictions and impacts found

- **Fixation with a producer.** The user confirmed (2026-11-22) a purchase contract a fixar with partial fixations, for producers: specified in [purchase-to-be-fixed](purchase-to-be-fixed.md), whose question F12 asks which estabelecimento each purchase fixation names. This spec covers the producer's estabelecimento at the purchase and the buyer's at a sale fixation.
- **One document per partner** ([party, Partner](../../../backend/crates/party/CLAUDE.md#partner)), read by `fiscal` through `find_partner_details` (document, state registration, address) and by the derived tax profile: both move to the operation's estabelecimento.
- **Partner bank data** doesn't exist in any module: "who receives the payment" can only be recorded (Q8).
- **Tax calculator #26:** the recipient's UF and municipality come from the chosen CNPJ's address; the place of the operation is still [fiscal Pending 6](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).
