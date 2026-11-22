# Feasibility: the Receita Federal tax calculator (CBS, IBS, IS)

**Date:** 2026-11-21 · **Status:** decided by the user on 2026-11-21 (section 0); the design is in sections 10 to 13, not implemented · **Read at:** the default branches of the three repositories on 2026-11-21 (regime regular `1.7.2`, Simples Nacional `1.0.2`).

## 0. Decisions taken (2026-11-21, backlog #26)

1. **Option A:** the IBS and CBS values on the notes come from the official calculators, run as our own services; the accountant's rule keeps the classification (CST, `cClassTrib`), not the values.
2. **Java on the server: allowed.**
3. **When:** together with #11 and #12, on their way to production.
4. **First slice:** only the NF-e of a sale (`IssueInvoiceUseCase`).
5. **Simples Nacional is in:** there are clients in the Simples, and the user's own grain merchant is in it, so the Simples calculator comes too.

Still open: section 9.

## 1. What each repository does

All three are MIT, published by the Receita Federal (built by Serpro, Java package `br.gov.serpro.rtc`), with a changelog, semantic versions, ADRs, and a roadmap.

| Repository | What it does | Language / runtime | Data |
|---|---|---|---|
| `calculadora-rtc-regime-regular` | REST API (`/api/calculadora`, port 8080) that computes CBS, IBS (state and municipal parts), and Imposto Seletivo for one operation of the regime regular, item by item; serves the official tables as "dados abertos" (CST, `cClassTrib`, legal grounds, NCM, NBS, reference rates); builds and validates the IBS/CBS XML groups of NF-e, NFC-e, NFS-e against the XSD; unified tax base of NF-e/NFS-e | Java 25, Spring Boot 4.1.2, Maven; formulas stored as JEXL expressions in the data (ADR001) | an embedded **SQLite** file opened read-only (ADR004), built from 70+ Flyway scripts in `flyway/sql` (ADR009) |
| `calculadora-rtc-simples-nacional` | REST API (port 8082) that computes CBS and IBS for an issuer in the **Simples Nacional** (activities, annexes, Fator R) | Java 25, Spring Boot 4.1.2 | the same SQLite file, built from the regime regular's Flyway scripts |
| `calculadora-rtc-gerador-danfse` | HTTP service that renders the **DANFSe** (the PDF of a service note, NFS-e) from its XML; also builds to WebAssembly | Go 1.27, Echo; Docker image on `alpine` | an in-memory catalog of places |

- Two endpoints compute: `POST /regime-geral` fails the whole operation at the first error (422); `POST /observabilidade/regime-geral` answers 200 with a state per item (`CALCULADO`, `CALCULO_SIMULADO`, `INCONSISTENCIA_ENTRADA`, `NAO_IMPLEMENTADO`, `FALHA_TECNICA`) and a calculation memory in text.
- The DANFSe generator is for services (NFS-e). This system issues NF-e for goods (grain), and `fiscal` already renders the DANFE (see `backend/crates/fiscal/CLAUDE.md`, Issuing engine), so this repository doesn't apply. The Simples Nacional calculator applies only if a client company (or the farm issuing with a CPF) is in the Simples Nacional.
- The Receita also runs an online install (`piloto-cbs.tributos.gov.br/servico/calculadora-consumo`), the reference the offline package compares its version with (`GET /versao/status`).

## 2. How it could be integrated

The calculator **does not classify the operation**: the caller sends the CST and the `cClassTrib` of each item (and, from 2027, the nominal rates; see section 3). It checks that they fit the NCM and the date, applies the reductions, deferral, and rounding of that classification, and returns the values and the XML group. The choice of classification for "corn sold by a rural producer to a cooperative in another state" stays with us, from the accountant's `TaxRule` (see `fiscal`, Choosing a note's tax rule).

