# Incomplete partner (no CPF/CNPJ, no phone)

**Status:** specified; slices 1, 2, 4 **ready**; slice 3 (the fiscal guardrail) ready only for the NF-e issue, the rest waits for Q-1 · **Backlog:** #79 · **Modules:** `party`, `fiscal` (guardrail), `weighing` (unchanged), `finance` (unchanged), MCP tools, frontend · **Input:** the user's request of 2026-11-11 (`inbox/request-1111-partner-incomplete.md`) · **Rules linked, not copied:** [partners](../../../backend/crates/party/docs/partners.md), [contract-and-partner-improvements, #74](contract-and-partner-improvements.md) (AC-48 to AC-51)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation · **[assumption]** unchecked · **[blocker]** stops marking a slice ready.

**Problem.** The scale operator often has no document or phone when the truck arrives; the producer is not registered, so tickets stay in `awaiting_links` (today 3 producers hold 6 inbound tickets from stock). **Outcome [confirmed]:** a partner can be created with only name and person type (PF/PJ); he is flagged **incomplete** until document and phone are both filled, and the system keeps reminding someone.

**What #74 already did (checked in the docs on `build/first-round`).** The phone is already optional (AC-48 to AC-51: empty `phones`, no principal, prints/messages skip it, existing partners unchanged; deploy rules in `partners.md`). The **document is still required** and unique per company (AC-48: "422 `invalid` on `document` when missing"; error `partner_document_in_use`). So this item: (1) makes the document optional, superseding that sentence of AC-48; (2) adds the derived flag, filter and screens; (3) adds the fiscal guardrail. The phone part needs no new rule, only the `missing_fields` and screens. #74's Q-PH1 (employee phone) stays as it is.

## Slices

