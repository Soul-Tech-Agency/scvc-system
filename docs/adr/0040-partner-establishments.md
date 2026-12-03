# ADR 0040: Partner establishments (several CNPJ/IE per partner), the optional economic group, and merging partners that share a CNPJ root

**Status:** **Proposed (2026-12-02, America/Sao_Paulo)**. Draft by the Software Architect. Nothing is built, and nothing runs in production without the user's OK. Track **Full**: a migration that merges partners, and money (titles, contracts, NF-e).

- **Request:** backlog #124, the user, 2026-12-02 ~22:30. One customer or producer has several fiscal registrations, and each load is invoiced to a different one under the same contract (Frangos Pioneiro: Ribeirão do Pinhal, Joaquim Távora, Cambará; RK: L. Agro, Agro K; a producer's CPF with one IE per farm). Three levels: **partner** (the legal person: CPF, or the CNPJ root), **establishment** (a fiscal registration of that partner: a full CNPJ with the same root, or an IE under the CPF, with its address; 1..N, one default), and an optional **economic group** (partners with different roots under one owner, for reporting and credit exposure only).
- **Spec:** written in parallel by the product owner (po124) in `docs/product/`. This ADR does not edit it. Where the two disagree, the user decides (section 5).
- **Related:** ADR 0012 (several buyers, `contract_buyers`, receivable following the note), ADR 0018 (invoice import, `by_documents`), ADR 0026 (partner without a document, #79), ADR 0037 (sale allocations, #121, D10 "recipient a buyer of every contract"), ADR 0035 (printable forms, not built), ADR 0001/0004 (assistant).
- **Docs read:** root `CLAUDE.md`, `docs/ops/delivery-and-resources.md`, `backend/CLAUDE.md`, `backend/docs/production-data.md`, `backend/crates/party/CLAUDE.md` + `docs/partners.md`, `docs/integration.md`, `docs/company-links.md`; `backend/crates/fiscal/CLAUDE.md` + `docs/tax-rules.md`, `docs/pending.md`; `backend/crates/weighing/CLAUDE.md` + `docs/linking.md`; ADRs 0012, 0026, 0037, 0038.
- **Line numbers** are at `6027be68`. Code paths are relative to `backend/crates/<module>/src/` unless they start with `backend/`, `frontend/` or a migration name.
- **Production:** not queried. How many partners share a CNPJ root is unknown. The dry run (3.0) answers that before any decision on the merge.

## Context: what the code holds today

- `party.partners` holds one `document` (CPF or full CNPJ, nullable since #79), one `state_registration` (format check only: 1–14 digits or `ISENTO`, `enterprise/value_objects/partner/state_registration.rs:10`, with no check digit per state), and one address in `party.partner_addresses` (1:1, no `company_id`). The document is unique per company among active partners (`partners_company_document_key`, `20261014201725_create_party_tables.up.sql:66`). So today **each CNPJ is its own partner**, and the frontend already warns when an additional buyer shares the principal's root (`frontend/src/features/finance/components/contract-buyers-editor.tsx:42`, `cnpjRoot`).
- **No other module stores a partner's fiscal data.** Every module stores only partner UUIDs, with no foreign keys to `party`. The two exceptions are the documents written on fiscal notes (`fiscal.invoices.issuer_document`, `recipient_document`, and the signed XML) and the typed documents of `finance.document_invoices`.
- `fiscal` re-reads the buyer **live** at each issue, preview, retry and unsigned processing check (`PartnerDirectory::details`, keyed on `partner_id`).
- `party` publishes no partner registered or updated event. It publishes only `PartnerPurged` and `PartnerPaymentAccountChanged`.
- The ticket → sale chain carries one partner id: the customer alias's `partner_id` → `TicketStockRequested.counterparty_id` (`shared_kernel/src/events/weighing.rs:17`) → `inventory.movements.counterparty_id` → `MovementRegistered.counterparty_id` (`events/inventory.rs:70`) → `finance.sales.buyer_id` (`finance/.../movement/apply.rs:178-300`) → `fiscal` `SaleInfo.buyer_id` → the NF-e `<dest>`.
- `#121`'s rule "the NF-e recipient is a buyer of every contract of the sale" is decided but **not built** (`fiscal/docs/issuing.md:24`). Today the recipient is always `SaleInfo.buyer_id`.
- No credit limit exists anywhere (no table, code or doc). Printable forms (ADR 0035) are not built.

## 1. Inventory: who reads partner fiscal data, and what each needs after the change

"Partner fiscal data" means the CPF/CNPJ, the IE, the address, the name used as the fiscal name, and the tax profile derived from them. **P** = stays on the partner. **E** = moves to (or is added for) the establishment. **P+E** = keeps `partner_id` and gains `establishment_id`.

### 1.a party (owner of the data)

| Where | What it does today | After |
|---|---|---|
| `20261014201725_create_party_tables.up.sql:50,66,69` | `partners.document`, `state_registration`; unique `(company_id, document)` among active partners; `partner_addresses` 1:1 | **E**: new `party.partner_establishments` + `party.establishment_addresses` (2.1). `partners.document`, `state_registration` and `partner_addresses` stay as a **mirror of the default establishment**, written only by the aggregate (expand/contract). Partner gains `document_root` |
| `20261112100000_make_partner_document_optional.up.sql` | document optional, `person_kind` | **P**: `person_kind` stays on the partner; a partner without a document has exactly one establishment, without a document (2.2) |
| `enterprise/entities/partner.rs:16,31,134,145,185,205,209` | entity; `missing_fields`/`incomplete`; `change_document`, `change_state_registration`, `change_address` | the three `change_*` act on the **default establishment** (old clients keep working); new `Establishment` child entity; `incomplete` stays partner-level (document, phone) and each establishment adds its own fiscal `missing_fields` (2.2) |
| `enterprise/value_objects/partner/state_registration.rs:10` | IE format only | **E**: `StateRegistration::for_state(uf, raw)`, check digits per UF (2.3), on new or changed establishments only |
| `shared_kernel/src/value_objects/document.rs:16,52` | `Document`, `root()` | used as is for the CNPJ-root rule |
| `infra/database/partner_repository.rs:30-44,424,443,475,306` | incomplete filter, search by document prefix, `document_taken`, writes | search also matches any establishment's document; `document_taken` becomes "establishment document taken" (2.2); writes dual-write the mirror |
| `application/usecases/partner/mod.rs:18,121,128,135`; `register.rs:72-76`; `update.rs:112-116` | `PERSONAL_FIELDS`; parsing; `partner_document_in_use` | register creates the partner **and** its default establishment in one transaction; establishment audit records mark the same personal fields |
| `infra/http/partner.rs:28,134,161,231,329-527` | partner routes and bodies | unchanged shape (mirror fields), plus `establishments[]` in the answer; new `/partners/{id}/establishments` routes (2.4) |
| `infra/database/queries.rs:67` `find_partners_by_document` | exact document → partner ("a branch never matches its head office") | **E**: matches establishments by full document (and IE for a CPF), returns `partner_id` **and** `establishment_id`; new `find_partners_by_document_root` for the "add as establishment of X?" suggestion |
| `infra/database/queries.rs:166` `find_partner_documents` | id → name, document (finance's contract buyers) | **P** (the mirror); later can show "+N estabelecimentos" |
| `infra/database/queries.rs:192` `find_partner_details` | id → name, document, IE, address (fiscal, staff) | kept for `staff` (employees, CPF); `fiscal` moves to the new `find_establishment_details` (2.5) |
| `infra/database/queries.rs:102` `find_employee_partners`; `app/src/adapters/party_partner_directory.rs:212` (payroll `find_by_documents`) | CPF → employee | **P**: unchanged (CPF partners, the mirror) |
| `infra/database/export/mod.rs:16,146,165-179` `parceiros.csv` | document, IE, address per partner | keeps its columns (mirror) + new `estabelecimentos_dos_parceiros.csv`; later `grupos_economicos.csv` |
| `docs/company-links.md:6` `link_partner_not_company` | the cerealista's partner must have the farm's document | **E**: the farm's document must be the document of **one establishment** of the partner (the link stays to the partner) |
| `shared_kernel/src/events/party.rs:89` `PartnerPurged` | purge | unchanged; purging a partner purges its establishments; new events in 2.6 |

### 1.b fiscal

| Where | What it does today | After |
|---|---|---|
| `application/ports/partner_directory.rs:7-37` | `PartnerInfo` (name, document, IE, address) by `partner_id`; `PartnerRef` by document | new `establishments(company, ids) -> Vec<EstablishmentInfo { id, partner_id, partner_name, name, document, state_registration, address, archived }>`; `by_documents` returns `establishment_id` too |
| `application/ports/finance_directory.rs:37-49` | `SaleInfo.buyer_id`, `contract_buyer_ids`, `FreightInfo.carrier_id` | **P+E**: `SaleInfo` gains `buyer_establishment_id` |
| `application/usecases/invoice/issuing.rs:211-244` | buyer = `sale.buyer_id`; refusals without document, address or valid IE | **E**: the recipient is an establishment: the one chosen at issue, else the sale's `buyer_establishment_id`, else the buyer's default; refusals read the establishment ("o estabelecimento X não tem endereço") |
| `issuing.rs:264` `Destination::between` | in/out of state by the buyer's UF | **E**: by the establishment's UF |
| `issuing.rs:277-312`; `usecases/partner_tax_profile/mod.rs:44-117`; `enterprise/value_objects/system_tax_profile.rs:27-35` | tax profile: the partner's `PartnerTaxProfile`, else derived from document + IE | **E first, then P**: establishment override → partner override → derived from the **establishment's** document + IE (2.5) |
| `issuing.rs:323-330` `NfeCarrier` | carrier document, IE, address | **P** in the first release (the carrier's default establishment); an establishment of the carrier is a later question (Q-8) |
| `issuing.rs:353-385` `NfeRecipient` | name, document, IE, address, `registration_indicator` | **E**: from `EstablishmentInfo`; the name is the partner's name (razão social, the same legal person) unless the establishment has its own legal name (Q-4) |
| `usecases/invoice/{issue.rs:53,89-91, retry.rs:107, check_processing.rs:129, preview.rs:114-167}` | callers; stores `recipient_document` | store `recipient_partner_id` and `recipient_establishment_id` on `fiscal.issued_invoices` (2.5); a signed XML is never rebuilt (`docs/issuing.md:77`) |
| `docs/issuing.md:22,24` | recipient chosen among the contract's buyers; #121 | rewritten as 2.7 |
| `usecases/import/view.rs:149-185`, `invoice/detail.rs:96-133`, `invoice/partner_draft.rs:40-143` | received notes: counterpart document → `by_documents` → partner; else a partner draft | **E**: exact match → establishment (and its partner); no match but the root matches an active partner → the draft offers "adicionar como estabelecimento de X"; else a new partner draft as today |
| `usecases/import/analysis.rs:102-136` | counterpart facts from the XML (IE, address) | unchanged; they fill the establishment draft |
| `migrations/20261015140000_create_fiscal_tables.up.sql:56-63` `partner_tax_profiles` | the only `partner_id` column in fiscal | **P**, kept; new `establishment_tax_profiles` |
| `infra/database/invoice_repository.rs:58`; `infra/database/public_queries.rs:66-93` | filter and `find_note_for_title` by document | unchanged (documents are already per establishment) |
| `infra/database/export/mod.rs:240-256,389-414` | `perfis_fiscais_dos_parceiros.csv`, `notas.csv` | + `perfis_fiscais_dos_estabelecimentos.csv`; `notas.csv` gains `recipient_establishment_id` |

### 1.c finance

| Where | What it does today | After |
|---|---|---|
| `finance.contracts.partner_id`, `finance.contract_buyers` (`20261103230000_add_contract_buyers`); `enterprise/entities/contract.rs:244-291,566` (`check_buyers`, `is_buyer`) | principal and additional buyers, partners | **P**, unchanged: any establishment of a buyer partner may receive loads and notes; `additional_buyer_ids` is for **different** partners. New rule: an additional buyer with the principal's root is refused once that root is one partner ("Este CNPJ é um estabelecimento do comprador principal: não precisa ser comprador adicional.") |
| `finance.sales.buyer_id`; `unit_of_work.rs:1654,1674`; `movement/apply.rs:178-300` | buyer partner from `MovementRegistered.counterparty_id` | **P+E**: `sales.buyer_establishment_id` (nullable), from `MovementRegistered.counterparty_establishment_id`, or set by the user while the sale has no authorized note (2.4) |
| `application/usecases/commercial.rs:632` `check_sale_contract` | buyer is principal or additional | **P**, unchanged (the establishment does not matter for the contract) |
| `infra/database/queries.rs:20-175` `find_sales` (for fiscal) | `buyer_id`, installments, `contract_buyer_ids` | + `buyer_establishment_id`; `contract_buyer_ids` stays partner ids, the intersection over allocations (ADR 0037 D10) |
| `finance.titles.partner_id` (`titles_partner_idx`); ADR 0012 slice 2 (re-point the receivable to the note's recipient) | debtor/creditor | **P**: the debtor stays the partner. ADR 0012's re-point compares **partners**: a note to another establishment of the same partner re-points nothing |
| `contract/update.rs:185-197`, `contract_repository.rs:493` `sale_buyers` | `contract_buyer_in_use` | **P**, unchanged |
| `infra/database/fiscal_note_titles.rs:180-240`; `ports/fiscal_note_reader.rs:50-53` | matches a received note by `partner_id` + total + role | **P**: the partner of the matched establishment |
| `finance.purchases.producer_id`, `withdrawals.producer_id`, `input_purchases.supplier_id`, `freights.carrier_id` | partners | **P** in this ADR's first releases; an establishment for the producer's note, the supplier's note and the carrier is Q-8 |
| brokerages, commissions, `settings_shareholders`, `producer_withholdings`, `partner_contracts`, `service_contracts`, `employee_payments`, `harvest_closing_*`, `withholding_taxes` | partners | **P**, unchanged (merge handling in 3.3) |
| `usecases/mod.rs:617-631`, `infra/http/contract.rs:255-285` | the only document finance prints: `buyers[].document` | **P** (mirror); later "CNPJ raiz + N estabelecimentos" |
| `infra/database/export/mod.rs` (`vendas.csv` :1014 and every other file) | partner UUIDs only | `vendas.csv` gains `buyer_establishment_id` |
| `harvest_position.rs:304-381`, `receiving_capacity.rs:127` | balance per owner (partner) | **P**; later grouped by economic group (2.8) |

### 1.d weighing and inventory

| Where | What it does today | After |
|---|---|---|
| `weighing.participant_aliases.partner_id` (`20261015180000_create_weighing_tables`), `participant_alias/update.rs:86-108` | a scale code → partner; matched by code only, never by document | **P+E**: `establishment_id` (nullable): a code is usually one physical establishment. Linking takes `{ partner_id, establishment_id? }`; an establishment must belong to the partner (port check) |
| `weighing.ticket_participants` (no partner column), `usecases/ticket/mod.rs:164-181` `links`, `enterprise/entities/ticket.rs:700-724` | owner and counterparty from aliases, outbound only | the counterparty's establishment from the customer alias; tickets keep no partner column |
| `shared_kernel/src/events/weighing.rs:11-21` `TicketStockRequested` | `owner_id`, `counterparty_id` | + `counterparty_establishment_id: Option<Uuid>` with `#[serde(default)]` (old outbox events still read) |
| `inventory.movements.counterparty_id`; `events/inventory.rs:63-77` `MovementRegistered` | the exit's buyer | **P+E**: `movements.counterparty_establishment_id` and the same optional field in the event |
| `inventory.stock_balances.owner_id`, `movement_lines.owner_id` | balance per partner | **P**, unchanged (the stock belongs to the legal person) |
| `weighing/infra/events/partner_purged.rs` | unlinks aliases | also clears `establishment_id` |
| exports `codigos_da_balanca.csv`, `estoque/movimentos.csv` | partner ids | + `establishment_id` / `counterparty_establishment_id` |

### 1.e app, MCP, data export, printable forms

| Where | What it does today | After |
|---|---|---|
| `backend/app/src/adapters/party_partner_details.rs:18-54` | fiscal's `details`, `by_documents` | + `establishments`; `by_documents` with establishment ids |
| `backend/app/src/adapters/party_partner_directory.rs:37-239` | names for inventory, farming, weighing, finance, staff, payroll | **P**, unchanged; weighing and finance gain `establishment_belongs(company, partner_id, establishment_id)` |
| `backend/app/src/adapters/mod.rs:95`, `router.rs:284` | wiring, routes | new routes and ports |
| `backend/app/src/middleware/assistant_confirmation.rs:22`, `router.rs:150` `/assistant/employees` | employees by CPF | **P**, unchanged |
| `backend/assistant-operations.txt:292-294,359-369`, `backend/app/src/fixtures/assistant-requirements.txt:95,120-122` | `party_partner_*`, `fiscal_partner_tax_profile_*` | + `party_establishment_list/get/register/update/archive` (write_pt, like partners), `fiscal_establishment_tax_profile_*`; the merge is **not** exposed to the assistant (Q-9) |
| `backend/mcp/src/enrichers.rs:125` `incomplete_line`, `:394-403` `note_lines`, `:899` `name_of`; `backend/mcp/src/generic.rs:574` `partner_name` | incomplete line, note preview (buyer name, recipient document), names | the note preview shows the establishment ("Frangos Pioneiro — Cambará, CNPJ …"); `name_of` follows `merged_into` (3.3) |
| `backend/mcp/src/privacy.rs:192-197,325` | drops documents, addresses, IE from lists | the establishment's `document`, `state_registration`, `address` match the same rule (field names kept) |
| `crates/data_export` | orchestrates module files | new files listed above; `crates/data_export/docs/contents-and-format.md` by the integration task |
| ADR 0035 printable forms | not built; no partner document, address or IE planned | nothing now |

### 1.f frontend (`frontend/src/`)

| Where | What it does | After |
|---|---|---|
| `features/party/components/partner-form.tsx:267,291,350,488,497,565,604`; `schemas/partner-schema.ts:25,89` | edit and show document, IE, address | an **Estabelecimentos** section (list, add, edit, mark default, archive); the partner's own fields edit the default one |
| `features/party/components/partners-page.tsx:232,369`, `partner-duplicate-dialog.tsx:13`, `partner-incomplete.tsx:55`, `incomplete-partners-card.tsx:20`, `link-farm-dialog.tsx:64-225` | list, duplicate warning, incomplete flags, farm link | "+N estabelecimentos"; the duplicate warning offers "adicionar como estabelecimento" on a root match; completeness per establishment |
| `components/shared/partner-combobox.tsx:95,99,145` | the one partner picker | a companion `EstablishmentSelect` (shown when the partner has more than one) |
| `components/shared/issue-invoice-dialog.tsx:66,146,170`, `invoice-refusal-fix.tsx:21-94`, `operation-invoices.tsx:188,229` | issue the note (sends only `sale_id`), fix the recipient | shows the recipient establishment (CNPJ, IE, city) and lets the user pick another of the same partner or of an accepted buyer; the fix link goes to the establishment |
| `features/fiscal/components/{invoice-details.tsx:73-170, invoice-page.tsx:154-159, invoices-page.tsx:63-188}` | note views | link to the establishment |
| `features/fiscal/components/partner-tax-profiles-page.tsx:168-287`, `partner-tax-profile-dialog.tsx:45,65` | profile overrides per partner | overrides per establishment (or the whole partner) |
| `features/fiscal/import/{import-row.tsx:139-165, pdf-fields-dialog.tsx:58-108, api-types.ts:43}`, `invoice-attach-form.tsx:80-648`, `duplicatas-dialog.tsx:61-396` | received notes | show the matched establishment; "adicionar estabelecimento a X" on a root match |
| `features/finance/components/contract-buyers-editor.tsx:26-158`, `contract-buyers-section.tsx`, `contract-buyers-dialog.tsx`, `contract-page.tsx:245-285` | additional buyers, the root warning | the warning becomes a refusal plus "é estabelecimento do comprador" once the root is one partner |
| `features/finance/components/sale-price-dialog.tsx:214`, `sale-page.tsx:236,607,668`, `features/inventory/components/movement-form.tsx:1232`, `movement-page.tsx` | buyer of a sale or exit | buyer + establishment |
| `features/weighing/components/{link-alias-dialog.tsx:61,376, participant-aliases-page.tsx:85,295, alias-combobox.tsx:42, ticket-sections.tsx:307, ticket-status-block.tsx:59, ticket-correction-page.tsx:283}` | link and show scale codes | link to partner + establishment; show it |
| `features/audit/lib/audit-fields.ts:19` | audit labels | labels for establishment fields |
| filters, reports, titles, broker, employee, shareholder pickers | partner level | unchanged |

## 2. Schema and module contracts

### 2.1 party tables (migration `party/<ts>_add_partner_establishments`)

```sql
SET LOCAL lock_timeout = '5s';

ALTER TABLE party.partners ADD COLUMN document_root VARCHAR(14);
ALTER TABLE party.partners ADD COLUMN economic_group_id UUID;
ALTER TABLE party.partners ADD COLUMN merged_into_partner_id UUID;

CREATE TABLE party.partner_establishments (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  partner_id         UUID NOT NULL,
  name               TEXT NOT NULL,
  document           VARCHAR(14),
  state_registration TEXT,
  is_default         BOOLEAN NOT NULL DEFAULT false,
  created_at         TIMESTAMPTZ NOT NULL,
  archived_at        TIMESTAMPTZ,
  version            BIGINT NOT NULL DEFAULT 0,
  CONSTRAINT partner_establishments_partner_fk FOREIGN KEY (company_id, partner_id) REFERENCES party.partners (company_id, id),
  CONSTRAINT partner_establishments_id_company_key UNIQUE (id, company_id),
  CONSTRAINT partner_establishments_document_not_blank_check CHECK (document IS NULL OR document <> ''),
  CONSTRAINT partner_establishments_default_active_check CHECK (NOT (is_default AND archived_at IS NOT NULL))
);

CREATE UNIQUE INDEX partner_establishments_default_key ON party.partner_establishments (partner_id) WHERE is_default;
CREATE UNIQUE INDEX partner_establishments_fiscal_key ON party.partner_establishments (company_id, document, COALESCE(state_registration, '')) WHERE archived_at IS NULL AND document IS NOT NULL;
CREATE INDEX partner_establishments_partner_idx ON party.partner_establishments (company_id, partner_id);

CREATE TABLE party.establishment_addresses (
  establishment_id UUID PRIMARY KEY REFERENCES party.partner_establishments (id),
  company_id UUID NOT NULL,
  street TEXT NOT NULL, number TEXT NOT NULL, complement TEXT, district TEXT NOT NULL,
  city TEXT NOT NULL, city_code VARCHAR(7) NOT NULL, state VARCHAR(2) NOT NULL, zip VARCHAR(8) NOT NULL
);

CREATE TABLE party.economic_groups (
  id UUID PRIMARY KEY, company_id UUID NOT NULL, name TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL, archived_at TIMESTAMPTZ,
  CONSTRAINT economic_groups_id_company_key UNIQUE (id, company_id)
);
```

- `partners.economic_group_id` and `merged_into_partner_id` get composite FKs `(x, company_id)` added `NOT VALID` then validated in a second migration (no row has them, so nothing can break; ADR 0038's pattern).
- **Company isolation:** every key carries `company_id`: the establishment's FK to its partner is `(company_id, partner_id)` (the `UNIQUE (company_id, id)` on partners exists since `20261103120000_create_partner_phones`), the fiscal unique key starts with `company_id`, and the address row copies it. Other modules reference `(establishment_id)` as a bare UUID (boundary rule 3) and check it through the port with `company_id`, as they do for partners.
- **Fiscal uniqueness:** a CNPJ is one establishment (its IE is single); a CPF may have one establishment per IE. The unique key `(company_id, document, COALESCE(IE, ''))` covers both, plus a domain rule: two active establishments with the same CNPJ are refused whatever their IE. Archived establishments never collide.
- **`partners.document`, `state_registration` and `partner_addresses` stay** as the default establishment's mirror (written only by the aggregate, never read for a rule by new code). They keep `parceiros.csv`, `find_partner_documents`, `staff`, `payroll` and every old reader working. Dropping them is a later contract step that needs the user's approval and is not planned.
- **`partners.document_root`:** the CNPJ root (8 characters, alphanumeric CNPJ included, `Document::root`) or the full CPF; `NULL` for a partner without a document. Filled in the same migration (`DO` check: every partner with a document has it, `count` equal). It is **not unique** until the merge decision: today several partners per root are normal. A unique `(company_id, document_root) WHERE deleted_at IS NULL AND document_root IS NOT NULL` is a narrowing change for after the merge, with the user's approval (3.5, Q-3).

### 2.2 Domain rules (party)

- `Partner` aggregate owns `establishments: Vec<Establishment>` (1..N while the partner is active, 0 archived allowed beside them), saved with the partner's `version`.
- **Exactly one default** among active establishments. Archiving the default requires choosing another first ("Escolha outro estabelecimento como principal antes de arquivar este.").
- **CNPJ partner:** every establishment has a CNPJ whose root equals `partners.document_root` ("O CNPJ do estabelecimento deve ter a mesma raiz (8 primeiros dígitos) do parceiro."), and at most one active establishment per CNPJ.
- **CPF partner:** every establishment has the partner's CPF; several are allowed only with **different numeric IEs** ("Este CPF já tem um estabelecimento com esta inscrição estadual."); at most one `ISENTO` or without IE.
- **Partner without a document (#79):** exactly one establishment, without a document; a second one requires the partner's document first ("Informe o CPF ou CNPJ do parceiro antes de adicionar outro estabelecimento.").
- **Changing the partner's document** (an existing `update`) changes the default establishment's document; refused while the partner has more than one active establishment and the new root differs.
- **`name`** of the establishment: a label ("Cambará", "Fazenda Santa Rita"), 1..200 like other names; the default one is backfilled as "Principal".
- **Incomplete:** the partner keeps `missing_fields` = document, phone (ADR 0026, unchanged). Each establishment answers `fiscal_missing_fields` (address, a valid IE when the partner is a CNPJ contributor), shown on the screen and in the NF-e refusal. Nothing stored.
- **Audit:** `party.establishment.register/update/archive/set_default`, `subject_ids` = the partner; `personal_fields` `/document`, `/state_registration`, `/address/street|number|complement|district|zip`, as the partner's.
- **Remove / purge:** removing a partner keeps its establishments (as history; they are inactive through the partner). Purging deletes them and their addresses in the same transaction, before the partner.

### 2.3 IE validated per state

- New `shared_kernel::value_objects::StateRegistration` (moved from party's and fiscal's two copies, `fiscal/src/enterprise/value_objects/state_registration.rs`): `ISENTO`, or digits valid for the given UF by the SEFAZ/SINTEGRA check-digit rules of the 27 UFs (with a table-driven test per UF, taken from public samples).
- The establishment's UF is its address's `state`. A numeric IE without an address is refused ("Informe o endereço para validar a inscrição estadual.").
- **Rules change forward:** only new or changed establishments are checked. Backfilled IEs are kept as they are; the dry run (3.0) lists those that fail their UF's rule so the user can fix them. Issuing a note to an establishment whose IE fails its UF's check is refused with the existing `recipient_incomplete` ("A inscrição estadual não é válida para PR."), because SEFAZ would reject it anyway (Q-5).

### 2.4 Routes

- `GET/POST /partners/{id}/establishments`, `GET/PATCH /partners/{id}/establishments/{eid}`, `POST .../{eid}/archive`, `POST .../{eid}/unarchive`, `POST .../{eid}/default`. Permissions: `partner:read` / `partner:update` (no new permission; an establishment is part of the partner).
- `GET /partners` and `GET /partners/{id}` answer `establishments[]` (`id`, `name`, `document`, `state_registration`, `address`, `is_default`, `archived`, `fiscal_missing_fields`) and `economic_group`.
- `PATCH /sales/{id}` accepts `buyer_establishment_id` (must belong to the sale's buyer; refused once the sale has a note `processing` or `authorized`, through ADR 0037 D11's port).
- `PATCH /participant-aliases/{id}` accepts `establishment_id` (with or without `partner_id`; must belong to the resulting partner).
- `POST /invoices` (issue) and its preview accept an optional `recipient_establishment_id` (2.7).
- Economic groups: `GET/POST /economic-groups`, `PATCH /economic-groups/{id}`, `PATCH /partners/{id}` with `economic_group_id` (permission `partner:update`).

### 2.5 fiscal

- Port `PartnerDirectory::establishments(company_id, ids)` (2.1 shape) and `default_establishments(company_id, partner_ids)`, adapter in `app` over new party queries `find_establishment_details` and `find_default_establishments`.
- `fiscal.issued_invoices` gains `recipient_partner_id UUID NULL` and `recipient_establishment_id UUID NULL` (additive). New notes write both. History: an optional System backfill fills `recipient_establishment_id` from `fiscal.invoices.recipient_document` matched exactly to an establishment of the company (unmatched rows stay `NULL`; the note keeps `recipient_document` and its XML, which are the legal truth).
- `fiscal.establishment_tax_profiles (company_id, establishment_id, profile_id, PRIMARY KEY (company_id, establishment_id))`. The note's profile: the establishment's override → the partner's override (`partner_tax_profiles`, kept) → derived from the establishment's document and IE (`SystemTaxProfile::derive`, unchanged).
- Received notes: `by_documents` returns `(partner_id, establishment_id)`; `MatchQuery` keeps `partner_id`.

### 2.6 Events and contracts between modules (`shared_kernel`)

| Event / field | Published by | Payload | Consumed by |
|---|---|---|---|
| `TicketStockRequested.counterparty_establishment_id` | weighing | `Option<Uuid>`, `#[serde(default)]` | inventory (stores it on the movement) |
| `MovementRegistered.counterparty_establishment_id` | inventory | `Option<Uuid>`, `#[serde(default)]` | finance (the sale's `buyer_establishment_id`) |
| `PartnerEstablishmentArchived` | party | `company_id`, `partner_id`, `establishment_id` | weighing (keeps the alias's link but marks it, so the screen asks for a new one; nothing is cleared silently) |
| `PartnersMerged` | party (3.3) | `merge_id`, `company_id`, `target_partner_id`, `sources: [{ partner_id, default_establishment_id }]`, `merged_at`, `merged_by` | finance, weighing, inventory, fiscal, staff, farming, audit, party's own `company_links` |
| `PartnerMergeUndone` | party (3.4) | `merge_id`, `company_id` | the same |
| `PartnerPurged` | party | unchanged | unchanged |

- Old events in the outbox read with the new fields `None`, so the sale's establishment is then the buyer's default at read (2.7). Every handler is idempotent through the module's inbox (`docs/events-and-queries.md`).
- Ports stay read-only; nothing in another module writes party data.

### 2.7 Which establishment a note goes to, and #121

- **Recipient** = `recipient_establishment_id` chosen at issue, else `sales.buyer_establishment_id`, else the **default establishment of `sales.buyer_id`** at issue time.
- **#121 / ADR 0037 D10 becomes:** the recipient establishment's **partner** must be a buyer (principal or additional) of **every** contract the sale is allocated to: `establishment.partner_id ∈ ⋂ contract_buyer_ids`. Any establishment of such a partner qualifies, so a load of Frangos Pioneiro's contract invoiced to the Cambará unit needs no additional buyer. Refusal code `recipient_not_contract_buyer` (422), text by the PO ("O estabelecimento escolhido não é de um comprador de todos os contratos desta venda.").
- **The receivable:** the debtor stays the sale's buyer **partner**. ADR 0012 slice 2's re-point applies only when the recipient's partner differs from the sale's buyer (a genuinely different additional buyer), never for another establishment of the same partner.
- An archived establishment cannot receive a new note.

### 2.8 Economic group (optional)

- `party.economic_groups` + `partners.economic_group_id`: a label over partners with different roots. **Never** merges titles, credit or stock: it only groups reports (harvest position, titles by partner, receivables exposure) through a filter `economic_group_id` resolved by party's port into partner ids. No credit limit exists today, so "credit exposure" is a report of open receivables per group until a credit feature exists. It can ship last or wait (Q-6).

## 3. Migration plan (each step needs the user's OK where marked)

### 3.0 Dry run: read-only report, before anything (user runs it first)

A SQL script `docs/ops/124-partner-establishments-dry-run.sql`, run by DevOps on production inside `BEGIN TRANSACTION READ ONLY ... ROLLBACK`, exporting CSVs for the user. It reads across schemas only as a report (no code, no write; the boundary rules govern code, not an operator's read-only report). Per company:

1. **Merge groups:** active partners with a CNPJ, grouped by `left(document, 8)` with more than one partner: company, root, each partner's id, name, CNPJ, IE, UF, city, types, created at, and the proposed target (the head office `/0001` when present, else the oldest).
2. **Conflicts per group:** names that differ beyond normalization; addresses in different UFs (normal for branches, listed for review); different `person_kind`; one partner removed (removed partners are never merged); a pair seller/buyer of the same `finance.partner_contracts` (would break `seller_id <> buyer_id`: **blocks**); both in `finance.settings_shareholders` (deduplicated); `producer_withholdings` of the same tax with different switches (**blocks** until the user picks one); both with a `fiscal.partner_tax_profiles` override to different profiles (each becomes an establishment override, no loss); one being an additional buyer of a contract whose principal is the other (the row is dropped: it becomes an establishment); both in the same `finance.harvest_closing_owners` closing and product (**blocks**: a closed harvest is history; Q-7); open `service_contracts` of the same product for both (listed; the open-client rule is checked); `company_links` on both.
3. **Money and stock on both sides:** per partner of a group, open receivables and payables (count and sum), stock balances per product/harvest (with negative ones flagged), open contracts, pending sales without notes, notes `processing`.
4. **CPF partners with several partners sharing a CPF:** none can exist among active partners (unique document); listed only for removed ones (never merged).
5. **IEs that fail their UF's check** and establishments-to-be without an address (2.3).
6. **Counts** to compare after each phase: partners, partners by document kind, aliases linked, sales with a buyer, issued notes.

The user reviews the groups and answers per group: merge (with which target), or keep separate.

### 3.1 Phase A: one default establishment per partner (additive, zero behaviour change)

- Migration 2.1, then in the same migration: `INSERT INTO party.partner_establishments` one row per partner (removed ones included, so history has an establishment), `id = uuid v7` generated in SQL (`gen_random_uuid()` is acceptable for backfilled rows if v7 is not available in SQL; Q-10), `name = 'Principal'`, `document`, `state_registration` copied, `is_default = true`, `archived_at = NULL`; addresses copied from `partner_addresses`; `document_root` filled.
- `DO` checks in the same migration: establishments count = partners count; defaults count = partners count; addresses count = `partner_addresses` count; per company, the multiset of `(document, state_registration)` equal on both sides; raise otherwise.
- Removed partners may share a document with an active one, so their establishments are backfilled **archived** (`archived_at = partners.deleted_at`, `is_default = false`, as `partner_establishments_default_active_check` requires); the `DO` check counts defaults against active partners only. The fiscal unique key then cannot fail: it covers active establishments only, and active partners' documents are already unique per company. Restoring a removed partner (if ever) unarchives its establishment and marks it default.
- Code: the party aggregate dual-writes (partner fields ↔ default establishment). No reader changes. Old API instances keep working (they ignore the new tables); new instances read the same values. Rollback: the down file drops the new tables and columns (development only).

### 3.2 Phase B: establishment references in other modules (additive), then their backfill

- Additive columns, all nullable, no FK across modules: `finance.sales.buyer_establishment_id`, `inventory.movements.counterparty_establishment_id`, `weighing.participant_aliases.establishment_id`, `fiscal.issued_invoices.recipient_partner_id`, `recipient_establishment_id`; indexes `(company_id, <column>) WHERE <column> IS NOT NULL` (movements and tickets: `CREATE INDEX CONCURRENTLY` in a migration of its own).
- **Meaning of `NULL`:** "the partner's default establishment". So no backfill is needed for behaviour, and none is done for sales, movements or aliases in this phase: the default is resolved at read time. This keeps the release with zero behaviour change.
- **Backfill that is needed, done just before a merge (3.3), per source partner only:** the rows that point to a source partner with `NULL` establishment get the source's default establishment id from the event payload (`sources[].default_establishment_id`), so after the merge they still mean the same fiscal registration. That is the only point where `NULL` would change meaning.
- Optional history backfill: `fiscal.issued_invoices.recipient_establishment_id` from `recipient_document` (2.5), a System job, idempotent (`WHERE recipient_establishment_id IS NULL`), counts reported.
- `NOT NULL` on any of these columns is **not** planned (a narrowing change, it would need the user's approval and gains nothing).

### 3.3 Phase C: the optional merge of partners sharing a CNPJ root (user's OK per group)

**Usecase** `party::merge_partners` (owner only, never the assistant), `POST /partner-merges` with `{ target_partner_id, source_partner_ids[] }`, and a preview `POST /partner-merges/preview` that runs the checks of 3.0 items 2–3 through ports and answers the plan without writing.

**In party, one transaction:**
1. Load target and sources `FOR UPDATE` (by `id` order); refuse when any is removed or merged, of another company, without a CNPJ, with a different root, or when a blocking conflict exists (read through ports: partner contracts between them, withholding switches, harvest closings).
2. Move every establishment of each source to the target (`partner_id = target`, `is_default = false`): **establishment ids never change**, so every establishment reference in other modules stays valid.
3. Phones, payment accounts: moved to the target (their `primary` stays only on the target's primary; the sources' become non-primary). Company links: repointed to the target (unique `(farm, grain_merchant)`: a duplicate link is dropped, keeping the target's).
4. Each source: `deleted_at = now()`, `merged_into_partner_id = target`. The document of a source stays on its row (history); the unique partner key ignores removed rows.
5. `party.partner_merges (id, company_id, target_partner_id, created_at, created_by, undone_at)` and `party.partner_merge_sources (merge_id, partner_id, default_establishment_id)`.
6. Audit `party.partner.merge` with before/after, `subject_ids` target + sources. Publish `PartnersMerged`.

**In each module, on `PartnersMerged` (inbox, idempotent: every statement is `WHERE <col> = source`, a rerun touches nothing), one transaction per module:**

| Module | Repoint | Unique keys / conflicts |
|---|---|---|
| finance | `contracts.partner_id`, `contract_buyers.partner_id` (drop the row when it would equal the contract's principal or duplicate the target), `sales.buyer_id` (first `buyer_establishment_id = COALESCE(buyer_establishment_id, source_default)`), `purchases.producer_id`, `withdrawals.producer_id`, `input_purchases.supplier_id`, `freights.carrier_id`, `titles.partner_id`, `brokerages.broker_id`, `withholding_taxes.payee_id`, `monthly_withholdings.payee_id`, `producer_withholdings` (same switch: dedupe; different: blocked earlier), `settings_shareholders` (dedupe), `partner_contracts.seller_id/buyer_id` (pair blocked earlier), `service_contracts.partner_id`, `employee_payments.employee_id`, `harvest_closing_tickets.customer_id`, `harvest_closing_owners.owner_id` (blocked earlier on a shared closing+product) | `DO`-style guard inside the handler: counts and sums of titles, sales, stock-relevant quantities per company unchanged before/after; raise → retry/alert, nothing half-written |
| inventory | `movement_lines.owner_id`, `movements.counterparty_id` (with `counterparty_establishment_id = COALESCE(…, source_default)`), `stock_balances`: rows of the source **summed into** the target's row of the same `(product, harvest)`, then deleted | the per-company sum of quantity and value per product/harvest equal before/after |
| weighing | `participant_aliases.partner_id` (with `establishment_id = COALESCE(…, source_default)`) | none (unique key has no partner) |
| fiscal | `partner_tax_profiles`: a source override becomes an `establishment_tax_profiles` row for each of the source's establishments, then deleted; `issued_invoices.recipient_partner_id` | PK per establishment: no conflict |
| staff, farming | employee partner ids (CPF partners never merge, so none expected), harvest destinations | — |
| audit | adds the target to the `subject_ids` of records naming a source (additive), so a search by the target finds the history; records themselves never change | — |

- **Merge log for undo:** every handler writes `<module>.partner_merge_log (merge_id, table_name, row_id, column_name, old_value, new_value)` for each row it changes, and the pre-merge `stock_balances` rows it summed. This is what makes 3.4 possible.
- **During the merge's propagation** (seconds): writes naming a source get `NotFound` from the ports (the source is removed), so nothing new points to it.
- **History and NF-e:** notes keep their XML and `recipient_document`; `recipient_establishment_id` is untouched; `recipient_partner_id` moves to the target. A title's history (settlements, offsets) stays on the title row, which only changes `partner_id`.
- **MCP references:** `GET /partners/{source}` answers 404 for writes and, for reads, the removed partner with `merged_into: { id, name }`; the enricher `name_of` and `generic.rs:574` follow `merged_into`. Old ids in the assistant's context keep resolving to a name.
- **Order of runs in production:** one group first (the user's choice), check the counts, then the others, each with the user's OK.

### 3.4 Rollback

- Production rolls forward. **Undo** is a usecase (`POST /partner-merges/{id}/undo`, owner only, `PartnerMergeUndone`): each module restores the logged rows (`old_value` where the row still has `new_value`), splits the stock balance back from the logged pre-merge rows **plus** the movements created after the merge (attributed by their establishment, else refused for that product), and party restores the sources (`deleted_at = NULL`, establishments, phones, accounts back). It is refused when the target got records after the merge that cannot be attributed to one side (a new title to the target, a new contract): the screen lists them. So the practical window is "before the merged partner is used".
- Before the first production merge: a fresh database backup (DevOps), kept until the user confirms the merged data. It is the last resort, not the plan.
- Phase A and B are additive: their rollback is "don't use the new columns"; the down files are for development.

### 3.5 Phase D (later, with approval): the root becomes the partner's key

- After the merges the user wants, a narrowing migration adds the unique `(company_id, document_root) WHERE deleted_at IS NULL AND document_root IS NOT NULL` on partners, preceded by a `DO` block that raises when any company still has two active partners with one root. From then on, registering a partner whose root exists answers "Este CNPJ é da mesma empresa que X: adicione como estabelecimento." with the action. Without this phase, the same is a warning only (Q-3).

### 3.6 What needs the user's explicit OK

1. Running the dry run on production (read-only, but it reads every company's partners).
2. Each merge group (or the whole list), and the target of each group.
3. The blocking cases (harvest closings, partner contracts between the two, withholding switches).
4. Phase D's unique key.
5. Any history backfill of `issued_invoices.recipient_establishment_id` (additive, but it touches notes' rows).

## 4. Slices (each ≤ 1 day, in order)

| # | Slice | Changes | Track |
|---|---|---|---|
| S0 | Dry-run script | `docs/ops/124-partner-establishments-dry-run.sql` + a how-to; no code | Normal (read-only, no release); the run is DevOps with the user's OK |
| S1 | party: tables + backfill + dual-write | migration 2.1 + `DO` checks; `Establishment` entity; aggregate dual-writes; no route | Full (migration) |
| S2 | shared_kernel `StateRegistration` per UF | value object, 27 UFs, tests; party and fiscal use it (fiscal keeps lenient read of old values) | Full (fiscal validation) |
| S3 | party: establishment routes and rules | routes 2.4, CNPJ-root rule, CPF+IE rule, audit, `find_establishment_details`, `find_partners_by_document` with establishments, export file, OpenAPI; MCP operations | Full (isolation) |
| S4 | frontend: establishments on the partner | partner form section, `EstablishmentSelect`, duplicate dialog root suggestion | Normal |
| S5 | fiscal: recipient = establishment | port, `issued_invoices` columns, `establishment_tax_profiles`, recipient choice at issue, the #121 rule as 2.7 (with ADR 0037 B-slices already built; else only the single-contract form), received notes match establishments | Full (NF-e, money) |
| S6 | frontend: NF-e and tax profiles | issue dialog shows/picks the establishment; refusal fix link; tax profile per establishment; import row "adicionar estabelecimento" | Normal |
| S7 | weighing + inventory + finance: the establishment along the chain | alias `establishment_id`; event fields; `movements.counterparty_establishment_id`; `sales.buyer_establishment_id` + `PATCH`; `find_sales` field | Full (events, migration) |
| S8 | frontend: aliases and sales | link-alias dialog, ticket and sale pages | Normal |
| S9 | contract buyers rule | refuse an additional buyer of the principal's root when the root is one partner; editor message | Full (contracts) |
| S10 | merge: party usecase + preview + logs | `partner_merges`, `PartnersMerged`, party side (3.3 steps 1–6) | Full |
| S11 | merge: module handlers | finance, inventory, weighing, fiscal, staff, farming, audit handlers + logs + guards | Full (split in two days if finance's handler is large: S11a finance, S11b the rest) |
| S12 | merge: undo + screen | `PartnerMergeUndone` handlers, merge/preview/undo screen | Full |
| S13 | Economic groups (if wanted) | table, routes, filter in reports | Normal |
| S14 | Phase D (if approved) | unique root key | Full |

S1–S9 deliver establishments with no merge. S10–S12 deliver the merge, run only after the dry run and the user's OK per group.

## 5. Questions for the user (each with a recommendation)

1. **Q-1 Merge at all?** Merge existing partners that share a CNPJ root into one partner with N establishments, or only use establishments for new cases? **Recommendation:** build establishments first (S1–S9); run the dry run; merge only the groups you approve, one group first.
2. **Q-2 Target of a group:** the head office (`/0001`) when registered, else the oldest partner; its name becomes the partner's name, the others' names become establishment labels. **Recommendation:** yes, with the option to choose per group in the preview.
3. **Q-3 After merging, block a second partner with the same CNPJ root?** **Recommendation:** yes (Phase D), after the merges; before that a warning with "adicionar como estabelecimento".
4. **Q-4 Name on the NF-e:** the partner's legal name for every establishment (the same legal person), or a legal name per establishment? **Recommendation:** the partner's name; an establishment's label is never printed on the note.
5. **Q-5 IE per state:** strict check-digit validation per UF for new and changed establishments, and refuse issuing a note to an establishment whose IE fails? Existing IEs are kept and listed in the dry run. **Recommendation:** yes.
6. **Q-6 Economic group:** build now, or later? It only groups reports (there is no credit limit today). **Recommendation:** later (S13), after the merge.
7. **Q-7 Blocking conflicts in a merge** (both partners in the same closed harvest's balances, a partner contract between them, different Funrural switches): block the group until you resolve it by hand? **Recommendation:** block and list; no automatic choice.
8. **Q-8 Establishments beyond sales:** also on purchases (the producer's IE on his note), input purchases (the supplier's note) and freights (the carrier's CNPJ on the NF-e)? **Recommendation:** not in this delivery: only sales, NF-e and scale codes; the rest as a follow-up when a case appears.
9. **Q-9 Assistant:** may the assistant register and edit establishments (like partners, with confirmation), but never merge? **Recommendation:** yes.
10. **Q-10 Removed partners** get an archived establishment in the backfill (so history has one) and are never merged. **Recommendation:** yes.
11. **Q-11 Undo window:** undoing a merge only while the merged partner has no new records that can't be attributed to one side; plus a database backup before the first merge. **Recommendation:** yes.
12. **Q-12 Additional buyers that become establishments:** after a merge, an additional buyer that was another CNPJ of the principal's root is removed from the contract (it is now an establishment of the principal, and still receives loads and notes). **Recommendation:** yes.