| Option | How | For | Against |
|---|---|---|---|
| **A. Separate service in a container** | build the official JAR and its SQLite file in our own image, pinned to a release; `app` runs it next to the API (same host, private network); `fiscal` calls it through a gateway (`TaxCalculatorGateway`, like `NfeGateway`) | the official engine and tables, unchanged; updating is changing a version and rebuilding the image; the observability endpoint explains each item | a JVM (≈ 300–500 MB of memory) on a shared server; one more process to deploy, monitor, and keep in step with the legislation; Java 25 build in CI |
| **B. The online API of the Receita** | `fiscal` calls `piloto-cbs.tributos.gov.br` | nothing to run or update | it is a pilot, with no SLA stated; sending every sale (partner, values) to a third party needs an LGPD basis; issuing stops when it is down |
| **C. Port the rules to Rust** | read the tables and reimplement the formulas in `fiscal` | one binary, no JVM | the formulas are JEXL expressions in the data plus Java code (rounding, deferral, government purchases, observability); every release would be ported by hand, and a wrong cent is a SEFAZ rejection (e.g., rejection 1091, fixed only in 1.7.2) |
| **D. Library** | — | — | not possible: it is a Spring Boot application, not a library, and there is no Rust binding; JNI or an embedded JVM is option A with more risk |
| **E. Tables only** | load the official tables (CST, `cClassTrib`, NCM links, reduction percentages) into `fiscal` and compute with our own short code for the few classifications a grain company uses | no JVM; validates the accountant's rules against the official links | still a partial port (section 5 says how small); needs its own update job |

## 3. Input data

One operation (`OperacaoInput`) per call, with its items (`ItemOperacaoInput`):

| Field | Meaning | Where it would come from here |
|---|---|---|
| `dhFatoGerador` | moment of the taxable event; selects the tables and the year's rules | the note's issue time |
| `uf`, `municipio` | UF and IBGE code of the place of the operation; select the IBS rates of the state and the municipality | which place (the issuer's or the recipient's) is a tax question for the accountant; the kernel's `Address` already has `city_code` (IBGE) |
| `tpDoc` | optional; `55` NF-e: checks the classification is allowed on that document | always 55 |
| item `ncm` (or `nbs` for a service) | 8 digits; must be linked to the `cClassTrib` | `ProductTax.ncm` in `fiscal` |
| item `cst`, `cClassTrib` | the IBS/CBS situation and classification (e.g., CST `200`, `cClassTrib` `200003` for a basic-basket item, 100% reduction) | the accountant's `TaxRule.taxes` for the scope (operation, customer profile, destination, NCM) |
| item `baseCalculo` (or `gComponentesBC`) | the base in reais, 2 decimals | the item's value (cents / 100) |
| item `quantidade`, `unidade` | needed for ad rem rates (none for grain today) | kg |
| item `aliquotasNominais` (`cbs`, `ibsEstadual`, `ibsMunicipal`) | **forbidden up to 2026** (the calculator knows the test rates); **required from 2027** for every CST with the IBS/CBS group, and the result is then `CALCULO_SIMULADO` | rates per entity from 2027 must come from somewhere else (see section 4) |
| item `tributacaoRegular`, operation `gCompraGov` | regular-taxation fallback group; sales to the government | not used by a grain company today |

There is **no field for the producer's regime or the buyer's profile**: they decide which CST and `cClassTrib` are sent, and that choice is the caller's.

## 4. Table data and how it changes

