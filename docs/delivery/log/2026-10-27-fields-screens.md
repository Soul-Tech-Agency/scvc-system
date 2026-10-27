# 2026-10-27 — #39 fields, slices 1 to 3 screens

- Scope: docs/product/features/fields.md slices 1-3 screens: properties, fields (talhões), plantings (dialog and page), field applications (list, two-step form with draft, detail with cancel/resend), planting costs per area; the plantio on manual payables and outgoing lançamentos (picker, list filter, name); the harvest type (safrinha) and the suggested-name announcement on the harvest form; menu "Lavoura" for farms only.
- Revision: build/fields-fe (8889541b QA e2e, 6f6ded14 dev work), merged locally as 29599168.
- Gates: frontend QA changes required (4 major, 19 minor, 1 question), fixed and approved (full vitest 6465, e2e farming/finance/inventory/shell 183); QA [Security] approved (0 findings, 2 info).
- PROVISÓRIA: see decisions.md 2026-10-27 #39 screens entries.
- Follow-ups: PlantingDialog to shared for finance's "Adicionar plantio"; invalid nesting warning in planting-dialog.tsx:360; slice 4 (harvests) backend in progress.
