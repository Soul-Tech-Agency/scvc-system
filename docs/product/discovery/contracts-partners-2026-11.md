# Discovery: contracts and partners requests of 2026-10-29 (state on 2026-11-03)

**Status:** discovery · **Owner:** Product Owner (Bússola) · **Input:** the user's request of 2026-10-29 (coverage bar, CNPJ lookup, several phones, CADPRO, printable contract), relayed by the Maestro on 2026-11-03 · **Spec already written:** [contract-and-partner-improvements](../features/contract-and-partner-improvements.md) (backlog #63 to #68, ACs 1 to 47). This note does **not** replace it: it says where each item stands today, what is still open, and the questions to close it. No acceptance criterion is added or changed here.

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation · **[assumption]** unchecked · **[blocker]** stops marking the slice ready. Sizes are **relative, my proposal (S/M/L)**; they are not estimates, the developers and the architect size the work.

## Where things stand (checked in the repository, `build/first-round` at `c3b8730`)

| Item | Backlog | Decided by the user | Built? | Still stops it |
|---|---|---|---|---|
| (a) Coverage bar | #63 | D1 (2026-10-29): bar + short text | No; the "Cobertura" column on the list is still text (`contracts-page.tsx`); a `ProgressBar` already exists and is used for the delivery column | the designer's layout; Q1 |
| (b) CNPJ lookup | #64 | the wish and "through the backend, free if possible" | No | D2 (service), limits and terms never verified |
| (c) Several phones | #65 | D3: up to 5, one principal, today's phone becomes principal | No | the architect's migration plan for the single `phone` |
| (d) CADPRO | #66 | nothing | No; the word appears in no module doc | D4: the user has not shown an example |
| (e) Printable contract | #67 | D5: fixed templates, purchase and sale, PDF | No | the user's current contract text |

Related, already integrated and **not** part of these items: #70 contracts totals (aggregate of all contracts, on the list and home; explicitly "not the coverage bar" and must agree with #21 AC-6) and #68 signed contract attached (independent of the print, AC-45). Neither changes the criteria of #63 to #67. One thing to watch: #70 shows R$ figures on the same list; Q1 below keeps the two from being mixed up.

---

## (a) Contracts coverage as a progress bar (#63, slice 1)

**Problem.** The "Cobertura" cell reads "Coberto 0,00 sc de 1.000,00 sc"; the eye compares two numbers and a zero looks broken. The user asked for a loading-style bar.

**Options (D1, decided).** (a) bar + short text under it **[confirmed]**; (b) bar only, figures in tooltip; (c) reword the text only. Chosen: (a).

**Recommendation.** Go as specified. The only open point is the unit: the request said "R$", the system's coverage is in **sacas** (links between contracts are in quantity). A bar in R$ would be a different feature (value covered), and #70 already covers money totals.