| # | Slice | Depends on | State |
|---|---|---|---|
| 1 | **Backend: optional document, derived flag, filter** (AC-1 to AC-12) | the Database Architect's plan for the nullable document and its uniqueness (Q-3) | **ready** |
| 2 | **Frontend: form notice, list badge and filter, detail banner, picker icon** (AC-13 to AC-19) | slice 1 contract (`incomplete`, `missing_fields`); the designer for layout | **ready** |
| 3 | **Fiscal guardrail** (AC-20 to AC-23) | slice 1; Q-1 for every action other than NF-e issue | NF-e issue **ready**; the rest **[blocker: Q-1]** |
| 4 | **Assistant (MCP) partner tools** (AC-24, AC-25) | slice 1 | **ready** |
| 5 | **Optional counter** (AC-26) | slices 1 and 2; only if cheap (the user's words) | **proposal**, ready when the Architect/frontend say it is cheap |

## 1. Backend

- **AC-1** Given a register with name and person type (PF/PJ) and no document and no phone, then the partner is created (201), with `incomplete=true` and `missing_fields=["document","phone"]`. [confirmed]
- **AC-2** Given a register without a name, or without the person type, then 422 `invalid` on that field, as today. [confirmed]
- **AC-3** Given a document that is provided, then every current rule holds: CPF/CNPJ check digits (alphanumeric CNPJ as the kernel rule), the per-company uniqueness (409 `partner_document_in_use`, "Já existe um parceiro com este CPF ou CNPJ nesta companhia."), the formats. An invalid CPF is still refused (422 on `document`). [confirmed]
- **AC-4** Given a phone that is provided, then the #74 rules hold (format, up to 5, one principal, no repeats). [confirmed]
- **AC-5** Given a blank or whitespace-only document or phone, then it counts as missing (not an error). [assumption]
- **AC-6** `incomplete` is **derived, never stored**: `true` when the document is missing **or** there is no phone; `missing_fields` lists `"document"` and/or `"phone"` (in that order; `[]` when complete). Both are returned by `get` and `list`. No new column, no backfill. [confirmed]
- **AC-7** Given an update that fills the missing document and phone, then `incomplete=false` and `missing_fields=[]`. Given an update that removes one of them, then it becomes incomplete again (allowed). [confirmed]
- **AC-8** `list` accepts `incomplete=true|false`: `true` only incomplete partners, `false` only complete, absent all; it combines with `type` and `search` (AND). Any other value: 422 on `incomplete`. [confirmed]
- **AC-9** Given existing partners, then nothing changes and nothing needs a backfill: they have a document, and the ones without a phone (#74) show `phone` in `missing_fields`. [confirmed]
- **AC-10** Company isolation: the flag, the filter and the counts only see the member's company; the document uniqueness stays per company. [confirmed]
- **AC-11** Given two partners without a document in the same company (including the same name), then both are saved: no document means no duplicate check (default of Q-2). [proposal, Q-2]
- **AC-12** Given the data export, the audit and the personal-data rules, then a partner without a document behaves like one without a phone (#74 AC-51): empty cell, no error; the purge/anonymization works. [proposal]
- **AC-12a** Given the weighing: linking scale participants to partners is **unchanged**; a ticket linked to an incomplete partner leaves `awaiting_links` and posts to stock normally. Likewise contracts and financial titles with an incomplete partner are **not** blocked. [confirmed] (tests in slice 1)

## 2. Frontend (pt-BR)

- **AC-13** Given the partner form, then CPF/CNPJ and phone are no longer required (no asterisk, no error when empty); a filled value is still validated (Zod optional but checked when filled); the name and type stay required. [confirmed]
- **AC-14** Given a save with the document or the phone empty, then the partner is saved and a **non-blocking notice** (not an error) shows: **"Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone."** [confirmed]
- **AC-15** Given the partner list, then each incomplete row shows a "Cadastro incompleto" badge (amber/warning, shadcn `Badge`), and a filter toggle **"Só incompletos"** sends `incomplete=true`. [confirmed]
- **AC-16** Given the detail page of an incomplete partner, then an amber banner at the top says **"Faltam: CPF/CNPJ, telefone"** (only the missing ones: "Faltam: CPF/CNPJ" / "Faltam: telefone"), with a button that jumps to editing those fields; the button label is the designer's (**[proposal]** "Completar cadastro"). A complete partner shows no banner. [confirmed]
- **AC-17** Given any place where a partner is picked (ticket linking, contracts, payables, etc.), then an incomplete partner shows a small warning icon next to the name (with the accessible text "Cadastro incompleto"); selecting him is still allowed. [confirmed]
- **AC-18** Given a document or phone that is empty, then every screen that shows them shows a dash (tables) or nothing, never "undefined"/"null". [assumption]
- **AC-19** Given a member without `partner:update`, then the banner shows the missing fields but not the editing button. [proposal]

## 3. Fiscal guardrail

- **AC-20** Given a fiscal document that legally requires the partner's document, when the partner has none, then the action fails with 422 and, in pt-BR, names the partner and the field. Fixed text for the NF-e issue **[confirmed]**: **"Não é possível emitir NF-e: o parceiro {nome} está sem CPF/CNPJ."** For the other actions of the list decided in Q-1 the text follows the same pattern with the action name (**[proposal]** "Não é possível {ação}: o parceiro {nome} está sem CPF/CNPJ."). 
- **AC-21** Given the NF-e issue (sale note, `fiscal` issuing/retry, also through the assistant), then the check happens **before a number is taken** and before any call to the SEFAZ; no note, no number, no state change is left. [confirmed for the NF-e issue]
- **AC-22** Given the same partner after the document is filled, then the same action works (no stale block). [confirmed]
- **AC-23** The guardrail never blocks stock movements, contracts or financial titles, nor the **phone**: a missing phone alone never blocks any fiscal document (**[assumption]**: the user named only the document; confirm in Q-1). [confirmed for stock/contracts/titles]

## 4. Assistant (MCP) tools

- **AC-24** Given the partner create/preview/update tools, then a payload without document and phone is accepted; the preview and the result return `incomplete` and `missing_fields`, so the assistant can remind the user (the text shown to the member is AC-14's). [confirmed]
- **AC-25** Given the partner get/list tools, then they return `incomplete`/`missing_fields` and accept `incomplete`; lists still never carry a phone (#74 AC-22c). Given an assistant tool that issues a note for an incomplete partner, then it returns AC-20's error. [confirmed / proposal for the last sentence]

## 5. Optional counter

- **AC-26** *(only if cheap)* Given at least one incomplete partner, then the dashboard/sidebar shows **"N parceiros com cadastro incompleto"** (singular "1 parceiro com cadastro incompleto"), linking to the list filtered by `incomplete=true`; with none, nothing shows. Counts only the member's company, only for members who can read partners. [confirmed as optional]

## Tests the user listed (mapped)

| User's test | Covered by |
|---|---|
| create without document/phone → incomplete | AC-1, AC-6 |
| create with an invalid CPF → still rejected | AC-3 |
| duplicate CNPJ → still rejected | AC-3 |
| NF-e emission for an incomplete partner → blocked with the message | AC-20, AC-21 |
| completing the fields → incomplete=false | AC-7, AC-22 |

## Open questions (none decided by me)

- **Q-1 (the user's item 6) Which actions need the document?** Certain **[confirmed]**: NF-e issue. Needs the user's answer, one line each: NF-e de entrada/produtor (the producer's own entry note: the issuer is the company but the producer is the counterpart, a CPF/CNPJ is mandatory on the note); other fiscal documents (return of stored grain, transfer, complement, MDF-e); and the borderline ones: payment remittance / PIX by document (the key or holder document is on the payment account, [partner-payment-accounts](partner-payment-accounts.md) AC-6, so it may already be covered by the account); boleto (the payer's document is required by the bank); Funrural / tax withholding reports ([purchase-tax-withholding](purchase-tax-withholding.md)); sale contract print; partner expense report; weighing ticket print; MCP finance previews; the partner used as buyer CNPJ in #71 (the buyer's CNPJ is the point of that feature: without a document the partner cannot be an allowed buyer of the note). Options: **(a)** block only what *legally* needs it: every fiscal document (NF-e issue, entrada/produtor, others), the boleto and a bank remittance that needs the document, and the #71 buyer; do not block reports, prints or previews, which show the warning instead; **(b)** only the NF-e issue and entrada/produtor (the strict reading of the request); **(c)** (a) plus the sale contract print. **Recommendation: (a)**, with reports/prints/previews showing a "Cadastro incompleto" warning line, never failing. The Fiscal and Finance specialists should confirm the legal list through the Maestro (I do not invent it).
- **Q-2 Duplicates without a document.** Options: **(a)** no duplicate check without a document (two partners with the same name are allowed); **(b)** a warning (not a block) on the form when the same normalized name exists, "Já existe um parceiro com este nome. Continuar?"; **(c)** block on the same name and type. **Recommendation: (b)**, since homonyms are real (João Silva) and the operator must not be stopped at the scale; AC-11 is written for (a)/(b) (the warning is a frontend add-on). Also a business risk to the user: the same producer registered twice, then merged by hand; a "merge partners" feature is out of scope.
- **Q-3 The company's own-CNPJ partner** (the partner that represents the company itself, e.g. in transfers/own stock). May an incomplete partner be it? **Recommendation: no**: a partner that stands for the company itself must have the document (a transfer note needs it); the question also depends on the Architect's design of the own-company partner (multi-CNPJ work). Until answered, the rule is not written into any AC.
- **Q-4 Document-required fields beyond the partner?** Does a missing *state registration* matter? No change proposed (it was already optional).
- **Q-5 Employees and drivers.** Do partners of type `Funcionário` (payroll, tax forms) and `Motorista` also allow no document? **Recommendation:** yes for all types in this item (the user spoke of partners in general), but payroll/withholding actions for employees follow Q-1 (same guardrail pattern). Needs confirmation.
- **Q-6 Who is reminded.** Beyond the badge/banner/counter, should a periodic notice (WhatsApp/home card) exist? **Recommendation:** no, out of scope; the counter (AC-26) is enough.
- **Q-7 Deploy** (for the Maestro): `document` goes from NOT NULL to nullable (no backfill), and the uniqueness must allow several NULLs. Old API instances reading a partner with no document would fail like the #74 phone case; the same "no rolling deploy overlap" rule applies; the Database Architect confirms.

## Out of scope
Merging duplicate partners; a periodic reminder; changing how scale participants are linked; a stored "incomplete" field; blocking stock, contracts or financial titles.
