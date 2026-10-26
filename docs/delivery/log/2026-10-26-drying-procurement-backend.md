# #38 drying (slices 1-2) and #40 procurement slice 1 wired, backend

- **Scope:** [drying-cost](../../product/features/drying-cost.md) slices 1-2 (cost per saca; the drying log: dryers, silos, shifts, readings); finance's public queries for drying; [purchase-requests-and-quotes](../../product/features/purchase-requests-and-quotes.md) slice 1 wired into app (module from 09e9382). Backend only.
- **Revision:** merge 055f301 of `build/integration-d` (c23091f) into `build/first-round`.
- **Data in production:** weighing `20261025150000_add_discount_alias_moisture` (additive); drying `20261025160000`, `20261026120000` (new tables).
- **Gates:** drying slice 1 and 2: backend QA approved; QA [Security] approved (L1 fixed in 99d9c5a, rechecked). Finance queries: backend QA approved. Integration D: QA [Security] approved (2 info), backend QA approved; workspace 6659 tests passed, OpenAPI consistent, cargo audit clean. Code Reviewer not run.
- **Known limitations:** no drying or procurement screens yet; nobody consumes the procurement approval events yet.
- **Follow-ups:** drying and procurement frontends; schema.ts regeneration; #40 slice 2.
