# Tax rules per kind of customer

**Status:** ready to build; production needs the accountant's values · **Modules:** `fiscal` (reads `party` through `PartnerDirectory`) · **Company kinds:** `Farm`, `GrainMerchant`

Rules: [fiscal, CustomerTaxProfile](../../../backend/crates/fiscal/CLAUDE.md#customertaxprofile), [PartnerTaxProfile](../../../backend/crates/fiscal/CLAUDE.md#partnertaxprofile), [TaxRule](../../../backend/crates/fiscal/CLAUDE.md#taxrule), [Choosing a note's tax rule](../../../backend/crates/fiscal/CLAUDE.md#choosing-a-notes-tax-rule), [Issuing a note for a sale](../../../backend/crates/fiscal/CLAUDE.md#issuing-a-note-for-a-sale). IBS and CBS values: [fiscal, IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation) ([tax-reform-calculator](tax-reform-calculator.md)). Still pending: [fiscal, Pending 1 (tax data)](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined), and Pending 4 to 6 for the IBS/CBS calculation (narrowed on 2026-11-22).

## Problem

The same sale of corn has different taxes depending on who buys it: a rural producer, a company that pays ICMS, someone who doesn't, inside or outside the state. Picking a rule by hand on every note invites mistakes. The user decided: "esses dados fiscais precisam ser fáceis de definir para cada tipo de cliente", the rule is chosen automatically, and new kinds of customer must be easy to add ("será possível aumentar os perfis facilmente?").

## How it works

- **Customer tax profiles** are a registry each company manages, created with three: `Produtor rural`, `Empresa contribuinte do ICMS`, and `Não contribuinte`. The company adds others (e.g., `Cooperativa`) with no code change.
- **A partner's profile** is derived from their document and state registration (a CPF with a numeric IE: produtor rural; a CNPJ with a numeric IE: contribuinte; no IE or `ISENTO`: não contribuinte), unless a user sets another profile for that partner. An added profile reaches a partner only by being set.
- **A rule's scope** is the operation (a sale, for now), the profile, in or out of the state, and, optionally, an NCM (e.g., corn), when the accountant says a crop differs. One rule per scope; one CFOP per rule.
- **Choosing:** the note takes the rule of its scope with the product's NCM, or else the one for every product. With none, the note isn't issued: "Não há regra fiscal para {operação} a {perfil} {dentro do estado / fora do estado}. Cadastre-a com o seu contador."
- **The grid:** the frontend shows each operation's rules as a grid of profiles by destination, with the empty cells, so the owner sees what is missing.
- **IBS and CBS:** decided by the user on 2026-11-21: a rule holds only the IBS/CBS classification (CST and `cClassTrib`), filled with the accountant; the values come from the Receita Federal's calculator when the note is built. ICMS, PIS, and COFINS stay as the rule says. Decided on 2026-11-22 (block K, [tax-reform-calculator](tax-reform-calculator.md)): the rates the calculator needs are not rule data either: the CBS and IBS rates from 2027 (`IbsCbsRates`) and a Simples company's monthly rate line (`SimplesRates`) are typed apart from the rules; a note the calculator can't compute is refused ([fiscal, IBS and CBS calculation](../../../backend/crates/fiscal/CLAUDE.md#ibs-and-cbs-calculation)).
- **A CPF issuer:** a farm whose company document is a CPF issues NF-e with it; its certificate is checked against the whole CPF.

## User stories

- As an owner, I want to set up the tax rules as a grid of customer kinds and in or out of the state, with my accountant, so that I see at once what is missing.
- As an owner, I want to add a kind of customer the system doesn't have, so that a customer with special taxes gets the right note.
- As an office clerk, I want the note's taxes chosen by the customer and the sale, so that I can't issue a note with the wrong rule.
- As an owner, I want to set a customer's tax profile when the derived one is wrong, so that their notes come out right.
- As a rural producer with a CPF, I want to issue my notes in the system, so that I don't need another program.

## Acceptance criteria

- **AC-1** The first time a company's profiles are read, the three system profiles exist; they can be renamed but not removed (`system_tax_profile`).
- **AC-2** Given a profile `Cooperativa` added by the owner and set on a partner, then that partner's notes use the rules of `Cooperativa`.
- **AC-3** Given a profile used by a rule or a partner, when someone removes it, then 422 `tax_profile_in_use`.
- **AC-4** Given a partner with a CPF and a numeric state registration, and no profile set, then their profile is `Produtor rural`; with a CNPJ and a numeric one, `Empresa contribuinte do ICMS`; with `ISENTO` or none, `Não contribuinte`.
- **AC-5** Given a sale of corn to a rural producer in the issuer's state, with a rule for (sale, `Produtor rural`, in the state), then the note is issued with that rule's CFOP and taxes, without the user picking a rule; its IBS and CBS values come from the calculator, with the rule's classification ([tax-reform-calculator](tax-reform-calculator.md)).
- **AC-6** Given rules for that scope with the corn NCM and for every product, then the one with the NCM is used.
- **AC-7** Given no rule for the scope, then 422 `tax_rule_missing` with the message above, and no number is taken.
- **AC-8** Given a second rule for the same scope, then 409.
- **AC-9** The note's `indIEDest` is 1 for a numeric state registration, 2 for `ISENTO`, and 9 for none, whatever the profile.
- **AC-10** Given a farm whose company document is a CPF, then its certificate must belong to that CPF, and its notes carry the CPF as the issuer's document ([fiscal, Certificate](../../../backend/crates/fiscal/CLAUDE.md#certificate)).

## Out of scope

- The values (CFOPs, CSTs or CSOSNs, `cClassTrib`, ICMS/PIS/COFINS rates): the accountant's, during the homologation tests.
- Computing taxes beyond what the rule says, except IBS and CBS, which the Receita's calculator computes from the rule's classification (decided 2026-11-21, [tax-reform-calculator](tax-reform-calculator.md)).
- Operations other than the sale (see the backlog).
- Picking or overriding the rule on a note.
