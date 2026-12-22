# Personal data (ADR 0035 A2.9, AC-69)

- **Personal:** the partner's name, CPF/CNPJ, IE, address and phone printed on a document, the broker's name, and every free field.
- **Where:** only `issued_forms.field_values`, `issued_forms.search_text` (name, printed document, contract number and free-field texts) and the stored PDF. Never in logs, `RequestHandled` (filters are named `search`), events or audit values; the issue audit records ids and the template name (in `personal_fields`), and names the printed partner and the broker in `subject_ids`.
- **Who reads:** `printable_form:read` reads every printed value of every issued document of the company (M-26); `printable_form:issue` without `printable_form:read` reads only the documents the member issued themselves (user decision 2026-12-22, `docs/issue.md`).
- **Legal basis:** LGPD art. 7, V (performance of a contract: the contract and the ficha de compra printed for it) and VI (regular exercise of rights: the signed copy kept as proof), and art. 16, I (kept to meet a legal or regulatory obligation), which is why issued documents stay after a partner's purge.
- **Retention and purge:** kept as long as the document; `PartnerPurged` and user purges change nothing. `CompanyPurged` deletes the company's PDFs (files first) and then every row, under the `printable_forms.purging_company` bypass, recording its inbox entry in the same transaction.
- **Export (AC-70):** `docs/export.md`; the CSV carries the stored snapshot (`field_values`) and never `search_text`.
