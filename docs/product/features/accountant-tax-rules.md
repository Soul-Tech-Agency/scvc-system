# The accountant fills in the tax rules himself

**Status:** ready (user request and answers 2026-12-16: Q-13 to Q-16, Q-18, Q-19 (nfe) as recommended; Q-17 (nfe) option (b) and its unique index swap approved; texts approved; 2026-12-17: NF-e issuing is configurable and the accountant configures it in the system, so nothing here waits on the accountant; 2026-12-17, second round: Q-20, Q-21, Q-23, Q-24 (nfe) option (a), Q-22 (nfe) the missing-data messages) · **Backlog:** #142 (slices 1 to 3), #143 (slice 4, a prerequisite of production issuing) · **Modules:** `fiscal`; `shared_kernel` (`OWNER_GRANTED_PERMISSIONS`); `audit` (slice 3, a read); frontend (`/fiscal/regras`, the members screen) · **Company kinds:** `Farm`, `GrainMerchant`

Rules today: [fiscal, TaxRule](../../../backend/crates/fiscal/docs/tax-rules.md#taxrule), [Choosing a note's tax rule](../../../backend/crates/fiscal/docs/tax-rules.md#choosing-a-notes-tax-rule), [fiscal, Pending 1](../../../backend/crates/fiscal/docs/pending.md), [fiscal permissions](../../../backend/crates/fiscal/CLAUDE.md#this-modules-permissions), [authorization](../../../backend/docs/authorization.md#authorization), [party, Member](../../../backend/crates/party/docs/companies-and-members.md#member), [audit](../../../backend/crates/audit/CLAUDE.md), [gateways-and-audit, Audit](../../../backend/docs/gateways-and-audit.md#audit); screens `frontend/docs/design/screens/fiscal/tax-rule-form.md`; features [tax-rules](tax-rules.md). What the accountant is asked: [accountant-list](accountant-list.md).

## Problem

Production NF-e waits for the accountant's tax values (fiscal Pending 1). Passing them by message to the owner, who types them, is slow and error-prone. The user wants the accountant to log in and fill the grid of rules at `/fiscal/regras` himself, seeing nothing else of the company.

**Rule (user, 2026-12-17):** NF-e issuing is customizable. Tax values and the like are settings the accountant configures in the system, never values fixed in code and never asked of the accountant before building ([fiscal, Configurable NF-e issuing](../../../backend/crates/fiscal/docs/tax-rules.md#configurable-nf-e-issuing)). The questions of [accountant-list](accountant-list.md) that are values (Part A, A-8, A-12, A-14, A-15 (nfe)) are settings now and no longer asked; the others went to the user ([fiscal, Pending](../../../backend/crates/fiscal/docs/pending.md)).

Until 2026-12-29 **no one could create a rule**: the shape of the taxes (`TaxRule.taxes`, the fields of "Tributos") was left to be set with the accountant, so the form kept "Cadastrar regra" disabled (`tax-rule-form.md`, Q51) and the engine refuses every note with `nfe_data_pending`. The accountant can't fill a grid whose fields don't exist. Slice 1 breaks this circle: the **fields** come from the NF-e layout and are decided now; only the **values** are the accountant's.

## What exists today (checked in the docs)

| Point | Today | Source |
|---|---|---|
| Roles | only `Owner` (every permission) and `Restricted` (the permissions granted to it, per member); no third role; one preset, "Contador" (AC-5, built 2026-12-29) | [party, Member](../../../backend/crates/party/docs/companies-and-members.md#member), [authorization](../../../backend/docs/authorization.md#authorization) |
| The permissions the accountant needs | exist: `tax_rule:create/read/update/delete`, `tax_profile:create/read/update/delete`, `product_tax:read/update`, `partner_tax_profile:read/update` | [fiscal, permissions](../../../backend/crates/fiscal/CLAUDE.md#this-modules-permissions) |
| The company's fiscal profile (IE, regime, series, environment, certificate) | read by the owner or with `fiscal_profile:read` (built 2026-12-29); changed by the owner only | [fiscal, profile usecases](../../../backend/crates/fiscal/docs/profile-and-certificate.md#usecases) |
| A rule's change history | recorded: every register, update, and remove writes an `ActionPerformed` (`fiscal.tax_rule.register` / `update` / `remove`) with the actor, the time, and the rule before and after; kept indefinitely | [gateways-and-audit, Audit](../../../backend/docs/gateways-and-audit.md#audit), [audit, Retention](../../../backend/crates/audit/CLAUDE.md#retention); the usecases in `fiscal/src/application/usecases/tax_rule/` |
| Who reads that history | only who reads the whole company audit (owner or `change_record:read`); nothing on the rule's screen | [audit, Usecases](../../../backend/crates/audit/CLAUDE.md) |
| A rule in time | no dates: one rule per scope; a change applies to the next notes; a note keeps its rule id | [tax-rules](../../../backend/crates/fiscal/docs/tax-rules.md#taxrule) |

## The accountant as a member: login, LGPD, isolation

- **A member with his own login.** The accountant signs up (e-mail or phone, as anyone) and the owner adds him by contact as a `Restricted` member (there is no invitation: "Peça para a pessoa se cadastrar primeiro"). He is told by e-mail and WhatsApp, as every new member. The owner removes him like any member, and his access ends at once.
- **Isolation.** He sees only the companies that added him; an accountant of several clients (the cerealista and the farm, for instance) is one user with one membership per company, and every request carries one company, as today. Within a company he reaches only what his permissions allow, plus what every member sees: the company's basic data (`GET /company`) and the members' names (`GET /member-names`). Nothing in finance, inventory, weighing, or settings.
- **LGPD.** The tax rules, the customer profiles, the products' fiscal data, and the company's fiscal profile hold no personal data of third parties. `partner_tax_profile:read` does (the partner's name, CPF/CNPJ, and IE), so it is **not** in the accountant's set (Q-14 (nfe)). The accountant acts for the company (an operator, in LGPD terms); the contract between them is the company's matter, outside the system. His every request and change is audited under his name.
- **The assistant.** If the owner enabled the assistant, the accountant may connect his own Claude like any member, with only his permissions (mcp-assistant AC-33, AC-45). Nothing new.
- **The farm.** Each company has its own fiscal profile, regime, and grid. If the farm also issues NF-e (A-16 (nfe)), the owner adds the accountant to the farm too, and he fills the farm's grid there. Slice 1's fields are those of the regime normal (CST, CRT 3); a farm under another regime (Simples, CSOSN) needs its fields added, after A-16 (nfe).

## User stories

- **US-1.** As an owner, I want to give my accountant access only to the tax rules, so that he fills them himself and sees nothing else of the company.
- **US-2.** As an accountant, I want to fill each cell of the grid (operation, kind of customer, in or out of the state) with the natureza, CFOP, legal text, and every tax field, so that the notes come out right without passing values by message.
- **US-3.** As an owner, I want to see who changed a rule, when, and what it was before, so that a wrong note can be traced to its change.
- **US-4.** As an accountant, I want to register the rules of a new tax period in advance with the date they start, so that on the first day of the new taxes the notes change by themselves.

## Acceptance criteria

### Slice 1: the taxes' fields (lifts the block on creating a rule)

- **AC-1** `TaxRule.taxes` gets a defined shape for the regime normal (Lucro Real, CRT 3, CST; decided 2026-11-27; the regime is a setting of the fiscal profile, 2026-12-17), field by field from the NF-e layout:
  - **ICMS:** CST, one of **00, 20, 40, 41, 50, 51, 90** (the CSTs without substituição tributária; Q-16 (nfe)); origem da mercadoria; modalidade da base; percentual de redução da base (CST 20, and 90 when used); alíquota (00, 20, 51, 90); percentual do diferimento (51); motivo da desoneração (20, 40, 41, 50, and 90 when used).
  - **PIS** and **COFINS**, each: CST; alíquota (when the CST is taxed).
  - **IBS and CBS:** CST; classificação tributária (cClassTrib); alíquotas of IBS (state and municipal) and CBS; its values and the dates they change are settings, as versions (slice 4).
  Values are never suggested and never invented; only their format and the combinations the layout forbids are checked (a CST without a rate refuses a rate). The form offers only these CSTs; the API refuses any other as `invalid` on its field. The Architect writes the shape into `fiscal/docs/tax-rules.md`.
- **AC-1a** (Q-20 (nfe) (a), user 2026-12-17) The accountant chooses, **per version** ("vigência", slice 4; per rule until slice 4 exists), whether the note carries the IBS/CBS group: given a version whose IBS and CBS fields are all empty, when a note uses it, then the note has no IBS/CBS group; given a version with them filled, then every item of the note carries the group with those values. Leaving them empty is never an error; a group partly filled follows AC-1's layout checks like any other tax. Rule: [fiscal, Configurable NF-e issuing](../../../backend/crates/fiscal/docs/tax-rules.md#configurable-nf-e-issuing).
- **AC-1b** (Q-23 (nfe) (a), user 2026-12-17) Given a new rule, a new version, or a fiscal profile without the payment means, then every tax field and the payment means start **empty**: the system never suggests a starting value, never copies one from another company, and never fills one by itself ("Nova vigência" of AC-12 copies only the company's own version in force, which the accountant filled). A note needing an empty value is refused (AC-2b). Rule: [fiscal, Configurable NF-e issuing](../../../backend/crates/fiscal/docs/tax-rules.md#configurable-nf-e-issuing).
- **AC-1c** (user, 2026-12-29) Each version has an optional benefit code (`cBenef`), empty at the start and never suggested; when filled, every item of the note carries it.
- **AC-2** The engine builds each item's tax groups from the rule's `taxes`; `nfe_data_pending` remains only for a rule without its required tax fields, or a profile without the payment means (AC-2a).
- **AC-2a** The payment means of the note's installments (`tPag`) is a **default of the company's fiscal profile** ("Meio de pagamento na nota", Q-18 (nfe)), a setting (2026-12-17; A-14 (nfe) is no longer asked), changed only by the owner (Q-21 (nfe) (a), AC-7); every note takes it. (Built 2026-12-29, on the profile screen.)
- **AC-2b** (Q-22 (nfe), user 2026-12-17; texts approved) Given an issue, a retry, or a preview, when the note's rule (the version used) lacks its required tax fields, or the profile has no payment means, then the answer is 422 `nfe_data_pending`, no number is taken, and the message says **what is missing**, one sentence per missing item, in this order (rules first, then the profile), each on its own line:
  | Missing | Message (pt-BR) | Status |
  |---|---|---|
  | the taxes of the rule `{regra}` (its name) | "Falta preencher os impostos na regra fiscal {regra}. Preencha em Fiscal > Regras fiscais." | approved 2026-12-17 |
  | the installments' payment means of the fiscal profile | "Falta preencher o meio de pagamento das parcelas. Preencha no Perfil fiscal." | approved 2026-12-17 |

  Given both are missing, then both sentences show. The old text ("...ainda não foram definidos com o contador.") is gone. After them come the profile's series and the counter of the note's environment when empty (Q-25 (nfe) (b), 2026-12-17; texts approved 2026-12-17 in [nfe-number-voiding](nfe-number-voiding.md) AC-26). This check has no other missing item: the IBS/CBS group left empty is a choice (AC-1a), not a gap; a missing rule stays `tax_rule_missing`, a missing NCM `product_without_ncm`, and an incomplete profile (IE, regime, address, certificate) `fiscal_profile_incomplete`, each with its own message. Rule: [fiscal, issuing, Errors](../../../backend/crates/fiscal/docs/issuing.md#errors).
- **AC-3** (built 2026-12-29) "Cadastrar regra" is enabled: the notice "Os campos dos tributos ainda estão sendo definidos com o contador…" goes away and "Tributos" shows the fields of AC-1 (`tax-rule-form.md` is updated by `ux-ui-designer`). A rule is never saved with empty taxes (Q51 stands).
- **AC-4** Given a rule with its taxes, when a note is issued in **homologation**, then SEFAZ's test environment authorizes it with those values; this is how the accountant checks his grid before production (fiscal, Homologation first).

### Slice 2: the accountant's access

- **AC-5** (built 2026-12-29; the button is shown only to an owner, and it unticks nothing) The members screen offers "Contador" when adding or editing a `Restricted` member (Q-13 (nfe) (a)): one click ticks exactly `tax_rule:read`, `tax_rule:create`, `tax_rule:update`, `tax_profile:read`, `tax_profile:create`, `tax_profile:update`, `product_tax:read`, `product_tax:update`, and `fiscal_profile:read` (Q-14 (nfe)), plus `product:read` (2026-12-30: without it the products' fiscal data lists only the products that already have an NCM, so a new one can't receive it), stored as plain permissions; the owner may tick or untick others afterwards. No new role in `party`. No remove permission (the user asked view, create, and edit).
- **AC-6** (built 2026-12-29) Given a member with only that set, then his menu shows only "Fiscal" with "Regras fiscais", "Tipos de cliente", "Dados fiscais dos produtos", and "Perfil fiscal" (read-only), plus the pages of the products (read-only, `product:read`); every other route answers 403 as today; he never reaches the certificate's file, the environment switch, the notes, or the partners' tax profiles.
- **AC-7** (built 2026-12-29; only an owner grants it, like AC-8) A new permission `fiscal_profile:read` ("Perfil fiscal: ver") lets its holder see the company's fiscal profile (IE, regime, address, series, the next numbers, environment, payment means, the certificate's owner and expiry); the profile's changes, the certificate, and the environment stay owner only. Given a member who is not the owner, when he tries to change the regime, the payment means, the series, a next number, the environment, or the certificate, then 403, whatever permissions he holds (Q-21 (nfe) (a), user 2026-12-17: the accountant sees and asks the owner; no permission to change the profile exists). Rule: [fiscal, profile usecases](../../../backend/crates/fiscal/docs/profile-and-certificate.md#usecases).
- **AC-8** (built 2026-12-29; integration keys that hold one keep it until their permissions change, and no key receives one) `tax_rule:create`, `tax_rule:update`, and `tax_rule:delete` join `OWNER_GRANTED_PERMISSIONS` (Q-15 (nfe) (a)): only an owner grants them, so a manager with `member:update` can't hand a member the power to change every note's taxes. Members who already hold them keep them. The same holds for `product_tax:update`, `tax_profile:create`, `tax_profile:update`, `tax_profile:delete`, and `partner_tax_profile:update` (user, 2026-12-16, decision 23 (b)), and for `withholding_tax:create`, `withholding_tax:update`, and `withholding_tax:delete` (user: only the owner hands out the tax permissions); `withholding_tax:read` stays out, like the other fiscal reads.

### Slice 3: the rule's history on screen

- **AC-9** The audit already records each change with who, when, and before and after (see "What exists today"); no new recording is needed. The rule's page gets "Histórico" for the owner or `tax_rule:read` (Q-19 (nfe) (a), the accountant included): each change newest first, with who ("{nome}", "{nome} (via assistente)"), when (Brasília), and each field that changed, before → after, in pt-BR labels ("CFOP: 5102 → 5101"). It reads only the records of that rule (`entity = tax_rule`, its id, and its versions of slice 4); it never opens the company audit to the reader. Through `audit`'s public query or a new filtered route: the Architect decides.
- **AC-10** A removed rule's history stays readable from the grid's "Regras removidas" (owner or `tax_rule:read`).
- **AC-10a** (Q-24 (nfe) (a), user 2026-12-17) Given the accountant registers, changes, or removes a rule or a version, then no notice goes to the owners (no e-mail, WhatsApp, or in-app notice); the history of AC-9 is how the owner sees who, when, and what. Rule: [fiscal, Configurable NF-e issuing](../../../backend/crates/fiscal/docs/tax-rules.md#configurable-nf-e-issuing).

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
| change the fiscal profile (regime, payment means, series, next numbers), the certificate, the environment | owner only (Q-21 (nfe) (a)) |
| grant the permissions that change rules, customer profiles, partners' tax profiles, and products' fiscal data | owner only (AC-8) |
| the rule's history | owner or `tax_rule:read` |

## Out of scope

- A third role in `party`.
- The accountant issuing, cancelling, or seeing notes, partners, or money.
- Telling the owners on each change of a rule (decided 2026-12-17, Q-24 (nfe) (a): no notice; the history of slice 3 shows it).
- Suggested starting values for taxes or the payment means (Q-23 (nfe) (a)).
- A permission for anyone but the owner to change the fiscal profile (Q-21 (nfe) (a)).
- Rules for operations other than the sale (the notes of A2, A3, A5 come with their own features).
- ICMS with substituição tributária (CST 10, 30, 60, 70): added only if the accountant asks.

## Open questions (for the user, in pt-BR)

Nothing for the accountant any more (user, 2026-12-17): Part A of [accountant-list](accountant-list.md), A-8, A-12, A-14, A-15 (nfe) are settings he fills in the system. A-16 (nfe), the farm, is a setting too (its own company, profile and grid), except a regime other than normal ([fiscal, Pending 1](../../../backend/crates/fiscal/docs/pending.md)). None blocks slices 1 to 4.

None open for the user. Resolved 2026-12-17 (second round): Q-20 (nfe) (a) → AC-1a; Q-21 (nfe) (a) → AC-2a, AC-7; Q-22 (nfe) → AC-2b; Q-23 (nfe) (a) → AC-1b; Q-24 (nfe) (a) → AC-10a. Q-25 (nfe) (b) (the series and last number start empty) → [nfe-number-voiding](nfe-number-voiding.md) AC-24 to AC-30; Q-26 (nfe) (a), series 0 to 889, and Q-27 (nfe) (b) resolved there (AC-25, AC-31, AC-32), where Q-28 and Q-29 (nfe) are open.

Technical, for the Architect: the shape in `tax-rules.md`, the history read, the versions' table and the index swap.