- **What the file holds:** CST (`SITUACAO_TRIBUTARIA`), `cClassTrib` (`CLASSIFICACAO_TRIBUTARIA`, ≈ 190 codes, with credit indicators and the formula of each treatment), the NCM/NBS links per classification and the LC 214/2025 annexes, reduction percentages per classification and tax, reference rates, municipalities and UFs, DF-e types, all with validity dates. Every row has `inicio_vigencia`/`fim_vigencia`, so a past date is computed with the tables of that date.
- **Where it comes from:** the official tables published by the Receita and the CG-IBS on the DF-e portal (the `cClassTrib` table is the "IT 2025.002", now v1.71), the NCM from Classif/MDIC, municipalities from the IBGE. Serpro turns each publication into a Flyway script (`V0011 ... nova_tabela_cclasstrib_portal_03_10_2025`, `V0073 ... IT 2025.002 v.1.71`).
- **How often:** 73 scripts since 2025; the classification table changed every one to two months in 2026 (October and December 2025, April, June, October, and November 2026). Releases of the regime regular: 1.2.4 (July) to 1.7.2 (November 18), about two a month, some only for the data or security.
- **How to update:** rebuild the SQLite file from the new release's scripts (`flyway:migrate`), replace the file, restart; `GET /versao/status` compares the local version with the online install.
- **Rates:** the file holds only the **2026 test rates** (CBS 0.9%, IBS state 0.1%, IBS municipal 0%, valid until 2026-12-31). The rates from 2027 (the Senate's reference rates and each state's and municipality's own) aren't published yet, so from 2027 the caller sends them (`aliquotasNominais`). Whoever integrates must keep a table of rates per UF and municipality until the calculator carries them; the roadmap doesn't promise a date.

## 5. Coverage for grain

Read from the calculator's tables built from release 1.7.2 (scripts up to `V0073`), valid on 2026-11-21. The reductions apply to CBS and both IBS parts alike.

| Case | `cClassTrib` (CST) | Reduction | NCMs it accepts |
|---|---|---|---|
| Taxed in full | `000001` (000) | none | any |
| Agricultural products in natura | `200036` (200) | 60% | not limited by NCM (it depends on the product being in natura) |
| Food for human consumption, LC 214 Annex VII | `200034` (200) | 60% | chapters 07, 10, 12... (soy 1201, corn 1005, wheat 1001, sorghum 1007 all pass the check) |
| Agricultural inputs, Annex IX | `200038` (200) | 60% | idem |
| Agricultural inputs with deferral, Annex IX | `515001` (515) | 60%, and the rest deferred | idem |
| Basic basket, Annex I (rice, beans, flours) | `200003` (200) | 100% | only the listed NCMs (e.g., rice 1006.30, beans 0713.33); **not** soy, corn, or wheat in grain |
| Supply by a rural producer who isn't a taxpayer | `410014` (410) | no IBS/CBS on the note | any |
| Supply by an agricultural cooperative to a member outside the regular regime; cooperatives in the specific regime | `200054`, `200020` (200) | 100% | — |
| Exports | `410004`, `550001`, `400001`... | no tax / suspension | — |

What the calculator does **not** decide or cover for this business:

- **Which of these applies.** The same NCM (corn) passes the check for `000001`, `200034`, `200036`, `200038`, and `515001`: the destination of the grain (food, feed, input, resale), the buyer's profile, and whether the producer opted into the regular regime pick the line. That is the accountant's rule (`TaxRule`), as today.
- **Whether a rural producer is a taxpayer** (revenue limit, the option to join the regular regime) and the **presumed credit** of who buys from a non-taxpayer producer: that is the buyer's period assessment (apuração), which the calculator says it doesn't do.
- **ICMS** (deferral, interstate rates, the ICMS of each state), **PIS/COFINS** in 2026, and **Funrural**: none is computed.
- **Storage services** (the withdrawal fee, the storage fee) are services with an NBS and, if the company issues service notes, an NFS-e; the system issues none today. The DANFSe generator would only matter then.
- **Sales to be priced (a fixar), complementary notes, returns of stored grain, transfers** (`fiscal` Pending, backlog #15, #19, #20): the calculator computes whatever classification it receives, but which one each takes is still open.

## 6. Reform timeline

From LC 214/2025 and EC 132/2023; the dates are the law's, and the accountant confirms how they reach this company.

| Year | CBS | IBS | Old taxes | The calculator |
|---|---|---|---|---|
| 2026 | 0.9%, test: shown on the note, offset against PIS/COFINS, not paid when the obligations are met | 0.1% (state), test | PIS, COFINS, ICMS, ISS, IPI as today | knows the rates; `aliquotasNominais` forbidden |
| 2027–2028 | in force at the full rate (less 0.1 point) | 0.1% (0.05% state, 0.05% municipal), test | PIS and COFINS end; IPI zero outside the ZFM; Imposto Seletivo starts; ICMS and ISS as today | rates sent by the caller (`CALCULO_SIMULADO`) |
| 2029–2032 | full | grows as ICMS and ISS shrink | ICMS and ISS at 90%, 80%, 70%, 60% of their rates | same, as published |
| 2033 | full | full | ICMS and ISS end | — |

**ICMS is outside the calculator** and stays on grain notes until 2032 (including the deferral on corn that `fiscal` Pending 1 mentions), as do PIS/COFINS in 2026 and the rural producer's Funrural. The calculator replaces none of the accountant's rules for them.

## 7. Risks

- **Maintenance and pace.** Two releases a month, data and code; a wrong or stale table is a note rejected by SEFAZ or a wrong tax. Someone has to watch the releases and update the image (or the tables), with a test of our grain cases on each update. The calculator answers for its own cases with `NAO_IMPLEMENTADO` where a rule isn't built yet.
- **Versions and contract.** The JSON contract changed in minor releases: 1.7.0 removed fields (`memoriaCalculo` moved) and 1.7.2 changed cents on totals and effective rates. Pin an exact release, never "latest"; read the changelog before each bump. Its rounding (2 decimals per field, effective rate with 4) must be the one that goes on the note, so `fiscal` takes the calculator's values as they come and never recomputes them.
- **Rates from 2027 are not in it.** Whoever integrates keeps the per-entity rates (section 4).
- **License.** MIT: use, change, and ship inside our image freely, keeping the notice. No obligation to publish our code.
- **Dependency security.** A JVM stack (Spring Boot 4, Jackson 3, sqlite-jdbc, JEXL, Lombok) outside our `cargo deny` and with its own CVE stream; 1.7.1 already shipped a JDK mitigation. The DANFSe image uses `alpine:latest`, unpinned. Mitigations: build our own image from a pinned tag and commit, scan it in CI, run it without internet access (the offline profile, no version check), on a private network reachable only by the API, read-only file system, no secret given to it. The input carries values and codes only, no personal data; the online option (B) would send the operation to a third party.
- **Operating cost.** A JVM on the shared server (memory, start time); it must be up to issue notes, so `fiscal` needs a timeout and an error the user understands.
- **Institutional.** It is an official reference, but it says it doesn't replace SEFAZ's validation; the accountant still owns the classification.

## 8. Recommendation

**Decided (section 0):** both calculators, regime regular and Simples Nacional, as separate services (option A), called by `fiscal` through one gateway (section 13); the DANFSe generator is not used.

- **Module: `fiscal`.** It already owns what the calculator needs and what it produces: the NCM (`ProductTax`), the accountant's rule per scope (`TaxRule.taxes`, where the CST and `cClassTrib` go), and the note (`NfeDocument`, whose items carry the IBS/CBS group). Not `finance` (it stores values, not taxes) and not a new module (the calculator is an outside engine, like SEFAZ). `fiscal` gets a `TaxCalculatorGateway` trait (`calculate(operation) -> per-item values or per-item errors`), implemented in `app` by an HTTP client to the container; no type of the calculator leaves `infra/gateways/`, as with `NfeGateway`.
- **Flow:** when a note is built, `fiscal` sends the date, the place, and each item's NCM, value, and the rule's CST and `cClassTrib` to `POST /observabilidade/regime-geral`, puts the returned values on the note as they come, and refuses to issue (`DomainError::Rule`, code to define) when an item isn't `CALCULADO`/`CALCULO_SIMULADO`, with the calculator's message. The note also stores the calculator release used and its result, for the audit.
- **Optionally, at rule registration:** check the `cClassTrib` against the product's NCM and the date through the calculator's open data, so a wrong rule is caught before a note.
- **Phases:**
  1. Now, no code: the accountant's tax data (`fiscal` Pending 1) includes the IBS/CBS CST and `cClassTrib` per scope.
  2. With #11/#12, before they go to production, the sale NF-e only: the two containers (section 10), the gateway, and tests with our grain cases, for a company in each regime; 2026 uses the test rates the calculator knows.
  3. Before 2027-01-01: the rates per UF and municipality (question 5), sent as `aliquotasNominais`, until the calculator carries them.
- **Fallback (no longer needed, Java is allowed):** option E (official tables loaded into `fiscal`, our own short computation for the few classifications in section 5). Not B (a pilot, and it sends every sale out) and not C (porting every release by hand).
- **Effort, rough:** the image and its CI (Java 25 build, scan) and deploy: a few days of infra; the gateway, its adapter, and the note's IBS/CBS group: about one slice of `fiscal`; then a version bump with its test on every release that touches our classifications.

## 9. Questions for the user

Questions 1 to 3 of the first version are answered (section 0). Still open:

1. **Service notes:** do the companies charge storage (the withdrawal fee) with an NFS-e? Today the system issues none; if they will, IBS/CBS on services and the DANFSe generator come in.
2. **Rates from 2027:** who provides each state's and municipality's IBS rate and the CBS rate until the calculator carries them: the accountant, per company, in the system?
3. **Producer purchases:** should the system compute the presumed credit of a purchase from a rural producer who isn't a taxpayer, or check the IBS/CBS of the notes received? The calculator does neither alone; it would be a new feature.
4. **Sending data out:** is calling the Receita's online calculator acceptable (sale values and codes, no personal data, but the company's operations), as a fallback when ours is down? The recommendation is no.
5. **MEI:** a company with `tax_regime` `Mei` is outside both calculators. Refuse its notes with a message (provisional), or issue without IBS/CBS values? Does any client issue as MEI?
6. **Option for the regular IBS/CBS regime:** may a Simples company in the system have opted to pay IBS and CBS in the regular regime? If so, the profile gets that option (section 11), set by the owner with the accountant.
7. **The Simples rates of each month:** who types the month's effective-rate line from the PGDAS-D (the owner, the accountant), and may a note use the calculator's first-bracket rates when the month's line is missing (provisional: no, the note is refused)?
8. **Simples in 2026:** does a Simples company's NF-e carry the IBS/CBS values already in 2026, or only from 2027? A question for the accountant; the calculator answers whatever date it gets.
9. **Texts** of the new rule codes (`tax_calculation_refused`, `tax_calculator_unavailable`, `simples_rates_missing`): the placeholders in sections 12 and 13 until approved.

## 10. Deployment: two calculators, one image

- **Two processes, not one.** Each calculator is its own Spring Boot application (its own JAR, port, and endpoints); merging them would mean forking the Receita's code. Both read the **same SQLite file**, built from the regime regular's Flyway scripts (the Simples README says so). Running both inside one container under a supervisor saves no memory and hides a crash from the health check.
- **So: one image, two containers.** A multi-stage build we own: stage 1 builds both JARs from pinned tags (a regime regular and a Simples release published together) and the SQLite file with `flyway:migrate`; stage 2 is a Java 25 runtime (JRE only) with both JARs and the file. Compose runs it twice with different commands: `tax-regular` (port 8080) and `tax-simples` (port 8082), on the API's private network, no published port, file system read-only, offline profile (no version check against the internet). One build guarantees both read the same tables.
- **Where it builds:** in CI, never on the server (Maven downloads a few hundred MB of dependencies and the build is heavy); the server only pulls the image.
- **Health:** `GET /api/versao` on each, which also gives the app and database versions.

**Weight on the shared server** (12 vCPU, 47 GB RAM, slow SSD). Estimates, to be measured on the first homologation deploy:

| | Each calculator | Both |
|---|---|---|
| Memory | heap capped at 384 MB (`-Xmx384m`), about 0.5–0.7 GB resident with metaspace, threads, and JIT; container limit 768 MB | about 1.0–1.5 GB, around 3% of the RAM |
| CPU | near zero when idle; a note is a few milliseconds; a burst of one core for 10–30 s at start (JIT); limit 1 vCPU | under 1 vCPU in normal use |
| Disk | image about 350 MB (JRE plus JARs; shared layers count once); the SQLite file a few MB, read-only, kept in the page cache after the first reads | one image |
| Slow SSD | only the start (loading classes) is slower; then nothing is read from disk per request; logs go to stdout | — |

- JVM flags: `-Xmx384m -XX:+UseSerialGC -XX:-UseBASE64Intrinsics` (the last one is the Receita's mitigation of 1.7.1). Serial GC suits a small heap with low traffic.
- Updating: a new image tag in the deploy; the two restart one after the other, and `fiscal` retries a call that hits a restart (section 13).

## 11. Which calculator: `FiscalProfile.tax_regime`

`fiscal` picks the calculator from the issuer's profile (`TaxRegime`, the CRT), never from the buyer:

| `tax_regime` (CRT) | IBS/CBS option of the company | Calculator | Endpoint |
|---|---|---|---|
| `Normal` (3) | — | regime regular | `POST /api/calculadora/observabilidade/regime-geral` |
| `Simples` (1), `SimplesExcess` (2) | pays IBS/CBS inside the Simples (the default) | Simples Nacional | `POST /api/calculadora/observabilidade/simples-nacional/nao-assistido`, `CRT` 1 or 2 |
| `Simples` (1), `SimplesExcess` (2) | opted to pay IBS/CBS in the regular regime (LC 214/2025 allows it) | regime regular for the values; the note keeps CRT 1 or 2 | as `Normal` |
| `Mei` (4) | — | none: outside both calculators (`CRT=4` is out of the Simples one's scope) | the note is refused with a rule code until the user decides (question 5) |

- The IBS/CBS option is not in `FiscalProfile` today: it needs a new field (e.g., `ibs_cbs_regular: bool`, default false), set by the owner with the accountant (question 6).
- `SimplesExcess` (over the sublimit): the Simples calculator handles it (the IBS goes outside the Simples), with `impedimentoSublimite` in the rate line (section 12).
- The choice is made in the usecase, from the profile read in the same flow, and recorded on the note (section 13), so a later change of regime never changes an issued note.

## 12. What the Simples Nacional calculator needs

The Simples calculator **does not compute the effective rate**: the rate that comes from the revenue of the last 12 months (RBT12) and the annex's brackets is the PGDAS-D's job, and its roadmap says so. The caller sends the rate line of the period; the calculator applies it per item, by activity.

| Input | Meaning | Where it comes from in the system |
|---|---|---|
| `data`, `tpDoc` | taxable event date; 55 (NF-e) | the note |
| `CRT`, `tpRegimeIBSCBS` | the issuer's regime and IBS/CBS option | `FiscalProfile.tax_regime` and the new option field (section 11) |
| item `cAtivSN` | Simples activity code (2 characters, NT 2026.005); the calculator derives the **annex** from it, through its activity catalog | the accountant's `TaxRule.taxes` of a Simples company, next to the CSOSN (reselling grain is a commerce activity; other activities, if any, also by rule) |
| item `cClassTrib` | IBS/CBS classification; also gives the kind of revenue (`tpRBSN`) | `TaxRule.taxes`, as in the regular regime |
| item `ncm` | 8 digits | `ProductTax.ncm` |
| item `baseCalculo` | `vProd + vFrete + vSeg + vOutro - vDesc`, without the Imposto Seletivo, 2 decimals | the item's value (first slice: no freight, insurance, or discount on the item) |
| `aliquotasEfetivas` | the company's line for the period: `pCBSSN` and `pIBSSN` per annex (I to V, with and without ISS redistribution for III to V), `impedimentoSublimite`, `fatorR` | **new data in `fiscal`**: the month's line from the PGDAS-D, typed by the owner or the accountant (question 7) |
| `fatorR` | payroll over revenue ≥ 28%; only matters for activity 09 (services, Annex III or V) | not for grain sales; sent `false`, or the month's value if a service activity ever appears |
| revenue (RBT12) | not an input; it is inside the effective rates | — (the system doesn't compute it) |

- **The month's rates:** a new `SimplesRates` record in `fiscal` per company and month (period of apuração), with the line above. A note for a month without it is refused (`DomainError::Rule`, `simples_rates_missing`: "Faltam as alíquotas do Simples Nacional deste mês. Peça-as ao seu contador.", text to approve).
- **Later:** the Receita plans (Release 16) to let the local calculator fetch each company's rates from the Receita Integra, with authentication. When it ships, the typed line can give way to that, as another decision.
- The calculator also ships preloaded rates "for the first bracket" per annex and year; they are right only for a company in the first bracket, so they are not used unless the user decides (question 7).

## 13. Draft contract of `TaxCalculatorGateway`

A trait in `fiscal` (`domain/gateways/`), implemented in `app` by an HTTP client to the two containers; no type of the calculators leaves the implementation. Money in cents (`i64`), rates as `Decimal` in percentage points, as the module's other types.

```rust
#[async_trait]
pub trait TaxCalculatorGateway: Send + Sync {
    async fn calculate(&self, request: TaxCalculationRequest) -> Result<TaxCalculation, TaxCalculatorError>;
}

pub struct TaxCalculationRequest {
    pub regime: CalculationRegime,
    pub occurred_at: DateTime<Utc>,        // dhFatoGerador / data
    pub state: String,                     // UF of the place of the operation
    pub city_code: String,                 // IBGE
    pub items: Vec<TaxItemInput>,          // the note's items, in order
}

pub enum CalculationRegime {
    Regular { nominal_rates: Option<NominalRates> },           // None up to 2026; required from 2027
    Simples { crt: TaxRegime, ibs_cbs_regular: bool, rates: SimplesRates },
}

pub struct NominalRates { pub cbs: Decimal, pub ibs_state: Decimal, pub ibs_city: Decimal }

pub struct TaxItemInput {
    pub number: u16,
    pub ncm: String,
    pub cst: Option<String>,               // regime regular
    pub class_code: String,                // cClassTrib
    pub activity_code: Option<String>,     // cAtivSN, Simples
    pub base: i64,                         // cents
    pub quantity_grams: i64,
}

pub struct TaxCalculation {
    pub calculator: CalculatorVersion,
    pub items: Vec<ItemTaxResult>,         // one per input item, same order
    pub totals: TaxTotals,                 // the calculator's totals, never recomputed
    pub simulated: bool,                   // CALCULO_SIMULADO or the x-warning-dados-simulados header
    pub raw: serde_json::Value,            // the calculator's answer as received
}

pub struct CalculatorVersion {
    pub kind: CalculatorKind,              // Regular | Simples
    pub app_version: String,               // e.g. "1.7.2"
    pub database_version: String,          // e.g. "V0073"
}

pub enum ItemTaxResult {
    Calculated(ItemTaxes),
    Refused { number: u16, state: ItemRefusal, code: String, message: String, pointer: Option<String> },
}

pub enum ItemRefusal { InvalidInput, NotImplemented, NotCalculated, TechnicalFailure }

pub struct ItemTaxes {
    pub number: u16,
    pub cst: Option<String>,
    pub class_code: String,
    pub base: i64,
    pub cbs: TaxPart,
    pub ibs_state: TaxPart,
    pub ibs_city: Option<TaxPart>,         // None in the Simples (one IBS rate)
    pub ibs: i64,
    pub deferred: Option<i64>,             // vDif, when there is deferral
    pub memory: String,                    // memoriaCalculo, for the user and the audit
}

pub struct TaxPart { pub rate: Decimal, pub reduction: Option<Decimal>, pub effective_rate: Decimal, pub amount: i64 }

pub enum TaxCalculatorError {
    Unavailable,                           // connection refused, timeout, 5xx: retried once, then the usecase fails
    Rejected { code: String, message: String },  // the whole request refused (4xx): a bug in what we sent
    Contract(String),                      // an answer we can't read: wrong version deployed
}
```

- **Endpoints:** `Regular` calls the regime regular's observability endpoint; `Simples` calls the Simples' `nao-assistido` endpoint, with `ibs_cbs_regular: true` going to the regime regular (section 11). Both answer 200 with one state per item, so a bad item is a `Refused`, not an error.
- **Values:** amounts come from the calculator's decimal strings, parsed exactly into cents (2 decimals); a value with more decimals is `Contract`. `fiscal` puts them on the note as they come and never sums or rounds them again (its totals are the calculator's).
- **Version:** read from the answer's version headers (`X-CALC-*`) on each call, or from `GET /api/versao` at start, and returned in `calculator`.
- **The usecase (`IssueInvoiceUseCase`, step 2):** calls the gateway after the checks and before taking the number, outside any database transaction (as the SEFAZ calls). Any `Refused` item stops the note with `DomainError::Rule` code `tax_calculation_refused` and the calculator's message for that item; `Unavailable` is `DomainError::Rule` code `tax_calculator_unavailable` ("O cálculo dos tributos está indisponível. Tente de novo em instantes.", text to approve); `Rejected` and `Contract` are `Unexpected` (logged, 500).
- **On the note:** `fiscal.invoices` gains `tax_calculation JSONB`: the `calculator` (kind, app and database versions), the request sent, and the `raw` answer. A retried note (`RetryInvoiceUseCase`) calculates again and replaces it; an authorized note's is never changed. It goes to the company's export with the note and contains no personal data (codes, values, the place).
- **Timeouts:** 5 s per call, one retry on `Unavailable`; the gateway is the only place that knows the URLs (`TAX_CALCULATOR_REGULAR_URL`, `TAX_CALCULATOR_SIMPLES_URL` in `app`).
- **Tests:** the gateway's tests run against recorded answers of the pinned release; a smoke test against the real containers in CI with our grain cases (corn and soy, one company per regime); a version bump re-records them.
