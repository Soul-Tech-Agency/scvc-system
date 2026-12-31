# fiscal: tax rules, tax profiles, and product tax data

## ProductTax

The fiscal data of a product.

| Field | Type | Rules |
|---|---|---|
| product_id | `Uuid` | a product of the company (`ProductCatalog`); the primary key with `company_id` |
| company_id | `Uuid` | |
| ncm | `String` | 8 digits |
| unit | `String` | the commercial unit on the note; default `KG` |

## CustomerTaxProfile

A kind of customer for taxes: a registry each company manages, so a new kind is a new record, never a code change.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among profiles not removed |
| system_key | `Option<SystemTaxProfile>` | marks the three the system derives from a partner's data (see Choosing a note's tax rule); at most one per key in the company; such a profile can be renamed but not removed |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The company's profiles are created the first time they are read: `Produtor rural` (`RuralProducer`), `Empresa contribuinte do ICMS` (`Taxpayer`), and `Não contribuinte` (`NonTaxpayer`). A profile the company adds (e.g., `Cooperativa`) reaches a partner only through a `PartnerTaxProfile`.

## PartnerTaxProfile

The profile a partner gets instead of the derived one.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| partner_id | `Uuid` | a partner of the company (`PartnerDirectory`, `NotFound` otherwise); the primary key with `company_id` |
| profile_id | `Uuid` | a `CustomerTaxProfile` of the company, not removed |

## TaxRule

The taxes of one kind of operation, for one kind of customer, in or out of the state, filled in the system by the company's accountant (see Configurable NF-e issuing). Each issued note uses one rule, chosen by the system (see Choosing a note's tax rule).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among rules not removed (e.g., "Venda a produtor rural dentro do estado") |
| operation | `FiscalOperation` | required |
| profile_id | `Uuid` | a `CustomerTaxProfile` of the company, not removed |
| destination | `Destination` | `InState` or `OutOfState` |
| ncm | `Option<String>` | 8 digits: a rule only for that NCM (e.g., corn), when the company's settings say a crop differs; `None` = every product |
| nature | `String` | the natureza da operação |
| cfop | `String` | 4 digits |
| taxes | `serde_json::Value` (`JSONB`) | the fields of The shape of `taxes`, below; its values are the company's settings (Configurable NF-e issuing) |
| additional_info | `Option<String>` | the legal text the note must carry; up to 5,000 characters, the NF-e's limit for `infCpl` |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

