# fiscal: integration with other modules

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `FinanceDirectory` | `claim_sale(company_id, sale_id, version)`: takes the sale as it was read, just before its note is sent (false when it changed); `sales(company_id, ids)`: the sale's `version`, buyer, product, quantity, items, value, date, ticket, freight, receivable installments, `status` (as `finance` stores it: `pending`, `priced`, `canceled`, or `reverted`), and `fully_priced`; a note is issued only for a sale `priced` and fully priced (`sale_not_priced`); `operation_ids(company_id, kind, ids)`: which purchases, sales, input purchases, or freights exist; `matching_operations(company_id, queries, visibility)`: for each note's partner, total and date, the operations that match (see Link suggestion in `docs/import.md`) | `finance::claim_sale_version`, `finance::find_sales`, `finance::find_operation_ids` and `finance::find_matching_operations` |
| `PartnerDirectory` | `details(company_id, ids)`: name, document (`None` when the partner has no CPF/CNPJ, ADR 0026), state registration, and address | `party::find_partner_details` |
| `CompanyDirectory` | `documents(ids)`: the companies' documents | `party::find_companies` |
| `ProductCatalog` | `find(company_id, ids)`: name, unit, and category | `inventory::find_products` |
| `TicketDirectory` | `find(company_id, ids)`: the plates | `weighing::find_tickets` |
| `TaxRuleHistory` | `changes(company_id, rule_id, page)`: the audit changes of `entity = tax_rule`, `entity_id` = the rule, whose action starts with `fiscal.tax_rule.`, newest first, with `actor_name` (a person's current name, `null` for an integration key or the system) and the assistant mark | `app` over an audit public query `entity_changes(company_id, entity, entity_id, action_prefix, page)` (prefix matched with `starts_with`, never a raw `LIKE`); passed to `fiscal::router_with_history`; until wired, the history route answers 502 |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `active_issued_invoices_for_sales(company_id, sale_ids)` | `Vec<ActiveIssuedInvoice { invoice_id, sale_id, number, series, status: IssueStatus }>`: the company's issued NF-e of those sales with status `processing` or `authorized` (canceled, rejected and denied left out), oldest first, by the partial unique index on `issued_invoices.sale_id`; a database failure is an error, never an empty list (ADR 0008 §3, R14) | `app`, for `weighing`'s `TicketLinkDirectory` and `finance`'s `FiscalNoteDirectory` (`sale_has_note`) |
| `find_profile_for_print(company_id)` | `Option<ProfilePrint { legal_name, trade_name, state_registration, address }>`: the fiscal profile's four print fields only (`address` is `None` when the stored one is not valid, never an error), never the certificate, the series, the counters, the regime or the environment; `None` for a company without a profile; read without `fiscal_profile:read` (ADR 0035 A2.6) | `app`, for `printable_forms`' `CompanyPrintSource` |
| `find_note_for_title(company_id, invoice_id)` | `Option<NoteForTitle { invoice_id, number, issued_on, recorded_month, total, company_role, counterpart_document, signature, source, duplicatas, operation, xml_sha256, active }>`: the note received or issued elsewhere, a removed one with `active: false`, one the company issued to itself with `company_role` `issuer`; `None` for an unknown one, one the company issued here, or one of another company | `app`, for `finance`'s `FiscalNoteReader` (see The account from the duplicatas in `docs/import.md`) |
| `find_note_reading(file_storage, company_id, invoice_id)` | `Option<NoteReading>`: whether that note is an entry (`tpNF` 0) or an exit, and which note of a sale for future delivery it is, if any (`future_delivery`, from the CFOP of its items), read from its kept XML; `None` when the file is gone, altered or unreadable, and for a note of another company; an outage of the storage is an error | the same |
| `export_company_page(company_id, page)` | one page of the company's files for its data export, in `fiscal/`, and whether more pages follow (see Data export): `perfil_fiscal.csv` (of the certificate only its owner and expiry, never the file or the password), `perfis_fiscais_de_clientes.csv`, `perfis_fiscais_dos_parceiros.csv`, `regras_fiscais.csv` (the content of the version in force on the export date), `vigencias_das_regras_fiscais.csv` (one row per version, "Vale a partir de" empty for "desde sempre"), `dados_fiscais_dos_produtos.csv`, `notas.csv`, `respostas_da_sefaz.csv`, `cartas_de_correcao.csv`, `inutilizacoes.csv`, in the format of `crates/data_export/docs/contents-and-format.md`; and every note's files as stored: `notas/emitidas/<access_key>.xml` (the authorized XML), `<access_key>.pdf` (the DANFE, rendered when it was never stored), `<access_key>-cancelamento.xml`, and `<access_key>-cce-<sequence>.xml`, and `notas/recebidas/<access_key or id>.xml` and `.pdf` (a file in the bucket goes as a checked stored entry with its `storage_key`, size and SHA-256; `data_export` hashes it while streaming and fails the build, with an alert by export and file id, when it differs (ADR 0018 Amendment 1, M6); one in `content` goes inline); it reads a removed company | `data_export`, through its `CompanyDataSource` port |

## Data export

- **Pages.** Page 1 holds the ten CSV files and the XML of each registered number voiding, read in one `REPEATABLE READ` snapshot, and says more follow when the company has any note. The same snapshot chooses the notes of every later page, in the order of `created_at, id`, and only their ids stay in the process (16 bytes each) until the last page. Each page after it reads the files of its notes in a snapshot of its own; the last page says no more follow, and a page past the end is empty. Page 0 doesn't exist (`RepositoryError::Unexpected`).
- **Size of a page.** Each note weighs the size of its received files (XML and PDF), and at least 400 KB; an issued note weighs 400 KB for its files, because they are added after it is issued and they are small (the XML, the DANFE, and the cancellation), plus the size of the XML of its registered correction letters. A note goes to the page of the notes' weight before it, divided by 20 MB. So a page holds at most 50 notes, and the received files of a page add up to at most 20 MB plus one note's files (at most 6 MiB: a 1 MiB XML and a 5 MiB PDF); a company's notes never sit in memory at once.
- **The edge between pages.** The notes of each page are fixed on page 1, so nothing saved, canceled or purged during the export moves another note. A note purged since is skipped, and the export goes on. A note added after page 1 waits for the next export. A note authorized or canceled between two pages has its new files if its page was not read yet, and not otherwise (`notas.csv` has the state of page 1's snapshot). A later page without the chosen notes (another process, a restart) chooses them again; the export's pages of one company must run in one process, as `build_company_exports` does.
- **File names.** An issued note's files go by its access key. A received note's files go by its access key, or by its id when it has none or when it was removed, because a note removed and attached again keeps the same key and their files would share a name. The signed XML is not exported. Each registered correction letter goes to `fiscal/notas/emitidas/<access_key>-cce-<sequence>.xml`, and each registered number voiding to `fiscal/notas/inutilizacoes/<series>-<first>-<last>.xml`, with `-homologacao` before `.xml` for one of homologation. Files go as stored, except the DANFE: a note with an authorized XML whose DANFE was never stored gets it rendered from that XML for the export (off the runtime, as the download does), so every authorized note has its PDF; it counts in the note's fixed weight. An authorized XML the renderer can't read gives no PDF and the export goes on; the log gets only the note's id and a fixed error kind (`danfe_render_failed`), never the renderer's message, which can quote the XML.
- **The CSV files.** Each row keeps its id and the ids it points to; removed records are exported with their `Removido em` or `Removida em`; enum values in pt-BR as the screens show them (`Emitida`, `Recebida`; `NF-e (modelo 55)`, `CT-e`, `Outra`; `Processando`, `Autorizada`, `Rejeitada`, `Denegada`, `Cancelada`, `Inutilizada`; `Homologação`, `Produção`; `Envio`, `Consulta`, `Cancelamento`; `Venda`, `Compra de grão`, `Compra de insumos`, `Frete`; `Dentro do estado`, `Fora do estado`; `Simples Nacional`, `Simples Nacional, excesso de sublimite`, `Regime normal`, `MEI`; the three system profiles by their names). A rule's taxes go as their JSON text. `perfil_fiscal.csv` has, of the certificate, only its owner (`Titular do certificado`) and expiry (`Certificado vence em`), empty without one; never the file or the password; its last column is `Meio de pagamento das parcelas`, empty while not filled. Its `Próximo número` columns are the number the next note takes, past the voided ranges, as the profile's screen shows. `cartas_de_correcao.csv` has one row per correction letter, in any state (`Enviando`, `Registrada`, `Recusada`), with the note's id and access key. `inutilizacoes.csv` has one row per number voiding, in any state.

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `CertificateExpiryDetected` | `alert_expiring_certificates`, once per certificate and threshold | `company_id`, `company_name`, `expires_at`, `days_left` (see Certificate expiry warning in `docs/profile-and-certificate.md`) | `notification` (warns the owners) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `CompanyPurged` | `party` | deletes the company's bucket folder `fiscal/<company_id>/` (`delete_prefix`), then purges all of the company's fiscal data, notes included: they went to the owner in the company's data export first (see `crates/data_export/CLAUDE.md`); a bucket failure stops before any row and the event is tried again |

## Tables

| Table | Description |
|---|---|
| `fiscal.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |
