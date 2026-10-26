# Finance: holidays in payment terms, sócios' names, #32 migration rename, review notes

- **Scope:** business days skip national holidays incl. Carnival, Good Friday and Corpus Christi (AC-11a); sócios' names only for owner or partner:read / receiving_capacity:read (AC-13a); #32 migration renamed to 20261026160044_add_harvest_closings (user approved); checked gram sums; sócios save race test; closing products: field names up to 100, duplicates 422, at most 100 (provisional).
- **Revision:** merge of `build/finance-2bc` (20afc7a4) + OpenAPI eacd9107 on `build/first-round`; pushed. Local dev DB: the migration row renamed (same checksum).
- **Gates:** backend QA approved incl. security (permission change); workspace tests pass; OpenAPI regenerated. Frontend texts for the hidden names and holidays pending.
