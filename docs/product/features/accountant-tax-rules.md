# The accountant fills in the tax rules himself

**Status:** ready (user request and answers 2026-12-16: Q-13 to Q-16, Q-18, Q-19 (nfe) as recommended; Q-17 (nfe) option (b) and its unique index swap approved; texts approved) · **Backlog:** #142 (slices 1 to 3), #143 (slice 4, a prerequisite of production issuing) · **Modules:** `fiscal`; `shared_kernel` (`OWNER_GRANTED_PERMISSIONS`); `audit` (slice 3, a read); frontend (`/fiscal/regras`, the members screen) · **Company kinds:** `Farm`, `GrainMerchant`

Rules today: [fiscal, TaxRule](../../../backend/crates/fiscal/docs/tax-rules.md#taxrule), [Choosing a note's tax rule](../../../backend/crates/fiscal/docs/tax-rules.md#choosing-a-notes-tax-rule), [fiscal, Pending 1](../../../backend/crates/fiscal/docs/pending.md), [fiscal permissions](../../../backend/crates/fiscal/CLAUDE.md#this-modules-permissions), [authorization](../../../backend/docs/authorization.md#authorization), [party, Member](../../../backend/crates/party/docs/companies-and-members.md#member), [audit](../../../backend/crates/audit/CLAUDE.md), [gateways-and-audit, Audit](../../../backend/docs/gateways-and-audit.md#audit); screens `frontend/docs/design/screens/fiscal/tax-rule-form.md`; features [tax-rules](tax-rules.md). What the accountant is asked: [accountant-list](accountant-list.md).

## Problem

Production NF-e waits for the accountant's tax values (fiscal Pending 1). Passing them by message to the owner, who types them, is slow and error-prone. The user wants the accountant to log in and fill the grid of rules at `/fiscal/regras` himself, seeing nothing else of the company.

But today **no one can create a rule**: the shape of the taxes (`TaxRule.taxes`, the fields of "Tributos") was left to be set with the accountant, so the form keeps "Cadastrar regra" disabled (`tax-rule-form.md`, Q51) and the engine refuses every note with `nfe_data_pending`. The accountant can't fill a grid whose fields don't exist. Slice 1 breaks this circle: the **fields** come from the NF-e layout and are decided now; only the **values** are the accountant's.

## What exists today (checked in the docs)

| Point | Today | Source |
|---|---|---|
| Roles | only `Owner` (every permission) and `Restricted` (the permissions granted to it, per member); no third role, no permission presets (employees.md lists presets as out of scope) | [party, Member](../../../backend/crates/party/docs/companies-and-members.md#member), [authorization](../../../backend/docs/authorization.md#authorization) |
| The permissions the accountant needs | exist: `tax_rule:create/read/update/delete`, `tax_profile:create/read/update/delete`, `product_tax:read/update`, `partner_tax_profile:read/update` | [fiscal, permissions](../../../backend/crates/fiscal/CLAUDE.md#this-modules-permissions) |
| The company's fiscal profile (IE, regime, series, environment, certificate) | **owner only**, no permission exists | [fiscal, profile usecases](../../../backend/crates/fiscal/docs/profile-and-certificate.md#usecases) |
| A rule's change history | recorded: every register, update, and remove writes an `ActionPerformed` (`fiscal.tax_rule.register` / `update` / `remove`) with the actor, the time, and the rule before and after; kept indefinitely | [gateways-and-audit, Audit](../../../backend/docs/gateways-and-audit.md#audit), [audit, Retention](../../../backend/crates/audit/CLAUDE.md#retention); the usecases in `fiscal/src/application/usecases/tax_rule/` |
| Who reads that history | only who reads the whole company audit (owner or `change_record:read`); nothing on the rule's screen | [audit, Usecases](../../../backend/crates/audit/CLAUDE.md) |
| A rule in time | no dates: one rule per scope; a change applies to the next notes; a note keeps its rule id | [tax-rules](../../../backend/crates/fiscal/docs/tax-rules.md#taxrule) |

## The accountant as a member: login, LGPD, isolation

- **A member with his own login.** The accountant signs up (e-mail or phone, as anyone) and the owner adds him by contact as a `Restricted` member (there is no invitation: "Peça para a pessoa se cadastrar primeiro"). He is told by e-mail and WhatsApp, as every new member. The owner removes him like any member, and his access ends at once.
- **Isolation.** He sees only the companies that added him; an accountant of several clients (the cerealista and the farm, for instance) is one user with one membership per company, and every request carries one company, as today. Within a company he reaches only what his permissions allow, plus what every member sees: the company's basic data (`GET /company`) and the members' names (`GET /member-names`). Nothing in finance, inventory, weighing, or settings.
- **LGPD.** The tax rules, the customer profiles, and the products' fiscal data hold no personal data. The company's fiscal profile carries the company's document (CNPJ or CPF), its address, and the certificate holder's name: for a rural producer issuing with his CPF, these are **personal data of the producer**, the company's own owner; the accountant sees them as the company's operator (Q-14 (nfe)), and only an owner can grant that view (AC-7, ADR 0050 D5). `partner_tax_profile:read` holds third parties' personal data (the partner's name, CPF/CNPJ, and IE), so it is **not** in the accountant's set (Q-14 (nfe)). The accountant acts for the company (an operator, in LGPD terms); the contract between them is the company's matter, outside the system. His every request and change is audited under his name.
- **The assistant.** If the owner enabled the assistant, the accountant may connect his own Claude like any member, with only his permissions (mcp-assistant AC-33, AC-45). Nothing new.
- **The farm.** Each company has its own fiscal profile, regime, and grid. If the farm also issues NF-e (A-16 (nfe)), the owner adds the accountant to the farm too, and he fills the farm's grid there. Slice 1's fields are those of the regime normal (CST, CRT 3); a farm under another regime (Simples, CSOSN) needs its fields added, after A-16 (nfe).

## User stories

- **US-1.** As an owner, I want to give my accountant access only to the tax rules, so that he fills them himself and sees nothing else of the company.
- **US-2.** As an accountant, I want to fill each cell of the grid (operation, kind of customer, in or out of the state) with the natureza, CFOP, legal text, and every tax field, so that the notes come out right without passing values by message.
- **US-3.** As an owner, I want to see who changed a rule, when, and what it was before, so that a wrong note can be traced to its change.
- **US-4.** As an accountant, I want to register the rules of a new tax period in advance with the date they start, so that on the first day of the new taxes the notes change by themselves.

## Acceptance criteria

### Slice 1: the taxes' fields (lifts the block on creating a rule)

- **AC-1** `TaxRule.taxes` gets a defined shape for the regime normal (Lucro Real, CRT 3, CST; decided 2026-11-27, to be confirmed by the accountant, A-15 (nfe)), field by field from the NF-e layout:
  - **ICMS:** CST, one of **00, 20, 40, 41, 50, 51, 90** (the CSTs without substituição tributária; Q-16 (nfe)); origem da mercadoria; modalidade da base; percentual de redução da base (CST 20, and 90 when used); alíquota (00, 20, 51, 90); percentual do diferimento (51); motivo da desoneração (20, 40, 41, 50, and 90 when used).
  - **PIS** and **COFINS**, each: CST; alíquota (when the CST is taxed).
  - **IBS and CBS:** CST; classificação tributária (cClassTrib); alíquotas of IBS (state and municipal) and CBS; required or not per A-12 (nfe).
  Values are never suggested and never invented; only their format and the combinations the layout forbids are checked (a CST without a rate refuses a rate). The form offers only these CSTs; the API refuses any other as `invalid` on its field. The Architect writes the shape into `fiscal/docs/tax-rules.md`.
- **AC-2** The engine builds each item's tax groups from the rule's `taxes` (today a stub answers `nfe_data_pending` for every note); `nfe_data_pending` then remains only for a rule saved without a required field, or a profile without the payment means (AC-2a).
- **AC-2a** The payment means of the note's installments (`tPag`) is a **default of the company's fiscal profile** ("Meio de pagamento na nota", Q-18 (nfe)), set by the owner with the accountant's value (A-14 (nfe)); every note takes it.
- **AC-3** "Cadastrar regra" is enabled: the notice "Os campos dos tributos ainda estão sendo definidos com o contador…" goes away and "Tributos" shows the fields of AC-1 (`tax-rule-form.md` is updated by `ux-ui-designer`). A rule is never saved with empty taxes (Q51 stands).
- **AC-4** Given a rule with its taxes, when a note is issued in **homologation**, then SEFAZ's test environment authorizes it with those values; this is how the accountant checks his grid before production (fiscal, Homologation first).

### Slice 2: the accountant's access

- **AC-5** The members screen offers "Contador" when adding or editing a `Restricted` member (Q-13 (nfe) (a)): one click ticks exactly `tax_rule:read`, `tax_rule:create`, `tax_rule:update`, `tax_profile:read`, `tax_profile:create`, `tax_profile:update`, `product_tax:read`, `product_tax:update`, and `fiscal_profile:read` (Q-14 (nfe)), stored as plain permissions; the owner may tick or untick others afterwards. No new role in `party`. No remove permission (the user asked view, create, and edit).
- **AC-6** Given a member with only that set, then his menu shows only "Fiscal" with "Regras fiscais", "Tipos de cliente", "Dados fiscais dos produtos", and "Perfil fiscal" (read-only); every other route answers 403 as today; he never reaches the certificate's file, the environment switch, the notes, or the partners' tax profiles.
- **AC-7** A new permission `fiscal_profile:read` ("Perfil fiscal: ver") lets its holder see the company's fiscal profile (the company's document (CNPJ or CPF), IE, regime, address, series, the next numbers, environment, payment means, the certificate's owner and expiry); the profile's changes, the certificate, and the environment stay owner only. Since the profile holds personal data when the company is a rural producer with a CPF (the document, the address, the certificate holder's name), `fiscal_profile:read` is **owner-granted** like the tax rule permissions of AC-8: only an owner grants it, and integration keys never carry it (QA [Security] F5, 2026-12-16; ADR 0050 D5).
- **AC-8** `tax_rule:create`, `tax_rule:update`, and `tax_rule:delete` join `OWNER_GRANTED_PERMISSIONS` (Q-15 (nfe) (a)): only an owner grants them, so a manager with `member:update` can't hand a member the power to change every note's taxes. Members who already hold them keep them.

### Slice 3: the rule's history on screen

- **AC-9** The audit already records each change with who, when, and before and after (see "What exists today"); no new recording is needed. The rule's page gets "Histórico" for the owner or `tax_rule:read` (Q-19 (nfe) (a), the accountant included): each change newest first, with who ("{nome}", "{nome} (via assistente)"), when (Brasília), and each field that changed, before → after, in pt-BR labels ("CFOP: 5102 → 5101"). It reads only the records of that rule (`entity = tax_rule`, its id, and its versions of slice 4); it never opens the company audit to the reader. Through `audit`'s public query or a new filtered route: the Architect decides.
- **AC-10** A removed rule's history stays readable from the grid's "Regras removidas" (owner or `tax_rule:read`).

### Slice 4: effective dates ("vigência"), #143, a prerequisite of production issuing

Decided 2026-12-16 (Q-17 (nfe) (b)); the unique index swap is approved by the user. It must be built **before** NF-e issuing goes to production (CBS 2027).

- **AC-11** A rule has versions: each with "Vale a partir de" (a date, Brasília). Given a note issued on date D, then the rule chosen is, for its scope, the version with the latest "vale a partir de" on or before D (then the NCM rule beats the general one, as today). A retry chooses again by its own issue date, as it already chooses its rule again. A note keeps the version it used.
- **AC-12** "Nova vigência" on a rule copies the version in force into a new one with a later date, for the accountant to edit; a version already used by a note can't change (a correction is a new version); a version not used yet can be edited or removed.
- **AC-13** Given no version in force on D for the scope, then `tax_rule_missing` as today.
- **AC-14** The old and new taxes of the transition are groups of **one** version: a version holds every tax of its period (ICMS, PIS and COFINS while they exist, IBS and CBS), never two rules at once.
- **AC-15** The grid shows, per cell, the version in force today and "Muda em {data}" when a later one exists.
- **AC-16** The existing rules get "vale a partir de" empty ("desde sempre"). The unique index of one rule per scope becomes one per scope and date (approved 2026-12-16), after a read-only check of the rules in production; the DBA plans the swap.

## Permissions

| Action | Who |
|---|---|
| fill rules, customer profiles, products' fiscal data | today's permissions; the "Contador" set of AC-5 |
| see the company's fiscal profile | owner or `fiscal_profile:read` (new) |
| change the fiscal profile, the certificate, the environment | owner only |
| grant the tax rule permissions | owner only (AC-8) |
| the rule's history | owner or `tax_rule:read` |

## Out of scope

- A third role in `party`.
- The accountant issuing, cancelling, or seeing notes, partners, or money.
- Telling the owners on each change of a rule (a later item if asked; the history of slice 3 shows it).
- Rules for operations other than the sale (the notes of A2, A3, A5 come with their own features).
- ICMS with substituição tributária (CST 10, 30, 60, 70): added only if the accountant asks.

## Open questions

None for the user. For the accountant: Part A of [accountant-list](accountant-list.md), A-12, A-14, A-15, A-16 (nfe). Technical, for the Architect: the shape in `tax-rules.md`, the history read, the versions' table and the index swap.
