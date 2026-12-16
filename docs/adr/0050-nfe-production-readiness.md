# ADR 0050: NF-e ready for production (taxes, rule versions, numbering per environment), CC-e and inutilização tables

**Status:** **proposed (2026-12-16, America/Sao_Paulo)**, Software Architect. Track **Full** (migrations, permissions, the fiscal engine, a dependency). Reviews needed: Database Architect (D2, D3, D4), QA [Security] (D1.6 dependency, D5 permissions, D4 SEFAZ parsing), Code Reviewer on each slice.
**Design reviews (2026-12-16, folded in this revision):** Database Architect: approved with required changes R1–R19, all folded; second review approved at `bf9d1deb` with F-a, F-b and nits, folded; each is marked "(R*n*)" where it applies. QA [Security]: changes required F1–F10, all folded, then approved at `bf9d1deb`, and again at `1a82375e` with conditions L1–L6, folded; each is marked "(F*n*)". See the review record at the end.
**User decisions (2026-12-16, `docs/delivery/decisions.md` on `agent/delivery-1210`):** Q-5, Q-13 to Q-19 (nfe). **The unique-index swap for tax rules is approved (Q-17)**; D2 does not need it (see D2.1). **The invoice-number index swap of D3.3 (N2) is approved** (user, 2026-12-16, option (a): one counter per environment; notes already issued are never renumbered). Decision 21 (b): the patched fiscal-core is a copy inside this repository (D1.6). Decisions 22 and 23 (b): the fiscal owner-granted list and the removal of those permissions from integration keys (D5).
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
| `icms.base_reduction` | `pRedBC` | percent, 2 decimals (`Rate`), above 0 and below 100; goes to the crate's existing `InvoiceItemData::icms_red_bc` (`pRedBC`), and the engine also computes from it the reduced base sent in the new `icms_v_bc` (D1.6) |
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
- `nfe_data_pending` stays only for: a rule whose stored `taxes` read as `NotFilled` (D1.4), and a profile without `payment_means` (AC-2a). Two messages, **for the PO to approve**: "Os tributos da regra fiscal {nome} não estão preenchidos. Peça ao seu contador para preenchê-los." and "Informe no perfil fiscal o meio de pagamento das parcelas.". Still checked by `validate`, before a number is taken.
- Amounts per item, in integer cents, rounded half away from zero: ICMS base = item value, reduced by `base_reduction`; `vICMSOp` = base × rate; CST 51: `vICMSDif` = `vICMSOp` × `deferral`, `vICMS` = `vICMSOp` − `vICMSDif`; others `vICMS` = `vICMSOp`; relief `vICMSDeson` = item value × `relief.rate` − `vICMS`. PIS/COFINS = item value × rate. IBS/CBS base = item value − the item's `vICMS`, `vPIS` and `vCOFINS` (LC 214/2025, art. 12 §2); each amount = base × rate × (1 − `rate_reduction`), with `pAliqEfet`; `deferral` fills `gDif`. Every formula is confirmed against SEFAZ's homologation answer (AC-4) before production; the accountant confirms the relief formula (A-15).
- The builder runs with `schema_version(PL010)` when any item has `ibs_cbs`, `PL009` otherwise.
- `document_sha256` (`docs/issuing.md:58`) gains `tax_rule_version_id` in its input; previews made before the release simply mismatch once (409 `invoice_preview_changed`).
- `tPag` 90 ("sem pagamento") sends `vPag` 0; `tPag` 99 sends `xPag` from `payment_description`.

**D1.4 Old JSON.** `production-data.md` requires the code to keep reading stored JSON. `RuleTaxes::read(&Value)` answers `Filled(..)` only for an object that says `"schema": 1` **and** passes every check of D1.2, and `NotFilled` for anything else, including an object that says `"schema": 1` but fails a check (R1). Reading never answers a decode error and never fails a get or a list; `restore` keeps the stored JSON as it is. A `NotFilled` rule is listed and shown ("Tributos não preenchidos"), never refused on read, and makes the issue answer `nfe_data_pending`. Saving it requires schema 1.

**D1.5 Payment means (Q-18).** Two new nullable columns, additive, with their named checks in the same `ALTER TABLE` (R2):

```sql
SET LOCAL lock_timeout = '5s';
ALTER TABLE fiscal.profiles
  ADD COLUMN payment_means TEXT NULL
    CONSTRAINT profiles_payment_means_check
    CHECK (payment_means IN ('01', '02', '15', '16', '18', '20', '90', '99')),
  ADD COLUMN payment_description TEXT NULL
    CONSTRAINT profiles_payment_description_check
    CHECK (char_length(payment_description) BETWEEN 2 AND 60),
  ADD CONSTRAINT profiles_payment_description_only_99
    CHECK ((payment_means IS NOT DISTINCT FROM '99') = (payment_description IS NOT NULL));
```

Every existing row has both `NULL`, which every check accepts. The list is the layout's codes that need no card group (dinheiro, cheque, boleto, depósito, transferência, PIX estático, sem pagamento, outros); a card or PIX dinâmico needs the acquirer's group and is added if the accountant asks (A-14). `PATCH /fiscal-profile` takes both (owner only); `99` without a description, or a description with another code, is `invalid`. `GET` and the audit's `profile_json` (`profile/mod.rs:29-45`) carry them; `perfil_fiscal.csv` gets "Meio de pagamento na nota" and "Descrição do meio de pagamento".

**D1.6 The engine crate's gaps (Context 7): a vendored copy of fiscal-core (user decision 21 (b), 2026-12-16).**

**What changes, checked against fiscal-core 0.7.3 (user condition 1): four fields, solving two problems, plus one call that needs no crate change.**

| Problem | Today in the crate | Field added to `InvoiceItemData` (`types/item.rs`) | Used by (`xml_builder/det/icms_variant.rs`) |
|---|---|---|---|
| 1. **Reduced base** | CST 20, 51 and 90 write `vBC` = `item.total_price`, ignoring `pRedBC` (`icms_variant.rs:240`, `:304`, `:378`) | `icms_v_bc: Option<Cents>`: the base after the reduction | CST 20 (`:233-249`), 51 (`:299-316`), 90 (`:375-379`): `vBC` = `icms_v_bc` when set, else today's value |
| 2. **Deferral** | CST 51 and 90 write `vICMSOp`, `pDif`, `vICMSDif` as `None` (`:306-308`, `:382-384`) | `icms_v_icms_op: Option<Cents>`, `icms_p_dif: Option<Rate4>`, `icms_v_icms_dif: Option<Cents>` | CST 51 and 90: those three tags from the fields when set, else `None` as today |
| IBS/CBS (not a crate change) | the item already takes `ibs_cbs: Option<IbsCbsData>` (`types/item.rs:226`), written only with schema `PL010` (`xml_builder/det/mod.rs:410`); the default is `PL009` (`types/enums.rs:80-86`) | none | our gateway calls the existing `InvoiceBuilder::schema_version(SchemaVersion::PL010)` (`xml_builder/builder.rs:212`) when any item has `ibs_cbs` (D1.3) |

