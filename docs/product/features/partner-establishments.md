# Partner establishments (one partner, several fiscal registrations) and economic groups

**Status:** specified, revision 1 (2026-12-03); blocked by the questions below and by the ADR of #124 (schema, inventory of readers, migration; written in parallel by the Software Architect) · **Backlog:** #124 · **Track:** Full (money, fiscal, migration) · **Modules:** `party` (establishments, groups, merge), `fiscal` (recipient, tax profile, import), `finance` (sales, contracts, titles, reports, export), `weighing` (participant aliases), `inventory` (producer balance, unchanged owner), `app`/MCP, frontend · **Input:** the user's request of 2026-12-02 ~22:30 (`req-124.md`, relayed by the Maestro) · **Rules linked, not copied:** [party partners](../../../backend/crates/party/docs/partners.md), [party integration](../../../backend/crates/party/docs/integration.md), [company links](../../../backend/crates/party/docs/company-links.md), [fiscal issuing](../../../backend/crates/fiscal/docs/issuing.md), [fiscal tax rules](../../../backend/crates/fiscal/docs/tax-rules.md), [fiscal import](../../../backend/crates/fiscal/docs/import.md), [finance contracts](../../../backend/crates/finance/docs/contracts.md), [purchases, sales and withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md), [titles](../../../backend/crates/finance/docs/titles-and-settlements.md), [weighing linking](../../../backend/crates/weighing/docs/linking.md), [#71](sale-contract-several-buyers.md), [#79](partner-incomplete.md), [#121](sale-allocations.md)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation, to be confirmed in the questions · **[assumption]** unchecked · **[blocker]** stops marking a slice ready.

## Problem

One customer or producer often has several fiscal registrations, and each load is invoiced to a different one under the same contract: Frangos Pioneiro has units in Ribeirão do Pinhal, Joaquim Távora and Cambará; RK has L. Agro and Agro K; a producer has one CPF and one inscrição estadual per farm. Today a partner has **one** document, **one** IE and **one** address, and the document is unique per company, so:

- each CNPJ of the same company is a separate partner, and its contracts, receivables, credit and stock balance are split across them;
- a producer's second farm (same CPF, other IE) **cannot be registered at all** (the CPF is already in use), so its notes go out with the wrong IE or the clerk edits the partner before each note;
- #71 solved part of it with "additional buyers" on a sale contract, but that treats branches of one legal person as different debtors.

