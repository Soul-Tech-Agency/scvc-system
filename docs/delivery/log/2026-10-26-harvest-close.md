# #32 close a harvest ("Fechar safra"), backend slices 1-2

- **Scope:** [harvest-close](../../product/features/harvest-close.md): the closing with the harvest position's figures, the sobra técnica recorded on the company's own stock, the refused tickets reposted, the reopening (slice 2).
- **Revision:** merge fdfb7ec of `build/integration-f` (133378e: #32 879cfa0 + app adapters df47177 + QA test) into `build/first-round`.
- **Data in production:** finance `20261027120000_add_harvest_closings` (new tables); inventory `20261026150000_add_harvest_closing_origin` (widens two CHECKs; guarded down).
- **Gates:** backend QA approved (no defects); QA [Security] approved (2 info hardened in 879cfa0); Integration F: QA [Security] and backend QA approved; workspace 6806 tests, OpenAPI consistent, cargo audit clean. Code Reviewer not run.
- **Known limitations:** no screens yet; closed_by/reopened_by names stay after the user leaves the company (as documented).
- **Follow-ups:** the harvest close screens (harvest-closing.md, harvest-closing-form.md); schema.ts; permission label harvest_closing.
