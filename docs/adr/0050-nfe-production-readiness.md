# ADR 0050: NF-e ready for production (taxes, rule versions, numbering per environment), CC-e and inutilização tables

**Status:** **proposed (2026-12-16, America/Sao_Paulo)**, Software Architect. Track **Full** (migrations, permissions, the fiscal engine, a dependency). Reviews needed: Database Architect (D2, D3, D4), QA [Security] (D1.6 dependency, D5 permissions, D4 SEFAZ parsing), Code Reviewer on each slice.
**User decisions (2026-12-16, `docs/delivery/decisions.md` on `agent/delivery-1210`):** Q-5, Q-13 to Q-19 (nfe). **The unique-index swap for tax rules is approved (Q-17)**; D2 does not need it (see D2.1). **The invoice-number index swap of D3.3 is NOT approved yet**: it needs the user's approval.
**Specs (read-only inputs, branch `agent/po-nfe` `ab0f8f5f`):** [accountant-tax-rules](../product/features/accountant-tax-rules.md) (#142 slices 1-3, #143), [nfe-number-voiding](../product/features/nfe-number-voiding.md) (#17, slice 0 AC-18..AC-23), [nfe-correction-letter](../product/features/nfe-correction-letter.md) (#16), [nfe-contingency](../product/features/nfe-contingency.md) (#18, only its place in the order).
**Module docs:** `backend/crates/fiscal/CLAUDE.md`, `docs/tax-rules.md`, `docs/profile-and-certificate.md`, `docs/issuing.md`, `docs/invoices.md`, `docs/integration.md`, `docs/pending.md`; `backend/docs/production-data.md`.

## Context

Facts from the code at `ab0f8f5f` (paths under `backend/crates/` unless noted):

1. **No note can be built today.** `FiscalCrateGateway` is created with `PendingData::undefined()` (`fiscal/src/infra/gateways/fiscal_crate_gateway.rs:118`), whose tax mapping always answers `DATA_PENDING` and whose payment means is `None` (`fiscal/src/infra/gateways/nfe_xml.rs:139-155`, used at `:233-241`). So `validate` answers `nfe_data_pending` for every note **before a number is taken** (`docs/issuing.md:7`, `:98`). Consequence: production holds no issued note at all unless one was written another way; the checks of D2.6 and D3.5 confirm it.
2. **`TaxRule.taxes` is free JSON.** `check` accepts any object up to 16 KB (`fiscal/src/enterprise/entities/tax_rule.rs:11`, `:54-70`); the item copies it as `serde_json::Value` (`fiscal/src/application/usecases/invoice/issuing.rs:398`, `NfeItem.taxes` at `fiscal/src/application/gateways/nfe_gateway.rs:50`). The register API is open to any object (`tax_rule/register.rs:25`); only the screen keeps "Cadastrar regra" disabled.
3. **One rule per scope, no dates.** `fiscal.tax_rules` with `tax_rules_name_key` `(company_id, name)` and `tax_rules_scope_key` `(company_id, operation, profile_id, destination, ncm) NULLS NOT DISTINCT`, both among rules not removed (`fiscal/migrations/20261015140000_create_fiscal_tables.up.sql:65-86`). A note stores `tax_rule_id` (`:135`). The issue and the retry choose again (`stored_rule: None`, `issue.rs:63`, `retry.rs:124`); only the processing check of a never-signed note reuses the stored rule (`check_processing.rs:139`). `TaxRule::choose` prefers the NCM rule (`tax_rule.rs:120-125`).
4. **One counter.** `fiscal.profiles.next_number` (`create_fiscal_tables.up.sql:19`). The issue takes it with `UPDATE fiscal.profiles SET next_number = next_number + 1 WHERE company_id = $1 AND next_number = $2` (`fiscal/src/infra/database/invoice_repository.rs:744-753`). The owner can change it until **any** issued note exists (`has_issued`, `invoice_repository.rs:632-640`; `profile/update.rs:123-134`; the upsert's `CASE` in `fiscal_profile_repository.rs:187-193`).
5. **The number is unique across environments.** `invoices_number_key` `(company_id, series, number) WHERE direction = 'issued'` (`create_fiscal_tables.up.sql:117-118`); `number` and `series` are `TEXT` (`:96-97`); the environment lives only in `fiscal.issued_invoices.environment` (`:134`).
6. **One file per kind and note.** `fiscal.invoice_files` primary key `(invoice_id, kind)` (`create_fiscal_tables.up.sql:164-172`, kinds widened in `20261106120000_expand_invoice_files.up.sql:13-30`). Several CC-e per note don't fit.
7. **The engine crate (fiscal-core 0.7.3) has gaps for the CSTs of Q-16:** CST 20, 51 and 90 always write `vBC` = the item's value, ignoring the base reduction (`fiscal-core-0.7.3/src/xml_builder/det/icms_variant.rs:233-249`, `:299-316`, `:375-379`); CST 51 and 90 always write `vICMSOp`, `pDif` and `vICMSDif` as absent (`icms_variant.rs:306-308`, `:382-384`); `Rate` holds hundredths of a percent (`newtypes/monetary.rs:65-76`), `Rate4` ten-thousandths (`:120-132`); IBS/CBS is written only with schema `PL010` (`xml_builder/det/mod.rs:410`), and the default is `PL009` (`types/enums.rs:80-86`). fiscal-sefaz 0.7.1 has `build_cce_request` (`request_builders/eventos.rs:73`, which `assert!`s a non-empty text, `:80`), `build_inutilizacao_request` (`request_builders/autorizacao.rs:190`, which `expect`s a valid UF, `:201`), `parse_inutilizacao_response` (`response_parsers/inutilize.rs`), and the situation query returns the note's `retEvento`s (`response_parsers/consult.rs:93`).
8. **Owner-granted permissions** are one kernel list, `OWNER_GRANTED_PERMISSIONS` (`shared_kernel/src/value_objects/permission.rs:10-14`), enforced on member grants (`party/src/application/usecases/member/mod.rs:47-70`) and refused on integration keys with a message chosen by prefix (`auth/src/enterprise/entities/integration_key.rs:205-215`); a stored key is not re-checked (`restore` calls only `check_permissions`, `:69-71`). `finance`'s test asserts every listed permission is finance's (`finance/src/lib.rs:274-284`).
9. The profile is owner only (`docs/profile-and-certificate.md:69`); fiscal's catalog is `fiscal/src/lib.rs:46-64`.

## Decisions

### D1. The `taxes` format (#142 slice 1, AC-1, AC-2, AC-2a)

**D1.1 Shape.** `taxes` stays a `JSONB` column (now on the version, D2) holding one object. Percentages are JSON **strings** in decimal with a dot (never JSON numbers, so no float ever touches them), from `0` to `100`, with at most the decimals the engine can carry:

```json
{
  "schema": 1,
  "icms": {
    "cst": "51",
    "origin": "0",
    "base_mode": "3",
    "base_reduction": null,
    "rate": "18.00",
    "deferral": "100.0000",
    "relief": null
  },
  "pis":    { "cst": "06", "rate": null },
  "cofins": { "cst": "06", "rate": null },
  "ibs_cbs": {
    "cst": "200",
    "class": "200034",
    "ibs_state_rate": "0.1000",
    "ibs_city_rate": "0.0000",
    "cbs_rate": "0.9000",
    "rate_reduction": "60.0000",
    "deferral": null
  }
}
```

The values above illustrate the format only; tax values are always the accountant's (`docs/tax-rules.md:60`).

| Field | NF-e tag | Format |
|---|---|---|
| `schema` | — | `1`; tells this shape apart from any older JSON (D1.4) |
| `icms.cst` | `CST` | one of `00`, `20`, `40`, `41`, `50`, `51`, `90` (Q-16); any other is `invalid` |
| `icms.origin` | `orig` | one digit `0`-`8` |
| `icms.base_mode` | `modBC` | one digit `0`-`3` |
| `icms.base_reduction` | `pRedBC` | percent, 2 decimals (`Rate`), above 0 and below 100 |
| `icms.rate` | `pICMS` | percent, 2 decimals (`Rate`) |
| `icms.deferral` | `pDif` | percent, 4 decimals, above 0 |
| `icms.relief` | `motDesICMS`, `vICMSDeson`, `indDeduzDeson` | `{ reason, rate, deducted }`: `reason` a code of the layout's list for that CST; `rate` percent, 2 decimals, the rate the relieved ICMS is computed at; `deducted` boolean |
| `pis.cst`, `cofins.cst` | `CST` | one of the sale (output) CSTs `01`, `02`, `04`, `05`, `06`, `07`, `08`, `09`, `49` |
| `pis.rate`, `cofins.rate` | `pPIS`, `pCOFINS` | percent, 4 decimals (`Rate4`) |
| `ibs_cbs` | group `IBSCBS` | `null` or the object; whether it is required waits on A-12 (nfe) (D1.2) |
| `ibs_cbs.cst` | `CST` | 3 digits |
| `ibs_cbs.class` | `cClassTrib` | 6 digits, whose first 3 are the `cst` |
| `ibs_cbs.ibs_state_rate`, `ibs_city_rate`, `cbs_rate` | `pIBSUF`, `pIBSMun`, `pCBS` | percent, 4 decimals |
| `ibs_cbs.rate_reduction` | `gRed/pRedAliq` (the same for the three) | percent, 4 decimals, above 0 and below 100 |
| `ibs_cbs.deferral` | `gDif/pDif` (the same for the three) | percent, 4 decimals, above 0 |

Natureza da operação (`nature`, `natOp`, 60 characters), CFOP (`cfop`, 4 digits) and the legal text (`additional_info`, `infCpl`, 5,000) stay plain columns, as today, now on the version (D2).

**D1.2 Validation** (domain value object `RuleTaxes`, in `enterprise/value_objects/rule_taxes.rs`; `TaxRule`'s `check` calls it). Only the format and the combinations the layout forbids are checked; values are never suggested:

| ICMS CST | `base_mode` | `base_reduction` | `rate` | `deferral` | `relief` |
|---|---|---|---|---|---|
| `00` | required | refused | required | refused | refused |
| `20` | required | required | required | refused | optional, reasons 3, 9, 12 |
| `40`, `41`, `50` | refused | refused | refused | refused | optional, reasons 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 16, 90 |
| `51` | all three of `base_mode`, `rate`, `deferral` together, or none (a CST 51 with only `orig`); `base_reduction` only with them | | | | refused |
| `90` | required when `rate` is given | optional, only with `rate` | optional | optional, only with `rate` | optional, reasons 3, 9, 12 |

The reason lists are copied by the developer from the layout's table (MOC 7.0, `motDesICMS`, with NT 2023.004) and checked in homologation (AC-4). PIS and COFINS: `rate` required for `01` and `02`, refused for `04` to `09`, optional for `49`. IBS/CBS: the three rates together or none (none means the CST carries no `gIBSCBS` group, e.g. immunity); `rate_reduction` and `deferral` only with the rates, never both. **Required or not:** `ibs_cbs` stays optional until A-12 (nfe) answers; if the answer makes it required from a date, the rule "a version in force on or after that date must have `ibs_cbs`" is a code constant added then.

Every refusal is `DomainError::Invalid` with the field's path as `field` (`taxes.icms.rate`, `taxes.ibs_cbs.class`, ...). Message templates, **for the PO to approve**: "Informe {rótulo} para o CST {cst}." · "O CST {cst} não leva {rótulo}." · "{Rótulo}: use um percentual de 0 a 100 com até {n} casas decimais." · "CST do ICMS não aceito. Use 00, 20, 40, 41, 50, 51 ou 90." · "A classificação tributária precisa ter 6 dígitos e começar pelo CST do IBS e da CBS.". A rule is never saved without `taxes` in schema 1 (Q51 stands).

**D1.3 Engine wiring (replaces `nfe_data_pending` as a stub).**
- `NfeItem.taxes` becomes `RuleTaxes` (typed); `NfeDocument` gains `payment: Option<NfePayment { means, description }>` from the profile (D1.5). `PendingData`, `TaxMapping`, `taxes_pending` and the gateway's `pending` field go away (`nfe_xml.rs:139-155`, `fiscal_crate_gateway.rs:34`, `:118`); `build` maps the item's `RuleTaxes` into `InvoiceItemData` itself.
- `nfe_data_pending` stays only for: a rule whose stored `taxes` are not schema 1 (D1.4), and a profile without `payment_means` (AC-2a). Two messages, **for the PO to approve**: "Os tributos da regra fiscal {nome} não estão preenchidos. Peça ao seu contador para preenchê-los." and "Informe no perfil fiscal o meio de pagamento das parcelas.". Still checked by `validate`, before a number is taken.
- Amounts per item, in integer cents, rounded half away from zero: ICMS base = item value, reduced by `base_reduction`; `vICMSOp` = base × rate; CST 51: `vICMSDif` = `vICMSOp` × `deferral`, `vICMS` = `vICMSOp` − `vICMSDif`; others `vICMS` = `vICMSOp`; relief `vICMSDeson` = item value × `relief.rate` − `vICMS`. PIS/COFINS = item value × rate. IBS/CBS base = item value − the item's `vICMS`, `vPIS` and `vCOFINS` (LC 214/2025, art. 12 §2); each amount = base × rate × (1 − `rate_reduction`), with `pAliqEfet`; `deferral` fills `gDif`. Every formula is confirmed against SEFAZ's homologation answer (AC-4) before production; the accountant confirms the relief formula (A-15).
- The builder runs with `schema_version(PL010)` when any item has `ibs_cbs`, `PL009` otherwise.
- `document_sha256` (`docs/issuing.md:58`) gains `tax_rule_version_id` in its input; previews made before the release simply mismatch once (409 `invoice_preview_changed`).
- `tPag` 90 ("sem pagamento") sends `vPag` 0; `tPag` 99 sends `xPag` from `payment_description`.

**D1.4 Old JSON.** `production-data.md` requires the code to keep reading stored JSON. `RuleTaxes::read(&Value)` answers `Filled(..)` for schema 1 and `NotFilled` for any other object; a `NotFilled` rule is listed and shown ("Tributos não preenchidos"), never refused on read, and makes the issue answer `nfe_data_pending`. Saving it requires schema 1.

**D1.5 Payment means (Q-18).** `fiscal.profiles` gains `payment_means TEXT NULL CHECK (payment_means IN ('01','02','15','16','18','20','90','99'))` and `payment_description TEXT NULL CHECK (char_length(payment_description) BETWEEN 2 AND 60)`, plus `CHECK (payment_description IS NULL OR payment_means = '99')`: new nullable columns, additive. The list is the layout's codes that need no card group (dinheiro, cheque, boleto, depósito, transferência, PIX estático, sem pagamento, outros); a card or PIX dinâmico needs the acquirer's group and is added if the accountant asks (A-14). `PATCH /fiscal-profile` takes both (owner only); `99` without a description, or a description with another code, is `invalid`. `GET` and the audit's `profile_json` (`profile/mod.rs:29-45`) carry them; `perfil_fiscal.csv` gets "Meio de pagamento na nota" and "Descrição do meio de pagamento".

**D1.6 The engine crate's gaps (Context 7).** Decision: a **patched fiscal-core**, pinned by `[patch.crates-io]` to an exact git revision of a fork owned by the organization, adding to `InvoiceItemData` `icms_v_bc: Option<Cents>`, `icms_v_icms_op: Option<Cents>`, `icms_p_dif: Option<Rate4>` and `icms_v_icms_dif: Option<Cents>`, used by CST 20, 51 and 90 when set; the same change offered upstream, and the patch dropped when a release carries it. This is a dependency change: QA [Security] and the license gate review it. Rejected: editing the XML text between `build` and `sign` (bypasses the builder's order and escaping, breaks silently on the next crate release); keeping CST 51 without `pDif` (the deferral of corn would not appear on the note). If the fork is refused, CST 20 and 51 with reduction or deferral answer `nfe_not_buildable` until the crate supports them, and the user is told. The calls into fiscal-sefaz that `assert!` or `expect` (Context 7) run only with inputs checked before (a non-empty text, a valid UF), so they never panic.

**D1.7 API.** `POST /tax-rules` and the version routes (D2.5) take `taxes` in the D1.1 shape; the OpenAPI schema describes it as an object (`RuleTaxesDto`), not free JSON. Responses return `taxes` as stored plus `taxes_filled: bool`.

### D2. Rule versions, "vale a partir de" (#143, AC-11..AC-16)

**D2.1 Shape: a table of versions, the rule keeps its identity.** New table `fiscal.tax_rule_versions`; the rule (`fiscal.tax_rules`) keeps its id, name, scope and removal; the content that changes in time (nature, CFOP, taxes, legal text) moves to the version.

Why not "one row of `tax_rules` per version" with the approved swap of `tax_rules_scope_key` to `(scope, valid_from)`: every version would share the rule's name, so `tax_rules_name_key` would need a second swap (not approved); the audit's history and the note's link would follow a different id per version; and removing a rule would mean removing every row. With the table, uniqueness per scope and date holds just the same (one rule per scope, D2.2's index one version per date), **no existing index is dropped or narrowed, and the approved swap is not used** (the approval stays on record, unspent).

```sql
CREATE TABLE fiscal.tax_rule_versions (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  rule_id         UUID NOT NULL REFERENCES fiscal.tax_rules (id),
  valid_from      DATE,                       -- Brasília date; NULL = "desde sempre"
  nature          TEXT NOT NULL,
  cfop            TEXT NOT NULL CHECK (cfop ~ '^[0-9]{4}$'),
  taxes           JSONB NOT NULL CHECK (jsonb_typeof(taxes) = 'object'),
  additional_info TEXT,
  revision        BIGINT NOT NULL DEFAULT 0,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ
);
CREATE UNIQUE INDEX tax_rule_versions_date_key
  ON fiscal.tax_rule_versions (rule_id, valid_from) NULLS NOT DISTINCT WHERE deleted_at IS NULL;
CREATE INDEX tax_rule_versions_company_rule_idx ON fiscal.tax_rule_versions (company_id, rule_id);
```

`fiscal.issued_invoices` gains `tax_rule_version_id UUID NOT NULL REFERENCES fiscal.tax_rule_versions (id)` (filled in the same migration, D2.6). `tax_rule_id` stays.

**D2.2 Choosing (AC-11, AC-13).** The note's date D is the Brasília date of the `now` that `prepare` receives (`today`, `issuing.rs:426-428`). `TaxRuleRepository::of_scope(company, operation, profile, destination, on: D)` returns each rule not removed with its version in force on D:

```sql
SELECT DISTINCT ON (r.id) r.*, v.*
FROM fiscal.tax_rules r
JOIN fiscal.tax_rule_versions v
  ON v.rule_id = r.id AND v.deleted_at IS NULL AND (v.valid_from IS NULL OR v.valid_from <= $5)
WHERE r.company_id = $1 AND r.operation = $2 AND r.profile_id = $3 AND r.destination = $4
  AND r.deleted_at IS NULL
ORDER BY r.id, v.valid_from DESC NULLS LAST
```

Then `TaxRule::choose` as today: among the rules with a version in force, the NCM rule beats the general one; none answers `tax_rule_missing` as today. A retry chooses again by its own date; the processing check of a never-signed note uses the stored `tax_rule_version_id` (in place of `stored_rule`, `check_processing.rs:139`). A version is one period's whole set of taxes (AC-14).

**D2.3 Editing rules (AC-12).**
- Registering a rule creates the rule and its first version; `valid_from` optional (empty = "desde sempre"), and when given, on or after today (Brasília).
- "Nova vigência" creates a version with `valid_from` required, on or after today, different from the rule's other versions. The screen copies the version in force into the form; the backend takes the full content.
- A version **used by a note** (`EXISTS` in `issued_invoices.tax_rule_version_id`) can't change or be removed: 409 `tax_rule_version_in_use`, "Esta vigência já foi usada em nota e não muda. Crie uma nova vigência." (for the PO). An unused version can be edited (its date again on or after today, unless it stays empty) or removed, unless it is the rule's only one (remove the rule instead): 422 `tax_rule_last_version`, "A regra precisa de ao menos uma vigência. Para tirá-la, remova a regra.".
- Race between an edit and an issue: the edit locks the version row (`FOR UPDATE`), checks "not used", writes and bumps `revision`. The issue's `register_issued` transaction reads the version `FOR SHARE` and compares `revision` with the one the note was built from; a difference answers 409 `conflict` with nothing numbered ("A regra fiscal mudou enquanto a nota era emitida. Emita de novo."). So a saved note's version always holds what was sent.
- Why "on or after today": a version dated in the past would change which version was "in force" on days whose notes already used another one. A correction applies from today. **For the PO to confirm** as the reading of AC-12's "later date".
- Removing a rule stays as today (soft delete); its versions stay, readable in "Regras removidas".
- `PATCH /tax-rules/{id}` keeps its fields (no client breaks): `name` and the scope change the rule; `nature`, `cfop`, `taxes` and `additional_info` change **the version in force today**, under the same rules (409 `tax_rule_version_in_use` when it was used).

**D2.4 Audit (feeds AC-9).** Rule actions stay `fiscal.tax_rule.register` / `update` / `remove`; versions write `fiscal.tax_rule.version_register` / `version_update` / `version_remove`, all with `entity = tax_rule` and `entity_id` = the rule's id, `before`/`after` the version's JSON with its `id` and `valid_from`. So one rule's whole history is `(entity, entity_id)`, which `audit.change_records` already indexes. No personal fields.

**D2.5 API.**
- `GET /tax-rules` and `/tax-rules/{id}`: the rule with `current_version` (in force today, or `null`) and `next_change_on` (the earliest later `valid_from`, for "Muda em {data}", AC-15). The rule's former top-level `nature`, `cfop`, `taxes`, `additional_info` stay in the response, from `current_version`, for compatibility.
- `GET /tax-rules/{id}/versions` (owner or `tax_rule:read`), `POST /tax-rules/{id}/versions` (owner or `tax_rule:create`), `PATCH /tax-rules/{id}/versions/{version_id}` (`tax_rule:update`), `DELETE /tax-rules/{id}/versions/{version_id}` (`tax_rule:delete`).
- `GET /tax-rules/{id}/history` (owner or `tax_rule:read`, removed rules included, AC-9, AC-10), newest first, paged: through a fiscal port `TaxRuleHistory` that `app` implements with a new audit public query `entity_changes(company_id, entity, entity_id, action_prefix, page)` (`entity = 'tax_rule'`, prefix `fiscal.tax_rule.`), with `actor_name` and the assistant mark. It never opens the company audit to the reader. The frontend computes the field diffs with pt-BR labels.
- Data export: `regras_fiscais.csv` keeps one row per rule (content from the version in force on the export date); new `vigencias_das_regras_fiscais.csv`, one row per version with "Vale a partir de" (empty = "desde sempre").

**D2.6 Migration T1 (additive; no user approval needed).** One migration, transactional:
1. `SET LOCAL lock_timeout = '5s'`; create the table and its indexes (D2.1).
2. Copy every rule into its first version: `INSERT ... SELECT id, company_id, id, NULL, nature, cfop, taxes, additional_info, 0, created_at, NULL FROM fiscal.tax_rules` (the first version **reuses the rule's id**, so the copy is checkable).
3. `ALTER TABLE fiscal.issued_invoices ADD COLUMN tax_rule_version_id UUID REFERENCES fiscal.tax_rule_versions (id)`; `UPDATE ... SET tax_rule_version_id = tax_rule_id`; then `SET NOT NULL` (a new column filled in the same migration, `production-data.md:9`).
4. A `DO` block raises when the count of versions differs from the count of rules, or any note has `tax_rule_version_id <> tax_rule_id` (`production-data.md:13`).
5. `ALTER TABLE fiscal.tax_rules ALTER COLUMN nature DROP NOT NULL, ALTER COLUMN cfop DROP NOT NULL, ALTER COLUMN taxes DROP NOT NULL` (widening). The code stops writing them; existing rows keep their values. Dropping those columns is a later contract release, with the user's approval.
- Down (development only): drop the column of step 3, drop the table, set the `NOT NULL`s back (fails if a rule was registered after the up).
- Before release: run `docs/ops/checks/tax-rule-versions.sql` (read-only) on production. Expected: no rule or a handful; "must be 0" lines at 0.
- `CONCURRENTLY`: not used. `fiscal.tax_rules` and `fiscal.issued_invoices` are not among the large tables of `production-data.md:14` and hold at most a few thousand rows; a transactional migration keeps the copy, the check and the constraint atomic.

### D3. One next number per environment (#17 slice 0, AC-18..AC-23)

**D3.1 The counter (additive).** `fiscal.profiles` gains `next_production_number BIGINT NOT NULL DEFAULT 1 CHECK (next_production_number BETWEEN 1 AND 999999999)`. The existing `next_number` **is** the homologation counter from now on (AC-22: every note issued so far was built for homologation, which the check confirms); no column is renamed (`production-data.md:8`). In code: `FiscalProfile.next_numbers: { homologation, production }`, `issued_number(environment)`; the counter is of the profile's current series, as today.
- `register_issued` runs one of two static statements by the note's environment (`... SET next_number = next_number + 1 WHERE company_id = $1 AND next_number = $2` or the same on `next_production_number`), keeping the 3 tries of today.
- `next_number_locked` becomes per environment: `has_issued(company_id, environment)` joins `issued_invoices`; the upsert's `CASE` (`fiscal_profile_repository.rs:187-193`) becomes one `CASE` per column, each with its environment.
- API: `GET`/`PATCH /fiscal-profile` carry `next_homologation_number` and `next_production_number`; `next_number` leaves the API in the same release (the owner's screen is its only writer; OpenAPI and `schema.ts` are regenerated together). The switch to production shows `next_production_number` before confirming (AC-21: frontend reads the profile).
- Audit `profile_json` and `perfil_fiscal.csv` carry both ("Próximo número (homologação)", "Próximo número (produção)", AC-23).

**D3.2 The note's environment on `fiscal.invoices`.** The unique index can only use columns of one table, so `fiscal.invoices` gains `environment TEXT NULL CHECK (environment IN ('homologation', 'production'))`, written by `insert_invoice` for issued notes together with `issued_invoices.environment` (a note's environment never changes). Received notes leave it `NULL`.

**D3.3 The unique index per environment — needs the user's approval.** Replace `invoices_number_key` `(company_id, series, number) WHERE direction = 'issued'` with `invoices_environment_number_key` `(company_id, environment, series, number) WHERE direction = 'issued'`. Dropping an index, and adding a `CHECK` and a unique index over existing rows, need the user's explicit approval (`production-data.md:10`). The new key is looser than the old: every set of rows the old allows, the new allows, so it can't fail where the old held; the risk is only the window and the `NULL` environment, both closed below.

**D3.4 Migrations.**
- **N1 (additive, no approval).** `SET LOCAL lock_timeout = '5s'`; a `DO` block raises `'AC-22: production notes exist; the release stops and the Maestro asks the user'` when any `issued_invoices.environment = 'production'` exists; add `next_production_number` (D3.1); add `invoices.environment` (D3.2); `UPDATE fiscal.invoices i SET environment = s.environment FROM fiscal.issued_invoices s WHERE s.invoice_id = i.id`; a `DO` block raises when the issued notes and the issued notes with an environment differ in count. Down: drop both columns.
- **N2 (needs the user's approval).** One transactional migration, in this order:
  1. `SET LOCAL lock_timeout = '5s'`;
  2. `DO` guard: raise when any issued note has `environment IS NULL`, when any differs from its `issued_invoices.environment`, when any received note has one, or when two issued notes share `(company_id, environment, series, number)`;
  3. `ALTER TABLE fiscal.invoices ADD CONSTRAINT invoices_issued_environment CHECK ((direction = 'issued') = (environment IS NOT NULL))`;
  4. `CREATE UNIQUE INDEX invoices_environment_number_key ON fiscal.invoices (company_id, environment, series, number) WHERE direction = 'issued'`;
  5. `DROP INDEX fiscal.invoices_number_key`.
  The new index exists before the old one goes, in one transaction, so there is no moment without a unique number. Down (development only): a guard raising when two issued notes share `(company_id, series, number)` across environments, then recreate `invoices_number_key`, drop the new index and the check.
- **`CONCURRENTLY`: not used**, because `fiscal.invoices` is not one of the large tables (`production-data.md:14`), holds no issued note today (Context 1), and the build takes milliseconds under the 5-second `lock_timeout`; a concurrent build would split the swap into separate non-atomic migrations. If the DBA measures otherwise, the plan becomes three migrations: N2a with steps 2-3 (`CHECK ... NOT VALID`, then `VALIDATE CONSTRAINT`), N2b `-- no-transaction` with only `CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS invoices_environment_number_key ...`, N2c `-- no-transaction` with only `DROP INDEX CONCURRENTLY IF EXISTS fiscal.invoices_number_key`, then the invalid-index check of `production-data.md:15`.

**D3.5 Read-only pre-check:** `docs/ops/checks/nfe-numbering-per-environment.sql`, run before N1 and again before N2. It counts notes per company, series and environment (by status, with lowest and highest numbers), and flags with counts that must be 0: production notes (AC-22), issued notes without an issue row, issue rows on received notes, numbers outside 1..999,999,999, the same series and number in both environments, duplicates under the new key, and homologation counters at or below an issued number. It shows internal ids and counts only (no names, documents, keys, recipients or amounts), in a `READ ONLY` transaction ending with `ROLLBACK`.

**D3.6 Without N2's approval.** N1 and the counters can ship, but a production note whose number equals a homologation note's of the same series is refused by the old index. The profile would then have to refuse a production counter at or below the highest homologation number of the series (a new error, `next_number_taken`), or the company would use another series in production. AC-19 is not met until N2.

### D4. CC-e and inutilização tables (#16, #17 slice 1)

**D4.1 Correction letters.**

```sql
CREATE TABLE fiscal.invoice_corrections (
  id            UUID PRIMARY KEY,
  invoice_id    UUID NOT NULL REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
  company_id    UUID NOT NULL,
  sequence      SMALLINT NOT NULL CHECK (sequence BETWEEN 1 AND 20),
  status        TEXT NOT NULL CHECK (status IN ('sending', 'registered', 'rejected')),
  text          TEXT NOT NULL CHECK (char_length(text) BETWEEN 15 AND 1000),
  environment   TEXT NOT NULL CHECK (environment IN ('homologation', 'production')),
  sent_by       UUID,
  sent_at       TIMESTAMPTZ NOT NULL,
  attempts      SMALLINT NOT NULL DEFAULT 1,
  code          TEXT,
  message       TEXT,
  protocol      TEXT,
  registered_at TIMESTAMPTZ,
  CONSTRAINT invoice_corrections_registered CHECK ((status = 'registered') = (protocol IS NOT NULL))
);
CREATE UNIQUE INDEX invoice_corrections_sequence_key
  ON fiscal.invoice_corrections (invoice_id, sequence) WHERE status <> 'rejected';
CREATE UNIQUE INDEX invoice_corrections_one_sending
  ON fiscal.invoice_corrections (invoice_id) WHERE status = 'sending';
CREATE INDEX invoice_corrections_sending_idx
  ON fiscal.invoice_corrections (sent_at) WHERE status = 'sending';

CREATE TABLE fiscal.invoice_correction_files (
  correction_id UUID NOT NULL REFERENCES fiscal.invoice_corrections (id) ON DELETE CASCADE,
  kind          TEXT NOT NULL CHECK (kind IN ('signed_event_xml', 'event_xml')),
  content_type  TEXT NOT NULL,
  size          BIGINT NOT NULL CHECK (size >= 0),
  sha256        TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  content       BYTEA NOT NULL,
  PRIMARY KEY (correction_id, kind)
);
```

- **Sequence (AC-7, AC-9):** taken in the transaction that inserts the letter `sending`, under the note's row lock (`SELECT ... FROM fiscal.invoices WHERE id = $1 FOR UPDATE`): 1 + the highest sequence among the note's letters not `rejected`. A rejected letter's sequence was never registered at SEFAZ, so it is used again; the limit counts letters not rejected (a 21st answers `correction_limit_reached`). The partial unique index keeps one `sending` per note (`correction_pending`).
- **The signed event XML is stored at the `sending` insert**, so every resend is the same bytes (same `dhEvento`, sequence and text).
- **Lost answer (AC-10):** every 5 minutes the check takes letters `sending` for more than 3 minutes: it queries the note by its key (situation query); a `retEvento` with `tpEvento` 110110, this `nSeqEvento` and cStat 135 or 136 makes the letter `registered`, and the stored `procEventoNFe` is assembled from the stored signed event plus that `retEvento`; without it, the stored signed event is sent again (`attempts` + 1). A cStat 573 (duplicate event) on a resend is never taken as registered: the next run queries again. A failed query leaves it `sending`.
- The note's status doesn't change; the letter publishes **no** `FiscalNoteChanged` (finance's projection doesn't change, ADR 0016 D6).
- AC-3 (the #94 mark) applies once #94 is built; until then there is no mark to check.
- **Export:** `cartas_de_correcao.csv` on page 1; each registered letter's `event_xml` with its note. A letter's event XML is under 8 KB (1,000 characters of text plus the signature), so 20 of them stay within the note's fixed 400 KB weight with the authorized XML, the DANFE and the cancellation; the weight doesn't change, and edges don't move (`docs/integration.md:25-26`).

**D4.2 Number voidings.**

```sql
CREATE TABLE fiscal.number_voidings (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  environment   TEXT NOT NULL CHECK (environment IN ('homologation', 'production')),
  series        INTEGER NOT NULL CHECK (series BETWEEN 1 AND 999),
  first_number  BIGINT NOT NULL CHECK (first_number BETWEEN 1 AND 999999999),
  last_number   BIGINT NOT NULL CHECK (last_number BETWEEN 1 AND 999999999),
  year          SMALLINT NOT NULL CHECK (year BETWEEN 0 AND 99),
  reason        TEXT NOT NULL CHECK (char_length(reason) BETWEEN 15 AND 255),
  status        TEXT NOT NULL CHECK (status IN ('sending', 'registered', 'rejected', 'confirmed_without_protocol')),
  requested_by  UUID,
  requested_at  TIMESTAMPTZ NOT NULL,
  attempts      SMALLINT NOT NULL DEFAULT 1,
  code          TEXT,
  message       TEXT,
  protocol      TEXT,
  registered_at TIMESTAMPTZ,
  CONSTRAINT number_voidings_range CHECK (first_number <= last_number),
  CONSTRAINT number_voidings_registered CHECK ((status = 'registered') = (protocol IS NOT NULL))
);
CREATE INDEX number_voidings_range_idx
  ON fiscal.number_voidings (company_id, environment, series, first_number);
CREATE INDEX number_voidings_sending_idx
  ON fiscal.number_voidings (requested_at) WHERE status = 'sending';

CREATE TABLE fiscal.number_voiding_files (
  voiding_id    UUID NOT NULL REFERENCES fiscal.number_voidings (id) ON DELETE CASCADE,
  kind          TEXT NOT NULL CHECK (kind IN ('signed_xml', 'voiding_xml')),
  content_type  TEXT NOT NULL,
  size          BIGINT NOT NULL CHECK (size >= 0),
  sha256        TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  content       BYTEA NOT NULL,
  PRIMARY KEY (voiding_id, kind)
);
```

- **Overlap (AC-5) without an extension:** the insert transaction locks the profile row (`SELECT ... FROM fiscal.profiles WHERE company_id = $1 FOR UPDATE`, the row that already serializes numbering), then checks overlaps with voidings `sending`, `registered` or `confirmed_without_protocol` of the same environment and series, and AC-3/AC-4 against the notes and the counter **of the same environment**. An `EXCLUDE` constraint would need `btree_gist`, a new extension: rejected.
- `issued_invoices.status` gets `voided` (`CHECK` widened with a guard, as `expand_invoice_files.up.sql:3-30` did). A registered voiding sets each `rejected` note of its environment, series and range to `voided` in the same transaction.
- **Lost answer (AC-8).** SEFAZ has no status query for a voiding. The signed request is stored at the `sending` insert, with its `year` fixed then (the request's `Id` holds the year, so a resend in January keeps December's). After 3 minutes the check **sends the same signed bytes again**:
  - cStat 102: `registered` with the protocol; `voiding_xml` (`procInutNFe`) is the stored request plus the answer.
  - cStat 563 (a request for this same range already exists): SEFAZ confirms the range is voided, but its answer has no protocol, so the request becomes **`confirmed_without_protocol`** — never `registered` without SEFAZ's protocol. It counts as voided for overlaps and for the list of slice 2, and turns the range's rejected notes `voided`. Shown as "Inutilizada na SEFAZ, sem protocolo" with "O protocolo não voltou da SEFAZ. Peça ao seu contador para obtê-lo no portal da SEFAZ." (**new state and texts for the PO and the user**).
  - cStat 256 (a number of the range is already voided) or any other refusal: `rejected` with SEFAZ's message, because it may come from a voiding made outside the system over part of the range.
  - unavailable or no answer: stays `sending`, tried again on the next run.
  The codes are the MOC's; slice 1's homologation tests send a voiding, drop the answer on purpose, and record what the resend answers, before production.
- **Export:** `inutilizacoes.csv` on page 1. Voidings are paged in one stream with the notes, by `created_at, id`, each with a fixed weight of 16 KB, so an item added at the end moves no earlier edge.

### D5. The "Contador" shortcut (#142 slice 2, Q-13..Q-15)

- **No new role.** The members screen (frontend, `party`'s member form) gets a "Contador" button when adding or editing a `Restricted` member. It ticks exactly `tax_rule:read`, `tax_rule:create`, `tax_rule:update`, `tax_profile:read`, `tax_profile:create`, `tax_profile:update`, `product_tax:read`, `product_tax:update` and `fiscal_profile:read`, stored as plain permissions (AC-5). The set is a frontend constant; the backend doesn't know it. Since it holds owner-granted permissions, the button is shown only to an owner.
- **`fiscal_profile:read` is new** (AC-7): added to fiscal's `PERMISSIONS` (`fiscal/src/lib.rs:46-64`) and its test; `GET /fiscal-profile` becomes owner or `fiscal_profile:read`; `PATCH`, the certificate and the environment stay owner only. The response is unchanged (the certificate's owner and expiry, never the file). For Security: the response carries the company's document and the certificate holder's name, which are personal data when the company is a person (CPF); Q-14 grants them to the accountant as the company's operator.
- **Owner-only grant (Q-15, AC-8):** `tax_rule:create`, `tax_rule:update` and `tax_rule:delete` join `OWNER_GRANTED_PERMISSIONS` (`shared_kernel/.../permission.rs:10-14`); `party`'s `ensure_can_grant` already enforces the list (`member/mod.rs:47-70`), and removing stays open; members who already hold them keep them.
- **Side effects of using that list:** (a) integration keys can no longer get them (`integration_key.rs:205-215` refuses the whole list); a key that already has them keeps them (`restore`, `:69-71`). Accepted: a program changing every note's taxes is the same risk Q-15 closes. The message chooser needs a third branch: "Chaves de integração não alteram regras fiscais." (**for the PO**). (b) `finance`'s test that every listed permission is finance's (`finance/src/lib.rs:274-284`) filters to its own prefixes, and fiscal gets the twin test.
- Shared files: `shared_kernel` and `finance/src/lib.rs` go to one backend integration task; `auth` to its owner; the members screen to the frontend owner of `party`.

### D6. Slices

Production issuing needs **P1, P2 and P3**, plus the accountant's values (Part A, A-8, A-14, A-15) and the homologation run of AC-4.

| Slice | Scope | Size | Migrations | Gates | Production prerequisite |
|---|---|---|---|---|---|
| **P1** | #17 slice 0: counters per environment, API, lock per environment, audit, export (D3) | M | N1 (additive); **N2 (needs approval)** | DBA (N1, N2, pre-check run), Code Reviewer, backend-qa, frontend-qa (profile counters, switch dialog) | **yes** (N2 or the D3.6 fallback) |
| **P2** | #142 slice 1: `RuleTaxes`, engine wiring, payment means, fiscal-core patch (D1); `tax-rule-form.md` by ux-ui-designer | L | profile payment columns (additive) | QA [Security] (dependency, license gate), DBA (light), Code Reviewer, backend-qa + homologation AC-4 | **yes** |
| **P3** | #143: versions, choosing by date, version routes, audit, export (D2) | L | T1 (additive) | DBA (T1, pre-check run), Code Reviewer, backend-qa, frontend-qa (grid, "Muda em", "Nova vigência") | **yes** (CBS 2027) |
| A1 | #142 slice 2: `fiscal_profile:read`, owner-granted list, key message, "Contador" (D5) | S + S | none | **QA [Security]** (authorization), Code Reviewer, backend-qa, frontend-qa | no (lets the accountant fill the grid himself) |
| A2 | #142 slice 3: history route and audit query (D2.5) | S-M | none | QA [Security] (audit read), Code Reviewer, QA | no |
| C1 | #16 slice 1: CC-e (D4.1), check job, export, MCP `write_s` | L | corrections tables | DBA, QA [Security] (SEFAZ parsing, assistant), Integration & E2E (assistant), Code Reviewer | no |
| V1 | #17 slice 1: voidings (D4.2), `voided` status, check job, export, MCP | L | voiding tables, status `CHECK` widened | same as C1 | no |
| later | #17 slice 2, #16 slice 2 (PDF), #18 slice 1 (no accountant dependency), #18 slice 2 (waits A-6, A-7) | — | — | — | no |

**Order and parallelism** (at most 4 code writers): wave 1 runs **P1**, **P2** and **A1** together (disjoint files: profile and numbering; gateway and rule taxes; permissions and the members screen) and **C1** (new tables and usecases only). **P3** starts when P2 is integrated (both touch `tax_rule` and the engine). **V1** starts after P1 (it reads the counters per environment). **A2** after P3 (it reads the version actions). Migration timestamps follow integration order: N1, payment columns, T1, corrections, voidings, then N2 once approved. Each slice's developer moves its rules into the fiscal topic files (`docs/tax-rules.md`, `profile-and-certificate.md`, `issuing.md`, `invoices.md`, `integration.md`), `fiscal/CLAUDE.md`'s permissions, `auth/docs/integration-keys.md`, and takes the decided items off `docs/pending.md`.

## Consequences

- Production issuing has a defined path: taxes in a checked shape, versions dated by the accountant, and numbering that doesn't carry homologation's numbers into production.
- The approved tax-rule index swap is not used; nothing in `fiscal.tax_rules` is dropped or narrowed in this release. Three legacy columns of `fiscal.tax_rules` stay until a contract release.
- A forked fiscal-core is a maintenance cost until upstream releases the fields.
- Integration keys lose the ability to receive tax-rule writes.

## Open items

- **User:** approve N2 (the invoice-number index swap, D3.3-D3.4), or choose the D3.6 fallback.
- **PO (texts and readings):** the D1.2 message templates; the two `nfe_data_pending` texts (D1.3); `tax_rule_version_in_use`, `tax_rule_last_version` and the issue's conflict text (D2.3); "on or after today" as AC-12's "later date" (D2.3); the integration-key text (D5); the state `confirmed_without_protocol` and its texts (D4.2).
- **Accountant:** A-12 (whether IBS/CBS is required, and from when), A-14 (payment means), A-15 (regime and the relief formula), A-8 (production counter).
- **Homologation (before production):** the D1.3 formulas against SEFAZ's answers; the relief reason lists; the voiding resend codes (D4.2).
