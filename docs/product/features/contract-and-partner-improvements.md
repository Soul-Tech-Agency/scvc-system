# Contract and partner improvements (coverage bar, CNPJ lookup, phones, CADPRO, contract print)

**Status:** specified; slices 1 and 3 ready (decisions D1, D3 taken 2026-10-29; each waits only for a deliverable named in its row), slice 5 decided (D5) and waiting for the contract text, slices 2 and 4 blocked (each slice below names what it waits for) · **Backlog:** #63 to #68 (the scale app holds #62) · **Modules:** `finance` (contracts), `party` (partners), a new outbound call to a CNPJ service from the backend · **Company kinds:** all that have partners; contracts as in [contracts](../../../backend/crates/finance/docs/contracts.md) · **Input:** the user's request of 2026-10-29 (he is already entering real data) · **Rules linked, not copied:** [partners](../../../backend/crates/party/docs/partners.md), [contracts](../../../backend/crates/finance/docs/contracts.md), [contract-number](contract-number.md), [contract-broker](contract-broker.md), [sale-contract-quality-standard](sale-contract-quality-standard.md), [contract-payment-modalities](contract-payment-modalities.md)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation, needs a go · **[assumption]** unchecked · **[blocker]** stops marking the slice ready.

## Slices

| # | Slice | Depends on | State |
|---|---|---|---|
| 1 | **Coverage as a progress bar** in the contracts list (AC-1 to AC-6) | the designer's layout (Traço) | **ready** (D1 decided 2026-10-29: bar plus short text); implementation starts when Traço delivers the layout |
| 2 | **Partner lookup by CNPJ** (AC-7 to AC-16) | D2 (which service) with terms checked; architect for the call | specified; **blocked by D2** |
| 3 | **Several phones per partner** (AC-17 to AC-23, 22a to 22c) | the migration plan of the Database Architect (delivered 2026-11-03, `inbox/reports/db-partner-phones-plan.md`: a child table, expand-contract in three releases, the drop of the old column only with the user's approval) | **ready** (D3 decided 2026-10-29); the old `phone` stays in the API during the transition (AC-21) |
| 4 | **CADPRO on the partner and on the purchase contract** (AC-24 to AC-28) | D4 (exact name, state, format) | specified; **blocked by D4** |
| 5 | **Printing a contract** (AC-29 to AC-36) | the user's current contract text (purchase and sale); slice 3 (phone) and slice 4 (CADPRO) lines | D5 decided 2026-10-29 (fixed templates, PDF); **blocked only by the contract text** |
| 6 | **Signed contract attached** (AC-37 to AC-47) | the file storage ([file-storage](file-storage.md)), which today accepts photos and videos only: the PDF type must be added (shared with #30) | user decision 2026-10-30 (scan/PDF of the paper copy); **ready** (all questions answered 2026-10-30); starts with the Architect's PDF-type delta |

Slices 1, 3, 4, 5 and 6 are independent. Slice 4's print line needs slice 5; slice 5's phone line uses slice 3 and its CADPRO line uses slice 4 (until then they print the single phone / no CADPRO).

### Phone no longer required (backlog #74, user 2026-11-04)

User decision: creating a partner ("entidade") no longer requires a phone; only the document (CPF/CNPJ, already required) stays mandatory. This supersedes "a partner always has at least one phone" (AC-17), AC-19's "no screen shows an empty list" and AC-20a's requirement, and the error "Informe pelo menos um telefone." in [partners](../../../backend/crates/party/docs/partners.md). Decision: `docs/delivery/decisions.md`, "2026-11-04 — Employees: PJ kind, scheduled salary, optional partner phone".

- **AC-48** (was AC-24 until 2026-11-05) Given the partner form, when the clerk leaves phones empty and fills name, type, and document, then the partner is saved with no phone; the document stays required (422 `invalid` on `document` when missing).
- **AC-49** (was AC-25 until 2026-11-05) Given a partner with phones, then exactly one is principal (AC-17 and AC-20a still hold when the list is not empty); with an empty list there is no principal. The API accepts an omitted or empty `phones`/`phone`.
- **AC-50** (was AC-26 until 2026-11-05) Given a partner without a phone, then every place that shows the principal phone shows nothing (or a dash on tables); the contract print leaves the phone line out; WhatsApp notices to him are not sent, and the screen that needs a number to send (a payment account notice, the employee's "Dar acesso" by phone) says "Cadastre um telefone para enviar a mensagem." instead of failing.
- **AC-51** (was AC-27 until 2026-11-05) Given existing partners, then nothing changes (all have at least one phone); removing the last phone of a partner is allowed. The data export leaves the phone column empty for a partner without a phone.
- **Open question Q-PH1:** does a partner of type `Funcionário` keep the phone required (the employee gets access by phone)? Default: no, optional like every partner; giving access by phone requires the number at that moment (AC-50).

---

## 1. Coverage as a progress bar

**Today** (`contracts-page`, "Cobertura" column): text such as "Coberto 0,00 sc de 1.000,00 sc" (for a purchase contract "Com destino"), from `covered` and `quantity` (see [contracts](../../../backend/crates/finance/docs/contracts.md), figures `covered` / `uncovered`). It is in **sacas**, not reais (the request said "R$"; I read it as a slip). The same figures exist on the contract screen and in the harvest position ("Cobertura das vendas"). **[assumption]** the request is about the list column; the contract screen follows the same format. Confirm.

**Problem:** with nothing linked the text reads as a broken number, and the eye must compare two figures.

**Outcome:** a person sees at a glance how much of the contract is covered, with the exact figures still available.

- **AC-1.** Given a contract with `quantity` > 0 and `covered` between 0 and `quantity`, then the cell shows a horizontal bar filled to `covered ÷ quantity` and, beside or under it, the figures and the percentage.
- **AC-2.** Given `covered` = 0, then the bar is empty and the text says "Nenhuma cobertura" (purchase contract: "Sem destino"), not "0,00 sc de 1.000,00 sc".
- **AC-3.** Given `covered` = `quantity`, then the bar is full and the text says "Coberto" ("Com destino" for a purchase contract).
- **AC-4.** Given the percentage, then it is rounded **down** to a whole percent (99,6% shows 99%, never 100% while something is uncovered); 100% only when `uncovered` = 0.
- **AC-5.** Given a person using a screen reader or no color, then the bar carries the figures as text (role and label with "X de Y sacas, Z%"); meaning never depends on color alone; the exact kilograms stay in the tooltip as today.
- **AC-6.** Given the narrow (phone) layout, then the bar and text stay readable without horizontal scroll; the words and wording follow the existing "Coberto/Descoberto" vocabulary of the glossary.

**Decision D1 (decided 2026-10-29, user): bar plus short text** (option a). Options considered:
- **(a) Chosen:** bar + short text under it ("250 de 1.000 sc · 25%"); empty and full states per AC-2/3.
- (b) Bar only, figures in the tooltip: cleaner, but hides the numbers on touch screens.
- (c) Keep the text, only reword the zero case: smallest change, does not answer "barra de loading".
Traço decides the visuals (colors, height, placement in the contract screen and the position report); this spec fixes the behavior only.

---

## 2. Partner lookup by CNPJ

**Outcome:** typing a CNPJ in the partner form fills the data that the public registry has, so the clerk does not retype name, address and contacts. **[confirmed]** the user wants it and the call goes through the backend; a free API if one exists.

**What I found (to be verified by the Prancheta or a researcher before D2; my fetches of the providers' own pages mostly failed, so treat the numbers as unverified, taken from search snippets):**

| Service | Limit as found | Terms / notes as found | Concern |
|---|---|---|---|
| BrasilAPI (`/api/cnpj/v1/{cnpj}`) | none published; "beta", asks not to abuse | no formal terms yet; no uptime guarantee | volunteer project; may vanish or throttle |
| CNPJá open (`open.cnpja.com/office/{cnpj}`) | 5 queries/min per IP, no key | public use under their Terms of Use (§2.4); data up to ~45 days old; free account raises it | per-IP limit |
| publica.cnpj.ws (`/cnpj/{cnpj}`) | 3/min per IP; more than 360 errors/hour blocks the IP for 1 h | contact and sensitive fields come reduced or `null`; a third-party summary says the data is for the user's own benefit and resale is forbidden | very low limit; phones may be missing |
| ReceitaWS (free) | not verified (I recall 3/min) | not verified (commercial use?) | verify |

**Research of 2026-11-03 (the researcher's report `research-cnpj-lookup`, partly unverified, vendor pages were blocked) corrects the table above:** all free sources derive from the same monthly Receita dump (data up to about a month old); BrasilAPI is backed by Minha Receita (a fallback between them shares the data, only the infrastructure differs, and an outage of one has reached the other); OpenCNPJ (`api.opencnpj.org`, static files on a CDN, free) is a better second source than CNPJá open; CNPJ.ws public (3/min) and ReceitaWS public (3/min, cache only) are contingency only; paid: ReceitaWS Bronze about R$ 149/month, CNPJá by credit, Serpro official (needs an e-CNPJ; price per query not retrieved). **[proposal]** the chain is BrasilAPI, then OpenCNPJ, then CNPJ.ws public. Still to confirm before building: the terms and limits pages, support for alphanumeric CNPJ in each provider, and a live test from the production network.

**Key point:** the call goes through our backend, so **every company shares one server IP**. A per-IP limit of 3 to 5 queries a minute is then a limit for the whole platform, not per user. This matters more than the choice of provider.

**Decision D2 (service), options:**
- **(a) Recommended for now (D2 is the user's: Q3/Q4, status proposed):** BrasilAPI first, OpenCNPJ and then CNPJ.ws public as fallbacks, behind a per-company throttle and a cache (the company data is public, so one cache serves all companies: a found CNPJ is kept 7 days; a not-found one 1 hour; when every source fails, an entry up to 90 days old may be shown flagged as old); when both fail or are slow, the form says so and the clerk types as today. Costs nothing; fragile by nature, so it must never block registering a partner.
- (b) A paid commercial plan (CNPJá commercial or CNPJ.ws commercial) with a key held by the backend: steady limits and written terms; a monthly cost (the user must approve it; I will not invent a price).
- (c) Import the Receita's open data dump ourselves: no third-party call and no limit, but a large monthly job and storage; too heavy for this need.

Not covered by any free service: **CPF** (no public lookup exists; the form for a CPF stays manual) and the **inscrição estadual** (the registry APIs do not return it reliably; it stays typed by the clerk, or is a later improvement via the commercial plan).

**LGPD (to confirm with the user):** a CNPJ of a company is public data, but an MEI's or sole proprietor's record carries the owner's name, address and phones, which is personal data. Proposals: the lookup only **suggests** values, nothing is saved until the clerk saves the form; the backend does not store the raw response or log the CNPJ with the answer; the CNPJ typed is sent to the third-party service (disclose it in the privacy notice; the architect and the security reviewer confirm). The audit keeps the partner's own record as today (`party.partner.register`).

- **AC-7.** Given the partner form with a valid CNPJ typed (14 digits, valid check digits, with or without punctuation), then the form asks the system to look it up as soon as the field is complete (or on a "Buscar dados" button, **[proposal]** both), shows "Buscando dados do CNPJ…", and does not block typing.
- **AC-8.** Given a found CNPJ, then the form fills **only the empty fields**: name (razão social, or the trade name when the registry has no legal name; **[proposal]** the legal name), address (street, number, complement, district, zip, city, state, city code when present), and phones/e-mail if the service returns them. A field the clerk already typed is never overwritten.
- **AC-9.** Given the filled values, then they are shown as editable, with the notice "Dados da Receita Federal, podem estar desatualizados. Confira antes de salvar."; nothing is saved by the lookup.
- **AC-10.** Given a CNPJ that is invalid, then no call is made and the field says "CNPJ inválido." (the document rules of the kernel apply).
- **AC-11.** Given a CNPJ not found, then "CNPJ não encontrado na Receita Federal. Preencha os dados manualmente." and the form stays usable.
- **AC-12.** Given the registry reporting the company as not active (baixada, suspensa, inapta), then the form shows a warning with the situation and the date, and still lets the clerk save (the company's decision).
- **AC-13.** Given the service unavailable, slow (over **10 s**, **[proposal]**), or its limit reached, then "Não foi possível buscar agora. Preencha manualmente ou tente de novo em instantes." and registering a partner is never blocked.
- **AC-14.** Given a CNPJ that already belongs to a partner of the company, then the lookup is not made and the form says so, as the existing duplicate rule ([partners](../../../backend/crates/party/docs/partners.md), `partner_document_in_use`).
- **AC-15.** Given the permission, then only a member who can register or update a partner (`partner:create` or `partner:update`) can use the lookup; it is rate limited per company and per user so one company cannot exhaust the shared limit; a refused request says "Muitas consultas. Tente de novo em instantes."
- **AC-16a.** *(proposed, depends on the user's D2 answer)* Given the data returned, then only the fields of AC-8 are used: **must fill** razão social, nome fantasia, address, situação cadastral; **suggested only** phones and e-mail (often empty or old); the partners/sócios (names and partial CPFs of people) are never requested, shown or kept; for an MEI or sole proprietor the name and phones are personal data and follow the partner's own personal-data rules once saved.
- **AC-16b.** *(proposed)* Given the data shown, then the form says where and when it comes from ("Dados da Receita Federal, atualizados em {data}"); given the answer came from the old-entry cache, then it also says "Dados antigos".
- **AC-16c.** Given an alphanumeric CNPJ (kernel rule: letters allowed in the first 12 characters, issued since 2026-07-31), then the field, the validation and the lookup accept it; if no source answers for it, AC-13 applies (manual entry), never an error that blocks the save.
- **AC-16d.** *(proposed)* Given the platform, then a failure rate of the main source above 20% for 15 minutes is the trigger to come back to the user with the paid option (Q3/Q4); nobody pays or contracts without his approval.
- **AC-16.** Given a CPF, then no lookup exists and the form behaves as today. Given the lookup runs, then the call is made by the backend only (the browser never calls the service) and the response is not stored beyond a short cache (D2 a: 24 h, keyed by CNPJ, **[proposal]**; no personal field kept longer, architect to confirm).

---

## 3. Several phones per partner

Today a partner has **one required phone** ([partners](../../../backend/crates/party/docs/partners.md), field `phone`). **Outcome:** a partner can have more than one phone (the clerk keeps the producer's mobile and the farm's landline).

**Decision D3 (decided 2026-10-29, user): a list of up to 5 phones, one principal; the principal is the one used for WhatsApp and printed on contracts; every existing partner's current phone becomes the principal.** Options considered:
- **(a) Chosen:** a list of phones, at least one, one marked **principal**; cap of 5 **[confirmed]**. A per-phone label ("Celular", "Comercial", "Outro") is **optional and not decided**: **[proposal]** include it as free optional text of up to 30 characters; the user was not asked, and it does not block the slice (it can be dropped without changing the rest).
- (b) One optional second phone field: simplest, but the third phone comes next month.
- (c) A free-text "other phones" note: no validation, not usable for messages.

**Rule decided:** WhatsApp messages and the contract print use the principal phone. **Question left (not blocking):** do you want the label? **Status: proposed (Q6).** The database design already has the optional label column (1 to 30 characters, free text), so answering later costs nothing; until the user answers, the screens do not show it.

- **AC-17.** Given the partner form, then the clerk can add, edit, remove and reorder phones; a partner always has **at least one** phone; exactly one is principal.
- **AC-18.** Given a phone typed, then it is validated and normalized as the existing phone rule (Brazilian numbers, with or without punctuation); the same number twice on one partner is refused: "Este telefone já está na lista."
- **AC-19.** Given an existing partner, then after the release its current phone is the principal and the only one; nothing is lost, no screen shows an empty list.
- **AC-20.** Given the partner list, the partner screen and any place that shows one phone today, then the **principal** shows; the others are on the partner screen. Given a message sent to the partner by WhatsApp, then it goes to the principal phone only.
- **AC-20a.** Given the principal phone removed, then the form requires another to be marked principal before saving: "Escolha qual telefone é o principal."; given a sixth phone, then "Um parceiro pode ter até 5 telefones." *(PO decision 2026-11-03, #65)* The next phone is **not** promoted automatically: removing the principal leaves no phone marked, and the clerk chooses (an automatic pick could send WhatsApp and the contract to the wrong number without anyone noticing). With a single phone left the choice is implicit. Messages of the list: "Escolha qual telefone é o principal." (none marked), "Marque só um telefone como principal." (more than one marked, shown if the API still receives it), "Um parceiro pode ter até 5 telefones."
- **AC-21.** Given the API, then old clients that send one `phone` keep working during the transition, **[proposal, architect decides the contract]**, and the principal is what an old reader receives.
- **AC-22.** Given the privacy rules, then every phone is personal data like the current one (audit `personal_fields`, anonymized when the partner is purged, included in the data export) ([partners](../../../backend/crates/party/docs/partners.md), Personal data).
- **AC-22a.** *(PO decision 2026-11-03, no user dependency)* Given the partner list's search box, then it also finds a partner by any of his phones: the typed digits (with or without punctuation, with or without 55) are compared with the start of each phone of the partner; a term with fewer than 4 digits does not search phones (names and documents only). Reason: the data model allows it at no extra cost and a clerk with a number on the screen of a call needs it. Not a cross-partner uniqueness rule: two partners may share a number, as today.
- **AC-22b.** *(PO decision 2026-11-03)* Given the company data export (CSV), then the existing phone column holds the principal phone and a new column "Outros telefones" holds the other phones in one cell separated by "; " (empty when none). The label, if Q6 is approved, is not exported in this slice.
- **AC-22c.** *(PO decision 2026-11-03, revised the same day; Security QA asked for a decision)* Given the assistant (MCP): **lists** of partners never carry any phone, label or phone list (as the single phone is dropped today); the **detail** of one partner (`get`) keeps showing what it shows today, the principal `phone`, and now also the numbers of `phones`, because a member who may read the partner sees them on screen and the assistant acts as that member; the **label** of a phone is never given to the assistant (free text that may hold a person's name). A phone is never written to the audit trail of the assistant's answers beyond the existing rules. *Status: proposed for the user's veto; the Security QA may tighten it (for example numbers only on request).*
- **AC-22d.** *(PO decision 2026-11-04, QA Security LOW-1; option (a) plus a preview line)* Given an update that sends `phones`, then an item **without the `label` key** keeps the label already saved for the **same number** of that partner; an item with `"label": null` or an empty text clears it; an item with a text sets it; a number that is new has no label. The rule is the API's, for **every client** (web, integration, assistant), so no client can erase labels by not knowing them. Given the assistant (it never sees labels, AC-22c), then its updates keep every label of the numbers it leaves in the list; removing a number removes its label with it. Given the preview of the assistant's update, then it says "Os rótulos dos telefones que continuam na lista são mantidos." (the member, not the model, sees it). Rejected: refusing the assistant's updates of `phones` (it could no longer fix a number); a `has_label` flag on the preview (it adds a field the model does not need). *(The web form always sends the label it shows, as designed; this rule only matters when a client omits it. Tests: omitted key keeps, null clears, new number empty, changed number empty, other partner unaffected, same rule through the assistant.)*
- **AC-23.** Given a company-isolation case, then a phone belongs to the partner of one company; the same number on partners of different companies is allowed, as today.

---

## 4. CADPRO on the partner and on the purchase contract

**What I found:** "CADPRO" (also "CAD/PRO") is the abbreviation of **Cadastro de Produtor Rural**; the name and the term are used by the **Paraná** tax authority (SEFA-PR) and it is tied to the producer's inscrição estadual. In **São Paulo** the producer's registration is the **Cadesp** (inscrição estadual of a produtor rural, natural-person nature code 412-0, at SEFAZ-SP), **not** CATI, which issues other registers (CAF, and the CAR sits with the state agriculture secretariat). I found no state-of-SP "CADPRO". So the name may be a local habit for the **inscrição estadual** the system already stores (`state_registration`), or a Paraná/other-state number, or something else entirely. **[blocker]** I will not guess the format.

**Questions to the user (blocking D4):** (1) show me a contract or note where the CADPRO appears, or an example number; (2) which state issues it; (3) is it the same number as the producer's inscrição estadual?

**Decision D4, options once the answers are known:**
- **(a) Recommended if it is a distinct number:** a new optional partner field "CADPRO" (label exact as the user confirms), free text with a length limit and **no format validation** until the user gives the rule; it prints on purchase contracts.
- (b) If it is the inscrição estadual: no new field; the purchase contract prints `state_registration` with the label the user wants ("CADPRO / IE").
- (c) A generic "registro de produtor rural" field with a type (IE, CADPRO, other): flexible, over-built for one number.

Criteria below assume (a); they change if (b).
- **AC-24.** Given the partner form, then an optional "CADPRO" field exists, shown for partners that have the type `producer` (the field may be kept for others; **[proposal]** hidden unless the type is producer, to keep the form short).
- **AC-25.** Given the value, then spaces at the ends are trimmed, a blank means none, the length limit is enforced and control characters are refused (as other text fields); no uniqueness is required unless the user says so.
- **AC-26.** Given a purchase contract printed (slice 5), then the producer's CADPRO is printed with his document and inscrição estadual; given no CADPRO, then the line is omitted (no empty label).
- **AC-27.** Given the privacy rules, then the CADPRO is marked like the state registration (audit `personal_fields`, anonymized on purge, in the export) **[proposal]**, since it identifies a producer.
- **AC-28.** Given a sale contract, then the CADPRO is not printed (**[assumption]** from "deve sair nos contratos de compra"; confirm).

---

## 5. Printing a contract

**Context:** `finance` has contracts (number, parties, product, harvest, quantity, price, payment modalities, broker, quality standard) but no printable document; `fiscal` already produces PDFs for the issued note (DANFE) from the authorized XML. The NF-e is a tax document and stays separate: the contract print is the commercial agreement and does not replace, issue or depend on the note. **[assumption]** the print is for signature by both parties, not a legal-validity feature (no digital signature in this slice).

**Decision D5 (decided 2026-10-29, user): option A, one fixed template for purchase and one for sale, as PDF, built from the text of the user's current contract.** Options considered:
- **(A) Chosen: fixed system templates and PDF.** One template for purchase and one for sale, with the contract's data filled in. Fast, consistent, no editing tool to build. Limit: every company gets the same clauses unless a few fixed options exist. Needs the **real contract text** the user uses today (**blocker, requested by the Maestro**; the clauses printed are exactly his; I will not write contract clauses myself, and the text should be reviewed by whoever answers for it legally).
- (B) The company uploads a **.docx with markers** like `{{comprador}}`, `{{quantidade}}`; the system fills it and returns a .docx (or a PDF). Each company keeps its own text and layout, familiar tool. Cost: a document engine, marker list and its validation, and PDF conversion is heavy; the clerk must keep the markers intact.
- (C) A text editor inside the system: most flexible, the largest build and a rich-text security surface; not recommended.
**Path:** A now; B as a later slice if companies need their own text. (A's data model makes B a pure add-on: the same markers.)

- **AC-29.** Given a contract (purchase or sale), then "Imprimir contrato" produces a PDF named with the contract number, available to a member who can read the contract (`contract:read`, **[proposal]**; the architect names the permission).
- **AC-30.** Given the PDF, then it shows the company (name, document, address from its profile), the parties with name, document, inscrição estadual, address and the principal phone, the product, harvest, quantity in sacas (and kilograms), the price and its unit, the payment modality and dates, the delivery period, the broker and his commission when set, the quality standard when set, and the contract number and date.
- **AC-31.** Given a purchase contract, then the producer's CADPRO appears (AC-26); given a field the contract does not have, then its line is omitted.
- **AC-32.** Given values, then money is "R$ 1.234,56", quantities "1.000,00 sc", dates "dd/mm/aaaa", and the text is pt-BR; the figures are those on the screen, never recomputed differently.
- **AC-33.** Given a contract still being edited or **canceled/closed**, then the print states the contract's situation in the header ("Rascunho"/"Encerrado") **[proposal]**; a canceled contract prints with a visible "CANCELADO".
- **AC-34.** Given a price still to fix (a sale a fixar) or a margin, then only the contract's own terms print; **margin, average linked price and the other side's links never appear** (internal figures).
- **AC-35.** Given company isolation, then a member of another company gets 404, and the PDF is generated for the requested contract only.
- **AC-36.** Given the same contract printed twice with no change, then the content is identical (except a printed-at stamp). The audit records "contract printed" with who and when **[proposal]**.

---

## 6. Signed contract attached

**Decisions (user, 2026-10-30) [confirmed]:** the signed contract is only **attached** to the contract: a scan or PDF of the paper copy, through the existing file storage. Electronic signature (gov.br, an integrated e-signature platform, ICP-Brasil) is out for now; the user is checking with the accountant. Limits and rules: PDF or photo up to 20 MB each; up to 10 files per contract; whoever may change the contract attaches and removes; no typed signing date (the upload date is enough); the system names the file and never stores the original name.

**Context [fact]:** the shared [file storage](file-storage.md) accepts today photos (JPEG, PNG, WebP, up to 10 MB) and videos only; a PDF is refused (its AC-2). The PDF type, with the 20 MB limit for it, is a delta of the shared storage for the Software Architect (shared with #30). Storage rules (private bucket, access by the record's permission, removal, export, purge) are those of [kernel, File storage](../../../backend/crates/shared_kernel/docs/file-storage.md); not repeated here.

- **AC-37.** Given a purchase or sale contract, then a member who may change the contract attaches the signed copy as a PDF or a photo (JPEG, PNG, WebP), up to 10 files per contract (several pages, an addendum); the 11th answers 422 on `file` ("O contrato aceita no máximo 10 arquivos.").
- **AC-38.** Given a file, then it is accepted by its content, not by its name or extension (a photo renamed `.pdf` is judged by its bytes); another type answers 422 on `file` ("Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP)."); a PDF or photo above 20 MB answers 422 ("O arquivo passa de 20 MB.").
- **AC-39.** Given an attached file, then the contract shows it with the system's name `contrato-<número>-<n>.<ext>`, its type, size, who attached it and when, and a member who can read the contract opens or downloads it; the original file name is kept and shown only for uploads made after AC-47a (older ones have none). No URL opens it without the session; without permission 403; another company 404; without a session 401. A contract without a number uses its identifier in the name's place **[assumption; the Architect confirms]**.
- **AC-40.** Given a contract with at least one attachment, then the list and the contract show "Assinado"; without one, "Sem via assinada"; the list has a filter "sem via assinada".
- **AC-41.** Given a member who may change the contract removes an attachment of an open contract, or the owner in person one of a closed contract (#120), then the file is deleted for good, the contract shows "Via removida por {nome} em {data}", and the audit records who, the system name, type, size and SHA-256, never the content or an original name.
- **AC-42.** Given a **closed** contract, then attachments can still be added and viewed (the paper often arrives after the closing), and only the owner in person removes one (user, 2026-11-27, P-114; #120, [signed-copy-owner.md](signed-copy-owner.md)); given a **removed** contract, its files stay with it (#162), under the rule it had when it was removed, and the audit keeps the record.
- **AC-43.** Given the company's export or purge, then the contract attachments follow the storage rules.
- **AC-44.** Given an upload cut by a drop of the connection, then nothing is stored, the contract and its other files stay, and "Reenviar" is offered; a file is never partly attached.
- **AC-45.** Given a printed contract (slice 5), then the attachment is independent of the print: printing never replaces or marks the signed copy, and the print never claims a signature. The system keeps what the user sends and checks no signature; no legal value is claimed.
- **AC-46.** Given a member who can read contracts opens the home page `/` ("Resumo"), then it shows the card "Contratos sem via assinada" with the count of the company's **open** contracts (not closed, not removed) with no signed copy attached; the card opens the contracts list already filtered "sem via assinada"; given zero, the card shows 0 **[designer's call: hide or show]**; given a member who cannot read contracts, the page keeps its current redirect and shows no card; another company's contracts never count. **[confirmed, user 2026-10-30, option (a)]**
- **AC-47a.** (user decision 2026-11-05, ADR 0016 Amendment 1; amends D-1 and AC-39, AC-41) Given a signed-contract attachment uploaded **from the release of this change on**, then its **original file name is also stored**, as visible and searchable information next to the system's name (downloads keep the standardized name); it is personal free text (audit and export treat it like the other free text, never in log lines). Attachments uploaded before stay **without** an original name, with no attempt to recover it. The rule lives in the **shared attachment layer** so one rule covers contract attachments and the [document attachments](document-attachments.md) of accounts. Rejected: documents only.
- **AC-47.** Given a company that has no contracts (other kinds of company), then nothing changes and no count shows.

**Left for the team:** the Software Architect adds the PDF type and its 20 MB limit to the shared storage (with #30), decides which module keeps the attachments, and confirms the file-name rule and the count's query; the Product Designer draws the mark, the filter and the home count.

## Out of scope (this round)
- Electronic signature of the contract (gov.br, an e-signature platform, ICP-Brasil): the user is checking with the accountant; only the attachment of the paper copy is in; sending the contract by e-mail or WhatsApp.
- CPF lookup; the state registration lookup (revisit with a paid plan).
- The NF-e itself (unchanged).

## Questions for the user (summary, with my recommendation)
1. **D1 decided:** bar + short text; Traço draws it.
2. **Coverage:** "R$ 0,00 de R$ 1.000,00": today it shows sacas; is that the cell you mean?
3. **D2:** CNPJ service: (a) BrasilAPI + CNPJá fallback, throttled and cached. **Recommended (a)** for now; (b) paid plan if volume grows. The Prancheta/researcher must verify limits and terms first; the shared server IP makes the free per-IP limits tight.
4. **D3 decided:** list of up to 5, principal used for WhatsApp and contracts. Left: the optional label.
5. **D4:** CADPRO: an example and the state, and whether it equals the inscrição estadual.
6. **D5 decided:** fixed templates + PDF. Left: the contract text you use today, purchase and sale.
