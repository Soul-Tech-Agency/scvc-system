# Incomplete partner (no CPF/CNPJ, no phone)

**Status:** specified, revision 3 (2026-11-12, user decisions folded in; designer questions PO-1 to PO-4 answered; assistant wording of the B5 review settled); slices 1 to 4 **ready**; slice 5 optional · **Backlog:** #79 · **Modules:** `party`, `fiscal` (guardrail), `staff` (employee form unchanged), `weighing` (unchanged), `finance` (unchanged), MCP tools, frontend · **Input:** the user's request of 2026-11-11 (`inbox/request-1111-partner-incomplete.md`) · **Decisions:** the user's answers of 2026-11-12 in `docs/delivery/decisions.md` (#79 entry) · **Contract:** [ADR 0026](../../adr/0026-partner-incomplete.md) (on `build/arch-partner-incomplete`) · **Rules linked, not copied:** [partners](../../../backend/crates/party/docs/partners.md), [contract-and-partner-improvements, #74](contract-and-partner-improvements.md) (AC-48 to AC-51), [farm-balance-at-grain-merchant, #61](farm-balance-at-grain-merchant.md) (AC-2)

Labels: **[confirmed]** the user said it · **[PO]** settled by the PO inside approved scope (presentation or matching detail, no new business rule) · **[proposal]** my recommendation · **[assumption]** unchecked · **[blocker]** stops marking a slice ready.

**Problem.** The scale operator often has no document or phone when the truck arrives; the producer is not registered, so tickets stay in `awaiting_links` (today 3 producers hold 6 inbound tickets from stock). **Outcome [confirmed]:** a partner can be created with only name and person type (PF/PJ); it is flagged **incomplete** until document and phone are both filled, and the screens keep showing it (no periodic reminder, Q-6).

**What #74 already did (checked in the docs on `build/first-round`).** The phone is already optional (AC-48 to AC-51: empty `phones`, no principal, prints/messages skip it, existing partners unchanged; deploy rules in `partners.md`). The **document is still required** and unique per company (AC-48: "422 `invalid` on `document` when missing"; error `partner_document_in_use`). So this item: (1) makes the document optional, superseding that sentence of AC-48; (2) adds the person type, the derived flag, the filter and the screens; (3) adds the fiscal guardrail on NF-e issuance. The phone part needs no new rule, only the `missing_fields` and screens. #74's Q-PH1 (employee phone) stays as it is.

## Slices

