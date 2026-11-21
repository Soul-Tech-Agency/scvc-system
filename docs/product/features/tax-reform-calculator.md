# Tax reform calculator (CBS, IBS)

**Status:** specified: direction decided by the user on 2026-11-21; slice A is blocked by [fiscal, Pending 1 and 4 to 7](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined) · **Modules:** `fiscal` (slice A); `finance`, `inventory`, `party` only in later slices · **Company kinds:** `Farm`, `GrainMerchant` · **Depends on:** #11, #12, the calculator's Java service; built right after wave 2 · **Technical study:** `docs/architecture/tax-calculator-feasibility.md` (Software Architect, branch `agent/w1`)

Rules: [fiscal, IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation), [TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule), [Choosing a note's tax rule](../../../backend/crates/fiscal/CLAUDE.md#choosing-a-notes-tax-rule), [Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale), [Issuing engine](../../../backend/crates/fiscal/CLAUDE.md#issuing-engine), [tax-rules](tax-rules.md). Still pending: [fiscal, Pending 1, 4, 5, 6, 7](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).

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

### Reform facts (from the technical study or general knowledge; **to verify** with the accountant)

| Fact | Source |
|---|---|
| 2026: CBS 0.9% and IBS 0.1% (state), test rates, shown on the note and offset against PIS/COFINS; the calculator knows them, and the caller may not send rates | study §4, §6 |
| 2027–2028: CBS in force; PIS/COFINS end; IBS 0.1% test; the caller must send the nominal rates (CBS, state IBS, municipal IBS) until the calculator carries them; result marked `CALCULO_SIMULADO` | study §3, §4, §6 |
| 2029–2032: IBS grows as ICMS shrinks; ICMS stays outside the calculator until 2032 | study §6 |
| The calculator doesn't classify: the same corn NCM accepts `000001`, `200034`, `200036`, `200038`, `515001`; choosing is the accountant's | study §5 |
| The Simples Nacional calculator needs the issuer's activity, annex, and Fator R | study §1 |
| The input carries values and codes only, no personal data | study §7 |
| A Simples company may choose to collect IBS/CBS outside the Simples, which changes its buyers' credit | general knowledge, to verify |

## Slice A: the grain sale's NF-e with IBS and CBS from the calculator

- When a note for a `Priced` sale is built ([Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale)), `fiscal` sends, per item, the rule's CST and `cClassTrib`, the NCM, the item's value, the date, and the place to the calculator of the issuer's regime, and puts the returned IBS/CBS values on the note as they come.
- Covers both issuers: a company in the regime regular (`tax_regime` `Normal`) and one in the Simples Nacional; the exact mapping of `Simples`, `SimplesExcess`, and `Mei` is [Pending 4](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).
- Homologation first, as every note ([Homologation first](../../../backend/crates/fiscal/CLAUDE.md#homologation-first)); the accountant validates the classification and the values on homologation notes before production.
- No change to `finance`, `inventory`, `weighing`, or `party`; nothing during wave 2.

### Later slices (ideas, not decided)

- B: simulate IBS/CBS on a sale or a contract price, without a note.
- C: presumed credit on purchases from rural producers who aren't taxpayers, and credits from input purchases and freight (the calculator does neither; study §5).
- D: taxes in titles or a net margin (today the margin stays gross: [finance, ContractLink](../../../backend/crates/finance/CLAUDE.md#contractlink)).
- E: NFS-e for storage and drying/cleaning, with the storage fee (#24), and the DANFSe generator.

## Who uses it

- **Owner**: sets up the fiscal profile and, with the accountant, the rules' classification.
- **Office clerk (`invoice:create`)**: issues the notes; never types an IBS/CBS value.
- **Accountant** (outside the system): provides the CST and `cClassTrib` per scope, and the data of Pending 4 to 6.

## User stories

- As an owner, I want the IBS and CBS on my sale notes computed by the Receita's official calculator, so that I don't keep yearly rates by hand and my notes come out right through the transition.
- As an owner of a company in the Simples Nacional, I want my notes calculated under the Simples rules, so that my IBS/CBS is right for my regime.
- As an office clerk, I want the IBS and CBS filled without my input, so that I can't put a wrong value on a note.
- As an owner, I want my accountant to set only the IBS/CBS classification of each rule, so that the values follow the official tables.

## Acceptance criteria

AC-1 to AC-5 follow the decisions; those marked **provisional** depend on a pending item and can't be built before it is answered.

- **AC-1** Given a company with `tax_regime` `Normal` in homologation, a `Priced` sale of corn, and a rule for its scope with an IBS/CBS CST and `cClassTrib`, when the clerk issues the note, then each item's IBS and CBS values on the note are exactly those returned by the regime regular calculator, and ICMS, PIS, and COFINS are the rule's ([IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation)).
- **AC-2** Given a company in the Simples Nacional, when it issues the note of a sale, then the IBS and CBS values come from the Simples Nacional calculator. **Provisional** in which `TaxRegime` values and inputs it uses: [Pending 4](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).
- **AC-3** Given a rule, then it holds no IBS or CBS rate or value, only their CST and `cClassTrib` ([TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule)).
- **AC-4** Given a note issued with calculated values, when the calculator's tables or rates change later, then the note keeps what was issued ([Rules change forward](../../../backend/CLAUDE.md#changing-what-is-already-in-production)).
- **AC-5** Given a `Rejected` note sent again, then its rule is chosen and its IBS/CBS calculated again ([Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale)).
- **AC-6 (provisional, Pending 7)** Given a rule without IBS/CBS classification, or an item the calculator refuses, when a note is issued, then it is refused with a code such as `tax_calculation_failed` and a pt-BR message such as "Não foi possível calcular CBS/IBS do item {produto}: {motivo da calculadora}. Confira a regra fiscal com o seu contador.", and no number is taken.
- **AC-7 (provisional, Pending 7)** Given the calculator unavailable, when a note is issued, then it is refused with a code such as `tax_calculator_unavailable` and the message "Não foi possível calcular CBS/IBS agora. Tente novamente em alguns minutos.", and no number is taken.
- **AC-8 (provisional, Pending 5)** Given a note dated in 2027 or later, then the calculation uses the nominal rates provided as Pending 5 decides, for the note's date.
- **AC-9 (provisional, Pending 6)** Given a sale to a buyer in another state or municipality, then the calculation uses the place Pending 6 decides.
- **AC-10** Given the calculation, then no CPF, CNPJ, or name of a partner is sent to the calculator (study §3, §7).

## Dependencies

| On | Why |
|---|---|
| #11 Fiscal | the note engine; slice A is part of building its `NfeDocument` |
| #12 Tax rules | the rule's scope and `taxes`, which hold the classification |
| The calculator's Java service(s) | regime regular and Simples Nacional, run on the server (D2); built, pinned, and deployed as the study says |
| The accountant | the IBS/CBS CST and `cClassTrib` per scope (Pending 1), and the data of Pending 4 to 6 |
| Wave 2 | in progress; nothing here starts before it ends |

## Out of scope

- Notes other than the sale's NF-e (#15 to #20), NFS-e, and the DANFSe generator.
- Presumed credit, input credits, and the apuração.
- Taxes in `finance` (titles, costs, margin): the margin stays gross.
- ICMS, PIS/COFINS, Funrural, and income taxes: unchanged, the rule's or outside the system.
- The Receita's online calculator, unless the user decides it (question 4).
- Recomputing notes already issued.

## Open questions

### Blocking slice A

1. **Simples Nacional mapping and inputs** ([Pending 4](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): which calculator `Simples`, `SimplesExcess`, and `Mei` use; does the user's company collect IBS/CBS inside the Simples or outside it (which would send it to the regime regular calculator); and where the activity, annex, Fator R, and revenue come from. **Provisional (recommendation, not confirmed by the user):** the accountant answers; the owner types them in the fiscal profile, in homologation first.
2. **Rates from 2027** ([Pending 5](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): production comes after wave 2, most likely in 2027, when the caller must send the CBS, state IBS, and municipal IBS rates. Who provides them? **Provisional (recommendation, not confirmed by the user):** a rate table kept by the platform for every company (official rates, the same for everyone in a place), per date, loaded from the official publication and checked by the accountant; not typed per company.
3. **Place of the operation** ([Pending 6](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): the issuer's or the recipient's UF and municipality. **Provisional (recommendation, not confirmed by the user):** what the accountant says; the system already has both addresses with the IBGE code.
4. **When the calculation fails** ([Pending 7](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): refuse the note, or call the Receita's online calculator as a fallback? **Provisional (recommendation, not confirmed by the user):** refuse, with the messages of AC-6 and AC-7; no online fallback (a pilot with no SLA; it sends the company's operations out).
5. **The accountant's tax data** ([Pending 1](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined)): the IBS/CBS CST and `cClassTrib` for each scope (e.g., corn sold to a producer, to a merchant, in or out of the state). **Provisional (recommendation, not confirmed by the user):** gathered during the homologation tests, as the rest of Pending 1.
6. **One or two Java services:** the two calculators are separate applications (the study: each a JVM of about 300–500 MB). The user allowed "a separate Java service". **Provisional (recommendation, not confirmed by the user):** both, since both regimes are in scope; confirm the server holds them.

### Not blocking slice A

7. **Store the calculator's version and result with the note**, for the audit. **Provisional (recommendation, not confirmed by the user):** yes (study §8).
8. **Check the `cClassTrib` against the NCM when a rule is saved**, so a wrong rule is caught before a note. **Provisional (recommendation, not confirmed by the user):** yes, in slice A or right after.
9. **Show the IBS/CBS on screen before transmitting.** **Provisional (recommendation, not confirmed by the user):** yes, per item and in total ("Base de cálculo", "Alíquota", "Valor da CBS", "Valor do IBS"); for `ux-ui-designer`.
10. **Who updates the calculator when the Receita publishes a release** (about two a month in 2026). **Provisional (recommendation, not confirmed by the user):** the platform team, pinned releases, with a test of the grain cases on each bump.
11. **Other operations** (producer purchase, input purchase, freight, services) and **NFS-e**. **Provisional (recommendation, not confirmed by the user):** later slices C and E.
12. **Taxes in finance and a net margin.** **Provisional (recommendation, not confirmed by the user):** no for now; the margin stays gross.
13. **Simulation for pricing** (slice B). **Provisional (recommendation, not confirmed by the user):** after slice A, if wanted.
14. **ICMS-based customer profiles vs. IBS/CBS taxpayer status** (does a separate "contribuinte de IBS/CBS" mark matter for the classification?). **Provisional (recommendation, not confirmed by the user):** no mark; the accountant's rule per profile carries the classification.
15. **Rural producers' choice (taxpayer or not, PF or PJ)**, for purchases and for a farm issuing with its CPF. **Provisional (recommendation, not confirmed by the user):** matters only for slice C; for a farm issuer, it is part of question 1.
16. **Apuração** (monthly summary of IBS/CBS for the accountant). **Provisional (recommendation, not confirmed by the user):** not now.

## Conflicts with the technical study

- **Simples Nacional:** the study says the Simples calculator applies "only if a client company is in the Simples". The calculator follows the issuer's regime, so customers in the Simples don't need it; the user's own company in the Simples does (D5). Consistent with the decision, but the study's recommendation (regime regular only) is superseded.
- **"Values come from the calculator" vs. 2027:** from 2027 the calculator needs the nominal rates from the caller (study §3, §4). So D1 holds for reductions, bases, rounding, and amounts, but the base rates must come from somewhere until the calculator carries them (question 2).
- **Two JVMs:** the study prices one JVM; with both regimes it is two (question 6).
- **Fallback:** the study's fallback is option E (tables plus our own computation) if the server can't hold a JVM; D2 makes that moot, and the rule now forbids computing IBS/CBS in our own code.
