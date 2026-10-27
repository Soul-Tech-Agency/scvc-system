# 2026-10-27 — #39 fields, slices 2 and 3 backend

- Scope: docs/product/features/fields.md slice 2 (a field application takes inputs out of stock at average cost, all or nothing, and its undo; planting costs per area; AC-10..AC-18, AC-29..AC-31) and slice 3 finance (a plantio on manual payables and manual outgoing lançamentos, planting expenses; AC-20..AC-23, AC-31, AC-32); 6 shared_kernel events; app adapters.
- Revision: build/fields-stock (de78e21d, 12ee0d5d/b2cb4b07 finance, c3733d4e merge, 7dc9b1e7/ab1f23a8 integration, db6a3f2e QA tests, 93233e53 security fixes, 7f793d57 QA test), merged locally into build/first-round (not pushed).
- Gates: backend QA approved (finance part, then the whole branch: workspace tests, migrations run/revert/run on a disposable DB); QA [Security] approved (0 critical/high/medium; L1 overflow and I2 event hardening fixed in 93233e53 and rechecked by backend QA; I1 notes visible to the assistant accepted under the MCP read rule).
- Migrations (additive): inventory origin CHECKs widened (field_application); farming applications and application_items; finance nullable planting_id + partial indexes.
- PROVISÓRIA: insufficient_stock without the item field; a planting with any application is in use.
- Known limitation: an application whose stock answer is ignored as malformed stays "Requested" with no way out in the app (needs a product decision if it ever happens).
- Follow-ups: the #39 screens (applications, costs, planting on titles/lançamentos); schema.ts regen.