**Open questions for the user.**
1. The bar shows how many **sacas** of the sale contract are tied to purchase contracts (today's "coberto/descoberto"). Is that what you meant, or did you want it in R$?
2. Should the same bar also appear on the contract screen and in the harvest position ("Cobertura das vendas"), or only on the list?

**Dependencies.** Traço's layout (colors, placement); existing `Progress` component (decoration only, figures always written beside it); the coverage figures `covered`/`uncovered` of [contracts](../../../backend/crates/finance/docs/contracts.md). No backend change expected **[assumption, architect confirms]**.
**Size (proposal).** S, frontend only. **Next owner:** Traço, then frontend. **Slice state:** ready once Q1 is answered.

---

## (b) Partner lookup by CNPJ (#64, slice 2)

**Problem.** The clerk retypes name, address and contacts of every company partner that the Receita already has.

**Options (D2).**
- **(a) Free public API through our backend** (BrasilAPI first, CNPJá open as fallback), per-company throttle and a 24 h cache, never blocking the form. Cost: none. Risk: no guarantees, and **all companies share one server IP**, so a 3 to 5 queries/min per-IP limit is a platform-wide limit.
- (b) Paid commercial plan with a key held by the backend: steady limits and written terms; a monthly cost the user must approve (I do not know the price).
- (c) Import the Receita's open-data dump: no limits, but a monthly job and storage; too heavy for this need.

The provider limits and terms in the spec come from search snippets and are **unverified**; checking them is a Prancheta/researcher task before D2 is closed.

**Recommendation.** (a) to start, with the architect verifying limits and terms first; switch to (b) only if volume or failures show up. The lookup only **suggests** values (nothing saved until the clerk saves), CPF has no lookup, and the inscrição estadual stays typed (the registry APIs do not return it reliably).

**Open questions for the user.**
3. Is a free service that may be slow or occasionally unavailable acceptable (the clerk then types as today), or do you prefer to pay a monthly plan for reliability?
4. If a paid plan: what monthly amount would you accept? (I will not invent one.)
5. Which fields matter most to fill: name, address, phones, e-mail? (decides what we show and what stays out)

**Dependencies.** Architect: the outbound call, throttle, cache, and the disclosure that the typed CNPJ is sent to a third party (LGPD; security reviewer confirms). `party` + `app`. Duplicate rule `partner_document_in_use` already exists.
**Size (proposal).** M (backend call + form behavior). **Next owner:** Prancheta (verify services, then ADR), then backend and frontend. **Slice state:** blocked by D2 (Q3).

---

## (c) Several phones per partner (#65, slice 3)

**Problem.** A partner has one required phone; the clerk needs the mobile and the farm's landline.

**Options (D3, decided).** (a) list of up to 5, one principal **[confirmed]**; (b) one optional second field; (c) free-text note. Chosen: (a). WhatsApp and the contract print use the principal; each existing partner's phone becomes the principal.

**Recommendation.** Go as specified. The only product point left is the optional per-phone label.

**Open questions for the user.**
6. Do you want a label on each phone ("Celular", "Comercial", "Outro")? Without a label the list is just numbers. (Recommendation: yes, optional, free text up to 30 characters.)

**Dependencies.** The architect's migration plan for the single `phone` (nothing in production may be lost, see `backend/docs/production-data.md`); old API clients that send one `phone`; personal-data handling (audit, purge, export) for every phone; #67 and #66 print lines use the principal.
**Size (proposal).** M (data migration, API contract, form list editor). **Next owner:** Prancheta (migration plan); then backend and frontend. **Slice state:** ready; starts when the migration plan lands. Q6 does not block.

---

## (d) CADPRO (#66, slice 4)

**Problem.** The user wants a "CADPRO" on the partner and on purchase contracts. I could not identify the term with certainty: it is used in Paraná as the Cadastro de Produtor Rural tied to the inscrição estadual; in São Paulo the producer's register is the Cadesp and I found no "CADPRO". It may be a local name for the IE the system already stores, a number from another state, or something else. **[blocker]** I will not guess the name, state or format.

**Options (D4).** (a) a new optional partner field "CADPRO", free text, no format validation, printed on purchase contracts; (b) if it is the IE, no new field, only a label on the print; (c) a generic "registro de produtor rural" with a type (over-built for one number).

**Recommendation.** Decide after the example. If it is a distinct number, (a); if it is the IE, (b). Either is small.

**Open questions for the user.**
7. Can you send a contract or note where the CADPRO appears (or an example number)?
8. Which state issues it?
9. Is it the same number as the producer's inscrição estadual?
10. Does it print only on purchase contracts (my reading of "deve sair nos contratos de compra") or also on sale contracts?

**Dependencies.** The answers; #67 for the print line; personal-data marking like the IE (audit, purge, export).
**Size (proposal).** S (a new field) or XS (a label), depending on Q9. **Next owner:** the user (answers), then Bússola to mark ready. **Slice state:** blocked by D4.

---

## (e) Printable contract template (#67, slice 5)

**Problem.** Contracts are registered in the system but the paper contract is made elsewhere; the clerk retypes the data.

**Options (D5, decided).** (A) fixed system templates (purchase and sale) as PDF, from the user's current text **[confirmed]**; (B) an uploaded .docx with markers, filled by the system (later, if each company needs its own text); (C) an in-app text editor (not recommended). Chosen: (A), with (B) as a later add-on on the same markers.

**Recommendation.** Go with (A) as soon as the text arrives. I will not write contract clauses; the text should be reviewed by whoever answers for it legally. The print states the contract's situation, never shows margin or links (internal figures), and does not claim a signature (the signed paper copy is #68, independent).

**Open questions for the user.**
11. Can you send the text of your current purchase contract and sale contract (a Word/PDF file or the pasted text)?
12. Do all your contracts use the same text, or do clauses change per client/product (for example quality or payment clauses)?
13. Does the same text serve every company of yours, or does each company (farm vs grain merchant) have its own?
14. Is a PDF to print enough, or do you also want to edit it before printing?

**Dependencies.** The contract text (**blocker**); #65 (principal phone line) and #66 (CADPRO line) with fallbacks until they land; `fiscal` already generates PDFs (DANFE), which the architect may reuse for the approach; permission `contract:read`.
**Size (proposal).** M to L (two templates, layout, audit, tests); unknown until the text is seen. **Next owner:** the user (text), then Bússola/Maestro to mark ready, then the architect and Traço (document layout). **Slice state:** blocked only by the contract text.

---

## Suggested order and what the user can unblock today

1. **Ready to start without the user:** (c) phones (architect's migration plan) and, once Q1 is answered, (a) the bar (Traço's layout).
2. **Needs one line from the user:** Q1 (unit of the bar), Q6 (label), Q3 (free vs paid lookup).
3. **Needs a document from the user:** Q7 to Q9 (CADPRO example), Q11 (contract text).
4. Suggested order by value, dependency and effort **[proposal]**: (a) and (c) first (cheap, decided), (b) after Prancheta verifies the services, (d) and (e) as soon as the user sends the example and the text; (e) last because it needs (c) and (d) for its lines.

## Pending decisions the Maestro should log once the user answers

Q1, Q3 (D2), Q6, Q7 to Q9 (D4), Q11 to Q14 (D5 text). Bússola will record the answers in the feature spec and mark the slices ready.

---

## Update 2026-11-03 (round 2): research of CNPJ services and the phones migration plan

Incorporated into [the spec](../features/contract-and-partner-improvements.md) (D2 section, AC-16a to AC-16d, AC-22a to AC-22c, slice 3 row).

**(b) CNPJ lookup.** The research changes the recommendation of option (a): chain BrasilAPI, then OpenCNPJ, then CNPJ.ws public (CNPJá open dropped to contingency), a shared cache of public company data (7 days found, 1 hour not found, up to 90 days old shown flagged when every source fails). All free sources share the monthly Receita dump, so "free" means data up to a month old and no guarantee. Paid options for Q3/Q4 (prices unverified): ReceitaWS Bronze about R$ 149/month; CNPJá by credit; Serpro official (needs e-CNPJ). **Proposed (waits for the user's Q3/Q4):** start free, and come back to the user if the main source fails over 20% for 15 minutes. **Proposed (Q5):** must fill razão social, fantasia, address, situação; phones and e-mail only as editable suggestions; partners/sócios never requested. New fact: alphanumeric CNPJ exists since 2026-07-31 and the kernel already accepts it (AC-16c). Still to confirm: provider terms and limits, alphanumeric support per provider, a live test from the production network.

**(c) Several phones.** The plan (child table, max 5 and one principal by database constraints, three releases, the drop of the old column only with the user's approval) matches D3 and the ACs. Product decisions taken by the PO, no user dependency (the user can veto):
- **Search the partner by phone: yes** (AC-22a), over all of a partner's phones, from 4 digits, no cross-partner uniqueness.
- **CSV column "Outros telefones": yes** (AC-22b), one cell joined by "; ", principal stays in the existing column.
- **Assistant never sees phones** (AC-22c).
- **Label: proposed (Q6).** The column is created now at no cost; the screens show it only after the user says yes.

**Impact on the questions for the user.** Q3 and Q4 now come with the price/benefit table above (free chain, R$ 149 plan, per-credit, Serpro); Q5 and Q6 stay as proposals with the recommendations written here; no new question. Q1, Q7 to Q9, Q11 unchanged.

**Slices.** #65 stays ready and can start (the migration plan is delivered). #64 stays blocked by D2 (Q3/Q4) and by the provider checks above.