Who has it: the sales and fiscal clerks (choosing the note's recipient), finance (one debtor, one statement), the scale (aliases per unit), the owner (exposure of a group).

## The model (decided by the user, 2026-12-02) [confirmed]

| Level | What it is | Owns |
|---|---|---|
| **Partner** (Parceiro) | the legal person: a CPF, or a CNPJ **root** (first 8 digits) | contracts, receivables and payables, credit, commission, stock balance |
| **Establishment** (Estabelecimento) | one fiscal registration of that partner: a full CNPJ with the partner's root, or an IE for a CPF; with its address; 1..N per partner, one marked default | where NF-e, tickets and sales point |
| **Economic group** (Grupo econômico), optional | several partners with different roots under one owner | reports and credit exposure only; never merges debts |

Rules [confirmed]: an establishment's CNPJ shares the partner's root; the IE is validated per state; the contract belongs to the partner and any of its establishments receives loads and notes without being an additional buyer (`additional_buyer_ids` stays for genuinely different partners); sale → establishment, title debtor → partner; weighing aliases map to an establishment; the NF-e uses the establishment's CNPJ/IE/address; #121's rule becomes "NF-e only for an establishment whose partner is a buyer on every contract of the sale"; existing partners sharing a root are merged only with the user's OK.

## Where partner fiscal data is read today (from the module docs; the ADR holds the code inventory)

| Reader | What it reads | Doc |
|---|---|---|
| `fiscal` issuing (sale NF-e, preview, retry, assistant AC-36) | recipient's name, document, IE, address (`find_partner_details`); the carrier's document | [issuing](../../../backend/crates/fiscal/docs/issuing.md) |
| `fiscal` tax rules | the partner's set `PartnerTaxProfile` (key `(company_id, partner_id)`) or the profile derived from document + IE; `InState`/`OutOfState` from the address; `indIEDest` from the IE | [tax-rules](../../../backend/crates/fiscal/docs/tax-rules.md) |
| `fiscal` import of received notes | `find_partners_by_document`: exact document, "a branch never matches its head office"; the partner draft | [import](../../../backend/crates/fiscal/docs/import.md) |
| `finance` sale contracts (#71) | the buyers' names and documents (`find_partner_documents`) | [contracts, Several buyers](../../../backend/crates/finance/docs/contracts.md) |
| `finance` `find_sales` → `fiscal` | `buyer_id`, `contract_buyer_ids` (the recipient check of #71/#121) | [finance integration](../../../backend/crates/finance/docs/integration.md) |
| `weighing` participant aliases | `partner_id` per alias | [linking](../../../backend/crates/weighing/docs/linking.md) |
| `party` company links (#61) | partner document = farm's document | [company-links](../../../backend/crates/party/docs/company-links.md) |
| `staff` | employee partners' document and address | `backend/crates/staff/docs/employees.md` |
| `party` export, audit, purge | `parceiros.csv`; the personal fields of the audit | [partners](../../../backend/crates/party/docs/partners.md) |
| MCP | partner tools (read, register, update), the NF-e preview | [mcp-assistant](mcp-assistant.md) |
| Printed contract (#67) | buyers' name, document, IE, address | [printable-forms](printable-forms.md) |

## User stories

- **US-1.** As a clerk, I want to register a customer's units (CNPJ branches) or a producer's farms (IEs under one CPF) under one partner, so that the contract, the debts and the balance stay in one place.
- **US-2.** As a fiscal clerk, I want to choose which establishment receives the NF-e of a load, with its own CNPJ, IE and address, so that each unit gets its own note under the same contract.
- **US-3.** As the scale operator, I want each scale code (alias) linked to the right unit, so that a ticket already says which establishment received the load.
- **US-4.** As finance, I want one debtor per legal person, whatever establishment got the note, so that statements, settlements and credit are per partner.
- **US-5.** As the owner, I want to group partners of one owner (different roots) to see their exposure together, without mixing their debts.
- **US-6.** As the owner, I want the partners that today duplicate one CNPJ root merged into one partner with its establishments, only when I approve, without losing history.
- **US-7.** As a member using the assistant, I want it to show and use establishments as the screens do.

## Slices [proposal]

Each slice is then cut by the ADR to at most 1 day per branch.

| # | Slice | ACs | Depends on | State |
|---|---|---|---|---|
| 1 | **Establishments in `party`**: every existing partner gets one default establishment from its own data (no value changes), CRUD, validation, search, screens, export, MCP reads | AC-1 to AC-16 | the ADR; Q-1 to Q-5 | specified |
| 2 | **Fiscal**: NF-e to an establishment, tax profile per establishment, import matching | AC-17 to AC-24 | slice 1; Q-6, Q-7 | specified |
| 3 | **Sales, tickets and contracts**: alias → establishment, sale → establishment, #71/#121 rules, per-establishment figures | AC-25 to AC-36 | slices 1 and 2; Q-8 to Q-10 | specified |
| 4 | **Merge of partners sharing a root**, user-approved | AC-37 to AC-48 | slices 1 to 3; Q-11 to Q-14 | specified, **[blocker]** runs only with the user's OK |
| 5 | **Economic group**: register, reports, credit exposure | AC-49 to AC-55 | slice 1; Q-15, Q-16 | specified |

## 1. Establishments (party)

- **AC-1.** Given a partner, then it has **1 to N establishments** (N: Q-2), exactly one marked **default** ("Principal"). Each establishment has: a name for the unit ("Unidade Cambará", "Fazenda Santa Rita"; the partner's name by default), a **CNPJ** (a CNPJ partner) or no CNPJ (a CPF partner), an **IE** (numeric or `ISENTO`, optional as today), an **address** (optional as today), and is active or removed. Phones, payment accounts, types and the partner's name stay on the partner. Rule: party partners (to be written by the ADR).
- **AC-2.** Given a CNPJ partner, when an establishment is saved with a CNPJ whose first 8 digits differ from the partner's root, then it is refused: "O CNPJ do estabelecimento deve ter a mesma raiz ({raiz}) do parceiro." on `cnpj`. A different root is a different partner (or an additional buyer, or an economic group). [confirmed]
- **AC-3.** Given a CPF partner, then its establishments carry no CNPJ and are told apart by IE and address; given a CNPJ partner, every establishment carries its full CNPJ. A CPF partner's establishment with a CNPJ is refused: "Parceiro com CPF: o estabelecimento é identificado pela inscrição estadual." [proposal]
- **AC-4.** Given an IE typed on an establishment, then it is validated by the rules of the **state of the establishment's address** (check digits and length per UF); `ISENTO` stays valid; an IE without an address (no state) is refused: "Informe o endereço (UF) para validar a inscrição estadual."; an invalid one: "Inscrição estadual inválida para {UF}." on `state_registration`. [confirmed: validated per state; the message is my proposal]
- **AC-5.** Given existing partners whose IE fails the new per-state check, then nothing is changed or refused on read; the establishment shows "Inscrição estadual não confere com a UF" and is refused only when saved with that IE or when an NF-e is issued to it (Q-3). [proposal; production-data rule]
- **AC-6.** Given uniqueness within a company, among partners and establishments not removed: a CNPJ root (CNPJ partners) or a CPF is one partner; a full CNPJ is one establishment; an IE (other than `ISENTO`) is one establishment per state. A new partner with a root already in use is refused with "Já existe um parceiro com a raiz deste CNPJ: {nome}. Adicione este CNPJ como estabelecimento dele." and the screen offers "Adicionar como estabelecimento". A repeated CNPJ: "Este CNPJ já é um estabelecimento de {parceiro}."; a repeated IE: "Esta inscrição estadual já é um estabelecimento de {parceiro}.". Existing partners that already share a root (before the merge) keep working; the rule applies only to new partners and to new or changed documents (Q-4).
- **AC-7.** Given the default establishment, then it is the one used when nothing else names an establishment (a sale with no ticket alias, a note of a partner with one establishment); exactly one per partner; marking another moves the mark; the default cannot be removed while others exist without choosing a new default ("Escolha outro estabelecimento principal antes de remover este.").
- **AC-8.** Given an establishment removed, then it is refused while it has a note `Processing` or a sale not yet invoiced pointing to it ("Este estabelecimento tem vendas sem nota."); history (notes, tickets, sales) keeps pointing to it and shows it with "(removido)". [proposal]
- **AC-9.** Given an existing partner on the release of slice 1, then it gets **one default establishment** carrying its current document (full CNPJ, or none for a CPF), IE and address; no value of any partner, note, ticket, sale or title changes; screens and reports read the same as before for a partner with one establishment. [confirmed: keep history intact; production-data rule]
- **AC-10.** Given a partner without a document (#79), then it has one default establishment with its IE and address (no CNPJ); adding a second establishment asks the document first: "Informe o CPF/CNPJ do parceiro antes de adicionar outro estabelecimento." `missing_fields`/`incomplete` stay as #79 defines them (document, phone); an establishment without address or IE does not make the partner incomplete, it only blocks an NF-e to it (AC-19). [proposal]
- **AC-11.** Given the partner's document after #124, then the partner shows its **CPF**, or its **CNPJ root** plus the default establishment's full CNPJ (Q-1); the partners list shows "{n} estabelecimentos" when more than one.
- **AC-12.** Given the partners search, then a term matching any establishment's CNPJ (prefix, with or without punctuation), IE, or unit name finds its partner, and the result says which establishment matched.
- **AC-13.** Given permissions, then establishments are written with `partner:create`/`partner:update` and read with `partner:read`; another company's establishment is 404; a member without `partner:read` sees no CNPJ/CPF on contracts as today (#71 AC-7a), now also no establishment CNPJ/IE. [proposal]
- **AC-14.** Given personal data, then a CPF partner's establishments (IE and address: a farm identifies a person) are personal data, marked in the audit like the partner's address today, anonymized by `PartnerPurged`; a CNPJ establishment's address follows today's partner rule (street, number, complement, district, zip marked). A partner purge purges its establishments.
- **AC-15.** Given the company data export, then `companhia/estabelecimentos_dos_parceiros.csv` lists every establishment (id, partner id, unit name, CNPJ, IE, address columns, default, created, removed), formatted as `parceiros.csv`; `parceiros.csv` keeps its columns (the document as Q-1 decides).
- **AC-16.** Given the screens, then the partner page gets an "Estabelecimentos" section (list with default mark, CNPJ/IE, city/UF, add, edit, mark as principal, remove); a partner with one establishment shows it inline as today (no extra step for the common case). Layout: `ux-ui-designer`.

## 2. Fiscal

- **AC-17.** Given an NF-e for a sale, then the recipient is the sale's **establishment**: its CNPJ (or the partner's CPF), its IE, its address, with the partner's name (razão social) and the unit name only where the NF-e allows it (Q-6); `indIEDest`, `InState`/`OutOfState` come from that establishment. [confirmed]
- **AC-18.** Given the issue dialog and the assistant preview ([mcp-assistant](mcp-assistant.md) AC-36), then they show the chosen establishment (unit, CNPJ/IE, city/UF) and let the clerk change it among the allowed establishments (AC-27) before issuing; a change after the preview makes the confirmation fail with `invoice_preview_changed`.
- **AC-19.** Given the guardrails, then `recipient_incomplete` is judged on the establishment (address, IE) and #79's `recipient_without_document` on the partner (a CPF partner without CPF, or an establishment of a CNPJ partner without CNPJ); the message names the establishment: "O cadastro do estabelecimento {unidade} de {parceiro} está incompleto: {o que falta}. Complete-o antes de emitir a nota."
- **AC-20.** Given an NF-e already authorized or processing, then its recipient never changes; it keeps showing the establishment it was issued to, even after that establishment is changed or removed (the note stores what it sent, as today).
- **AC-21.** Given the partner tax profile (#12), then a set profile is **per establishment** (a CPF producer's farm with IE is `RuralProducer`, a unit out of state may differ), and the derived profile is computed from the establishment's data; existing set profiles move to the partner's default establishment (Q-7). [proposal]
- **AC-22.** Given the import of received notes, then the counterpart is matched to an **establishment**: a CNPJ by its full number, a CPF by CPF + IE (a CPF note without IE, or with an IE not registered, matches the partner's default establishment and says so); a CNPJ not registered but with a registered root is proposed as a **new establishment of that partner** ("Adicionar como estabelecimento de {parceiro}"), never as a new partner. [proposal]
- **AC-23.** Given the carrier of a freight, then it stays a partner (its default establishment's CNPJ/IE/address on the note) until a need for carrier units appears. [proposal; out of scope otherwise]
- **AC-24.** Given notes issued before slice 2, then none changes; reports by establishment place them on the default establishment that slice 1 created for their partner.

## 3. Sales, tickets and contracts

- **AC-25.** Given a participant alias of a scale, then it links to an **establishment** (choosing the partner preselects its default; a partner with one establishment needs no extra choice); existing links point to the default establishment of their partner; filtering tickets by partner includes every establishment of it, and by establishment only its own. Linking stays `participant_alias:update`; `own_stock` unchanged. [confirmed: aliases map to an establishment]
- **AC-26.** Given a sale created from a ticket, then it points to the establishment of the ticket's `Customer` alias; a sale without a ticket points to the buyer's default establishment; the clerk may change it while the sale has no note `Processing` or `Authorized`. A purchase and a withdrawal also record the producer's establishment from the ticket, for reports and the producer note (Q-8). [confirmed for sales; proposal for purchases]
- **AC-27.** Given a sale under one or several contracts (#121), then its note may go to **any establishment of a partner that is a buyer (principal or additional) on every contract the sale is allocated to**; establishments of the sale's own partner are always allowed when that partner is a buyer of every contract; others are refused: "Este estabelecimento não é de um comprador de todos os contratos desta venda." [confirmed: #121 rule rewritten]
- **AC-28.** Given an establishment of the **same partner** chosen for the note, then nothing changes in finance: the receivable's debtor stays the partner, its due date the contract's rule. [confirmed: title debtor = partner]
- **AC-29.** Given an establishment of **another partner** (an additional buyer, #71) chosen for the note, then the sale's buyer becomes that partner and the receivable follows it, as #71 slice 2 decided ("payment goes through the CNPJ of the note"); that move stays blocked by #71 slice 2's open design (ADR 0012) and Q-9. [confirmed by #71 decision 4; mechanism pending]
- **AC-30.** Given a contract, then it belongs to the partner and **any of its establishments** receives loads and notes without being added as an additional buyer; `additional_buyer_ids` refuses an establishment of the principal's own partner ("Este estabelecimento já é do comprador principal.") and is only for different partners. [confirmed]
- **AC-31.** Given existing contracts whose additional buyers are partners that a merge (slice 4) folds into the principal, then the merge removes them from `additional_buyer_ids` (they become establishments of the principal) and nothing else of the contract changes (AC-42).
- **AC-32.** Given the contract screen (#71 AC-16), then "invoiced per buyer" becomes **per establishment**, grouped by partner: sacas invoiced to each establishment, plus "Sem nota"; their sum equals the contract's `delivered`. [proposal]
- **AC-33.** Given the receivables and the partner statement, then they stay per partner, with a column "Estabelecimento" (the note's) and a filter by establishment; settlements are per partner (any establishment's notes can be paid together). [proposal]
- **AC-34.** Given the producer's stock balance, commission, credit and contracts, then they stay per partner whatever establishment a ticket or note named; reports may break them down by establishment, never split ownership. [confirmed]
- **AC-35.** Given barter (`barter_supplier_not_buyer`), then the supplier of the input purchase must be the contract's **partner** (any establishment). [proposal; follows the partner rule]
- **AC-36.** Given the assistant (MCP), then partner reads carry `establishments[]` (unit, CNPJ, IE, city/UF, default); sale and ticket reads carry their establishment; the NF-e preview names the establishment (AC-18); creating or changing establishments goes through preview and confirmation like partners ([mcp-assistant](mcp-assistant.md) slice 2); the merge (slice 4) is never offered by the assistant. [proposal]

## 4. Merge of partners sharing a CNPJ root (user-approved step)

[confirmed] The user approves before anything runs. [proposal] The merge is an owner-only action on the screen, per group of candidates, with a preview; the system never merges by itself.

- **AC-37.** Given the partners of a company, then "Parceiros com a mesma raiz de CNPJ" lists the groups of **non-removed** CNPJ partners sharing a root (with each one's CNPJ, IE, city, number of contracts, open titles, tickets, stock balance); partners without a document and removed partners are not candidates (Q-12).
- **AC-38.** Given a group, when the owner opens "Unificar", then they choose the **surviving partner** (default: the head office `/0001` when present, else the oldest) and its name, see a preview of everything that moves (below) and confirm by typing the root; a member who is not the owner sees no action (Q-11).
- **AC-39.** Given the confirmation, then in one transaction: each other partner's establishment(s) become establishments of the survivor (the survivor's default stays default); the other partners are marked **merged into** the survivor (not purged); every record that pointed to them (contracts, contract buyers, sales, purchases, withdrawals, titles and settlements, commissions, fixations, freights, notes, tax profiles, aliases, payment accounts, stock movements and balances, company links, attachments, audit subjects) points to the survivor and, where it has one, to the establishment that came from that partner.
- **AC-40.** Given figures, then **no amount, quantity, date or status changes**: the survivor's receivables, payables, stock balance and contract figures are the sums of the merged ones; a report run before and after for the root shows the same totals. The proof is part of the merge's QA (Q-14).
- **AC-41.** Given history, then notes keep the CNPJ they were issued to; tickets and their audit keep their names; the audit records one `party.partner.merge` with the survivor, the merged ids, and per entity the count of records moved; looking up a merged partner's id (old link, audit, export) answers the survivor with "Unificado em {parceiro} em {data}".
- **AC-42.** Given conflicts, then: types are united; phones are united up to 5, the survivor's main kept, the rest listed for the owner to pick when more than 5; payment accounts are united, the survivor's primary kept; a contract where both were buyers keeps the survivor only; two set tax profiles stay each on its establishment; a #61 company link stays with the establishment whose CNPJ is the farm's (Q-13).
- **AC-43.** Given a merged partner, then it disappears from lists, pickers and searches; its CNPJ is found as an establishment of the survivor.
- **AC-44.** Given a merge confirmed, then it cannot be undone by the user [proposal; Q-14 asks whether an undo is needed]; a backup of the database is taken before the release that enables it.
- **AC-45.** Given the export, then `parceiros.csv` keeps merged partners with a column "Unificado em" (the survivor's id); a partner purge of the survivor purges what came from the merged ones.
- **AC-46.** Given an alias that pointed to a merged partner, then it points to the establishment that came from it; tickets in `AwaitingLinks` are not affected.
- **AC-47.** Given a merge started while another write touches one of the partners, then one of them fails with `conflict` and nothing is half-moved.
- **AC-48.** Given CPF partners, then there is nothing to merge (the CPF is already unique per company); a producer's farms are added as establishments by hand (AC-3).

## 5. Economic group

- **AC-49.** Given the partners, then a **group** (name, optional notes) holds two or more partners of the company with different roots or CPFs; a partner is in at most one group; adding or removing a partner is audited. Permissions: `partner:update` (Q-16). [confirmed: optional, reporting and credit only]
- **AC-50.** Given a group, then **no debt, credit, balance or contract is merged or offset**: each title, settlement, barter offset and contract stays with its partner; a group never makes a partner a buyer of another's contract (that stays `additional_buyer_ids`). [confirmed]
- **AC-51.** Given the report "Grupo econômico", then per partner and as a group total: open receivables (of which overdue), open payables, open sale and purchase contract quantities, producer stock balance; payables are never subtracted from receivables. [proposal]
- **AC-52.** Given **credit exposure**, then it is the group's open receivables (overdue included) plus priced sales with no receivable yet, shown on the group, on each partner's page ("Exposição do grupo: R$ …"), and on the sale and contract screens of a grouped partner; there is no credit limit today, so nothing is blocked (Q-15). [proposal]
- **AC-53.** Given the assistant, then it reads groups and the report; it creates and changes groups with preview and confirmation.
- **AC-54.** Given the export and purge, then `grupos_economicos.csv` lists groups and their partners; purging a partner removes it from its group; a group with fewer than two partners stays, shown as such. [proposal]
- **AC-55.** Given #71 slice 4 (a group of CNPJs added to a contract lets its branches receive notes), then it is **superseded**: same-root branches are establishments (AC-30), different roots stay additional buyers, and the economic group never grants buying rights (Q-10).

## Out of scope

- Credit limits that block a sale (only exposure is shown; Q-15).
- Establishments for carriers, drivers, brokers and employees (they use the default only).
- Splitting one sale between establishments (one sale, one establishment; #121 splits by contract, not by recipient).
- Purchase contracts with several producers (#71 out of scope stays).
- Undoing a merge (unless Q-14 says otherwise).

## Contradictions and conflicts with the module docs

| # | Where | Today | With #124 | Who resolves |
|---|---|---|---|---|
| C-1 | party `partners.md`: `document` unique per company; one IE, one address per partner | full document unique | root/CPF unique per partner, CNPJ and IE unique per establishment; IE and address move to the establishment | ADR + party docs when decided |
| C-2 | party `partners.md`: IE "1 to 14 digits or ISENTO" | no state check | per-state validation (AC-4); existing invalid IEs (AC-5) | Q-3 |
| C-3 | party `integration.md` `find_partners_by_document`: "a branch never matches its head office" | exact document | match by establishment; a known root proposes a new establishment (AC-22) | ADR |
| C-4 | fiscal `tax-rules.md`: tax profile keyed by `(company_id, partner_id)` | per partner | per establishment (AC-21) | Q-7 |
| C-5 | #71 decision 4 / AC-12: "payment follows the CNPJ of the note" | every CNPJ a partner | within one partner the debtor never moves (AC-28); it moves only between different partners (AC-29) | consistent with the user's model; confirm in Q-9 |
| C-6 | #71 decision 3 / AC-10: "the CNPJ is chosen only when the NF-e is issued" | no CNPJ at the sale | the sale points to an establishment from the ticket alias (AC-26), still changeable until the note | Q-8 |
| C-7 | #71 slice 4 (AC-20 to AC-22): a group on a contract lets its branches receive notes | proposed, not built | the economic group is reporting only (AC-55) | Q-10 |
| C-8 | #121 AC-21 / fiscal `issuing.md`: recipient a buyer of every contract | partner | establishment of such a partner (AC-27) | decided by the user; docs updated with the ADR |
| C-9 | party `company-links.md` (#61): partner document = farm document | full document | farm's CNPJ = one establishment's CNPJ (or a CPF farm = the partner's CPF) | Q-13 |
| C-10 | weighing `linking.md`: alias → `partner_id` | partner | establishment (AC-25) | ADR |
| C-11 | finance contracts: `contract_buyer_in_use`, buyers' `document` in `buyers[]` | one document per buyer | establishments under a buyer; additional buyer can't be an establishment of the principal (AC-30) | ADR |
| C-12 | `backend/docs/production-data.md`: no release changes production data | — | the merge (slice 4) changes references of existing rows: needs the user's explicit approval per company or per run | Q-11 |
| C-13 | #79 AC-23: only NF-e issuance needs the document | partner | also adding a second establishment (AC-10) | Q-5 |

## Open questions for the user (batched; each with a recommendation)

- **Q-1. What does the partner show as its "CPF/CNPJ"?** (a) the root `12.345.678` plus the default establishment's full CNPJ; (b) the default establishment's full CNPJ only (today's look). **Recommend (a)**: it makes clear the partner is the legal person, and old screens still have a full CNPJ to show.
- **Q-2. How many establishments per partner?** (a) up to 50; (b) no limit. **Recommend (a)**: a guard against mistakes; big chains are rare among buyers of a cerealista.
- **Q-3. Existing IEs that fail the per-state check:** (a) keep them, flag "não confere", refuse only on save and on NF-e; (b) refuse on any read of the partner until fixed. **Recommend (a)**: nothing in production stops working.
- **Q-4. New partner with a CNPJ root already registered:** (a) refuse and offer "Adicionar como estabelecimento"; (b) warn and let it be created. **Recommend (a)**: it is the model you decided; (b) recreates the duplicates the merge removes.
- **Q-5. A partner without CPF/CNPJ (#79) and a second establishment:** (a) asks the document first; (b) allowed without it. **Recommend (a)**: without the root/CPF, the system cannot check that the units belong to the same person.
- **Q-6. Name on the NF-e of a branch:** (a) the partner's razão social, the unit name only in the internal screens; (b) "razão social – unidade". **Recommend (a)**: a branch has the same razão social as the head office; the unit's name is ours. (The accountant may confirm.)
- **Q-7. Tax profile set by hand (#12):** (a) per establishment, existing ones go to the default establishment; (b) stays per partner. **Recommend (a)**: a producer's farm in another state, or a unit with a different IE situation, needs its own.
- **Q-8. Purchases and withdrawals of a producer with several farms:** should they also record the farm (establishment) from the ticket, for reports and the producer note? (a) yes, recorded and shown; the balance stays per producer; (b) only sales for now. **Recommend (a)**: the alias already says which farm; it costs little and the producer note needs the IE.
- **Q-9. Note to a unit of a *different* partner (an additional buyer, #71):** confirm the money then goes to that partner (as #71 decided), and same-partner units never move the debt. **Recommend yes**; the mechanism stays #71 slice 2 (ADR 0012).
- **Q-10. #71 "group of CNPJs" (slice 4, not built):** replace it by establishments + economic group (the group never lets a partner buy on another's contract). **Recommend yes**, and close #71 slice 4.
- **Q-11. Who approves and runs the merge?** (a) the owner of each company, on a screen, per group, with preview and typed confirmation; (b) the Maestro runs a migration from a list you approve in the chat. **Recommend (a)**: each company decides its own data, it can be done over time, and every merge is audited; (b) is faster for one company only.
- **Q-12. Merge candidates:** only non-removed CNPJ partners with the same root; partners without a document, or removed ones, never automatic. Allow the owner to also pick a partner **without document** (a likely duplicate) into a group by hand? **Recommend: not now**; it can come later if you see such duplicates.
- **Q-13. #61 link (farm ↔ its partner in the cerealista) after #124:** the farm's CNPJ must equal **one establishment's CNPJ** of that partner (not only the default). **Recommend yes.**
- **Q-14. Undo a merge?** (a) no undo, backup before the release, the merge's QA proves totals before/after per root; (b) an undo for 7 days. **Recommend (a)**: an undo after new notes and payments on the survivor is risky and complex.
- **Q-15. Credit exposure:** (a) only shown (group and partner), no limit; (b) a credit limit per partner or group that warns or blocks a sale. **Recommend (a) now**, (b) as a later item if you want it.
- **Q-16. Who manages economic groups?** (a) whoever has `partner:update`; (b) owner only. **Recommend (a)**: it moves no money.

## Ready for

Blocked by the questions (Q-1 to Q-16) and by the ADR of #124 (Software Architect). After the answers: the PO writes the rules into the party, fiscal, finance and weighing docs; `ux-ui-designer` designs the establishments section, the pickers, the issue dialog's recipient, the merge screen and the group report; then `backend-dev` slice by slice.