- One rule per scope (`operation`, `profile_id`, `destination`, `ncm`) among the rules not removed; another one is `RepositoryError::Conflict`.
- **Versions (ADR 0050 D2, T1).** `nature`, `cfop`, `taxes` and `additional_info` live in the rule's versions (`TaxRuleVersion`: `valid_from`, a Brasília date or empty for "desde sempre", and that content; `taxes` in the shape below). The rule keeps its id, name, scope, removal and a `revision` that every change of the rule or of a version raises. Registering a rule creates its first version, under the rule's own id, from `valid_from` (optional, today or later). The version in force on a day is the latest whose `valid_from` is empty or on or before that day; a rule whose versions all start later has none in force yet and is not chosen. "Nova vigência" adds a version from a required date, today or later, different from the rule's other versions (`tax_rule_version_date_in_use`). A version a note used never changes nor goes (`tax_rule_version_in_use`); an unused one can be changed (a dated one keeps a date of today or later and never becomes "desde sempre": `valid_from: null` on it answers 422 `invalid` on `valid_from`; only a first version without a date stays without one) or removed, unless it is the rule's only one (`tax_rule_last_version`). A version change on a removed rule answers 404 `not_found`. `PATCH /tax-rules/{id}` keeps its fields: `name` and the scope change the rule, the content changes the version in force today. Every version create, change and removal and every rule change locks the rule's row, checks the version is unused after the lock, and raises `revision`, in one transaction (R3). A version change or removal, and a `PATCH /tax-rules/{id}` that changes the content, also re-read the version under the lock: gone (removed meanwhile) answers 404 `not_found`, different from what the user read answers 409 `conflict`, so a stale copy is never written back. A rule edit or removal locks the rule only while it is not removed (404 `not_found` otherwise) and writes only when the rule's `revision` is still the one the user read (409 `conflict` otherwise), so a removed rule never comes back. Issue and retry refuse a note without the rule revision it read (500, never a silent pass).
- The legacy `nature`, `cfop` and `taxes` columns of `fiscal.tax_rules` are no longer written (null for rules registered after T1); dropping them is a later contract release, with the user's approval.
- Tax values are always the company's settings: never invent a CFOP, a CST, or a rate in code, and never create a rule with values on the company's behalf (see Configurable NF-e issuing, below).
- **Built 2026-12-29 (user, 2026-12-16; backlog #142 and #143, `docs/product/features/accountant-tax-rules.md` at the repository root):** `tax_rule:create`, `tax_rule:update`, `tax_rule:delete`, `product_tax:update`, `tax_profile:create`, `tax_profile:update`, `tax_profile:delete`, and `partner_tax_profile:update` are owner-granted (the last five: user, 2026-12-16, decision 23 (b)), and `fiscal_profile:read` lets a member see the profile. Rules get **versions by "vale a partir de"**: a note takes, per scope, the version with the latest date on or before its issue date; a version used by a note never changes; the unique index becomes one per scope and date (approved by the user 2026-12-16). #143 is a prerequisite of production issuing (CBS 2027).

### The shape of `taxes`

Built 2026-12-29 (`RuleTaxes`, AC-1 to AC-1c of `docs/product/features/accountant-tax-rules.md` at the repository root). A JSON object, every value a text; an absent field, `null` and `""` are the same, empty. Regime normal only (CST, not CSOSN).

| Field | Rules |
|---|---|
| `icms.cst` | required: `00`, `20`, `40`, `41`, `50`, `51`, `90` |
| `icms.origin` | required: `0` to `8` |
| `icms.base_mode` | `0` to `3`; required on 00 and 20; on 51 and 90, required once any field of the base is filled; refused on 40, 41, 50 |
| `icms.rate` | a percentage; as `base_mode` |
| `icms.base_reduction` | a percentage; required on 20, optional on 90 with the base, refused on the others |
| `icms.deferral` | a percentage; required on 51 once any field of the base is filled, refused on the others |
| `icms.exemption_reason` | optional: `3`, `9`, `12` on 20 and 90; `1`, `3` to `11`, `16`, `90` on 40, 41, 50; refused on 00 and 51 |
| `pis.cst`, `cofins.cst` | required: a CST of the layout except `03` (by quantity, not supported) |
| `pis.rate`, `cofins.rate` | a percentage; required, except on `04` to `09`, which refuse it |
| `ibs_cbs.cst`, `ibs_cbs.class_code` | 3 and 6 digits; both required once any field of the group is filled; the whole group empty is a choice (no group on the note) |
| `ibs_cbs.ibs_state_rate`, `ibs_cbs.ibs_municipal_rate`, `ibs_cbs.cbs_rate` | percentages; all three or none |
| `benefit_code` | optional `cBenef`: 8 or 10 upper-case letters and digits, or `SEM CBENEF` |

- A percentage is a decimal text from 0 to 100 with up to 4 decimals (`"7.6"`).
- Every write of a version's content checks it: the first field missing, badly formed, or not carried by the CST answers `invalid` with its path as `field` (`taxes.icms.rate`); an unknown field answers on `taxes`. A rule is never saved with empty taxes, and nothing is suggested.
- A version stored before this shape still reads, with its JSON untouched. `pending_taxes`, in every version answered, lists the fields it still needs; empty, the version is complete.
- The lists come from the NF-e layout as published; the official schema (`.xsd`) is not in the repository, so no test checks them against it.

## Configurable NF-e issuing

Decided by the user 2026-12-17, not built beyond what exists; spec `docs/product/features/accountant-tax-rules.md` at the repository root.

| Rule | |
|---|---|
| Settings, not code | NF-e issuing is customizable: everything a note carries that depends on the company's tax situation is a **setting** the company keeps in the system, never a value in code, a seed, or a migration |
| What is a setting | per rule (and per version, "vale a partir de"): the natureza, CFOP, legal text (`additional_info`), and every tax value of `taxes` (CSTs, origin, base mode, reduction, rates, deferral, exemption reason, IBS/CBS classification and rates); the customer tax profiles; the products' NCM and unit (`ProductTax`); in the fiscal profile: the regime (CRT), the series, the next number per environment, and the installments' payment means |
| Who fills it | the company's accountant, in the system, with the "Contador" set of permissions (or the owner). The fiscal profile's fields (regime, payment means, series, next numbers, environment, certificate) are changed **only by the owner**; the accountant sees them (`fiscal_profile:read`) and asks the owner (user, 2026-12-17, Q-21 (nfe) (a)); see `docs/profile-and-certificate.md` |
| Not asked now | no tax value is asked of the accountant before building or before production: a feature that needs one ships with the setting, empty; the accountant fills it on screen and checks the result in homologation |
| Starts empty | every tax field of a new rule or version, and the profile's payment means, start empty: no suggested starting value, no value copied from another company, no default in code (user, 2026-12-17, Q-23 (nfe) (a)). So do the profile's series (0 to 889, Q-26 (nfe)) and next number per environment (user, 2026-12-17, Q-25 (nfe) (b); see Series and last number start empty in `docs/profile-and-certificate.md`). "Nova vigência" copies only the company's own version in force |
| Empty setting | a note whose setting is not filled is refused (`tax_rule_missing`, `nfe_data_pending` with a sentence per missing item, see Errors in `docs/issuing.md`); no number is taken; the system never fills a value by itself and never suggests one |
| The IBS/CBS group | the accountant chooses per version whether the note carries it: IBS and CBS fields all empty, the note has no IBS/CBS group (not an error, never `nfe_data_pending`); filled, every item carries it, under the layout's checks (user, 2026-12-17, Q-20 (nfe) (a)) |
| Changes are not notified | registering, changing, or removing a rule or a version sends the owners no notice; the rule's history (who, when, before and after, from the audit) shows it (user, 2026-12-17, Q-24 (nfe) (a)) |

What is not a setting (a note that does not exist yet, its flow, or when it is issued) is a product decision: see `docs/pending.md`.

## Value objects

- `FiscalOperation`: `Sale` for now; the notes in the backlog add theirs. Stored as `sale`.
- `Destination`: `InState` or `OutOfState`. Stored as `in_state` / `out_of_state`.
- `SystemTaxProfile`: `RuralProducer`, `Taxpayer`, or `NonTaxpayer`. Stored as `rural_producer` / `taxpayer` / `non_taxpayer`.

## Choosing a note's tax rule

The user never picks a rule: the note's rule is chosen from the recipient and the operation.

1. **Operation:** `Sale`, for a sale.
2. **Recipient's profile:** the partner's `PartnerTaxProfile`, when there is one. Otherwise it is derived from the partner's data (`PartnerDirectory`): a CPF with a numeric state registration is `RuralProducer`; a CNPJ with a numeric state registration is `Taxpayer`; no state registration, or `ISENTO`, is `NonTaxpayer`. The derived profile is the company's profile with that `system_key`. For a customer with several CNPJs, each note derives it from the branch it goes to (Which of the buyer's CNPJs in `docs/issuing.md`); his page and the list show the derived profile only when all the CNPJs in use give the same one, and none otherwise.
3. **Destination:** `InState` when the recipient's address is in the issuer's state, `OutOfState` otherwise.
4. **Rule:** the rule of that operation, profile, and destination with the product's NCM; without one, the rule of that scope with no NCM. With neither, `DomainError::Rule` with code `tax_rule_missing`: "Não há regra fiscal para {operação} a {perfil} {dentro do estado / fora do estado}. Cadastre-a com o seu contador.".

The note's `indIEDest` comes from the recipient's state registration, not from the profile: a numeric one is 1 (contribuinte), `ISENTO` is 2, none is 9.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| product tax get / list | owner or `product_tax:read` | |
| product tax update | owner or `product_tax:update` | creates or changes it |
| tax profile register | owner or `tax_profile:create` | see CustomerTaxProfile |
| tax profile get / list | owner or `tax_profile:read` | ordered by `name, id` |
| tax profile update | owner or `tax_profile:update` | only the name |
| tax profile remove | owner or `tax_profile:delete` | not a system profile (`system_tax_profile`), and only while no rule or partner not removed uses it (`tax_profile_in_use`) |
| partner tax profile get / list | owner or `partner_tax_profile:read` | each partner's profile: the one set, or the derived one, marked as such |
| partner tax profile update | owner or `partner_tax_profile:update` | sets the partner's profile, or clears it (back to the derived one) |
| tax rule register / update | owner or `tax_rule:create` / `tax_rule:update` | see TaxRule; a rule used by a note keeps its id, and a note keeps what was issued |
| tax rule get / list | owner or `tax_rule:read` | filters: `operation`, `profile_id`, `destination`, `ncm`; the frontend shows them as a grid per operation (profiles by destination), with the empty cells |
| tax rule remove | owner or `tax_rule:delete` | |
| tax rule versions list | owner or `tax_rule:read` | the rule's versions not removed, by `valid_from` |
| tax rule version register / update / remove | owner or `tax_rule:create` / `tax_rule:update` / `tax_rule:delete` | see Versions; audited as `fiscal.tax_rule.version_register` / `version_update` / `version_remove` on `entity = tax_rule`, `entity_id` = the rule, `before`/`after` the version |
| tax rule history | owner or `tax_rule:read` | the rule (removed ones included) of the company, else 404 before any audit read; then its changes and its versions', newest first, at most 100 per page, through the `TaxRuleHistory` port (`app`, over the audit), with `actor_name` for a person and `null` for an integration key or the system |

## Routes

- `GET /product-taxes`, `GET /product-taxes/{product_id}`, and `PATCH /product-taxes/{product_id}` (creates or changes `ncm` and `unit`), each with `product_name`, `category`, and `subcategory` from `inventory`. The list has only the products with fiscal data, ordered by product id.
- The standard routes for `/tax-profiles` and `/tax-rules`, without purge. A rule carries its `profile_name`, its `current_version` (in force today, or `null`), `next_change_on` (the next later `valid_from`, for "Muda em {data}"), and, for compatibility, `nature`, `cfop`, `taxes` and `additional_info` from `current_version` (`null` without one).
- `GET`/`POST /tax-rules/{id}/versions`, `PATCH`/`DELETE /tax-rules/{id}/versions/{version_id}`: every query filters by the company, the rule and the version together; a version of another rule or company is 404 (F8). `GET /tax-rules/{id}/history` (F7).
- `GET /partner-tax-profiles` (the partners with a profile set, ordered by partner id; filter `profile_id`), `GET /partner-tax-profiles/{partner_id}` (the set or the derived profile, with `source` `set` or `derived`), and `PATCH /partner-tax-profiles/{partner_id}` `{ profile_id }` (`null` goes back to the derived one). Each carries `partner_name`, `partner_document`, `state_registration`, `profile_name`, and the `derived_profile_id` and `derived_profile_name`.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `tax_profile_name_in_use` | 409 | Já existe um perfil fiscal com este nome nesta companhia. | tax profile `register` or `update` |
| `system_tax_profile` | 422 | Este perfil é do sistema: pode ser renomeado, mas não removido. | tax profile `remove` of a system profile |
| `tax_profile_in_use` | 422 | Este perfil é usado por uma regra fiscal ou por um parceiro e não pode ser removido. | tax profile `remove` |
| `tax_rule_name_in_use` | 409 | Já existe uma regra fiscal com este nome nesta companhia. | tax rule `register` or `update` |
| `tax_rule_scope_in_use` | 409 | Já existe uma regra fiscal para esta operação, perfil, destino e NCM. Altere a que existe. | tax rule `register` or `update` onto the scope of another rule |
| `tax_rule_missing` | 422 | see Choosing a note's tax rule | issue or retry |
| `tax_rule_version_in_use` | 409 | Esta vigência já foi usada em nota e não muda. Crie uma nova vigência. | version update or remove, or a rule `PATCH` of the content, when a note used the version (proposed text) |
| `tax_rule_last_version` | 422 | A regra precisa de ao menos uma vigência. Para tirá-la, remova a regra. | removing a rule's only version (proposed text) |
| `tax_rule_version_date_in_use` | 409 | Esta regra já tem uma vigência com esta data. | a version on the date of another version of the rule (proposed text) |
| `invalid` (`field: valid_from`) | 422 | A vigência deve começar hoje ou depois. / Informe a data em que a nova vigência começa. / Uma vigência com data não pode passar a valer desde sempre. Informe uma data. | a date before today (Brasília), a new version without one, or `valid_from: null` on a dated version (proposed texts) |
| `conflict` | 409 | A regra fiscal mudou enquanto a nota era emitida. Emita de novo. | issue or retry whose rule changed while it was built (the revision differs); nothing is numbered (proposed text) |

## Tables

| Table | Description |
|---|---|
| `fiscal.product_taxes` | primary key `(company_id, product_id)` |
| `fiscal.customer_tax_profiles` | the companies' customer tax profiles; unique `(company_id, name)` among those not removed, and `(company_id, system_key)` where `system_key` is set |
| `fiscal.partner_tax_profiles` | primary key `(company_id, partner_id)` |
| `fiscal.tax_rules` | unique `(company_id, name)` among those not removed; unique `(company_id, operation, profile_id, destination, ncm)` among those not removed, with `NULLS NOT DISTINCT`; `revision BIGINT`; `nature`, `cfop`, `taxes` nullable (legacy, not written since T1) |
| `fiscal.tax_rule_versions` | a rule's versions (T1, `20261216190000`): unique `(id, rule_id)`; unique `(rule_id, valid_from)` among those not removed, `NULLS NOT DISTINCT`; `issued_invoices.tax_rule_version_id` points at `(id, rule_id)`, so a note's version is of its rule; `issued_invoices_tax_rule_version_idx` indexes `issued_invoices.tax_rule_version_id`; the company purge deletes versions after the invoices and before the rules. T1 ships in a stop-then-start deploy and its down (development only) refuses whenever it would lose data: a rule without legacy content, a version count different from the rule count, a version that is not its rule's undated, not removed copy under the rule's id, or a copy that differs from the rule's legacy columns |
