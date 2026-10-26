# #37 employee pay and #21 slice 1 harvest position, screens

- **Scope:** employee payments (list, form, detail, summary, cancel) and the harvest position slice 1. Specs: [employee-pay](../../product/features/employee-pay.md), [harvest-position](../../product/features/harvest-position.md).
- **Revision:** aeb8e83 on `build/first-round` (with schema.ts regenerated).
- **Gates:** frontend QA approved with 2 minor findings (39 QA tests added; 1341 finance tests; axe clean). e2e not run. Code Reviewer and QA [Security] not run (frontend only).
- **Known limitations:** harvest position tables wrap on a phone instead of labelled pairs; "Data do pagamento" follows the due date until touched (spec says today); "pago a {nome}" without the date.
- **Follow-ups:** the 2 minor findings; the settlement date in the API; navigation entries (frontend Integration).
