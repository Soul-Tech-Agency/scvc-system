# Tax reform calculator (CBS, IBS, IS)

**Status:** specified (draft): every acceptance criterion is **provisional** until the user answers the open questions · **Modules:** `fiscal` (main), `finance`, `party` (read only), possibly `inventory` (cost of supplies) · **Company kinds:** `Farm`, `GrainMerchant` (both use `fiscal` and `finance`) · **Depends on:** #11, #12, #9, #10; must not interrupt wave 2 (#6, #9) · **Technical study:** `docs/architecture/tax-calculator-feasibility.md` (in progress, by the Software Architect; it decides library vs. service and how to integrate)

Rules today: [fiscal, TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule), [Choosing a note's tax rule](../../../backend/crates/fiscal/CLAUDE.md#choosing-a-notes-tax-rule), [Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale), [Issuing engine](../../../backend/crates/fiscal/CLAUDE.md#issuing-engine), [fiscal, Pending 1 (tax data)](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined), [finance, ContractLink (margin)](../../../backend/crates/finance/CLAUDE.md#contractlink), [finance, Input purchases](../../../backend/crates/finance/CLAUDE.md#input-purchases), [finance, Freight](../../../backend/crates/finance/CLAUDE.md#freight), [inventory, Pending 1 (storage fee)](../../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined), [tax-rules](tax-rules.md).

## Problem

The user asked (verbatim): "fiquei sabendo que a receita federal lançou um repositório que ajuda a calcular os impostos; se não atrapalhar demais o processo, gostaria que implementasse".

The Receita Federal published, as open source (MIT), the calculator of the consumption tax reform (Calculadora de Tributos da Reforma Tributária): `calculadora-rtc-regime-regular` and `calculadora-rtc-simples-nacional`, at github.com/ReceitaFederal. It computes CBS (federal), IBS (states and municipalities), and IS (imposto seletivo).

Who has the problem: the owner and the office clerk of a cerealista or a farm. Today the system plans to put on each NF-e the IBS and CBS values the accountant types into each tax rule ([TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule): `taxes` holds the rates of ICMS, PIS, COFINS, IBS, and CBS and the IBS/CBS classification). During the transition the rates change every year, the classification is new to everyone (accountants included), and the grain business has special treatments (reduced rates, presumed credit on purchases from rural producers who are not taxpayers). Typing and keeping these values by hand, per rule and per year, invites mistakes on notes that carry fiscal value. A calculator from the Receita itself could reduce that risk and, possibly, show the tax effect on prices and margins.

### Reform facts this spec relies on (general knowledge, **to verify** with the accountant and the technical study; none of them is decided here)

| Fact | Status |
|---|---|
| 2026 is a test year: notes carry CBS 0.9% and IBS 0.1%, informative, offset against PIS/COFINS | to verify |
| CBS is charged from 2027; PIS and COFINS end then; IS starts in 2027 | to verify |
| IBS phases in from 2029 to 2032 while ICMS (and ISS) phase out; full regime in 2033 | to verify |
| IBS is due at the destination (the buyer's state and municipality), not at the origin | to verify |
| Agricultural products and agricultural inputs have a reduced rate (60% reduction); some foods of the cesta básica have a zero rate; whether raw soy and corn fall in either depends on NCM and classification | to verify |
| A rural producer (PF or PJ) under a revenue threshold (around R$ 3.6 million a year) may choose not to be an IBS/CBS taxpayer; the company that buys from him gets a presumed credit | to verify |
| IS (selective tax) does not apply to grain | to verify |
| Simples Nacional companies may choose to collect IBS/CBS inside or outside the Simples, which changes the credit their buyers get | to verify |
| The NF-e and the national NFS-e get IBS/CBS groups and a classification code (cClassTrib) | to verify |
| The Receita calculator covers the regular regime and the Simples Nacional, per operation, from the operation's data and classification | to verify, by the technical study |

## What the system already decides about taxes

| Topic | Today | How CBS/IBS/IS fit or conflict |
|---|---|---|
| Where tax values come from | the accountant, typed into `TaxRule.taxes`; "never invent a CFOP, a CST, or a rate in code, and never create a rule with values on the company's behalf" ([TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule)) | a calculator computes values from official tables instead of typed ones: either it **replaces** the typed IBS/CBS rates, or it **checks/suggests** them while the accountant keeps the last word. Not decided (Q6) |
| Shape of `taxes` | IBS and CBS rates and classification are already listed; the exact fields are [fiscal, Pending 1](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined) | the calculator may dictate the fields (classification, reductions, credit), so Pending 1 and this feature should be closed together with the accountant |
| Scope of a rule | operation, customer profile, in/out of the state, optional NCM | IBS is due at the destination municipality (to verify): "out of the state" may not be fine-grained enough for IBS; a calculator per operation would sidestep it |
| Computing taxes | [tax-rules](tax-rules.md), Out of scope: "Computing taxes beyond what the rule says" | **this request reopens that decision** (see Contradictions) |
| Issuing engine | one engine, the `fiscal` crate (port of sped-nfe), "builds the XML (with IBS and CBS)" ([Issuing engine](../../../backend/crates/fiscal/CLAUDE.md#issuing-engine)) | the note layout already has room for IBS/CBS; the calculator would only feed values |
| Notes issued | only the NF-e of a `Priced` sale; others (#15 to #20) are ideas | purchases, freight, and services have no issued note (Q4) |
| Notes received | the producer's NF-e and the carrier's CT-e are attached, with no tax fields read | input credits would need the received notes' IBS/CBS (Q7) |
| Issuer regime | `FiscalProfile.tax_regime`: `Simples`, `SimplesExcess`, `Normal`, `Mei` (CRT 1 to 4), one per company | answers that the regime is per company and the system is multi-company; which regimes the user's companies actually use is still open (Q2) |
| Customer kinds | `CustomerTaxProfile`: `Produtor rural`, `Empresa contribuinte do ICMS`, `Não contribuinte`, plus the company's own | names are ICMS-based; IBS/CBS need "taxpayer of IBS/CBS or not", which may differ from ICMS (Q3, Q9) |
| Supplier side | none: no tax profile for a producer or a supplier selling to the company | needed for the presumed credit and input credits (Q3, Q7) |
| Margin | gross: "no freight, drying, taxes, or the cost of the payment terms" ([ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink)); [contracts](contract-payment-modalities.md), Out of scope: "Freight and taxes in the margin" | a margin net of taxes reopens a decided rule (Q8) |
| Titles, purchases, sales, input purchases, freight | values with no tax split; an input purchase's item `cost` is its total and feeds the average cost in `inventory` | taxes in titles, or recoverable credits out of the cost, change `finance` and possibly `inventory` (Q7, Q8) |
| Storage fee | parked ([inventory, Pending 1](../../../backend/crates/inventory/CLAUDE.md#pending-do-not-implement-until-defined)) | a service; would bring NFS-e and IBS/CBS on services when it is built (Q1, Q4) |
| Drying and cleaning fee | a receivable on a withdrawal, no note | also a service charge (Q1, Q4) |
| Homologation | every profile starts in homologation; production only by the owner | the calculation can be tested in homologation like the rest of #11 |
| Rules change forward | existing records keep what was decided ([backend, Rules change forward](../../../backend/CLAUDE.md#changing-what-is-already-in-production)) | notes and titles already issued never get recomputed when rates change |

## Where the taxes show up

| Operation | Who is taxed / credited (to verify) | What the system has today | Candidate for this feature |
|---|---|---|---|
| Sale of grain (company to buyer) | the company owes CBS/IBS; the buyer may take credit | NF-e for a `Priced` sale (#11, #12) | yes, the most direct (Q1) |
| Purchase from the producer | the producer owes, or, as a non-taxpayer, the buyer gets a presumed credit | the producer's note is attached; no tax data | maybe (Q1, Q3) |
| Input purchase (diesel, fertilizer, seeds, parts) | the supplier owes; the company takes credit if under the regular regime | `InputPurchase` with totals; attached note | maybe (Q1, Q7) |
| Freight | the carrier owes (CT-e); the company takes credit when it pays | `Freight` with its payable; CT-e attached | maybe (Q1, Q7) |
| Storage and drying/cleaning (services) | the company owes CBS/IBS on the service (NFS-e) | drying fee as a receivable; storage fee parked | later (Q1, Q4) |
| Sale a fixar | as a sale, but the note's value is pending | [fiscal, Pending 3](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined) | follows #15 |
| Return of stored grain, transfers between owners | depends on the CFOP and the operation | #19, #20 (ideas) | follows them |

## Who uses it

- **Owner**: sets up the fiscal profile and the rules with the accountant, decides prices and wants to see the tax effect.
- **Office clerk (`invoice:create`)**: issues the notes; should never type a tax value.
- **Accountant** (outside the system, or a future restricted member): provides and validates the values, as for #12.
- **Grain buyer / commercial user**: may want to simulate the price with taxes (only if Q5 says so).

## Proposed slices (to confirm after the answers and the technical study)

1. **Slice A, the sale's NF-e with calculated CBS/IBS** (smallest end to end): when a note for a sale is issued, the CBS/IBS values come from the calculator, from the rule's classification, instead of rates typed per rule; the user sees them before transmitting; homologation first. Plugs into #11/#12, after wave 2.
2. **Slice B, a simulation without a note**: the owner asks "quanto de CBS/IBS nesta venda?" for a sale or a contract price, for information only.
3. **Slice C, credits on purchases**: presumed credit on producer purchases and credits from input purchases and freight, read from the received notes.
4. **Slice D, finance**: taxes in titles and a net margin, only if the user reopens the gross-margin decision.
5. **Slice E, services**: NFS-e for storage and drying/cleaning, with the storage fee (#24).

## User stories (provisional)

- As an owner, I want the CBS and IBS on my sale notes computed by the Receita's own calculator, so that I don't depend on typing yearly rates by hand and my notes come out right through the transition.
- As an office clerk, I want to see the CBS and IBS of a note before I send it, so that I can stop a wrong note before it goes to SEFAZ.
- As an owner, I want the accountant to validate the classification and the calculated values in homologation, so that production notes only carry values he approved.
- As an owner, I want to simulate the CBS and IBS of a sale or a contract price, so that I price the grain knowing the tax. (only if Q5)
- As an owner of a company under the regular regime, I want the credits of my purchases from producers, of supplies, and of freight to be computed, so that I know the tax I really pay. (only if Q7)

## Acceptance criteria (all **provisional**; none can be built before the open questions are answered)

- **AC-1 (provisional)** Given a company in homologation with a sale `Priced` and a rule for its scope with an IBS/CBS classification, when the clerk issues the note, then the note's CBS and IBS values are the ones the calculator returns for that operation and date, and the rest of the note follows [Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale). (Q6)
- **AC-2 (provisional)** Given a note issued in 2026, then its CBS and IBS are at the test rates the calculator returns (CBS 0.9% and IBS 0.1%, to verify) and the note says they are informative, if the accountant confirms the text. (Q10)
- **AC-3 (provisional)** Given a rule without the IBS/CBS data the calculator needs, when a note is issued, then it is refused with a code such as `tax_classification_missing` and a pt-BR message such as "A regra fiscal {nome} não tem a classificação de CBS/IBS. Cadastre-a com o seu contador.", and no number is taken (as `tax_rule_missing`, [tax-rules AC-7](tax-rules.md)). Code and text to confirm.
- **AC-4 (provisional)** Given the calculator is unavailable (if it is an external service, per the study), when a note is issued, then the behavior follows the answer to Q11 (refuse with a pt-BR message such as "Não foi possível calcular CBS/IBS agora. Tente novamente em alguns minutos." or issue with the rule's typed values).
- **AC-5 (provisional)** Given a note issued with calculated values, when the rates or tables change later, then the note keeps what was issued ([Rules change forward](../../../backend/CLAUDE.md#changing-what-is-already-in-production)), and the values used are kept with the note.
- **AC-6 (provisional)** Given a company with `tax_regime` `Simples` and one with `Normal`, then each note is calculated under its issuer's regime. (Q2)
- **AC-7 (provisional)** Given the clerk is about to transmit, then the screen shows, per item and in total, the CBS and IBS bases, rates, and values, in pt-BR ("Base de cálculo", "Alíquota", "Valor da CBS", "Valor do IBS").
- **AC-8 (provisional)** No CPF, CNPJ, or name of a partner leaves the system to compute taxes unless the user approves it and `security-qa` reviews it (LGPD; depends on the study). (Q12)

## Dependencies

| On | Why |
|---|---|
| #11 Fiscal | the note engine and the issued notes; no CBS/IBS on a note without it |
| #12 Tax rules | the rule's scope and `taxes`, where the classification lives; [fiscal, Pending 1](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined) should be closed together |
| #9 Finance | the sale's items and receivable (`find_sales`, excluded from wave 2); input purchases and freight for slice C |
| #10 Contracts | prices for a simulation (slice B) and the margin (slice D) |
| #15 Sale a fixar | the note's value under a contract a fixar |
| #24 Storage fee | services (slice E) |
| The accountant | classification per product and operation, validation in homologation |
| The technical study | library vs. service, offline vs. online, updates of the tables, the calculator's coverage |
| Wave 2 | in progress; nothing here starts before it ends, and nothing here changes `weighing` or `finance` while it runs |

## Out of scope (for now)

- Technical choices (library vs. service, hosting, integration): the technical study.
- Any rate, classification, CST, or CFOP decided by the team: the accountant's.
- Notes other than the sale's NF-e (#15 to #20) and NFS-e, until Q4 is answered.
- Recomputing notes, titles, or margins already recorded.
- Income taxes (IRPJ, CSLL), Funrural/Senar, and the ICMS calculation itself.
- Filing obligations (apuração, declarations, split payment settlement), unless Q13 says otherwise.

## Open questions

1. **Which operations need the calculation?** Grain sale, producer purchase, input purchase, freight, storage/drying services. Recommendation: start with the grain sale's NF-e only (slice A); the others need notes or tax data the system doesn't have.
2. **Which regime are the user's companies in: regular, Simples Nacional, or both?** The system already stores the regime per company (`FiscalProfile.tax_regime`), so it is multi-company; the question is which ones to support first. Recommendation: the regime of the user's own companies first; both only if he has (or sells to) companies in each.
3. **Rural producers: PF or PJ, and their choice under the reform** (taxpayer of IBS/CBS or not; presumed credit for the buyer). Matters for purchases from producers (credit) and sales to producers (the buyer's credit). Recommendation: record the producer's choice on the partner only when slice C is approved; slice A doesn't need it.
4. **Notes: does the system issue only the sale's NF-e, or also NFS-e (storage, drying/cleaning) and other notes?** Today `fiscal` issues only the NF-e of a sale; CT-e and the producer's note are attached, not issued. Recommendation: keep NF-e of a sale for this feature; NFS-e is a separate feature, with the storage fee.
5. **Is the calculation only for the note, or also for information and pricing** (simulating a sale or a contract price)? Recommendation: the note first; a simulation as slice B if the user wants it.
6. **Who has the last word on the values: the calculator or the accountant?** Today every tax value is the accountant's ("never invent a rate in code"). Options: (a) the calculator replaces the typed IBS/CBS rates, the accountant only sets the classification per rule; (b) the calculator suggests, the accountant approves per rule; (c) the calculator only checks the typed values and warns on a difference. Recommendation: (a), with the accountant validating in homologation, because it removes yearly retyping; it changes the TaxRule rule, so it needs the user's explicit decision.
7. **Does the calculated tax go into finance?** Taxes split on titles, recoverable credits taken out of an input purchase's cost (which changes the average cost in `inventory`), freight credit. Recommendation: not in the first slice; decide after slice A.
8. **Should the contract margin become net of taxes?** Today it is gross by decision ([ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink)). Recommendation: keep gross; at most show a separate "margem estimada após CBS/IBS" later.
9. **Customer tax profiles under the reform:** do the ICMS-based profiles (`Empresa contribuinte do ICMS`, `Não contribuinte`) also decide IBS/CBS, or does the system need a separate "contribuinte de IBS/CBS" mark? Recommendation: ask the accountant; until then, IBS/CBS follow the rule's classification only.
10. **Which milestone is the target?** Today is 2026-11-21: the 2026 test year is nearly over, CBS is charged from January 2027 (to verify), IBS from 2029. Options: (a) before January 2027, which competes with wave 2 and #11, and the notes aren't in production yet; (b) together with #11/#12 going to production, whenever that is; (c) before IBS in 2029. Recommendation: (b), built right after wave 2 with #11/#12, so the first production notes already carry correct CBS/IBS.
11. **If the calculation fails or is unavailable, does the note wait or go out with the rule's typed values?** A truck may be waiting for its NF-e. Recommendation: depends on the study (a library has no availability problem); if a service, fall back to the rule's typed values with a warning, if the accountant accepts it.
12. **Personal data:** if the calculator runs as an external service, may operation data (values, NCM, municipality) be sent, and never the partner's CPF/CNPJ or name? Recommendation: send no personal data; prefer what the study shows can run inside the system.
13. **Apuração and obligations:** is a monthly summary of CBS/IBS owed and credited wanted (for the accountant), or only the per-note calculation? Recommendation: per note only, for now.
14. **Who provides and validates the classification and the values?** The accountant, as for #12? Does he need a restricted member role in the system to review the rules and the homologation notes? Recommendation: the accountant, through the owner, as today; a member role for him is a separate idea.
15. **Updates of the calculator's tables:** who updates them when the Receita publishes new rates or classifications, and does a change apply from a date? Recommendation: leave the mechanism to the study; the rule is that a change applies to notes issued from then on.
16. **Farm companies:** does a farm (often a PF rural producer issuing with its CPF) use the calculator too, and under which choice (taxpayer or not)? Recommendation: yes, same feature, once Q3 is answered.

## Contradictions

- **With [tax-rules](tax-rules.md), Out of scope:** "Computing taxes beyond what the rule says." The request asks for exactly that. Not resolved here: Q6.
- **With [fiscal, TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule):** "Tax values are always data from the accountant: never invent a CFOP, a CST, or a rate in code." A calculator that produces the rates isn't "inventing" them, but it does take them out of the accountant's typed data. Q6.
- **With [finance, ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink) and [contracts](contract-payment-modalities.md), Out of scope:** the margin is gross, with no taxes. Only relevant if the user wants taxes in pricing or margin: Q5, Q8.
- **Timing vs. wave 2:** CBS charging from January 2027 (to verify) falls during or right after wave 2, before #11 is built. The user said "se não atrapalhar demais o processo": Q10.
