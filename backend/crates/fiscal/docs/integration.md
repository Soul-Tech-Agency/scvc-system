# fiscal: integration with other modules

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `FinanceDirectory` | `sales(company_id, ids)`: the sale's buyer, product, quantity, items, value, date, ticket, freight, receivable installments, `status` (as `finance` stores it: `pending`, `priced`, `canceled`, or `reverted`), and `fully_priced`; a note is issued only for a sale `priced` and fully priced (`sale_not_priced`); `operation_ids(company_id, kind, ids)`: which purchases, sales, input purchases, or freights exist | `finance::find_sales` and `finance::find_operation_ids` |
| `PartnerDirectory` | `details(company_id, ids)`: name, document (`None` when the partner has no CPF/CNPJ, ADR 0026), state registration, and address | `party::find_partner_details` |
| `CompanyDirectory` | `documents(ids)`: the companies' documents | `party::find_companies` |
| `ProductCatalog` | `find(company_id, ids)`: name, unit, and category | `inventory::find_products` |
| `TicketDirectory` | `find(company_id, ids)`: the plates | `weighing::find_tickets` |
| `TaxRuleHistory` | `changes(company_id, rule_id, page)`: the audit changes of `entity = tax_rule`, `entity_id` = the rule, whose action starts with `fiscal.tax_rule.`, newest first, with `actor_name` (a person's current name, `null` for an integration key or the system) and the assistant mark | `app` over an audit public query `entity_changes(company_id, entity, entity_id, action_prefix, page)` (prefix matched with `starts_with`, never a raw `LIKE`); passed to `fiscal::router_with_history`; until wired, the history route answers 502 |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `active_issued_invoices_for_sales(company_id, sale_ids)` | `Vec<ActiveIssuedInvoice { invoice_id, sale_id, number, series, status: IssueStatus }>`: the company's issued NF-e of those sales with status `processing` or `authorized` (canceled, rejected and denied left out), oldest first, by the partial unique index on `issued_invoices.sale_id`; a database failure is an error, never an empty list (ADR 0008 §3, R14) | `app`, for `weighing`'s `TicketLinkDirectory` |
| `find_profile_for_print(company_id)` | `Option<ProfilePrint { legal_name, trade_name, state_registration, address }>`: the fiscal profile's four print fields only (`address` is `None` when the stored one is not valid, never an error), never the certificate, the series, the counters, the regime or the environment; `None` for a company without a profile; read without `fiscal_profile:read` (ADR 0035 A2.6) | `app`, for `printable_forms`' `CompanyPrintSource` |
| `export_company_page(company_id, page)` | one page of the company's files for its data export, in `fiscal/`, and whether more pages follow (see Data export): `perfil_fiscal.csv` (of the certificate only its owner and expiry, never the file or the password), `perfis_fiscais_de_clientes.csv`, `perfis_fiscais_dos_parceiros.csv`, `regras_fiscais.csv` (the content of the version in force on the export date), `vigencias_das_regras_fiscais.csv` (one row per version, "Vale a partir de" empty for "desde sempre"), `dados_fiscais_dos_produtos.csv`, `notas.csv`, `respostas_da_sefaz.csv`, in the format of `crates/data_export/docs/contents-and-format.md`; and every note's files as stored: `notas/emitidas/<access_key>.xml` (the authorized XML), `<access_key>.pdf` (the DANFE, rendered when it was never stored), and `<access_key>-cancelamento.xml`, and `notas/recebidas/<access_key or id>.xml` and `.pdf` (a file in the bucket goes as a checked stored entry with its `storage_key`, size and SHA-256; `data_export` hashes it while streaming and fails the build, with an alert by export and file id, when it differs (ADR 0018 Amendment 1, M6); one in `content` goes inline); it reads a removed company | `data_export`, through its `CompanyDataSource` port |

## Data export

- **Pages.** Page 1 holds the seven CSV files, read in one `REPEATABLE READ` snapshot, and says more follow when the company has any note. Each page after it holds the files of the next notes, in the order of `created_at, id`, read in a snapshot of its own; the last page says no more follow, and a page past the end is empty. Page 0 doesn't exist (`RepositoryError::Unexpected`).
- **Size of a page.** Each note weighs the size of its received files (XML and PDF), and at least 400 KB; an issued note always weighs 400 KB, whatever its files, because they are added after it is issued and they are small (the XML, the DANFE, and the cancellation). A note goes to the page of the notes' weight before it, divided by 20 MB. So a page holds at most 50 notes, and the received files of a page add up to at most 20 MB plus one note's files (at most 6 MiB: a 1 MiB XML and a 5 MiB PDF); a company's notes never sit in memory at once.
- **The edge between pages.** A note's page depends only on the notes before it, and their weights never change once they exist: a received note's files are kept as attached, and an issued note's weight is fixed. So a note authorized or canceled between two pages moves no edge: its files appear if its page was not read yet, and not otherwise (`notas.csv`, on page 1, has the state of page 1's snapshot). A note added during the export goes to the end, and appears if the last page was not read yet. Only two things move an edge: purging a received note during the export (the notes after it may move to the page already read, and are then left out), and a note whose `created_at` is earlier than a note already exported but which is saved after it (a request that takes long); both need someone acting on the company while it is exported. A file repeated by such a move fails the build, which `data_export` tries again from page 1.
- **File names.** An issued note's files go by its access key. A received note's files go by its access key, or by its id when it has none or when it was removed, because a note removed and attached again keeps the same key and their files would share a name. The signed XML is not exported. Files go as stored, except the DANFE: a note with an authorized XML whose DANFE was never stored gets it rendered from that XML for the export (off the runtime, as the download does), so every authorized note has its PDF; it counts in the note's fixed weight. An authorized XML the renderer can't read gives no PDF and the export goes on; the log gets only the note's id and a fixed error kind (`danfe_render_failed`), never the renderer's message, which can quote the XML.
- **The CSV files.** Each row keeps its id and the ids it points to; removed records are exported with their `Removido em` or `Removida em`; enum values in pt-BR as the screens show them (`Emitida`, `Recebida`; `NF-e (modelo 55)`, `CT-e`, `Outra`; `Processando`, `Autorizada`, `Rejeitada`, `Denegada`, `Cancelada`; `Homologação`, `Produção`; `Envio`, `Consulta`, `Cancelamento`; `Venda`, `Compra de grão`, `Compra de insumos`, `Frete`; `Dentro do estado`, `Fora do estado`; `Simples Nacional`, `Simples Nacional, excesso de sublimite`, `Regime normal`, `MEI`; the three system profiles by their names). A rule's taxes go as their JSON text. `perfil_fiscal.csv` has, of the certificate, only its owner (`Titular do certificado`) and expiry (`Certificado vence em`), empty without one; never the file or the password.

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
