# Integration

## Ports (`app` provides the adapters)

| Port | Answers | Over |
|---|---|---|
| `CompanyDirectory::kind` | the company's kind | `party::find_companies` |
| `CompanyLogoSource::current` | the company's logo now, with the preview or the print file; read again when it was replaced meanwhile | `party::find_company_logo`, the platform's storage |
| `CompanyPrintSource::find` | `CompanyPrint` (name, document, fiscal print data) | `party::find_companies`, `fiscal::find_profile_for_print` |
| `PartnerPrintSource::find` | `PartnerPrint`, removed included | `party::find_partners_for_print` |
| `ContractPrintSource::find` | `ContractPrint`, removed included, with `brokerage.broker_id` and the broker's name | `finance::find_contract_for_print`, `inventory`, `party` |
| `ContractPicker::search` | `ContractPick` pages, newest first | `finance::search_contracts_for_print`, `party::search_partner_ids` |
| `MemberNames::names` | the members' names by user id, for the export and the issuer name of the issued list, the issued document and the issue's answer, and who last changed a draft in the preview of its edit (`PrintableFormsPorts::members`) | `party`'s member names |
| `FileStorage` (the kernel's, `PrintableFormsPorts::file_storage`) | put, get and delete of the images' files | the platform's storage |
| `PdfStore` | put (answers SHA-256 and size), get, delete by prefix | the kernel's `FileStorage` |

The module's own adapters: `TypesetFontCoverage` (`typeset::first_uncovered`) and `DocumentRenderer` (`DocumentPages`, `DocumentIssuer`) over the single process `Typesetter`.

## Wiring

`printable_forms::router(pool, PrintableFormsPorts { .. }, typesetter, designed_format, app_url)` (`app_url` builds the link to send an image), `printable_forms::subscribers(pool, pdfs, file_storage)`, `printable_forms::migrate`, `ApiDoc`, and the export source `printable_forms::export_company_page(pool, members, company_id, page)` (folder `formularios`).

## Events

- Consumed: `CompanyPurged` (subscriber `printable_forms.CompanyPurged`, inbox `printable_forms.inbox`).
- Published: `PrintImageDeleted` (`company_id`, `file_id`), after an image is deleted; consumed only by this module (`printable_forms.PrintImageDeleted`), which deletes its files.
