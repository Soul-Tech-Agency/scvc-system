# Tax reform calculator (CBS, IBS)

**Status:** specified: direction decided by the user on 2026-11-21, blocks K and L on 2026-11-22; slice A is blocked by [fiscal, Pending 1 and 4 to 6](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined) (4, 5, 6 narrowed) · **Modules:** `fiscal` (slice A); `finance`, `inventory`, `party` only in later slices · **Company kinds:** `Farm`, `GrainMerchant` · **Depends on:** #11, #12, the calculator's Java service; built right after wave 2 · **Technical study:** `docs/architecture/tax-calculator-feasibility.md` (Software Architect, branch `agent/w1`)

Rules: [fiscal, IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation), [FiscalProfile](../../../backend/crates/fiscal/CLAUDE.md#fiscalprofile), [IbsCbsRates](../../../backend/crates/fiscal/CLAUDE.md#ibscbsrates), [SimplesRates](../../../backend/crates/fiscal/CLAUDE.md#simplesrates), [TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule), [Choosing a note's tax rule](../../../backend/crates/fiscal/CLAUDE.md#choosing-a-notes-tax-rule), [Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale), [Issuing engine](../../../backend/crates/fiscal/CLAUDE.md#issuing-engine), [tax-rules](tax-rules.md). Still pending: [fiscal, Pending 1, 4, 5, 6](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).

## Problem

The user asked (verbatim): "fiquei sabendo que a receita federal lançou um repositório que ajuda a calcular os impostos; se não atrapalhar demais o processo, gostaria que implementasse".

The Receita Federal published, as open source (MIT), the calculators of the consumption tax reform: `calculadora-rtc-regime-regular` and `calculadora-rtc-simples-nacional` (Java services). Without them, the IBS and CBS rates would be typed by the accountant into each tax rule and retyped every year of the transition; the calculator applies the official tables, reductions, and rounding for the classification it receives.

Who has the problem: the owner and the office clerk of a cerealista or a farm, who issue the NF-e of grain sales; and the accountant, who would otherwise keep IBS/CBS rates by hand. The user's own grain company is in the Simples Nacional, and some customers are too.

## Decisions (user, 2026-11-21)

| # | Topic | Decision | Where |
|---|---|---|---|
| D1 | Who computes IBS and CBS | the Receita's official calculator; the accountant's rule keeps only the IBS/CBS classification (CST and `cClassTrib`); ICMS, PIS, COFINS unchanged | [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation), [TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule) |
| D2 | Hosting | the server may run the calculator as a separate Java service | [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation) |
| D3 | Timing | together with #11/#12 going to production, right after wave 2 | backlog #26 |
| D4 | First slice | only the NF-e of a grain sale | [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation) |
| D5 | Regimes | both: the regime regular and the Simples Nacional calculators (the user's own grain company is in the Simples) | [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation), Pending 4 |

## Decisions (user, 2026-11-22, block K)

Numbered as the technical study's questions (§9).

| # | Topic | Decision | Where |
|---|---|---|---|
| T2 | Rates from 2027 | the accountant types each company's CBS, state IBS, and municipal IBS rates in the system, until the calculator carries them | [IbsCbsRates](../../../backend/crates/fiscal/CLAUDE.md#ibscbsrates), [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation) |
| T3 | Presumed credit on producer purchases; checking the IBS/CBS of received notes | deferred to its own backlog item, #30 | [backlog #30](../backlog.md) |
| T4 | Online calculator as a fallback | never | [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation) |
| T5 | `Mei` issuer | its notes are refused with a message until a MEI client appears | [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation), [Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale) |
| T6 | Simples company paying IBS/CBS in the regular regime | the fiscal profile gets that option, set by the owner with the accountant | [FiscalProfile](../../../backend/crates/fiscal/CLAUDE.md#fiscalprofile) (`ibs_cbs_regular`) |
| T7 | The month's Simples rate line | typed by the owner or the accountant with the fiscal permission; without it the note is refused; the calculator's first-bracket rates are never used | [SimplesRates](../../../backend/crates/fiscal/CLAUDE.md#simplesrates) |
| T9 | Texts | `simples_rates_missing`: "Faltam as alíquotas do Simples Nacional deste mês. Peça-as ao seu contador."; `tax_calculator_unavailable`: "O cálculo dos tributos está indisponível. Tente de novo em instantes."; `tax_calculation_refused`: the calculator's message for the item | [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation) |

Still open from block K: T1 (NFS-e for storage, question 12; fiscal Pending 8) and T8 (Simples NF-e in 2026, question 2).

## Decisions (user, 2026-11-22, block L)

All with the recommended options.

| # | Topic | Decision | Where |
|---|---|---|---|
| L1 | Who types the rates | new fiscal permissions `ibs_cbs_rates:create/read/update` and `simples_rates:create/read/update`, for the accountant as a restricted member; the owner always can. Rejected: reusing `tax_rule:create/update` | [This module's permissions](../../../backend/crates/fiscal/CLAUDE.md#this-modules-permissions), [Usecases](../../../backend/crates/fiscal/CLAUDE.md#usecases) |
| L2 | Rates from 2027 | kept by the date they take effect (`valid_from`), as already designed | [IbsCbsRates](../../../backend/crates/fiscal/CLAUDE.md#ibscbsrates) |
| L3 | Texts | `mei_not_supported`: "A emissão de notas para MEI ainda não está disponível no sistema."; `ibs_cbs_rates_missing`: "Faltam as alíquotas de IBS e CBS desta data. Peça-as ao seu contador." | [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation) |
| L4 | A rule without IBS/CBS classification | refused before the calculator is called, code `tax_rule_without_ibs_cbs`; its text is **not approved** yet (Pending 6) | [IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation), [Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale) |
| L5 | For the accountant | one rate table per company only if the place is the seller's (Pending 5, with the place); `SimplesExcess` and `cAtivSN` (Pending 4); T1 and T8 stay open | [Pending](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined) |

### Reform facts (from the technical study or general knowledge; **to verify** with the accountant)

| Fact | Source |
|---|---|
| 2026: CBS 0.9% and IBS 0.1% (state), test rates, shown on the note and offset against PIS/COFINS; the calculator knows them, and the caller may not send rates | study §4, §6 |
| 2027–2028: CBS in force; PIS/COFINS end; IBS 0.1% test; the caller must send the nominal rates (CBS, state IBS, municipal IBS) until the calculator carries them; result marked `CALCULO_SIMULADO` | study §3, §4, §6 |
| 2029–2032: IBS grows as ICMS shrinks; ICMS stays outside the calculator until 2032 | study §6 |
| The calculator doesn't classify: the same corn NCM accepts `000001`, `200034`, `200036`, `200038`, `515001`; choosing is the accountant's | study §5 |
| The Simples Nacional calculator doesn't compute the effective rate: it needs the month's rate line from the PGDAS-D and the item's activity (`cAtivSN`) | study §12 |
| The input carries values and codes only, no personal data | study §7 |
| A Simples company may choose to collect IBS/CBS outside the Simples, which changes its buyers' credit | general knowledge, to verify |

## Slice A: the grain sale's NF-e with IBS and CBS from the calculator

- When a note for a `Priced` sale is built ([Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale)), `fiscal` sends, per item, the rule's CST and `cClassTrib`, the NCM, the item's value, the date, and the place to the calculator of the issuer's regime, and puts the returned IBS/CBS values on the note as they come.
- The calculator follows the issuer's profile ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation)): `Normal` and a Simples company with the regular IBS/CBS option go to the regime regular calculator; `Simples` to the Simples Nacional one, with the month's rate line; `Mei` is refused. `SimplesExcess` is still [Pending 4](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).
- From 2027 the regime regular calculator gets the company's typed nominal rates valid on the note's date.
- New data for the owner (the rates also for the accountant, with the rate permissions, L1): the regular IBS/CBS option in the fiscal profile, the IBS/CBS rates from 2027, and the Simples rate line of each month.
- Homologation first, as every note ([Homologation first](../../../backend/crates/fiscal/CLAUDE.md#homologation-first)); the accountant validates the classification and the values on homologation notes before production.
- No change to `finance`, `inventory`, `weighing`, or `party`; nothing during wave 2.

### Later slices (ideas, not decided)

- B: simulate IBS/CBS on a sale or a contract price, without a note.
- C: credits from input purchases and freight (the calculator doesn't compute them; study §5). The presumed credit on purchases from rural producers who aren't taxpayers, and checking the IBS/CBS of received notes, are their own backlog item, #30 (T3).
- D: taxes in titles or a net margin (today the margin stays gross: [finance, ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink)).
- E: NFS-e for storage and drying/cleaning, with the storage fee (#24), and the DANFSe generator (question 12).

## Who uses it

- **Owner**: sets up the fiscal profile, including the regular IBS/CBS option with the accountant; types the IBS/CBS rates from 2027 and the Simples rate line of each month; with the accountant, the rules' classification.
- **Office clerk (`invoice:create`)**: issues the notes; never types an IBS/CBS value or rate.
- **Accountant**: provides the CST and `cClassTrib` per scope and the data of Pending 4 and 5; types the IBS/CBS rates and the Simples rate line as a restricted member with `ibs_cbs_rates:*` and `simples_rates:*` (L1).

## User stories

- As an owner, I want the IBS and CBS on my sale notes computed by the Receita's official calculator, so that I don't keep yearly rates by hand and my notes come out right through the transition.
- As an owner of a company in the Simples Nacional, I want my notes calculated under the Simples rules, so that my IBS/CBS is right for my regime.
- As an owner of a company in the Simples that pays IBS/CBS in the regular regime, I want to mark that option in my fiscal profile, so that my notes are calculated as my accountant set.
- As an accountant, I want to type my client's IBS/CBS rates from 2027 and its Simples rate line each month, so that its notes use the right rates without the owner retyping them.
- As an office clerk, I want the IBS and CBS filled without my input, so that I can't put a wrong value on a note.
- As an owner, I want my accountant to set only the IBS/CBS classification of each rule, so that the values follow the official tables.

## Acceptance criteria

Those marked **provisional** depend on a pending item and can't be built before it is answered.

- **AC-1** Given a company with `tax_regime` `Normal` in homologation, a `Priced` sale of corn, and a rule for its scope with an IBS/CBS CST and `cClassTrib`, when the clerk issues the note, then each item's IBS and CBS values on the note are exactly those returned by the regime regular calculator, and ICMS, PIS, and COFINS are the rule's ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation)).
- **AC-2** Given a company with `tax_regime` `Simples` and `ibs_cbs_regular` `false`, with the `SimplesRates` of the note's month, when it issues the note of a sale, then the IBS and CBS values come from the Simples Nacional calculator, which received that month's line ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation)). **Provisional** for `SimplesExcess` and for the activity code `cAtivSN`: [Pending 4](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).
- **AC-3** Given a rule, then it holds no IBS or CBS rate or value, only their CST and `cClassTrib` ([TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule)).
- **AC-4** Given a note issued with calculated values, when the calculator's tables or the typed rates change later, then the note keeps what was issued ([Rules change forward](../../../backend/CLAUDE.md#changing-what-is-already-in-production)).
- **AC-5** Given a `Rejected` note sent again, then its rule is chosen and its IBS/CBS calculated again ([Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale)).
- **AC-6** Given an item the calculator refuses, when a note is issued, then it is refused with 422 `tax_calculation_refused`, whose message is the calculator's message for that item, and no number is taken ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation)).
- **AC-7** Given the calculator unavailable, when a note is issued, then it is refused with 422 `tax_calculator_unavailable` and the message "O cálculo dos tributos está indisponível. Tente de novo em instantes.", no number is taken, and no other calculator (the Receita's online one included) is called ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation)).
- **AC-8** Given a company with `IbsCbsRates` valid from 2027-01-01 and others valid from 2028-01-01, when a note dated 2027-06-10 goes to the regime regular calculator, then it sends the CBS, state IBS, and municipal IBS of the 2027 row ([IbsCbsRates](../../../backend/crates/fiscal/CLAUDE.md#ibscbsrates)).
- **AC-9** Given a note dated up to 2026-12-31, then no nominal rate is sent to the calculator, whatever `IbsCbsRates` holds ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation)).
- **AC-10** Given the calculation, then no CPF, CNPJ, or name of a partner is sent to the calculator (study §3, §7).
- **AC-11** Given a company in the Simples Nacional calculator with no `SimplesRates` for the note's month, when a note is issued, then it is refused with 422 `simples_rates_missing` and the message "Faltam as alíquotas do Simples Nacional deste mês. Peça-as ao seu contador.", no number is taken, and the calculator's first-bracket rates are not used ([SimplesRates](../../../backend/crates/fiscal/CLAUDE.md#simplesrates)).
- **AC-12** Given a company with `tax_regime` `Simples` and `ibs_cbs_regular` `true`, when it issues the note of a sale, then the values come from the regime regular calculator and the note keeps its CRT ([FiscalProfile](../../../backend/crates/fiscal/CLAUDE.md#fiscalprofile)).
- **AC-13** Given the fiscal profile, then only the owner changes `ibs_cbs_regular`, it starts `false` (existing profiles included), and it is ignored when `tax_regime` is `Normal` or `Mei` ([FiscalProfile](../../../backend/crates/fiscal/CLAUDE.md#fiscalprofile)).
- **AC-14** Given an owner or a restricted member with `ibs_cbs_rates:create` (or `simples_rates:create`), when they register `IbsCbsRates` (or `SimplesRates`) for a date (or month) that already has one, then 409; a restricted member without the permission of the usecase (`*:create`, `*:read`, `*:update`) gets 403 ([Usecases](../../../backend/crates/fiscal/CLAUDE.md#usecases); L1).
- **AC-15** Given a company with `tax_regime` `Mei`, when a note is issued, then it is refused with 422 `mei_not_supported` and the message "A emissão de notas para MEI ainda não está disponível no sistema.", and no number is taken ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation); L3).
- **AC-16** Given a note dated 2027 or later for the regime regular calculator and no `IbsCbsRates` valid on its date, then it is refused with 422 `ibs_cbs_rates_missing` and the message "Faltam as alíquotas de IBS e CBS desta data. Peça-as ao seu contador.", and no number is taken ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation); L3).
- **AC-17 (message provisional, Pending 6)** Given the note's rule without the IBS/CBS classification (CST and `cClassTrib`), when a note is issued, then it is refused with 422 `tax_rule_without_ibs_cbs` before the calculator is called, and no number is taken; its message awaits the user's approval ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation); L4).
- **AC-18 (provisional, Pending 5)** Given a sale to a buyer in another state or municipality, then the calculation uses the place Pending 5 decides.

## Dependencies

| On | Why |
|---|---|
| #11 Fiscal | the note engine; slice A is part of building its `NfeDocument` |
| #12 Tax rules | the rule's scope and `taxes`, which hold the classification |
| The calculator's Java service(s) | regime regular and Simples Nacional, run on the server (D2); built, pinned, and deployed as the study says |
| The accountant | the IBS/CBS CST and `cClassTrib` per scope (Pending 1), the data of Pending 4 and 5, the rates from 2027, and the Simples line of each month |
| Wave 2 | in progress; nothing here starts before it ends |

## Out of scope

- Notes other than the sale's NF-e (#15 to #20), NFS-e, and the DANFSe generator.
- Presumed credit on producer purchases and checking the IBS/CBS of received notes: #30 (T3). Input credits and the apuração.
- Taxes in `finance` (titles, costs, margin): the margin stays gross.
- ICMS, PIS/COFINS, Funrural, and income taxes: unchanged, the rule's or outside the system. Funrural stays outside the calculator; its withholding on producer purchases is #31 ([funrural-withholding](funrural-withholding.md)).
- The Receita's online calculator: never, not even as a fallback (T4).
- The calculator's first-bracket Simples rates (T7).
- Computing the Simples effective rate or the revenue (RBT12): the PGDAS-D's, typed as the month's line.
- Recomputing notes already issued.

## Open questions

### Blocking slice A

1. **Simples Nacional, what remains** ([Pending 4](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): does `SimplesExcess` go to the Simples calculator with `impedimentoSublimite` (study §11), and where does the activity code `cAtivSN` come from? **Provisional (recommendation, not confirmed by the user):** yes for `SimplesExcess`; `cAtivSN` in the rule's `taxes` of a Simples company, next to the CSOSN, with Pending 1.
2. **Simples in 2026 (T8)** ([Pending 4](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): does a Simples company's NF-e carry the IBS/CBS values already in 2026, or only from 2027? A question for the accountant; the calculator answers whatever date it gets.
3. **Place of the operation** ([Pending 5](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): the issuer's or the recipient's UF and municipality. If it is the recipient's, the typed rates (T2) must cover other states and municipalities, which one rate table per company (one row per date) doesn't; a question for the accountant (L5). **Provisional (recommendation, not confirmed by the user):** what the accountant says; the system already has both addresses with the IBGE code.
4. **The text of `tax_rule_without_ibs_cbs`** ([Pending 6](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): the code and the refusal before the calculator are decided (L4); the other texts are approved (L3). **Proposed, not approved by the user:** "A regra fiscal {regra} não tem a classificação de IBS/CBS. Complete-a com o seu contador.".
5. **The accountant's permission:** resolved in block L (L1, L2).
6. **The accountant's tax data** ([Pending 1](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): the IBS/CBS CST and `cClassTrib` for each scope (e.g., corn sold to a producer, to a merchant, in or out of the state). **Provisional (recommendation, not confirmed by the user):** gathered during the homologation tests, as the rest of Pending 1.
7. **One or two Java services:** the two calculators are separate applications (the study: each a JVM of about 300–500 MB). The user allowed "a separate Java service". **Provisional (recommendation, not confirmed by the user):** both, since both regimes are in scope; confirm the server holds them.

### Not blocking slice A

8. **Store the calculator's version and result with the note**, for the audit ([Pending 6](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)). **Provisional (recommendation, not confirmed by the user):** yes (study §8).
9. **Check the `cClassTrib` against the NCM when a rule is saved**, so a wrong rule is caught before a note. **Provisional (recommendation, not confirmed by the user):** yes, in slice A or right after.
10. **Show the IBS/CBS on screen before transmitting.** **Provisional (recommendation, not confirmed by the user):** yes, per item and in total ("Base de cálculo", "Alíquota", "Valor da CBS", "Valor do IBS"); for `ux-ui-designer`.
11. **Who updates the calculator when the Receita publishes a release** (about two a month in 2026). **Provisional (recommendation, not confirmed by the user):** the platform team, pinned releases, with a test of the grain cases on each bump.
12. **Service notes (T1):** do the companies charge storage (the withdrawal fee) with an NFS-e? If they will, IBS/CBS on services and the DANFSe generator come in (slice E). Other operations (input purchase, freight) are slice C. **Provisional (recommendation, not confirmed by the user):** later slices C and E.
13. **Taxes in finance and a net margin.** **Provisional (recommendation, not confirmed by the user):** no for now; the margin stays gross.
14. **Simulation for pricing** (slice B). **Provisional (recommendation, not confirmed by the user):** after slice A, if wanted.
15. **ICMS-based customer profiles vs. IBS/CBS taxpayer status** (does a separate "contribuinte de IBS/CBS" mark matter for the classification?). **Provisional (recommendation, not confirmed by the user):** no mark; the accountant's rule per profile carries the classification.
16. **Rural producers' choice (taxpayer or not, PF or PJ)**, for purchases and for a farm issuing with its CPF. **Provisional (recommendation, not confirmed by the user):** for purchases it belongs to #30; for a farm issuer, it is part of question 1.
17. **Apuração** (monthly summary of IBS/CBS for the accountant). **Provisional (recommendation, not confirmed by the user):** not now.

## Conflicts with the technical study

- **Simples Nacional:** the study says the Simples calculator applies "only if a client company is in the Simples". The calculator follows the issuer's regime, so customers in the Simples don't need it; the user's own company in the Simples does (D5). Consistent with the decision, but the study's recommendation (regime regular only) is superseded.
- **"Values come from the calculator" vs. 2027:** from 2027 the calculator needs the nominal rates from the caller (study §3, §4). D1 holds for reductions, bases, rounding, and amounts; the base rates are typed per company (T2).
- **Rates per company vs. the place:** T2 keeps one set of rates per company, which fits only if the place of the operation is the issuer's; if Pending 5 picks the recipient's place (the reform's destination principle, to verify), rates of other places are needed (question 3).
- **Two JVMs:** the study prices one JVM; with both regimes it is two (question 7).
- **Fallback:** the study's fallback is option E (tables plus our own computation) if the server can't hold a JVM; D2 makes that moot, and the rule now forbids computing IBS/CBS in our own code. The online calculator (option B) is ruled out (T4).
- **The study's §9 questions** are answered in block K except T1 and T8; the study itself is not updated here (it lives outside `docs/product/`).