| # | Slice | Depends on | State |
|---|---|---|---|
| 1 | **Backend: optional document, person type, derived flag, filter** (AC-1 to AC-12a, AC-27, AC-28) | ADR 0026 (D1 to D4, D6 migration approved by the DBA) | **ready** |
| 2 | **Frontend: person type, form notice, duplicate-name warning, list badge and filter, detail banner, picker icon** (AC-13 to AC-19b) | slice 1 contract (`person_kind`, `incomplete`, `missing_fields`); the designer for layout | **ready** |
| 3 | **Fiscal guardrail on NF-e issuance, recipient and carrier** (AC-20 to AC-23) | slice 1; ADR 0026 D5 (the carrier error code, see "Open points") | **ready** |
| 4 | **Assistant (MCP) partner tools** (AC-24, AC-25) | slice 1 | **ready** |
| 5 | **Optional counter** (AC-26) | slices 1 and 2; only if cheap (the user's words; ADR 0026 says it is, no new endpoint) | **ready, optional** |

Release: slices 1 to 4 go out together (ADR 0026 D4: the readers that tolerate a missing document ship with the migration). Deploy conditions: see "Deploy and post-deploy smoke".

## 1. Backend

- **AC-1** Given a register with name and person type (PF/PJ) and no document and no phone, then the partner is created (201), with `incomplete=true` and `missing_fields=["document","phone"]`. The person type is the `person_kind` field (`individual` = PF, `company` = PJ) of ADR 0026 D2/D3. [confirmed, QA-1 (a)]
- **AC-2** Person type rules: [confirmed, QA-1 (a)]
  - Given a register without a name, then 422 `invalid` on `name`, as today.
  - Given no document and no person type, then 422 `invalid` on `person_kind`, "Informe se é pessoa física ou jurídica.".
  - Given a document, then the person type is optional: it comes from the document (CPF → PF, CNPJ → PJ). Given both and they disagree, then 422 `invalid` on `document`, "O CPF/CNPJ não corresponde ao tipo de pessoa.".
  - Every response carries the person type, never empty (existing partners included).
- **AC-3** Given a document that is provided, then every current rule holds: CPF/CNPJ check digits (alphanumeric CNPJ as the kernel rule), the per-company uniqueness (409 `partner_document_in_use`, "Já existe um parceiro com este CPF ou CNPJ nesta companhia."), the formats. An invalid CPF is still refused (422 on `document`). [confirmed]
- **AC-4** Given a phone that is provided, then the #74 rules hold (format, up to 5, one principal, no repeats). [confirmed]
- **AC-5** Given a blank or whitespace-only document or phone, then it counts as missing (not an error). [confirmed by ADR 0026 D1]
- **AC-6** `incomplete` is **derived, never stored**: `true` when the document is missing **or** there is no phone; `missing_fields` lists `"document"` and/or `"phone"` (in that order; `[]` when complete). Both are returned by `get` and `list`. No backfill. [confirmed]
- **AC-7** Given an update that fills the missing document and phone, then `incomplete=false` and `missing_fields=[]`. Given an update that **clears** a filled document (or removes the last phone), then it is saved and the partner becomes incomplete again; the partner keeps its person type. [confirmed, QA-2 (a)]
- **AC-8** `list` accepts `incomplete=true|false`: `true` only incomplete partners, `false` only complete, absent all; it combines with `type` and `search` (AND). Any other value: **400** `bad_request` (the same error as a bad `type` today). [confirmed, QA-6 (a)]
- **AC-9** Given existing partners, then nothing changes and nothing needs a backfill: they have a document, and the ones without a phone (#74) show `phone` in `missing_fields`. [confirmed]
- **AC-10** Company isolation: the flag, the filter and the counts only see the member's company; the document uniqueness stays per company. [confirmed]
- **AC-11** Given two partners without a document in the same company (including the same name), then both are saved: the backend never blocks a duplicate name (the screen warns, AC-19a). [confirmed, Q-2 (b)]
- **AC-12** Given the data export, the audit and the personal-data rules, then a partner without a document behaves like one without a phone (#74 AC-51): empty cell, no error; the purge/anonymization works. [proposal, not questioned by the user]
- **AC-12a** Given the weighing: linking scale participants to partners is **unchanged**; a ticket linked to an incomplete partner leaves `awaiting_links` and posts to stock normally. Likewise contracts and financial titles with an incomplete partner are **not** blocked. [confirmed] (tests in slice 1)
- **AC-27** Every partner type (producer, client, supplier, carrier, driver, employee, etc.) may be saved without a document. The **staff employee form** (registering/editing an employee) still requires the document, as today; only a partner created from the partner screens may lack it. [confirmed, Q-5]
- **AC-28** Issued NF-e keep their snapshot: given an authorized NF-e for a partner, when that partner's document is later changed or cleared, then the authorized XML, the DANFE, the invoice detail screen, the invoice list and every report about that invoice still show the document **as it was on the issued note**; no screen or report re-reads the partner's current document for a past invoice. Given a reader that today reads the partner's current document for an issued invoice, then that is a defect to fix in this item (the Architect lists them). [confirmed, the user's condition on QA-2]
- **Company's own partner (Q-3, answered by an existing rule).** The only link between a company and a partner standing for it is #61 (a farm ↔ its partner record in a cerealista). It already requires the partner's document to equal the farm's, so a partner without a document is refused with the existing 422 `link_partner_not_company` ("O cadastro escolhido na cerealista não tem o documento da fazenda."), [#61 AC-2](farm-balance-at-grain-merchant.md). No new rule; slice 1 adds a test with a partner without a document. [confirmed]

## 2. Frontend (pt-BR)

- **AC-13** Given the partner form, then CPF/CNPJ and phone are no longer required (no asterisk, no error when empty); a filled value is still validated; the name stays required. [confirmed]
- **AC-13a** Given the partner form, then a person type choice (Pessoa física / Pessoa jurídica) is shown; it is **required only when the CPF/CNPJ is empty** (error "Informe se é pessoa física ou jurídica."); with a CPF/CNPJ it follows the document, and a mismatch shows "O CPF/CNPJ não corresponde ao tipo de pessoa.". Editing a partner whose document is cleared keeps its type. Layout is the designer's. [confirmed, QA-1 (a)]
- **AC-14** Given a save with the document or the phone empty, then the partner is saved and a **non-blocking notice** (not an error) shows: **"Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone."** [confirmed] The sentence is **fixed**: the same text is shown whether one or both fields are missing (the user approved this exact wording; the detail page banner of AC-16 is where only the missing ones are named). [PO, PO-1]
- **AC-15** Given the partner list, then each incomplete row shows a "Cadastro incompleto" badge (amber/warning), and a filter toggle **"Só incompletos"** sends `incomplete=true`. [confirmed]
- **AC-16** Given the detail page of an incomplete partner, then an amber banner at the top says **"Faltam: CPF/CNPJ, telefone"** (only the missing ones: "Faltam: CPF/CNPJ" / "Faltam: telefone"), with a button that jumps to editing those fields; the button label is the designer's (**[proposal]** "Completar cadastro"). A complete partner shows no banner. [confirmed]
- **AC-17** Given any place where a partner is picked (ticket linking, contracts, payables, etc.), then an incomplete partner shows a small warning icon next to the name (with the accessible text "Cadastro incompleto"); selecting it is still allowed. [confirmed]
- **AC-18** Given a document or phone that is empty, then every screen that shows them shows a dash (tables) or nothing, never "undefined"/"null". [assumption]
- **AC-19** Given a member without `partner:update`, then the banner shows the missing fields but not the editing button. [proposal]
- **AC-19a** Given a **new** partner saved **without a document** whose name matches an existing partner of the same company, then before saving the screen asks **"Já existe um parceiro com este nome. Continuar?"**; "Continuar" saves it (AC-11), cancelling goes back to the form with the data kept. With a document no warning shows (the uniqueness of AC-3 applies). [confirmed, Q-2 (b)] The match ignores letter case, accents and extra spaces (leading, trailing, repeated); punctuation is **not** normalized, so names that differ only in punctuation ("J. Silva" / "J Silva") may show no warning: an accepted limit, since the warning never blocks and a missed one costs at most a duplicate the user can see in the list (ADR 0026, Q-2 (b)). Editing an existing partner shows no warning. When the check cannot run (no `partner:read`, network error), the partner is saved without the warning. [PO, PO-4]
- **AC-19b** Given an NF-e issuance refused by AC-20, then the screen shows the message as returned and links to the partner named in it (the recipient or the carrier, not always the recipient). [confirmed, QA-3 adjusted]

## 3. Fiscal guardrail (NF-e issuance only)

- **AC-20** Given an NF-e issuance where the **recipient** has no CPF/CNPJ, then it fails with 422 and the message **"Não é possível emitir NF-e: o destinatário {nome} está sem CPF/CNPJ."** Given one where the **carrier** (freight branch) has no CPF/CNPJ, then it fails with 422 and **"Não é possível emitir NF-e: o transportador {nome} está sem CPF/CNPJ."** `{nome}` is the partner's registered name. The response identifies which role and which partner caused it, so the screen points to the right one (AC-19b); the error code is the Architect's (ADR 0026 D5: `recipient_incomplete` with the role, or a `carrier_incomplete` code). Given both are missing, then the recipient message is shown [assumption: the recipient is checked first]. [confirmed, QA-3 adjusted, QA-4 (a)]
- **AC-21** Given the NF-e issuance (sale note, `fiscal` issuing/retry, also through the assistant), then the check happens **before a number is taken** and before any call to the SEFAZ; no note, no number, no state change is left. [confirmed]
- **AC-22** Given the same partner after the document is filled, then the same action works (no stale block). [confirmed]
- **AC-23** The guardrail applies **only to NF-e issuance** (recipient and carrier). It never blocks: prints, reports, previews of reports or of finance actions, the weighing ticket, contracts, financial titles, stock movements, nor choosing a partner as a #71 buyer. A missing **phone** never blocks anything. Any **future** NF issuer (entry/producer note, other fiscal documents) reuses this same guardrail and these messages. [confirmed, QA-5 / Q-1]
  - **Buyers of a sale contract (#71):** given a partner without a document, then it may be added as a buyer of a sale contract (one or several buyers) and named by a fixation, and the contract saves normally; no screen, API or assistant check asks for its document there. The block comes only when an NF-e is issued to that buyer (AC-20; #71 AC-11 `recipient_incomplete` for the chosen CNPJ). #71 never required a document for a buyer (its AC-1: "any partner may be added"). On the contract detail and the buyers editor a buyer without a document shows the empty value (AC-18), and the "different CNPJ root" note does not appear for it. [confirmed, QA-5 / Q-1; clarified 2026-11-12 for #79 F3]

## 4. Assistant (MCP) tools

- **AC-24** Given the partner create/preview/update tools, then a payload without document and phone is accepted (with the person type when there is no document, AC-2); the preview and the result return `person_kind`, `incomplete` and `missing_fields`, so the assistant can remind the user (the text shown to the member is AC-14's). [confirmed]
  - **Reminder after saving, every assistant connection:** given the assistant saves a partner and the result has `incomplete=true`, then it reminds the member with AC-14's fixed sentence, whatever kind of connection or tool path was used (the generic write tools as much as the partner-specific ones). [PO, reading of AC-24; B5 review F1]
  - **Preview before saving:** given the assistant's write preview of a partner that will be incomplete, then the preview may name what will be missing, one line: "Cadastro incompleto: falta CPF/CNPJ." / "Cadastro incompleto: falta telefone." / "Cadastro incompleto: faltam CPF/CNPJ e telefone."; no line when nothing will be missing. This is a different moment from AC-14 (it informs before the member confirms, like the AC-16 banner names only the missing fields); the fixed sentence of AC-14 stays the text of the reminder **after** saving. [PO, B5 review Q1]
- **AC-25** Given the partner get/list tools, then they return `incomplete`/`missing_fields` and accept `incomplete`; lists still never carry a phone (#74 AC-22c). Given an assistant tool that issues an NF-e for a partner without a document, then it returns AC-20's error with the right role. [confirmed]

## 5. Optional counter

- **AC-26** *(only if cheap)* Given at least one incomplete partner, then the dashboard/sidebar shows **"N parceiros com cadastro incompleto"** (singular "1 parceiro com cadastro incompleto"), linking to the list filtered by `incomplete=true`; with none, nothing shows. Counts only the member's company, only for members who can read partners. [confirmed as optional]
  - Placement: a card on the "Resumo" (dashboard) page, shown to members who can read partners **and** already see that page; `partner:read` alone does **not** give access to the "Resumo" page (its access rule is unchanged). A member with only `partner:read` sees no counter; the list filter "Só incompletos" (AC-15) still serves them. [PO, PO-3]
  - When the count cannot be loaded, the card is not shown and no error is shown (the counter is optional and must not disturb the other cards). [PO, PO-2]

## Tests the user listed (mapped)

| User's test | Covered by |
|---|---|
| create without document/phone → incomplete | AC-1, AC-6 |
| create with an invalid CPF → still rejected | AC-3 |
| duplicate CNPJ → still rejected | AC-3 |
| NF-e emission for an incomplete partner → blocked with the message | AC-20, AC-21 (recipient and carrier) |
| completing the fields → incomplete=false | AC-7, AC-22 |
| issued NF-e unaffected by a later change of the document (QA-2 condition) | AC-28 |

## Deploy and post-deploy smoke

Deploy conditions accepted by the user (2026-11-12): no overlap of old and new API instances (the procedure and EasyPanel service checks are given to the user), a database backup right before the deploy, deploy outside office hours, **the user deploys** (not the team), then runs the checklist below. Before the deploy the user is told whether it conflicts with the weighing hotfix or the invoice-detail fix.

**Checklist pós-deploy (executado pelo usuário, em pt-BR)**

1. Em **Parceiros → Novo parceiro**, cadastre um parceiro de teste só com o nome e o tipo de pessoa (sem CPF/CNPJ e sem telefone). Esperado: salva, aparece o aviso "Cadastro incompleto: lembre de preencher CPF/CNPJ e telefone.".
2. Tente o mesmo cadastro sem escolher o tipo de pessoa. Esperado: não salva e mostra "Informe se é pessoa física ou jurídica.".
3. Cadastre outro parceiro sem CPF/CNPJ com o mesmo nome do passo 1. Esperado: pergunta "Já existe um parceiro com este nome. Continuar?"; ao continuar, salva.
4. Na lista de parceiros, confira o selo "Cadastro incompleto" nesses parceiros e use o filtro "Só incompletos": só os incompletos aparecem.
5. Abra o parceiro do passo 1: a faixa "Faltam: CPF/CNPJ, telefone" aparece no topo.
6. Se o contador foi entregue: confira "N parceiros com cadastro incompleto" no painel e que o clique abre a lista filtrada.
7. Tente emitir uma NF-e de venda com esse parceiro como **destinatário**. Esperado: não emite, mostra "Não é possível emitir NF-e: o destinatário {nome} está sem CPF/CNPJ." e o link leva a esse parceiro; nenhum número de nota é consumido.
8. Tente emitir uma NF-e com um destinatário completo e esse parceiro como **transportador**. Esperado: não emite, mostra "Não é possível emitir NF-e: o transportador {nome} está sem CPF/CNPJ." e o link leva ao transportador.
9. Preencha CPF/CNPJ e telefone do parceiro de teste. Esperado: o selo e a faixa somem; a emissão do passo 7 passa a funcionar (emita só se for uma nota real; senão, pare na pré-visualização).
10. Abra uma NF-e já emitida antes do deploy e confira que o CPF/CNPJ do destinatário continua o mesmo da nota.
11. No cadastro de funcionário (Equipe), confira que o CPF continua obrigatório.
12. Apague (ou inative) os parceiros de teste.

## Open points

- **Carrier error code (for the Architect, does not block any slice):** reuse `recipient_incomplete` with the role in the response, or a new `carrier_incomplete` code (ADR 0026 D5). The product outcome is fixed by AC-20/AC-19b either way; the ruling is to be reported to the user.
- **AC-28 reader audit (for the Architect):** list any screen/report that today reads the partner's current document for an issued invoice; each one found is fixed in this item.
- **NF-e issue preview:** the issue preview runs the same checks as the issuance (ADR 0026 D5), so it shows AC-20's error too. I read "previews never block" (QA-5) as report/finance previews; [assumption], to be confirmed only if the Maestro reads it otherwise.

## Answered questions (2026-11-12, see decisions.md)

- **Q-1 / QA-5** which actions need the document: only NF-e issuance (recipient, carrier); future issuers reuse the guardrail → AC-20, AC-23.
- **Q-2** duplicates without a document: (b) non-blocking warning → AC-11, AC-19a.
- **Q-3** company's own partner: answered by the #61 rule `link_partner_not_company` → section 1.
- **Q-4** state registration: no change (it was already optional).
- **Q-5** all partner types may lack a document; the staff employee form keeps requiring it → AC-27.
- **Q-6** no periodic reminder → out of scope.
- **Q-7** deploy: conditions accepted by the user → "Deploy and post-deploy smoke".
- **QA-1** (a) person type field required only without a document → AC-1, AC-2, AC-13a. **QA-2** (a) clearing allowed, with the snapshot condition → AC-7, AC-28. **QA-3** role-specific messages → AC-20, AC-19b. **QA-4** (a) carrier refused → AC-20. **QA-6** (a) 400 → AC-8.

## Designer questions answered (2026-11-12, design spec `build/design-79-partner-incomplete` 3341e661)

All four are settled inside the approved scope; none needed a user decision.

- **PO-1** fixed AC-14 sentence even when only one field is missing → yes, AC-14 (the user approved the exact text).
- **PO-2** home card when the count fails → hidden, no error line → AC-26.
- **PO-3** `partner:read` alone opens "Resumo" → no, the page rule is unchanged → AC-26. A count beside "Parceiros" in the sidebar for those members is a possible later improvement, not in this item.
- **PO-4** matching ignores case, accents and spaces; punctuation not normalized → AC-19a.

## Assistant review questions answered (2026-11-12, Code Review of B5, `inbox/reports/lince-cr-79-b5.md`)

- **Q1** the preview line names the missing fields while AC-14 is one fixed sentence → consistent: preview (before saving) and reminder (after saving) are different moments; both texts recorded in AC-24.
- **F1** reminder on full connections → yes, every assistant connection reminds with AC-14's sentence after saving an incomplete partner → AC-24.

## Out of scope
Merging duplicate partners; a periodic reminder (Q-6); changing how scale participants are linked; a stored "incomplete" field; blocking stock, contracts, financial titles, prints, reports or #71 buyers; making the document optional on the staff employee form.
