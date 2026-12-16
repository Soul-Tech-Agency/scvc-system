# The accountant fills in the tax rules himself

**Status:** specified (user request 2026-12-16). Slice 1 (the taxes' fields, which lift the block on creating a rule) ready once Q-16 (nfe) and Q-18 (nfe) are answered; slice 2 (the accountant's access) once Q-13 to Q-15 (nfe) are answered; slice 3 (the rule's history on screen) once Q-19 (nfe) is answered; slice 4 (effective dates, "vigência") once Q-17 (nfe) is answered, with the user's approval of its database change · **Backlog:** #142 (slices 1 to 3), #143 (slice 4), numbers proposed, the Maestro confirms · **Modules:** `fiscal`; `party` (only if Q-13 (nfe) is (b)); `audit` (slice 3, a read); frontend (`/fiscal/regras`, the members screen) · **Company kinds:** `Farm`, `GrainMerchant`

Rules today: [fiscal, TaxRule](../../../backend/crates/fiscal/docs/tax-rules.md#taxrule), [Choosing a note's tax rule](../../../backend/crates/fiscal/docs/tax-rules.md#choosing-a-notes-tax-rule), [fiscal, Pending 1](../../../backend/crates/fiscal/docs/pending.md), [fiscal permissions](../../../backend/crates/fiscal/CLAUDE.md#this-modules-permissions), [authorization](../../../backend/docs/authorization.md#authorization), [party, Member](../../../backend/crates/party/docs/companies-and-members.md#member), [audit](../../../backend/crates/audit/CLAUDE.md), [gateways-and-audit, Audit](../../../backend/docs/gateways-and-audit.md#audit); screens `frontend/docs/design/screens/fiscal/tax-rule-form.md`; features [tax-rules](tax-rules.md). What the accountant is asked: [accountant-list](accountant-list.md).

## Problem

Production NF-e waits for the accountant's tax values (fiscal Pending 1). Passing them by message to the owner, who types them, is slow and error-prone. The user wants the accountant to log in and fill the grid of rules at `/fiscal/regras` himself, seeing nothing else of the company.

But today **no one can create a rule**: the shape of the taxes (`TaxRule.taxes`, the fields of "Tributos") was left to be set with the accountant, so the form keeps "Cadastrar regra" disabled (`tax-rule-form.md`, Q51) and the engine refuses every note with `nfe_data_pending`. The accountant can't fill a grid whose fields don't exist. Slice 1 breaks this circle: the **fields** come from the NF-e layout and can be decided now; only the **values** are the accountant's.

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
- **Isolation.** He sees only the companies that added him; an accountant of several clients is one user with one membership per company, and every request carries one company, as today. Within a company he reaches only what his permissions allow, plus what every member sees: the company's basic data (`GET /company`) and the members' names (`GET /member-names`). Nothing in finance, inventory, weighing, or settings.
- **LGPD.** The tax rules, the customer profiles, and the products' fiscal data hold no personal data. `partner_tax_profile:read` does (the partner's name, CPF/CNPJ, and IE), so it is **not** in the accountant's set by default (Q-14 (nfe)). The accountant acts for the company (an operator, in LGPD terms); the contract between them is the company's matter, outside the system. His every request and change is audited under his name.
- **The assistant.** If the owner enabled the assistant, the accountant may connect his own Claude like any member, with only his permissions (mcp-assistant AC-33, AC-45). Nothing new.

## User stories

- **US-1.** As an owner, I want to give my accountant access only to the tax rules, so that he fills them himself and sees nothing else of the company.
- **US-2.** As an accountant, I want to fill each cell of the grid (operation, kind of customer, in or out of the state) with the natureza, CFOP, legal text, and every tax field, so that the notes come out right without passing values by message.
- **US-3.** As an owner, I want to see who changed a rule, when, and what it was before, so that a wrong note can be traced to its change.
- **US-4.** (slice 4) As an accountant, I want to register the 2027 rules in advance with the date they start, so that on the first day of the new taxes the notes change by themselves.

## Acceptance criteria

### Slice 1: the taxes' fields (lifts the block on creating a rule)

- **AC-1** `TaxRule.taxes` gets a defined shape for the company's regime (Lucro Real, CRT 3, CST; decided 2026-11-27), field by field from the NF-e layout, with the CST options of Q-16 (nfe):
  - **ICMS:** CST; origem da mercadoria; modalidade da base; percentual de redução da base (when the CST has one); alíquota; percentual do diferimento (CST 51); motivo da desoneração (when the CST has one).
  - **PIS** and **COFINS**, each: CST; alíquota (when the CST is taxed).
  - **IBS and CBS:** CST; classificação tributária (cClassTrib); alíquotas of IBS (state and municipal) and CBS; whether they are filled in 2026 is A-12 (nfe).
  Values are never suggested and never invented; only their format and the combinations the layout forbids are checked (e.g., a CST without a rate refuses a rate). The Architect writes the shape into `fiscal/docs/tax-rules.md`.
- **AC-2** The engine builds each item's tax groups from the rule's `taxes` (today a stub answers `nfe_data_pending` for every note); `nfe_data_pending` then remains only for a rule saved without a required field, and the payment means comes from Q-18 (nfe).
- **AC-3** "Cadastrar regra" is enabled: the notice "Os campos dos tributos ainda estão sendo definidos com o contador…" goes away and "Tributos" shows the fields of AC-1 (`tax-rule-form.md` is updated by `ux-ui-designer`). A rule is never saved with empty taxes (Q51 stands).
- **AC-4** Given a rule with its taxes, when a note is issued in **homologation**, then SEFAZ's test environment authorizes it with those values; this is how the accountant checks his grid before production (fiscal, Homologation first).

### Slice 2: the accountant's access

- **AC-5** (Q-13 (nfe) (a)) The members screen offers "Contador" when adding or editing a `Restricted` member: one click ticks exactly the accountant's set of Q-14 (nfe) (proposed: `tax_rule:read`, `tax_rule:create`, `tax_rule:update`, `tax_profile:read`, `tax_profile:create`, `tax_profile:update`, `product_tax:read`, `product_tax:update`), stored as plain permissions; the owner may tick or untick others afterwards. No new role in `party`.
- **AC-6** Given a member with only that set, then his menu shows only "Fiscal" with "Regras fiscais", "Tipos de cliente", and "Dados fiscais dos produtos"; every other route answers 403 as today; he never reaches the certificate, the environment, the notes, or the partners' tax profiles.
- **AC-7** (only if Q-14 (nfe) includes it) A new permission `fiscal_profile:read` lets him see the company's fiscal profile (IE, regime, address, series, environment, the certificate's owner and expiry); the profile's changes, the certificate, and the environment stay owner only.
- **AC-8** (Q-15 (nfe) (a)) `tax_rule:create`, `tax_rule:update`, and `tax_rule:delete` join `OWNER_GRANTED_PERMISSIONS`: only an owner grants them, so a manager with `member:update` can't hand a member the power to change every note's taxes.

