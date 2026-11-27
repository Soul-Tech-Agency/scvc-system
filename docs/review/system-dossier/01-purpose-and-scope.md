# 01 — Purpose and scope

Source: the production lineage, read-only at `agent/dossier` = `origin/main` = `build/first-round` (HEAD `ed520ad6`, "docs(delivery): manual movement reversal delivery record"). Material from in-flight branches is labelled **IN PROGRESS — branch X, not in production**. The archived, abandoned lineage `archive/main-2026-11-20` exists. It was frozen by the user's "canonical lineage" decision of 2026-11-24 (`docs/delivery/decisions.md`, on `origin/agent/w192` line 473), and this section does not use it.

Status vocabulary: IMPLEMENTED (code + tests), PARTIAL, SPEC ONLY, IDEA, NOT STARTED.

## 1. What the system is for

- `CLAUDE.md` (root): "System for managing grain storage and trading (armazenagem e comercialização de grãos), for farms and grain merchants."
- `backend/openapi.json` `info`: title "Management API", description "API for managing grain storage and trading.", version `0.1.0`. It has 320 paths and 476 operations.
- **Product name.** "SCVC Sistemas", by user decision on 2026-10-27 (`docs/delivery/decisions.md` line 125; `docs/delivery/log/2026-10-27-product-name.md`). The OpenAPI title and the package names stay "Management" on purpose: they are developer-facing names, per the same log.
- **Company kinds.** There are exactly two: `CompanyKind::Farm` ("Fazenda") and `CompanyKind::GrainMerchant` ("Cerealista"). They are used across modules, for example `backend/crates/payroll/src/enterprise/entities/charge_profile.rs` `ChargeRates::default_for`. Spec `docs/product/features/farm-vs-grain-merchant.md` (backlog #58) describes the farm's menu without the cerealista's features (lousa, grain purchases, …).
- **Functional scope**, by the backend modules in `backend/Cargo.toml` `members`:
  - `party`: users, companies, members, partners.
  - `auth`: login, sessions, integration keys, assistant OAuth.
  - `inventory`: products, safras, movements, balances, average cost.
  - `weighing`: scale tickets, romaneio import.
  - `finance`: accounts, titles, contracts, fixação, lousa/board prices, purchases, sales, withdrawals, Funrural withholding, barter, sócio contracts, shared accounts.
  - `fiscal`: NF-e issuing, received notes, invoice import.
  - `payroll`: the accountant's payroll recorded, never recalculated.
  - `staff`: employees, time clock, salary.
  - `tasks`; `procurement`: purchase requests and quotes; `farming`: talhões, plantings, applications, harvest records.
  - `drying`: dryer log and drying cost. The user decided to remove it; see 06.
  - `notification`, `audit`, `data_export`, `shared_kernel`.
  - Separate binaries: `backend/mcp` (the AI-assistant MCP server) and `desktop/scale-app` (Windows scale reader, Tauri).
- **Architecture of tenancy.** One deployment already serves many companies. Every company-scoped row carries `company_id`, and a user can belong to several companies:
  - `auth.assistant_connection_companies` in `backend/crates/auth/migrations/20261028180000_create_assistant_connection_companies.up.sql`.
  - Company links in `backend/crates/party/migrations/20261027180000_create_company_links.up.sql`.
  - ADR 0005 (multi-company assistant connection).
  - ADR 0025 (accounts shared between companies of the same owner).
  - A platform admin above companies is specified but NOT STARTED: `docs/product/features/platform-admin.md`, ADR 0014; no `admin` route in `backend/openapi.json`.

## 2. Which companies it serves

| Company named in the brief | Found in repo? | Evidence |
|---|---|---|
| Fazenda Bandeirantes | Only as sample text in a screen mock | `frontend/docs/design/screens/payroll/relatorios.md` lines 87, 91 |
| Fazenda Vera Cruz | **NOT FOUND** | none in the production lineage, nor in the in-flight refs grepped (`port/cameras-service-contracts`, `agent/po-rules`, `agent/w192`, `agent/fa-po`) |
| SCVC Cerealista Ltda | "SCVC Cerealista" only as sample text in the same mock | `frontend/docs/design/screens/payroll/relatorios.md`; the exact string "Cerealista Ltda" is NOT FOUND |

Company facts recorded as user decisions (not as code):

- **The cerealista's tax regime is Lucro Real**, so CST and not CSOSN. Per-profile tax values stay Pending until the accountant answers. Source: `origin/agent/w192:docs/delivery/decisions.md` line 520, 2026-11-27.
- **The farm is an individual rural producer**, FPAS 604, with no employer INSS/RAT (Funrural substitution). Source: user brief 2026-11-05, decisions.md line 315.
- **The scale is a Balanças Jundiaí program** (`gerenciadorpesagem.exe`, SQL Server). Sources: `desktop/scale-app/docs/bj-source.md`; ADR 0006; decisions.md lines 163 and 172.
- **First service-contract client: Porto Cereais LTDA.** IN PROGRESS — `port/cameras-service-contracts`, not in production. Sources: `docs/product/features/service-contracts.md` line 13; ADR 0034 D11.
- **The owner's sócios** appear by name in decisions.md (for example line 455: a correction transfer between two sócios). Those are personal data and are not repeated here.

## 3. Stated plan to sell the system to other companies

The evidence is explicit, but only in decisions and specs. No commercial feature (plans, billing, tenant onboarding) is built.

1. **User decision, 2026-11-23** (#85 live cameras, request v3), marked by the user as "taken, not to reopen": "the system will be sold to other companies, so no Ultralytics/YOLO (AGPL-3.0) and no AGPL/GPL/SSPL code or model weights without the user's explicit approval". Source: `docs/delivery/decisions.md` line 463 on `origin/agent/w192` (also on `port/cameras-service-contracts` and `agent/po-rules`). IN PROGRESS — not on `origin/main`'s decisions.md, which stops at the 2026-11-19 entries.
2. **Live cameras spec, AC-57 and Q-P9**: "LGPD: recordings are images of people, and the system may be sold to other companies". Source: `docs/product/features/live-cameras.md` lines 101 and 217 (IN PROGRESS — `port/cameras-service-contracts`).
3. **Licence gate in CI** (#85 S1-G, ADR 0033 D14). It enforces a permissive-licence allow-list for Rust and Node dependencies (`.github/workflows/license-gate.yml`, `.github/scripts/license-gate.mjs`, `backend/deny.toml`). It was decided by the user on 2026-11-27 (decisions.md lines 501–506). IN PROGRESS — `port/cameras-service-contracts`.
4. **User answer D, 2026-11-27**: "rebuild the **pre-first-client** priority list with the current backlog". Source: decisions.md line 529 on `origin/agent/w192`.
5. **Platform admin request**, user 2026-11-04: "eu quero que haja uma parte 'administrativa' da aplicação, onde eu consiga fazer atendimento com os donos das companhias…". Source: `docs/product/features/platform-admin.md` History.
   - The same spec, §4, says "Typical for this SaaS" and lists suspend/reactivate and "Plans, billing, and usage" as **not planned unless the user asks**.
   - `docs/product/backlog.md` "Why this order": the account-recovery slice "should still come before many customers depend on the system".
6. **#84 S1** (user, 2026-11-24): "no price in code, seed or migration; the price is a field of the service line". This is a deliberate genericity rule. Source: decisions.md line 469.

Status of commercial readiness:

| Item | Status |
|---|---|
| Multi-tenant data model | IMPLEMENTED |
| Platform admin, support, account recovery | SPEC ONLY: #23, ADR 0014; redefined on 2026-11-27 as a minimal owner-only role, see 06 |
| Plans, billing, suspension | IDEA: listed and explicitly not planned, platform-admin.md §4 |
| Self-service onboarding of a new customer | UNKNOWN: companies are created by users through `party` routes (`/companies`); no customer onboarding spec found |
| White-label or branding per customer | NOT STARTED: see §4, brand hardcoded |

## 4. What is hardcoded or specific to Grupo SCVC

Method: `git grep` on the production lineage for company names, CNPJ patterns, "SCVC", bank names, Funrural rates, person names and the sack weight. For `.rs` files, a hit counts as production code only if it is not in a test file and sits above the file's first `#[cfg(test)]`.

### 4.1 In production code or production configuration (affects multi-company or commercial use)

| # | What | Where | Impact |
|---|---|---|---|
| H1 | Brand "SCVC Sistemas" is a compile-time constant in the web app | `frontend/src/lib/brand.ts` (`export const APP_NAME = "SCVC Sistemas"`), used by `app/layout.tsx`, `components/shared/app-sidebar.tsx`, `brand-mark.tsx`, `document-title.tsx`, assistant consent and connections pages, purge and export texts | Rebranding or white-label needs a rebuild. The backend instead reads `APP_NAME` from the environment (`backend/app/src/config.rs` line 160, required). |
| H2 | MCP OAuth metadata `resource_name: "SCVC Sistemas"` | `backend/mcp/src/http.rs` `protected_resource_metadata`, line 67 | This is the name shown in Claude's connector for every customer; it is not configurable. |
| H3 | Deploy stack named `scvc`; default `APP_NAME` | `deploy/docker-compose.yml`: `name: scvc`; DB user and database `scvc`; containers `scvc-postgres`, `scvc-rustfs`, `scvc-backup`, `scvc-backup-files`; `APP_NAME: ${APP_NAME:-SCVC Sistemas}`; `BACKUP_S3_PREFIX` default `scvc`. Also `deploy/env.example`, `docs/deploy/easypanel.md` | One production stack serves all companies. Names are cosmetic for SaaS, but they block a second isolated install on the same host without edits. |
| H4 | Scale desktop app branding and identity | `desktop/scale-app/app/src-tauri/tauri.conf.json` (`productName` "SCVC Balança", `identifier` `br.com.scvc.balanca`, window title "Balança · SCVC Sistemas"); `desktop/scale-app/crates/shell/src/paths.rs` `APP_DIR = ["SCVC","Balanca"]`; `crates/secrets/src/lib.rs` `SERVICE = "SCVC Balança"`; `app/src-tauri/src/runtime.rs` line 500; `app/ui/index.html`; `app/ui/src/main.ts` line 41; `crates/core/src/api.rs` user agent `scvc-balanca/` | Branding is fixed. |
| H5 | Scale app updates and downloads come from a **personal GitHub account's public repo** | `desktop/scale-app/docs/release.md` (`LvDias/scvc-balanca-releases`, token owner); `.github/scripts/scale_release.py`, `publish-scale-release.sh`; `deploy/env.example` `SCALE_APP_DOWNLOAD_BASE_URL` example. Backend validation: `backend/app/src/config.rs` lines 527/560 (error text only), `backend/app/src/gateways/scale_program_host.rs` (tests) | The only release channel is tied to one person's account. The backend host is configurable, but the release pipeline is not. |
| H6 | Scale integration supports **only the Balanças Jundiaí program** | `desktop/scale-app/crates/source-bj` is the only `ScaleSource` implementation (`crates/core` defines the trait, ADR 0006). `crates/source-bj/src/db.rs` `SKIPPED_TYPES` (TicketType 3 and 4, from SCVC's database per decisions.md line 172). `skip_product_ids` is a setting (`crates/source-bj/src/lib.rs` line 38) | Another customer with a different scale program needs a new source crate. |
| H7 | **Payroll rubrics of the SCVC farm's accountant seeded into every Farm company** | `backend/crates/payroll/src/application/usecases/defaults/ensure.rs` (`EnsurePayrollDefaultsUseCase`, run as a route layer per `backend/crates/payroll/CLAUDE.md` lines 18–19) calls `farm_october_2026` in `backend/crates/payroll/src/enterprise/entities/rubric.rs` line 228: 11 rubrics with accountant codes `8781` "Dias normais", `8783` "Dias férias", `150` "Horas extras 50%", `250`, `512`, `807`, `931`, … | Any new farm gets SCVC's accountant's rubric codes, which are tied to one accounting system. This is a strong blocker for other customers. |
| H8 | Employer-charge defaults per company kind mirror SCVC's setup | `backend/crates/payroll/src/enterprise/entities/charge_profile.rs`. `ChargeRates::farm_default`: `RuralIndividual`, FPAS `604`, employer INSS 0, RAT 0, FGTS 8%, Funrural substitution, Salário-Educação 2.5%, INCRA 0.2%. `grain_merchant_default`: `Company`, `TaxRegime::LucroReal`, FPAS `515`, employer INSS 20%, **RAT 0%**, Senac 1%, Sesc 1.5%, Sebrae 0.6%. Seeded by `ChargeProfile::seed` via `default_for(kind)` (line 203) | A farm as a legal entity, a Simples merchant, or a cooperative gets wrong defaults. They are editable, since the profile has create/supersede use cases. RAT 0% for a company is questionable (open question). |
| H9 | Single time zone `America/Sao_Paulo` ("Brasília") | `backend/app/src/jobs/certificate_expiry.rs`, `expired_documents.rs`, `fiscal_retention.rs`, `backend/app/src/adapters/finance_salary_directory.rs`, `backend/app/src/router.rs` line 3566; many module docs say "Brasília" | Customers in MT, MS, RO, AM, AC (UTC−4/−5), a large share of grain production, get day boundaries one or two hours off. |
| H10 | National holidays only | `backend/crates/shared_kernel/src/calendar.rs` (Easter-based plus fixed; decision recorded in `backend/crates/finance/docs/receiving-capacity.md` line 39) | State and municipal holidays are not modeled. |
| H11 | Sack = 60 kg, defined in several places | `backend/crates/finance/src/enterprise/value_objects/money.rs` `GRAMS_PER_SACK`; `backend/crates/farming/src/application/usecases/figures.rs` `SACK_GRAMS = 60_000`; `backend/crates/drying/src/enterprise/value_objects/drying_cost.rs` `SACK_KG = 60` | Fine for soja, milho and trigo. Other crops (for example arroz, 50 kg) are not supported. The constant is duplicated. |
| H12 | Only two company kinds | `CompanyKind::{Farm, GrainMerchant}` (shared kernel) | Cooperatives, tradings, input retailers or a farm operating as a cerealista are not modeled. |
| H13 | A natural person's full name in OpenAPI examples | `backend/crates/finance/src/infra/http/harvest_closing.rs` lines 37/264, `harvest_position.rs` line 20, `settings.rs` line 36 (`example = "Marco Antonio M… R…"`, abbreviated here). Short first-name examples appear in `partner_contract.rs`, `procurement/src/infra/http/common.rs`, `weighing/src/infra/http/ticket.rs` and `participant_alias.rs`. Published in `backend/openapi.json` and `frontend/src/lib/api/schema.ts` | Personal data (it appears to be a sócio, per decisions.md line 455) ships in the public API schema. |
| H14 | `"Cartão SCVC"` as an OpenAPI example | `backend/crates/finance/src/infra/http/intercompany.rs` line 84, `settlement.rs` line 79, `sharing.rs` lines 74/106 | Cosmetic. |
| H15 | Container user `scvc` | `backend/Dockerfile` lines 16–17 | Cosmetic. |

Checked and clean:

- **Migrations carry no SCVC data.** Only two migrations contain `INSERT` (`auth/20261028180000_create_assistant_connection_companies.up.sql` and `party/20261103120100_fill_partner_phones.up.sql`), and both copy existing rows. No migration sets a monetary or tax-rate `DEFAULT`.
- **The Funrural rate is not hardcoded** in production code. Withholding taxes and rates are a per-company registry (`finance` `withholding_tax`). The value `163` (1.63%) appears only in tests, for example `backend/crates/finance/src/application/usecases/purchase/register.rs` test module.
- **Fees are per-company settings**: withdrawal fee, drying/cleaning fee and payment terms are in `finance.settings` (see `docs/ops/farm-grain-merchant-records.sql` header).
- **No hardcoded production domain** in `deploy/` or `docs/deploy/`.
- **No real-company CNPJ found in production code.** The CNPJ-pattern hits are test fixtures with valid check digits: `11.222.333/0001-81`, `11.444.777/0001-61`, `12.345.678/0001-95`, `45.723.174/0001-10` (`backend/crates/shared_kernel/src/nfe/fixtures.rs` `RECIPIENT_CNPJ`, `backend/crates/fiscal/src/application/usecases/fixtures.rs` `BUYER_CNPJ`), `04.597.362/0001-62` (`backend/app/src/router.rs` test). Whether `45.723.174/0001-10` or `04.597.362/0001-62` belongs to a real company is UNKNOWN. The first also appears as an OpenAPI example (`backend/crates/fiscal/src/infra/http/invoice.rs` line 1186).

### 4.2 Tests, fixtures and docs only (no runtime effect)

- **"Sicredi" / "Sicredi PJ" / "Banco do Brasil" as account names** in finance tests: `account/update.rs`, `transaction/update.rs`, `settlement/update.rs`, `receiving_capacity.rs` (test modules), `backend/crates/finance/src/enterprise/entities/account.rs` line 299 (test), `backend/mcp/src/corrections.rs` line 763 (test). Also in many `frontend/**/*.test.tsx` and `frontend/e2e/*.spec.ts` files.
- **"Integrada" and "Procer"**: no hit as company names in the production lineage. NOT FOUND.
- **`docs/ops/*.sql`** are read-only SQL to run on production. They contain no company literals.
- **The SCVC logo and reference PDFs** sit in the user's inbox (`inbox/specs/ficha-aplicacao/`). They are copied to `docs/product/features/printable-forms/logo-scvc.png` on `origin/agent/fa-po` (IN PROGRESS). The inbox request says "Layout must match the reference PDF exactly: SCVC logo, green palette" (`request.md` line 23). The user later changed the scope to a user-built template builder with a per-company logo (decisions.md line 485; spec #87 v5), so the logo is no longer meant to be hardcoded.

### 4.3 Regional or market assumptions (not SCVC-specific, but limit the market)

- **Brazil only**: pt-BR and BRL formatting (`frontend/src/lib/formatters.ts`), NF-e/SEFAZ, CPF/CNPJ, Funrural, FPAS.
- **The `alqueire` unit** in the Ficha de Aplicação request (`inbox/specs/ficha-aplicacao/request.md`). The alqueire differs by region (paulista ≈ 2.42 ha, mineiro/goiano ≈ 4.84 ha). Whether spec #87 or farming fixes its size is UNKNOWN. `farming` uses hectares, per backlog #39.

## Open questions for the product owner

**Commercial / platform**
1. Is selling the system (SaaS, many unrelated customers on one deployment) a confirmed goal with a date? Or is "may be sold" (decisions.md line 463) only a licensing precaution? Who is the "first client" in decision D of 2026-11-27?
2. Will customers share the one production stack (`deploy/docker-compose.yml`), or get one install each?
3. Should the brand stay "SCVC Sistemas" for other customers, or should `frontend/src/lib/brand.ts` and `backend/mcp/src/http.rs` read it from configuration?
4. Plans, billing and company suspension are "not planned unless the user asks" (platform-admin.md §4). Are they needed before the first external customer?

**payroll**
5. Should `farm_october_2026` (the SCVC accountant's rubric codes) be seeded for every new Farm, or only offered as a template?
6. Are the `grain_merchant_default` values (Lucro Real, FPAS 515, RAT 0%) right for SCVC? Are they acceptable as defaults for other merchants?

**weighing / scale-app**
7. Will other scale programs (besides Balanças Jundiaí) be supported? Should the release channel move off a personal GitHub account?

**shared_kernel (time and units)**
8. Must companies in UTC−4 states be supported (time zone per company)? Are state and municipal holidays needed in payment terms?
9. Are crops with sack weights other than 60 kg in scope?

**party**
10. Are other company kinds (cooperative, trading, farm acting as a merchant) planned beyond `Farm` and `GrainMerchant`?

**docs / privacy**
11. May a sócio's full name stay in the public OpenAPI examples (H13), or should it be replaced?