**`pRedBC` is already written by the crate: no fifth field (checked 2026-12-16 at the coordinator's request).**
- The item has a public, settable field `icms_red_bc: Option<Rate>`, documented as "ICMS base reduction rate (`pRedBC`)" (`types/item.rs:98-99`), with the builder method `icms_red_bc(v: Rate)` (`types/item.rs:482-485`).
- `icms_variant.rs` passes it to the three CSTs: CST 20 `p_red_bc: item.icms_red_bc.unwrap_or(Rate(0))` (`:239`), CST 51 `p_red_bc: item.icms_red_bc` (`:302`), CST 90 `p_red_bc: item.icms_red_bc` (`:379`).
- The XML writer emits the tag: CST 20 always (`tax_icms/cst_xml.rs:202`, inside the `Cst20` arm that starts at `:177`), CST 51 when set (`:330`, `optional_field`, arm at `:305`), CST 90 when set (`:560`, arm at `:513`). This matches the layout: required on 20, optional on 51 and 90.
- Precision: `Rate` holds hundredths of a percent and is written with 4 decimals (`fc4`, `tax_icms/mod.rs:45-47`, through `format_utils.rs:104`), so `pRedBC` carries at most 2 significant decimals (e.g. `33.33` is written `33.3300`). The layout allows up to 4. D1.1 already limits `base_reduction` to 2 decimals. If the accountant needs 4 (e.g. `33.3333`), that becomes a crate change of its own, with a new review.
- What is missing is only the base computed with that reduction (`vBC`, problem 1 above). So the field list stays at **four**, and the vendored diff stays within `types/item.rs` and `icms_variant.rs`.
- The engine sets `icms_red_bc` from `icms.base_reduction` and sets `icms_v_bc` to the reduced base, for CST 20 (always, since D1.2 requires the reduction) and for 51 and 90 when the rule has a reduction.

**Where and how.**
- The copy lives at **`backend/vendor/fiscal-core/`**: upstream's published 0.7.3 source (the crates.io package, checksum `8e1e6157…3d66` in `Cargo.lock`), plus only the four fields above and their use in `icms_variant.rs`. Cargo uses it through `[patch.crates-io] fiscal-core = { path = "vendor/fiscal-core" }` in `backend/Cargo.toml` (a shared file: the integration task applies it). It is a path dependency, so no `allow-git` entry is needed.
- It keeps upstream's MIT license and copyright. The published 0.7.3 package has no `LICENSE` file (its `Cargo.toml` says `license = "MIT"`, repository `https://github.com/JoaoHenriqueBarbosa/fiscal-rs`), so the `LICENSE` is copied from that repository at the `v0.7.3` tag. A `README.md` in the folder states the origin: the crate, the version 0.7.3, the crates.io checksum, the upstream URL and tag, and the exact diff applied.
- **How `UPSTREAM.sha256` is made (L1).** Download `fiscal-core-0.7.3.crate` from crates.io (`https://static.crates.io/crates/fiscal-core/fiscal-core-0.7.3.crate`); check that its SHA-256 equals the crates.io checksum recorded in `Cargo.lock` (`8e1e6157ed6c0bc1773ddf6216ee8c509133f10337504530b362a3d81dbc3d66`), and stop if it differs; extract it into an empty folder; hash every file (`sha256sum`, paths relative to the package root, sorted). The PR records these commands and their output, and QA [Security] and the Code Reviewer repeat them and compare.
- **Not a workspace member (L2).** `backend/Cargo.toml`'s `[workspace]` gets `exclude = ["vendor/fiscal-core"]`, so the copy is built only as the patched dependency, never as a member (no `cargo test --workspace`, clippy or fmt run over it).
- **Integrity test.** `backend/vendor/fiscal-core/UPSTREAM.sha256` lists the SHA-256 of every file of the published 0.7.3 package that the copy leaves unchanged. A test (in the fiscal crate's tests, run by `cargo test -p fiscal`) checks every listed file against its hash, and checks that the only files not listed are `src/types/item.rs`, `src/xml_builder/det/icms_variant.rs`, `LICENSE`, `README.md` and `UPSTREAM.sha256`. `pRedBC` needs no change (above), so `tax_icms/cst_xml.rs` stays unchanged and in the list. The PR also carries the diff of those two source files against the published 0.7.3, and QA [Security] and the Code Reviewer review it.
- **Gates.** The license gate classifies the copy as MIT. `cargo deny` and `cargo audit` pass. The PR shows `cargo deny list` with `fiscal-core` as MIT (L3).
- **Version (L3).** The copy keeps `version = "0.7.3"` in its `Cargo.toml`, so advisories against fiscal-core 0.7.3 still match it.
- **Upstream.** The same change is offered upstream in a PR opened in the same slice. A follow-up item drops the copy, and the `[patch]`, when a release carries the fields. Until then, the same follow-up holds a **monthly check** (L3, as the user defined it on 2026-12-16), because an advisory fixed upstream would need porting into the copy by hand, with a new review:
  - **When:** on the first working day of each month, starting the month after the copy reaches `main`.
  - **Who:** the Maestro starts a read-only QA [Security] agent.
  - **What the agent does:**
    - checks the RustSec advisory database and GitHub's advisories for `fiscal-core` and the `fiscal-rs` repository;
    - compares the vendored copy with upstream's latest release; if a release carries the four fields, it reports so and the Maestro opens the task to drop the copy and the `[patch]`;
    - reruns the checksum test (`UPSTREAM.sha256`).
  - **Where it is recorded:** `docs/delivery/log/<YYYY-MM-DD>-fiscal-core-monthly.md`, with the date, the versions checked (the copy's and upstream's latest), the advisories found (or "none") and the action taken; and a one-line summary on `docs/delivery/board.md`.
  - An advisory that affects the copy goes to the user as a finding, and its fix is a new reviewed change to the copy.
- **No other change** to the copy without a new review by QA [Security] and the Code Reviewer.
- **Release gate (user condition 3).** Before production, one note authorized by SEFAZ in homologation for each change: (1) CST 20 with a reduced base, whose XML carries `pRedBC` and the reduced `vBC`; (2) CST 51 with deferral (`vICMSOp`, `pDif`, `vICMSDif`), and with a base reduction if the accountant's grid has one (`pRedBC` and the reduced `vBC`); (3) a note carrying the IBS/CBS group (schema `PL010`). Each authorized XML is kept as the gate's evidence in the slice's delivery log entry. Production issuing stays off until the three pass.
- **Fallback.** If the copy is not accepted, CST 20 and 51 with a reduction or a deferral answer `nfe_not_buildable` until a crate release supports them, and the user is told.

Rejected: editing the XML text between `build` and `sign` (it bypasses the builder's order and escaping, and breaks silently on the next crate release); keeping CST 51 without `pDif` (the deferral of corn would not appear on the note); a fork in a separate repository (the user chose the copy, 21 (b)). The calls into fiscal-sefaz that `assert!` or `expect` (Context 7) run only with inputs checked before (a non-empty text, a valid UF), so they never panic.

**D1.7 API.** `POST /tax-rules` and the version routes (D2.5) take `taxes` in the D1.1 shape; the OpenAPI schema describes it as an object (`RuleTaxesDto`), not free JSON. `RuleTaxes` and every nested struct (`icms`, `relief`, `pis`, `cofins`, `ibs_cbs`) are `#[serde(deny_unknown_fields)]`, so an unknown key at any level answers `invalid` on save; the 16 KB limit of `MAX_TAXES_BYTES` (`tax_rule.rs:11`) stays, checked before parsing (F10). Reading stored JSON doesn't use `deny_unknown_fields` to refuse anything: an object it can't read is `NotFilled` (D1.4). Responses return `taxes` as stored plus `taxes_filled: bool`.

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
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ,
  CONSTRAINT tax_rule_versions_id_rule_key UNIQUE (id, rule_id)
);
CREATE UNIQUE INDEX tax_rule_versions_date_key
  ON fiscal.tax_rule_versions (rule_id, valid_from) NULLS NOT DISTINCT WHERE deleted_at IS NULL;
CREATE INDEX tax_rule_versions_company_rule_idx ON fiscal.tax_rule_versions (company_id, rule_id);

ALTER TABLE fiscal.tax_rules ADD COLUMN revision BIGINT NOT NULL DEFAULT 0;
```

- `fiscal.issued_invoices` gains `tax_rule_version_id UUID NOT NULL` (filled in the same migration, D2.6) with the composite foreign key `issued_invoices_tax_rule_version_fkey FOREIGN KEY (tax_rule_version_id, tax_rule_id) REFERENCES fiscal.tax_rule_versions (id, rule_id)`, so a note's version always belongs to the note's rule (R4). `tax_rule_id` stays. The unique `(id, rule_id)` is on the new table, so no existing row is constrained.
- **Company of a version (R4):** a composite key with `company_id` would need a new unique index on `fiscal.tax_rules`, which needs the user's approval; not done. Instead T1's `DO` block checks that every version's `company_id` is its rule's and every note's version is of the note's company (D2.6), and a repository test proves the repository writes a version only with its rule's company and reads it only within the caller's company.
- `fiscal.tax_rules.revision` (new, `DEFAULT 0`, additive) counts every change of a rule or of any of its versions (R3, D2.3).

**D2.2 Choosing (AC-11, AC-13).** The note's date D is the Brasília date of the `now` that `prepare` receives (`today`, `issuing.rs:426-428`). `TaxRuleRepository::of_scope(company, operation, profile, destination, on: D)` returns each rule not removed with its version in force on D:

```sql
SELECT DISTINCT ON (r.id)
       r.id              AS rule_id,
       r.company_id      AS rule_company_id,
       r.name            AS rule_name,
       r.operation       AS rule_operation,
       r.profile_id      AS rule_profile_id,
       r.destination     AS rule_destination,
       r.ncm             AS rule_ncm,
       r.revision        AS rule_revision,
       r.created_at      AS rule_created_at,
       v.id              AS version_id,
       v.valid_from      AS version_valid_from,
       v.nature          AS version_nature,
       v.cfop            AS version_cfop,
       v.taxes           AS version_taxes,
       v.additional_info AS version_additional_info,
       v.created_at      AS version_created_at
FROM fiscal.tax_rules r
JOIN fiscal.tax_rule_versions v
  ON v.rule_id = r.id AND v.deleted_at IS NULL AND (v.valid_from IS NULL OR v.valid_from <= $5)
WHERE r.company_id = $1 AND r.operation = $2 AND r.profile_id = $3 AND r.destination = $4
  AND r.deleted_at IS NULL
ORDER BY r.id, v.valid_from DESC NULLS LAST
```

Every column is named and aliased (R6): `r.*, v.*` would return two `id`s, two `company_id`s and two `created_at`s, and a later column on either table would shift the mapping silently.

Then `TaxRule::choose` as today: among the rules with a version in force, the NCM rule beats the general one; none answers `tax_rule_missing` as today. A retry chooses again by its own date; the processing check of a never-signed note uses the stored `tax_rule_version_id` (in place of `stored_rule`, `check_processing.rs:139`). A version is one period's whole set of taxes (AC-14).

**D2.3 Editing rules (AC-12).**
- Registering a rule creates the rule and its first version; `valid_from` optional (empty = "desde sempre"), and when given, on or after today (Brasília).
- "Nova vigência" creates a version with `valid_from` required, on or after today, different from the rule's other versions. The screen copies the version in force into the form; the backend takes the full content.
- A version **used by a note** (`EXISTS` in `issued_invoices.tax_rule_version_id`) can't change or be removed: 409 `tax_rule_version_in_use`, "Esta vigência já foi usada em nota e não muda. Crie uma nova vigência." (for the PO). An unused version can be edited (its date again on or after today, unless it stays empty) or removed, unless it is the rule's only one (remove the rule instead): 422 `tax_rule_last_version`, "A regra precisa de ao menos uma vigência. Para tirá-la, remova a regra.".
- **Race between an edit and an issue (R3).** Every version create, edit and remove, and every `PATCH /tax-rules/{id}`, runs in one transaction that first locks **the rule's row** (`SELECT ... FROM fiscal.tax_rules WHERE id = $1 AND company_id = $2 FOR UPDATE`), then runs the "not used" `EXISTS` on `issued_invoices.tax_rule_version_id`, then writes and sets `revision = revision + 1` on the rule. The `EXISTS` runs **after** the `FOR UPDATE`, under `READ COMMITTED` (the default), so its statement snapshot sees every note committed before the lock was granted. The issue's `register_issued` transaction reads the rule `FOR SHARE` and compares its `revision` with the one the note was built from (`prepare` reads it with the version); a difference answers 409 `conflict` with nothing numbered ("A regra fiscal mudou enquanto a nota era emitida. Emita de novo."). Either the edit waits for the issue and then sees its note (and refuses), or the issue waits for the edit and then sees the new revision (and refuses). So a saved note's version always holds what was sent. Versions carry no revision of their own.
- Why "on or after today": a version dated in the past would change which version was "in force" on days whose notes already used another one. A correction applies from today. **For the PO to confirm** as the reading of AC-12's "later date".
- Removing a rule stays as today (soft delete); its versions stay, readable in "Regras removidas".
- `PATCH /tax-rules/{id}` keeps its fields (no client breaks): `name` and the scope change the rule; `nature`, `cfop`, `taxes` and `additional_info` change **the version in force today**, under the same rules (409 `tax_rule_version_in_use` when it was used).

**D2.4 Audit (feeds AC-9).** Rule actions stay `fiscal.tax_rule.register` / `update` / `remove`; versions write `fiscal.tax_rule.version_register` / `version_update` / `version_remove`, all with `entity = tax_rule` and `entity_id` = the rule's id, `before`/`after` the version's JSON with its `id` and `valid_from`. So one rule's whole history is `(entity, entity_id)`, which `audit.change_records` already indexes. No personal fields.

**D2.5 API.**
- `GET /tax-rules` and `/tax-rules/{id}`: the rule with `current_version` (in force today, or `null`) and `next_change_on` (the earliest later `valid_from`, for "Muda em {data}", AC-15). The rule's former top-level `nature`, `cfop`, `taxes`, `additional_info` stay in the response, from `current_version`, for compatibility.
- `GET /tax-rules/{id}/versions` (owner or `tax_rule:read`), `POST /tax-rules/{id}/versions` (owner or `tax_rule:create`), `PATCH /tax-rules/{id}/versions/{version_id}` (`tax_rule:update`), `DELETE /tax-rules/{id}/versions/{version_id}` (`tax_rule:delete`). Every query of these routes filters by the actor's `company_id`, the path's rule id **and** the version id together (`WHERE company_id = $1 AND rule_id = $2 AND id = $3`); a version of another rule or company answers 404 `not_found` (F8).
- `GET /tax-rules/{id}/history` (owner or `tax_rule:read`, AC-9, AC-10), newest first, paged:
  - it first loads the rule by `(actor.company_id(), id)`, removed rules included; not found answers 404 before any audit read (F7);
  - then reads through a fiscal port `TaxRuleHistory` that `app` implements with a new audit public query `entity_changes(company_id, entity, entity_id, action_prefix, page)`, with `entity = 'tax_rule'` and prefix `fiscal.tax_rule.`. The prefix is matched with `starts_with` in the query (`left(action, length($prefix)) = $prefix`) or an escaped `LIKE` (`_` and `%` escaped), never a raw `LIKE` on the given text;
  - pages hold at most 100 records (`limit` above 100 is `invalid`);
  - each record carries `actor_name` for a person (from the current source, `ActorDirectory`, as the audit screen does) and `null` for an integration key or `System`, following the user's R14-Q1 precedent; the assistant mark stays;
  - it never opens the company audit to the reader. The frontend computes the field diffs with pt-BR labels.
  - The `fiscal.tax_rule.*` payloads written so far (`tax_rule/register.rs`, `update.rs`, `remove.rs`) carry only the rule (name, scope, nature, CFOP, taxes, legal text), with no `personal_fields` and no `subject_ids`; the version payloads keep that. The A2 developer confirms it with a test over each action's `ActionPerformed`.
- Data export: `regras_fiscais.csv` keeps one row per rule (content from the version in force on the export date); new `vigencias_das_regras_fiscais.csv`, one row per version with "Vale a partir de" (empty = "desde sempre").

**D2.6 Migration T1 (additive; no user approval needed).** One migration, transactional:
1. `SET LOCAL lock_timeout = '5s'`; create the table and its indexes, and add `tax_rules.revision` (D2.1).
2. Copy every rule into its first version: `INSERT INTO fiscal.tax_rule_versions (id, company_id, rule_id, valid_from, nature, cfop, taxes, additional_info, created_at, deleted_at) SELECT id, company_id, id, NULL, nature, cfop, taxes, additional_info, created_at, NULL FROM fiscal.tax_rules` (the first version **reuses the rule's id**, so the copy is checkable).
3. `ALTER TABLE fiscal.issued_invoices ADD COLUMN tax_rule_version_id UUID`; `UPDATE ... SET tax_rule_version_id = tax_rule_id`; then `SET NOT NULL` (a new column filled in the same migration, `production-data.md:9`) and add `issued_invoices_tax_rule_version_fkey` (D2.1).
4. A `DO` block (`production-data.md:13`) raises when (R5):
   - the count of versions differs from the count of rules;
   - any rule has no version with its own id, or that version's `company_id`, `nature`, `cfop`, `taxes` or `additional_info` differs from the rule's (`IS DISTINCT FROM`, so `NULL`s compare);
   - any note has `tax_rule_version_id IS NULL`, or `tax_rule_version_id <> tax_rule_id`;
   - any note's version belongs to another company than the note (R4).
5. `ALTER TABLE fiscal.tax_rules ALTER COLUMN nature DROP NOT NULL, ALTER COLUMN cfop DROP NOT NULL, ALTER COLUMN taxes DROP NOT NULL` (widening). The code stops writing them; existing rows keep their values. Dropping those columns is a later contract release, with the user's approval.
- **Forward-only, stop-then-start deploy (R7).** Once T1 has run, rules registered by the new code have `NULL` in those three columns, which the previous release can't read. So T1 ships in a deploy that stops the old app before the new one starts (never side by side), and a rollback is a new migration, never the down.
- Down (development only) refuses with a clear message while any rule has `nature`, `cfop` or `taxes` `NULL` (`RAISE EXCEPTION 'tax rules registered after T1 have no legacy content; T1 cannot be reverted'`); otherwise drops the foreign key and the column of step 3, the table, `tax_rules.revision`, and sets the `NOT NULL`s back.
- **Company purge.** `company_fiscal_repository.rs:80-86` deletes the company's invoices, then its tax rules. Versions must be deleted between the two (after the invoices, whose issue rows point at versions; before the rules, which versions point at), in the same transaction, with a test that purges a company holding a rule, a second version and a note.
- Before release: run `docs/ops/checks/tax-rule-versions.sql` (read-only) on production. Expected: no rule or a handful; "must be 0" lines at 0.
- `CONCURRENTLY`: not used. `fiscal.tax_rules` and `fiscal.issued_invoices` are not among the large tables of `production-data.md:14` and hold at most a few thousand rows; a transactional migration keeps the copy, the check and the constraint atomic.

### D3. One next number per environment (#17 slice 0, AC-18..AC-23)

**D3.1 The counter (additive).** `fiscal.profiles` gains `next_production_number BIGINT NOT NULL DEFAULT 1 CHECK (next_production_number BETWEEN 1 AND 999999999)`. The existing `next_number` **is** the homologation counter from now on (AC-22: every note issued so far was built for homologation, which the check confirms); no column is renamed (`production-data.md:8`). In code: `FiscalProfile.next_numbers: { homologation, production }`, `issued_number(environment)`; the counter is of the profile's current series, as today.
- `register_issued` runs one of two static statements by the note's environment (`... SET next_number = next_number + 1 WHERE company_id = $1 AND next_number = $2` or the same on `next_production_number`), keeping the 3 tries of today.
- `next_number_locked` becomes per environment: `has_issued(company_id, environment)` joins `issued_invoices`; the upsert's `CASE` (`fiscal_profile_repository.rs:187-193`) becomes one `CASE` per column, each with its environment. Once V1 exists, a voiding `registered` or `confirmed_without_protocol` of an environment also locks that environment's counter (R11): the voided numbers are below it, and moving it back could reuse them.
- API: `GET`/`PATCH /fiscal-profile` carry `next_homologation_number` and `next_production_number`; `next_number` leaves the API in the same release (the owner's screen is its only writer; OpenAPI and `schema.ts` are regenerated together). The switch to production shows `next_production_number` before confirming (AC-21: frontend reads the profile).
- Audit `profile_json` and `perfil_fiscal.csv` carry both ("Próximo número (homologação)", "Próximo número (produção)", AC-23).

**D3.2 The note's environment on `fiscal.invoices`.** The unique index can only use columns of one table, so `fiscal.invoices` gains `environment TEXT NULL CHECK (environment IN ('homologation', 'production'))`, written by `insert_invoice` for issued notes together with `issued_invoices.environment` (a note's environment never changes). Received notes leave it `NULL`.

**D3.3 The unique index per environment — approved by the user (2026-12-16, option (a)).** Replace `invoices_number_key` `(company_id, series, number) WHERE direction = 'issued'` with `invoices_environment_number_key` `(company_id, environment, series, number) WHERE direction = 'issued'`. Dropping an index, and adding a `CHECK` and a unique index over existing rows, need the user's explicit approval (`production-data.md:10`), **given on 2026-12-16**. Notes already issued keep their numbers: N2 changes only the index, never a row. The new key is looser than the old: every set of rows the old allows, the new allows, so it can't fail where the old held; the risk is only the window and the `NULL` environment, both closed below.

**D3.4 Migrations.**
- **N1 (additive, no approval).** `SET LOCAL lock_timeout = '5s'`; a `DO` block raises `'AC-22: production notes exist; the release stops and the Maestro asks the user'` when any `issued_invoices.environment = 'production'` exists; add `next_production_number` (D3.1); add `invoices.environment` (D3.2); `UPDATE fiscal.invoices i SET environment = s.environment FROM fiscal.issued_invoices s WHERE s.invoice_id = i.id`; a `DO` block raises when the issued notes and the issued notes with an environment differ in count.
  - **Stop-then-start deploy (R9).** The previous release writes notes without `invoices.environment` and takes every number from `next_number`, so it must not run beside the new one after N1.
  - Down (development only) refuses (R8) while any production note exists (`issued_invoices.environment = 'production'`) or any profile has `next_production_number <> 1` (`RAISE EXCEPTION 'production numbering is in use; N1 cannot be reverted'`); otherwise drops both columns.
- **N2 (approved by the user, 2026-12-16).** It runs only after `docs/ops/checks/nfe-numbering-before-n2.sql` was run on production with every guard line at 0, and its row count recorded in the N2 task (R10). One transactional migration, in this order:
  1. `SET LOCAL lock_timeout = '5s'`;
  2. `DO` guard: raise when any issued note has `environment IS NULL`, when any differs from its `issued_invoices.environment`, when any received note has one, or when two issued notes share `(company_id, environment, series, number)`;
  3. `ALTER TABLE fiscal.invoices ADD CONSTRAINT invoices_issued_environment CHECK ((direction = 'issued') = (environment IS NOT NULL))`;
  4. `CREATE UNIQUE INDEX invoices_environment_number_key ON fiscal.invoices (company_id, environment, series, number) WHERE direction = 'issued'`;
  5. `DROP INDEX fiscal.invoices_number_key`.
  The new index exists before the old one goes, in one transaction, so there is no moment without a unique number. Down (development only): a guard raising when two issued notes share `(company_id, series, number)` across environments, then recreate `invoices_number_key`, drop the new index and the check.
- **`CONCURRENTLY` or not, by size (R10).** The single-transaction N2 above is the plan while `fiscal.invoices` has **under about 1 million rows** (issued and received together): `fiscal.invoices` is not one of the large tables (`production-data.md:14`), holds no issued note today (Context 1), and the build stays well under the 5-second `lock_timeout`, while a concurrent build would split the swap into non-atomic migrations. The pre-check (`nfe-numbering-before-n2.sql`) reports the table's total, issued and received row counts, and the N2 task records that count in its PR. At or above about 1 million rows, the plan becomes three migrations: N2a with steps 2-3 (`CHECK ... NOT VALID`, then `VALIDATE CONSTRAINT`), N2b `-- no-transaction` with only `CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS invoices_environment_number_key ...`, N2c `-- no-transaction` with only `DROP INDEX CONCURRENTLY IF EXISTS fiscal.invoices_number_key`, then the invalid-index check of `production-data.md:15`.

**D3.5 Read-only pre-checks** (both under `docs/ops/checks/`, each in a `READ ONLY` transaction ending with `ROLLBACK`, with `ON_ERROR_STOP`, `statement_timeout` 60 s and `lock_timeout` 5 s; internal ids and counts only, never names, documents, keys, recipients or amounts):
- `nfe-numbering-per-environment.sql`, **before N1**: the table's total, issued and received row counts; notes per company, series and environment (by status, with lowest and highest numbers); and counts that must be 0: production notes (AC-22), issued notes without an issue row, issue rows on received notes, numbers outside 1..999,999,999, and homologation counters at or below an issued number of the profile's series.
- `nfe-numbering-before-n2.sql`, **before N2** (after N1 ran): the row counts for R10, and N2's guards: issued notes without `invoices.environment`, notes whose environment differs from `issued_invoices.environment`, received notes with one, duplicates under the new key, and the same series and number in both environments.
- `invoices.series` and `invoices.number` are `TEXT` (R12): every numeric comparison casts through a guard (`CASE WHEN number ~ '^[0-9]{1,9}$' THEN number::bigint END`, `CASE WHEN series ~ '^[0-9]{1,3}$' THEN series::int END`), never a bare cast and never a text comparison with an integer turned to text.

**D3.6 Without N2's approval (not taken: N2 approved).** Kept for the record: N1 and the counters can ship, but a production note whose number equals a homologation note's of the same series is refused by the old index. The profile would then have to refuse a production counter at or below the highest homologation number of the series (a new error, `next_number_taken`), or the company would use another series in production. AC-19 is not met until N2.

### D4. CC-e and inutilização tables (#16, #17 slice 1)

**D4.0 Rules for both.**
- **Escaping and length (F1).** fiscal-sefaz's builders paste the text into the XML as it is (`build_cce_request`, `request_builders/eventos.rs:73`; `build_inutilizacao_request`, `request_builders/autorizacao.rs:190`). So the letter's text and the voiding's reason pass, in order: trim; refuse any control character (`invalid`, as AC-4 of #16 and AC-6 of #17 already say); check the length **on the text as typed** (15 to 1,000 for a letter, 15 to 255 for a reason); then `fiscal_core::xml_utils::escape_xml` (`&`, `<`, `>`, `"`, `'`) before the builder. SEFAZ counts the length of the element's value after parsing, which is the unescaped text, so an escaped `&amp;` counts as one character; this reading is confirmed in homologation with a text of exactly 1,000 (and 255) characters that includes `&` and `<`. The stored text (`text`, `reason`) is the unescaped one. Tests: a text with `<`, `&`, and the literal `</xCorrecao>` (and `</xJust>` for a reason) produces a well-formed signed XML whose element, parsed back, equals the typed text, and adds no element.
- **Panics.** The builders `assert!` a non-empty text (`eventos.rs:80`) and `expect` a valid UF (`autorizacao.rs:201`); they are called only after those checks, so they never panic.
- **The check job's limits (F9)**, for the letters and the voidings resolved every 5 minutes:
  - at most 50 rows per kind per run, oldest first; the rest wait for the next run;
  - each SEFAZ call keeps the client's 90-second timeout (`docs/issuing.md:42`), and a run stops taking new rows after 4 minutes, so two runs never overlap;
  - each call uses mTLS with **the certificate of the row's company**, opened by the same pools and limits as signing (`docs/profile-and-certificate.md:51`), and verifies SEFAZ against the ICP-Brasil roots (`docs/issuing.md:16-17`);
  - answers keep the client's 10 MB cap and UTF-8 check (`docs/issuing.md:16`);
  - the answer is parsed with no DTD and no entity expansion (the parser refuses a `<!DOCTYPE>`);
  - logs carry the row's id, the company's id, the cStat and a fixed error kind; never the certificate, its password, the XML, the text or the reason.
- **Stop rule (R14).** `attempts` is `INTEGER` and counts every send since the row was created (the F2 and F3 rules for a resend read it). The stop rule counts a window that starts at the later of the row's sending time (`sent_at` for a letter, `requested_at` for a voiding) and `resumed_at`: a row `sending` leaves the automatic loop after **48 attempts in the window** (`attempts - attempts_at_resume >= 48`) **or 2 days since the window started** (`now() - greatest(<sending time>, resumed_at) > interval '2 days'`), whichever comes first. The job then sets `stopped_at`, writes one `ActionPerformed` (actor `System`), and the row is listed for attention on the note (letters) or the "Inutilizações" tab (voidings), with "A SEFAZ não respondeu depois de várias tentativas. Tente de novo ou fale com o seu contador." (**text for the PO**). "Tentar de novo" (owner or `invoice:update`) clears `stopped_at`, sets `resumed_at = now()` and `attempts_at_resume = attempts`, and puts the row back in the loop, so a fresh window of 48 attempts and 2 days starts (DBA F-a); without that, a row older than 2 days would stop again at once. Until then the row stays `sending` and keeps blocking another letter of the note or an overlapping voiding.

**D4.1 Correction letters.**

```sql
CREATE TABLE fiscal.invoice_corrections (
  id            UUID PRIMARY KEY,
  invoice_id    UUID NOT NULL,
  company_id    UUID NOT NULL,
  sequence      SMALLINT NOT NULL CHECK (sequence BETWEEN 1 AND 20),
  status        TEXT NOT NULL CHECK (status IN ('sending', 'registered', 'rejected')),
  text          TEXT NOT NULL CHECK (char_length(text) BETWEEN 15 AND 1000),
  environment   TEXT NOT NULL CHECK (environment IN ('homologation', 'production')),
  sent_by       UUID,
  sent_at       TIMESTAMPTZ NOT NULL,
  attempts      INTEGER NOT NULL DEFAULT 1 CHECK (attempts >= 1),
  stopped_at    TIMESTAMPTZ,
  resumed_at    TIMESTAMPTZ,
  attempts_at_resume INTEGER NOT NULL DEFAULT 0 CHECK (attempts_at_resume >= 0),
  code          TEXT,
  message       TEXT,
  protocol      TEXT,
  registered_at TIMESTAMPTZ,
  CONSTRAINT invoice_corrections_invoice_id_fkey
    FOREIGN KEY (invoice_id) REFERENCES fiscal.invoices (id) ON DELETE CASCADE,
  CONSTRAINT invoice_corrections_registered
    CHECK ((status = 'registered') = (protocol IS NOT NULL)),
  CONSTRAINT invoice_corrections_registered_at
    CHECK ((status = 'registered') = (registered_at IS NOT NULL)),
  CONSTRAINT invoice_corrections_stopped_only_sending
    CHECK (stopped_at IS NULL OR status = 'sending'),
  CONSTRAINT invoice_corrections_resume_within_attempts
    CHECK (attempts_at_resume <= attempts)
);
CREATE UNIQUE INDEX invoice_corrections_sequence_key
  ON fiscal.invoice_corrections (invoice_id, sequence)
  WHERE status <> 'rejected' OR code = 'event_mismatch';
CREATE UNIQUE INDEX invoice_corrections_one_sending
  ON fiscal.invoice_corrections (invoice_id) WHERE status = 'sending';
CREATE INDEX invoice_corrections_sending_idx
  ON fiscal.invoice_corrections (sent_at) WHERE status = 'sending' AND stopped_at IS NULL;

CREATE TABLE fiscal.invoice_correction_files (
  correction_id UUID NOT NULL,
  kind          TEXT NOT NULL CHECK (kind IN ('signed_event_xml', 'event_xml')),
  content_type  TEXT NOT NULL,
  size          BIGINT NOT NULL CHECK (size >= 0),
  sha256        TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  content       BYTEA NOT NULL,
  PRIMARY KEY (correction_id, kind),
  CONSTRAINT invoice_correction_files_correction_id_fkey
    FOREIGN KEY (correction_id) REFERENCES fiscal.invoice_corrections (id) ON DELETE CASCADE
);
```

- **Sequence (AC-7, AC-9):** taken in the transaction that inserts the letter `sending`, under the note's row lock (`SELECT ... FROM fiscal.invoices WHERE id = $1 AND company_id = $2 FOR UPDATE`): 1 + the highest sequence among the note's letters that **hold** their sequence: those not `rejected`, and those `rejected` with code `event_mismatch` (DBA F-b: SEFAZ already holds an event with that `nSeqEvento`, so it can never be used again). A letter rejected by SEFAZ for any other reason never registered its sequence, so that sequence is used again. The 20-letter limit counts the same letters (a 21st answers `correction_limit_reached`), and the partial unique index covers the same set. The partial unique index keeps one `sending` per note (`correction_pending`). The lock is held only by that short insert transaction, never across signing or the SEFAZ call.
- **The signed event XML is stored at the `sending` insert**, so every resend is the same bytes (same `Id`, `dhEvento`, sequence and text).
- **Lost answer (AC-10, F2).** The check takes letters `sending` for more than 3 minutes and not stopped, and queries the note by its key (situation query, `consult.rs:93`). A returned event counts as **this** letter only when every one of these matches the stored signed event: `chNFe`, `tpAmb`, `tpEvento` 110110, `nSeqEvento`, the event's `Id`, and its content (the `DigestValue` of its signature, or else its `xCorrecao` compared after parsing with the stored text), with cStat 135 or 136. Then the letter is `registered`, and the stored `procEventoNFe` is the stored signed event plus that `retEvento`.
  - An event of this sequence that matches the key but not the content is **not** ours: the letter becomes `rejected` with the fixed code `event_mismatch`, and the owners get an alert (same path as the certificate warning), with the note's id and sequence only. Nothing is registered.
  - No event of this sequence: the stored signed event is sent again (`attempts` + 1).
  - A refusal on a resend (`attempts` > 1), including cStat 573 (duplicate event), is **never** taken at its word: the row stays `sending` and the next run queries SEFAZ first; only a query that shows no event of this sequence, followed by a refusal on the next send, marks it `rejected`. A refusal on the first send is `rejected` at once (AC-8).
  - A failed query leaves it `sending`.
- The note's status doesn't change; the letter publishes **no** `FiscalNoteChanged` (finance's projection doesn't change, ADR 0016 D6).
- AC-3 (the #94 mark) applies once #94 is built; until then there is no mark to check.
- **Company purge (R16).** The purge deletes the company's invoices (`company_fiscal_repository.rs:80`); the letters go with them through `invoice_corrections_invoice_id_fkey` (`ON DELETE CASCADE`), and their files through `invoice_correction_files_correction_id_fkey`. A test purges a company with a note holding a registered letter and a rejected one, and finds no row left in either table.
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
  attempts      INTEGER NOT NULL DEFAULT 1 CHECK (attempts >= 1),
  stopped_at    TIMESTAMPTZ,
  resumed_at    TIMESTAMPTZ,
  attempts_at_resume INTEGER NOT NULL DEFAULT 0 CHECK (attempts_at_resume >= 0),
  code          TEXT,
  message       TEXT,
  protocol      TEXT,
  registered_at TIMESTAMPTZ,
  confirmed_at  TIMESTAMPTZ,
  CONSTRAINT number_voidings_range CHECK (first_number <= last_number),
  CONSTRAINT number_voidings_registered
    CHECK ((status = 'registered') = (protocol IS NOT NULL)),
  CONSTRAINT number_voidings_registered_at
    CHECK ((status = 'registered') = (registered_at IS NOT NULL)),
  CONSTRAINT number_voidings_confirmed_at
    CHECK ((status = 'confirmed_without_protocol') = (confirmed_at IS NOT NULL)),
  CONSTRAINT number_voidings_stopped_only_sending
    CHECK (stopped_at IS NULL OR status = 'sending'),
  CONSTRAINT number_voidings_resume_within_attempts
    CHECK (attempts_at_resume <= attempts)
);
CREATE INDEX number_voidings_range_idx
  ON fiscal.number_voidings (company_id, environment, series, first_number);
CREATE INDEX number_voidings_sending_idx
  ON fiscal.number_voidings (requested_at) WHERE status = 'sending' AND stopped_at IS NULL;

CREATE TABLE fiscal.number_voiding_files (
  voiding_id    UUID NOT NULL,
  kind          TEXT NOT NULL CHECK (kind IN ('signed_xml', 'voiding_xml')),
  content_type  TEXT NOT NULL,
  size          BIGINT NOT NULL CHECK (size >= 0),
  sha256        TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  content       BYTEA NOT NULL,
  PRIMARY KEY (voiding_id, kind),
  CONSTRAINT number_voiding_files_voiding_id_fkey
    FOREIGN KEY (voiding_id) REFERENCES fiscal.number_voidings (id) ON DELETE CASCADE
);
```

- **Overlap (AC-5) without an extension (R15, F3).** The insert transaction locks the profile row (`SELECT ... FROM fiscal.profiles WHERE company_id = $1 FOR UPDATE`, the row that already serializes numbering), checks overlaps with the voidings `sending`, `registered` or `confirmed_without_protocol` **`WHERE company_id = $1`** and of the same environment and series, checks AC-3/AC-4 against that company's notes and counter **of the same environment**, inserts the row `sending` with the signed request, and commits. The lock is held only by that short transaction, **never across signing or the SEFAZ call** (signing happens before, the call after). An `EXCLUDE` constraint would need `btree_gist`, a new extension: rejected.
- **Numbers on notes (R12).** `fiscal.invoices.series` and `number` are `TEXT`: the overlap with notes compares `CASE WHEN i.series ~ '^[0-9]{1,3}$' THEN i.series::int END = $series` and `CASE WHEN i.number ~ '^[0-9]{1,9}$' THEN i.number::bigint END BETWEEN $first AND $last`, never text against text.
- `issued_invoices.status` gets `voided` (`CHECK` widened with a guard, as `expand_invoice_files.up.sql:3-30` did). A voiding that becomes `registered` or `confirmed_without_protocol` sets to `voided`, in the same transaction, each `rejected` note **`WHERE invoices.company_id = <the voiding's company_id>`** (F3) and of its environment, series and range (compared as above).
- **Checking SEFAZ's answer (F3).** A cStat 102 or 563 counts only when every field SEFAZ echoes equals the stored request: `tpAmb`, `cUF`, `CNPJ` or `CPF`, `ano`, `mod` (55), `serie`, `nNFIni` and `nNFFin`. Any difference marks the request `rejected` with the fixed code `answer_mismatch` and alerts the owners (the request's id only); nothing is voided.
- **Lost answer (AC-8).** SEFAZ has no status query for a voiding. The signed request is stored at the `sending` insert, with its `year` fixed then (the request's `Id` holds the year, so a resend in January keeps December's). After 3 minutes the check **sends the same signed bytes again** (`attempts` + 1):
  - cStat 102: `registered` with the protocol and `registered_at`; `voiding_xml` (`procInutNFe`) is the stored request plus the answer.
  - cStat 563 (a request for this same range already exists) **on a resend only** (`attempts` > 1): SEFAZ confirms the range is voided, but its answer has no protocol, so the request becomes **`confirmed_without_protocol`** with `confirmed_at` — never `registered` without SEFAZ's protocol. It counts as voided for overlaps, for the counter's lock (R11) and for the list of slice 2, and turns the range's rejected notes `voided`. Shown as "Inutilizada na SEFAZ, sem protocolo" with "O protocolo não voltou da SEFAZ. Peça ao seu contador para obtê-lo no portal da SEFAZ." (**new state and texts for the PO and the user**). **On a first send**, 563 means someone else already voided this range: `rejected` with SEFAZ's message (F3).
  - cStat 256 (a number of the range is already voided) or any other refusal: `rejected` with SEFAZ's message, because it may come from a voiding made outside the system over part of the range.
  - unavailable or no answer: stays `sending`, tried again on the next run, until the stop rule (D4.0).
  The codes are the MOC's; slice 1's homologation tests send a voiding, drop the answer on purpose, and record what the resend answers, before production.
- **Company purge (R16).** Voidings have no link to a note, so the purge deletes them explicitly: `DELETE FROM fiscal.number_voidings WHERE company_id = $1` in `company_fiscal_repository.rs`'s transaction, with their files going through `number_voiding_files_voiding_id_fkey` (`ON DELETE CASCADE`). A test purges a company holding a registered voiding with both files and a `sending` one, and finds no row left in either table, while another company's voiding stays.
- **Export:** `inutilizacoes.csv` on page 1. Voidings are paged in one stream with the notes, by `created_at, id`, each with a fixed weight of 16 KB, so an item added at the end moves no earlier edge.

### D5. The "Contador" shortcut and the owner-granted fiscal permissions (#142 slice 2, Q-13..Q-15; user decisions 22 and 23 (b))

- **No new role.** The members screen (frontend, `party`'s member form) gets a "Contador" button when adding or editing a `Restricted` member. It ticks exactly `tax_rule:read`, `tax_rule:create`, `tax_rule:update`, `tax_profile:read`, `tax_profile:create`, `tax_profile:update`, `product_tax:read`, `product_tax:update` and `fiscal_profile:read`, stored as plain permissions (AC-5). The set is a frontend constant; the backend doesn't know it. Since it holds owner-granted permissions, the button is shown only to an owner.
- **`fiscal_profile:read` is new** (AC-7): added to fiscal's `PERMISSIONS` (`fiscal/src/lib.rs:46-64`) and its test; `GET /fiscal-profile` becomes owner or `fiscal_profile:read`; `PATCH`, the certificate and the environment stay owner only. The response is unchanged (the certificate's owner and expiry, never the file). It carries the company's document and address and the certificate holder's name, which are **personal data when the company is a rural producer issuing with a CPF**; Q-14 grants them to the accountant as the company's operator. So it is owner-granted (QA [Security] F5).

**D5.1 The owner-granted list.** These join `OWNER_GRANTED_PERMISSIONS` (`shared_kernel/src/value_objects/permission.rs:10-14`):

| Permission | Why | Decided |
|---|---|---|
| `tax_rule:create`, `tax_rule:update`, `tax_rule:delete` | change every note's taxes | Q-15 |
| `fiscal_profile:read` | the producer's personal data | QA [Security] F5 |
| `product_tax:update` | changes the NCM and unit of every note of a product | user 23 (b) |
| `tax_profile:create`, `tax_profile:update`, `tax_profile:delete` | the kinds of customer that pick a note's rule | user 23 (b) |
| `partner_tax_profile:update` | changes a partner's kind of customer (`PATCH /partner-tax-profiles/{partner_id}`, `docs/tax-rules.md:91`, `:100`), so the rule of that partner's notes | user 23 (b) |

- `party`'s `ensure_can_grant` already enforces the list (`member/mod.rs:47-70`): only an owner adds them; removing stays open to whoever may update the member.
- Integration keys can never get them: `integration_key.rs:205-215` refuses the whole list. The message chooser gets a third branch for the fiscal ones: "Chaves de integração não alteram dados fiscais nem leem o perfil fiscal." (**text approved by the user, 2026-12-16**).
- `finance`'s test that every listed permission is finance's (`finance/src/lib.rs:274-284`) filters to its own prefixes, and fiscal gets the twin test for its own.

**D5.2 Existing grants on integration keys are removed (user 22 and 23 (b), data change approved by the user on 2026-12-16).**
- **Chosen: a migration in `auth`**, `remove_fiscal_owner_granted_from_keys`, in the same release as the code that adds the permissions to the list (so a key can't get them back). Rejected: a manual release step (it depends on someone running it, and leaves no trace in the migration history).
- It touches only active keys (`revoked_at IS NULL`). A revoked key can't act, and its stored permissions stay as they were.
- Steps, in one transaction:
  1. `SET LOCAL lock_timeout = '5s'`.
  2. **Count before:** the number of active keys holding any of the nine permissions of D5.1, the number of (key, permission) pairs to remove, and the total of `cardinality(permissions)` over active keys.
  3. **Guard:** raise, changing nothing, when an active key would be left with no permission (`auth.integration_keys` requires `cardinality(permissions) > 0`, `auth/migrations/20261014213349_create_auth_tables.up.sql:42`). Such a key is the user's decision (revoke it or give it another permission); the holders check reports it before the release.
  4. **Update:** `UPDATE auth.integration_keys SET permissions = ARRAY(SELECT p FROM unnest(permissions) AS p WHERE p <> ALL ($list) ORDER BY p) WHERE revoked_at IS NULL AND permissions && $list`, with `$list` the nine permissions written in the migration.
  5. **Check after:** raise when any active key still holds one of them, when the number of rows updated differs from the count of step 2, or when the new total of `cardinality` differs from the old total minus the pairs removed.
  6. `RAISE NOTICE` with **ids only**: each key's id and the permissions removed from it. Never the key's name, its secret hash or its last four characters.
- **Deploy (L4).** The migration ships either in a stop-then-start deploy, or in the same deploy step as the code that adds the nine permissions to `OWNER_GRANTED_PERMISSIONS`, so no old instance can grant them to a key after the migration ran.
- **No cache to wait for (L4).** Every request with a key reads the key's permissions from the database: `app`'s authentication middleware calls `auth::authenticate_key` per request (`app/src/middleware/authentication.rs:147-153`), which runs `SELECT company_id, secret_hash, permissions FROM auth.integration_keys WHERE id = $1 AND revoked_at IS NULL` (`auth/src/infra/database/queries.rs:36-60`). auth's only cache is the assistant's client metadata (`auth/src/infra/gateways/client_metadata.rs:15-16`), unrelated to keys. So the removal takes effect on the next request.
- **After the release (L4).** Rerun queries 2 and 4 of `fiscal-owner-granted-holders.sql`: both must return no row (no active key holds any of the nine; no key left without a permission). Any row goes to the Architect and the DBA at once.
- **The user's ok before the release (user decision 25 (a), 2026-12-16).** Before the release that strips the nine permissions, the Maestro sends the user a list of every active key that would lose a permission: the company, the key's **name**, the exact permissions it loses, and whether it is **the scale program's key or another integration**. The release waits for the user's ok.
  - The list comes from the keys section of `fiscal-owner-granted-holders-names.sql`, which the user runs on his own machine (key names are company data, not shared). The Maestro's message carries only what the user reads back to him, or the user reads it himself.
  - **Scale program or other integration:** the table has no field that says what a key is for. The scale program needs `ticket:create` to send tickets (`docs/product/features/scale-app.md` AC-3, and its 403 rule), so the check marks a key holding `ticket:create` as "programa da balança (provável)" and any other as "outra integração"; the user confirms by the key's name.
- **The assistant (MCP) is not an integration key and is not affected (checked in the code).**
  - A request's bearer token goes to the assistant path when it starts with `ASSISTANT_TOKEN_PREFIX` (`app/src/middleware/authentication.rs:98-104`), which reads `auth::authenticate_assistant_token` (`:157-170`), never `auth.integration_keys`. Only other bearer tokens go to `by_key` and `auth::authenticate_key` (`:106`, `:147-153`).
  - The assistant's actor is built with `Actor::assistant(request_id, user_id, company_id, owner, permissions, connection_id)` (`app/src/middleware/caller.rs:442-458`; `shared_kernel/src/actor.rs:103-118`): a `CallerKind::User` with the assistant connection's mark, whose permissions come from **the member's** membership (`assistant_permissions(&membership.permissions, membership.owner, ...)`).
  - So the D5.2 migration doesn't touch the assistant. The assistant keeps exactly what its member keeps: if the user removes a permission from a member, that member's assistant loses it too.
- **Telling the owners (L5).** Before the release, the owners of each affected company are told which key loses which permission, by the key's name and the permission, so a program that depended on it can be changed in time. The Maestro asks the user how (the user or the system's usual channel).
- **Records (L5).** The migration writes no `ActionPerformed` (migrations don't). The delivery log of the release records **counts only** (companies, keys, permissions removed). The list of key ids from the `RAISE NOTICE` stays in the release's **private operations record**, never in the repository or the delivery log.
- Down (development only): does nothing (`SELECT 1`), with a comment: the removed permissions are not restored, by the user's decision.
- **Members are decided by the user, case by case.** Nothing is removed from a member automatically. Before the release, two read-only checks run:
  - `docs/ops/checks/fiscal-owner-granted-holders.sql` (shareable output): per company, the count of restricted members and active keys holding each permission of D5.1, with ids only, and the count of active keys the D5.2 guard would stop.
  - `docs/ops/checks/fiscal-owner-granted-holders-names.sql` (**personal data**): per company not removed, each restricted member's id and name (no e-mail: the member id tells homonyms apart) with the permissions of D5.1 they hold, for the user to decide. **It runs only on the user's own machine, with a read-only database role, printing to the terminal only (no `-o`, no redirect), with the connection string kept out of the shell history; its output is never pasted into a chat, a PR, an issue, a delivery record, or any shared place** (L6).
- The user removes a member's permission through the members screen; that change is audited as usual.

### D6. Slices

Production issuing needs **P1, P2 and P3**, plus the accountant's values (Part A, A-8, A-14, A-15) and the homologation run of AC-4.

| Slice | Scope | Size | Migrations | Gates | Production prerequisite |
|---|---|---|---|---|---|
| **P1** | #17 slice 0: counters per environment, API, lock per environment, audit, export (D3) | M | N1 (additive); N2 (approved 2026-12-16) | DBA (N1, N2, both pre-check runs, stop-then-start deploy, N2's row count recorded), Code Reviewer, backend-qa, frontend-qa (profile counters, switch dialog) | **yes** |
| **P2** | #142 slice 1: `RuleTaxes`, engine wiring, payment means, fiscal-core patch (D1); `tax-rule-form.md` by ux-ui-designer | L | profile payment columns (additive) | QA [Security] (the vendored copy's diff and the D1.6 conditions, license gate, `cargo deny`, `cargo audit`); **release gate: the three homologation notes of D1.6**, DBA (light), Code Reviewer, backend-qa + homologation AC-4 | **yes** |
| **P3** | #143: versions, choosing by date, version routes, audit, export (D2) | L | T1 (additive) | DBA (T1, pre-check run, stop-then-start deploy), Code Reviewer, backend-qa (race test of D2.3, purge test), frontend-qa (grid, "Muda em", "Nova vigência") | **yes** (CBS 2027) |
| A1 | #142 slice 2: `fiscal_profile:read`, owner-granted list, key message, "Contador" (D5) | S + S | none | **QA [Security]** (authorization), Code Reviewer, backend-qa, frontend-qa; both holders checks run before release; the `auth` key migration of D5.2 (count guard) | no (lets the accountant fill the grid himself) |
| A2 | #142 slice 3: history route and audit query (D2.5) | S-M | none | QA [Security] (audit read), Code Reviewer, QA | no |
| C1 | #16 slice 1: CC-e (D4.1), check job, export, MCP `write_s` | L | corrections tables | DBA, QA [Security] (SEFAZ parsing, assistant), Integration & E2E (assistant), Code Reviewer | no |
| V1 | #17 slice 1: voidings (D4.2), `voided` status, check job, export, MCP | L | voiding tables, status `CHECK` widened | same as C1 | no |
| later | #17 slice 2, #16 slice 2 (PDF), #18 slice 1 (no accountant dependency), #18 slice 2 (waits A-6, A-7) | — | — | — | no |

**Order and parallelism** (at most 4 code writers): wave 1 runs **P1**, **P2** and **A1** together (disjoint files: profile and numbering; gateway and rule taxes; permissions and the members screen) and **C1** (new tables and usecases only). **P3** starts when P2 is integrated (both touch `tax_rule` and the engine). **V1** starts after P1 (it reads the counters per environment). **A2** after P3 (it reads the version actions). Migration timestamps follow integration order: N1, payment columns, T1, corrections, voidings, then N2 once approved. Each slice's developer moves its rules into the fiscal topic files (`docs/tax-rules.md`, `profile-and-certificate.md`, `issuing.md`, `invoices.md`, `integration.md`), `fiscal/CLAUDE.md`'s permissions, `auth/docs/integration-keys.md`, and takes the decided items off `docs/pending.md`.

## Consequences

- Production issuing has a defined path: taxes in a checked shape, versions dated by the accountant, and numbering that doesn't carry homologation's numbers into production.
- The approved tax-rule index swap is not used; nothing in `fiscal.tax_rules` is dropped or narrowed in this release. Three legacy columns of `fiscal.tax_rules` stay until a contract release.
- A vendored fiscal-core is a maintenance cost until upstream releases the fields.
- Integration keys lose, and can no longer receive, the nine fiscal permissions of D5.1 (user-approved data change, D5.2). Members keep theirs until the user decides each case.
- T1 and N1 are forward-only in production and ship in stop-then-start deploys.

## Open items

- **User:** decided 2026-12-16: N2 approved (a); fiscal-core vendored (21 (b)); keys lose the fiscal owner-granted permissions (22); `product_tax:update`, `tax_profile:*` and `partner_tax_profile:update` owner-granted (23 (b)). Still open: each member who holds them (case by case, with `fiscal-owner-granted-holders-names.sql` on the user's machine), and any active key the D5.2 guard would stop.
- **PO (texts and readings):** the D1.2 message templates; the two `nfe_data_pending` texts (D1.3); `tax_rule_version_in_use`, `tax_rule_last_version` and the issue's conflict text (D2.3); "on or after today" as AC-12's "later date" (D2.3); the state `confirmed_without_protocol` and its texts (D4.2); the stop-rule text (D4.0).
- **Accountant:** A-12 (whether IBS/CBS is required, and from when), A-14 (payment means), A-15 (regime and the relief formula), A-8 (production counter).
- **Homologation (before production):** the D1.3 formulas against SEFAZ's answers; the relief reason lists; the voiding resend codes (D4.2); SEFAZ's length count of escaped texts (D4.0).

## Review record (2026-12-16)

| Item | Where folded |
|---|---|
| DBA R1 | D1.4 |
| DBA R2 | D1.5 |
| DBA R3 | D2.1 (`tax_rules.revision`), D2.3 |
| DBA R4 | D2.1 (unique `(id, rule_id)`, composite foreign key, company by `DO` check and repository test; no new index on `tax_rules`), D2.6 |
| DBA R5 | D2.6 step 4 |
| DBA R6 | D2.2 |
| DBA R7 | D2.6 (forward-only, stop-then-start, refusing down) |
| DBA R8, R9 | D3.4 N1 |
| DBA R10 | D3.4, `nfe-numbering-before-n2.sql` |
| DBA R11 | D3.1 |
| DBA R12 | D3.5, D4.2, both numbering checks |
| DBA R13 | D4.1, D4.2 (`registered_at`, `confirmed_at` checks) |
| DBA R14 | D4.0 (stop rule), `attempts INTEGER`, `stopped_at`; window restarted by `resumed_at` and `attempts_at_resume` (F-a) |
| DBA F-a, F-b (second review) | D4.0, D4.1, D4.2 (resume window); D4.1 (`event_mismatch` holds its sequence, index widened) |
| DBA R15 | D4.1, D4.2 (locks only in the short insert transaction) |
| DBA R16 | D4.1, D4.2 (named cascades, explicit voiding delete, tests); D2.6 (versions in the purge) |
| DBA R17, R18, R19 | `docs/ops/checks/*.sql` |
| Security F1 | D4.0 (escaping, control characters, lengths, tests) |
| Security F2 | D4.1 (lost answer matching, mismatch, query before rejecting a resend) |
| Security F3 | D4.2 (echoed fields, 563 only on a resend, `company_id` filters) |
| Security F4 | D1.6 (conditions, rewritten for the vendored copy after user decision 21 (b)) |
| Security F5 | D5, spec `accountant-tax-rules.md` (LGPD paragraph, AC-7), `fiscal-owner-granted-holders.sql` |
| Security F6 | D5.1 (decided by the user, 23 (b)) |
| Security F7 | D2.5 (history route) |
| Security F8 | D2.1, D2.2, D2.5 (version routes) |
| Security F9 | D4.0 (check job limits) |
| Security F10 | D1.7 (`deny_unknown_fields`, 16 KB); serde_json is 1.0.157 in production (`79928e63`) |
| User decisions of 2026-12-16 (N2 (a), 21 (b), 22, 23 (b)) | header; D1.6 (vendored copy, four fields, release gate); D3.3, D3.4 (N2 approved, run after the before-N2 check); D5.1, D5.2; D6; holders checks |
| Security L1–L6 (approval at `1a82375e`) | D1.6 (L1 checksum procedure, L2 workspace exclude, L3 version, monthly advisory check, `cargo deny list`); D5.2 (L4 deploy, no cache, rerun after release; L5 owners told, counts only in the log); `fiscal-owner-granted-holders-names.sql` (L6) |
| User, 2026-12-16 (key text approved; monthly fiscal-core check defined) | D5.1; D1.6 |
| User decision 25 (a), 2026-12-16 | D5.2 (the user's ok on the list of keys before the release; scale or other integration; the assistant is not a key); keys section of `fiscal-owner-granted-holders-names.sql` |