### Slice 3: the rule's history on screen

- **AC-9** The audit already records each change with who, when, and before and after (see "What exists today"); no new recording is needed. The rule's page gets "Histórico" (owner or `tax_rule:read`, Q-19 (nfe)): each change newest first, with who ("{nome}", "{nome} (via assistente)"), when (Brasília), and each field that changed, before → after, in pt-BR labels ("CFOP: 5102 → 5101"). It reads only the records of that rule (`entity = tax_rule`, its id); it never opens the company audit to the reader. Through `audit`'s public query or a new filtered route: the Architect decides.
- **AC-10** A removed rule's history stays readable from the grid's "Regras removidas" (owner or `tax_rule:read`).

### Slice 4: effective dates ("vigência"), option (b) of Q-17 (nfe)

- **AC-11** A rule has versions: each with "Vale a partir de" (a date, Brasília). Given a note issued on date D, then the rule chosen is, for its scope, the version with the latest "a partir de" on or before D (then the NCM rule beats the general one, as today). A retry chooses again by its own issue date, as it already chooses its rule again. A note keeps the version it used.
- **AC-12** "Nova vigência" on a rule copies the version in force into a new one with a future date, for the accountant to edit; a version already used by a note can't change (a correction is a new version); a future version can be edited or removed.
- **AC-13** Given no version in force on D for any scope, then `tax_rule_missing` as today.
- **AC-14** The old and new taxes of the transition are groups of **one** version: a 2027 version holds the taxes of 2027 (CBS, IBS, and ICMS, without PIS and COFINS if the accountant says so), never two rules at once.
- **AC-15** The grid shows, per cell, the version in force today and "Muda em {data}" when a future one exists.
- **AC-16** The existing rules get "a partir de" empty ("desde sempre"). The unique index of one rule per scope becomes one per scope and date: a constraint change that needs the user's explicit approval (`backend/docs/production-data.md`), after a read-only check of the rules in production.

## Effective dates: the options (Q-17 (nfe))

| Option | How a note finds its rule | Old and new taxes | Cost | Risk |
|---|---|---|---|---|
| (a) No dates: the accountant edits the rules on the day the taxes change | the only rule of its scope | the rule's groups are edited on that day | nothing to build | notes issued before the edit (the first hours of 1/1, a holiday) go with the old taxes; the accountant must be available that day |
| **(b) Versions with "a partir de"** (recommended) | the version with the latest date on or before the note's date | one version = the complete set of taxes of its period | slice 4, a unique index changed (approval) | small: a forgotten version keeps the old one in force, shown on the grid |
| (c) Versions with "de" and "até" | the version whose period holds the date | as (b) | (b) plus checks of gaps and overlaps | gaps refuse notes; more for the accountant to keep |

Recommendation: (b). Not urgent: production NF-e is not live and will start in 2027 already with the 2027 values, so (a) holds until the next change of taxes (A-13 (nfe)); (b) must be built before it.

## Permissions

| Action | Who |
|---|---|
| fill rules, customer profiles, products' fiscal data | today's permissions; the accountant's set by Q-14 (nfe) |
| grant the tax rule permissions | owner, or anyone with `member:update` today; owner only with Q-15 (nfe) (a) |
| the rule's history | owner or `tax_rule:read` (Q-19 (nfe)) |
| the company's fiscal profile | owner only; read by `fiscal_profile:read` only if Q-14 (nfe) adds it |

## Out of scope

- A third role in `party` (unless Q-13 (nfe) is (b)).
- The accountant issuing, cancelling, or seeing notes, partners, or money.
- Telling the owners on each change of a rule (a later item if asked; the history of slice 3 shows it).
- Rules for operations other than the sale (the notes of A2, A3, A5 come with their own features).

## Open questions

For the user: Q-13 to Q-19 (nfe). For the accountant: Part A of [accountant-list](accountant-list.md), and A-12 (nfe).
