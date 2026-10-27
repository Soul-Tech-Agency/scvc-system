# 2026-10-27 — #61 slice 1 backend, company links

- Scope: docs/product/features/farm-balance-at-grain-merchant.md slice 1 (AC-1..AC-8), ADR 0002: the cerealista's owner who is a member of the farm links the farm to its partner record in the cerealista; POST/GET/DELETE /company-links; audit on both sides; purges; export vinculos_entre_companhias.csv.
- Revision: build/company-links (1595ee4b, 6bfd3557, fef79bde QA, 78e48936 security fixes, 01ada6cb QA), merged locally as 526db89d (not pushed).
- Gates: backend QA approved (workspace 7278 tests, concurrent create race, migration run/revert/run); QA [Security] approved with 3 low, fixed (partner shown only with partner:read on the cerealista's side; no partner_id in the farm's audit copy; links to removed companies hidden) and rechecked by backend QA.
- Migration: party.company_links, new table only.
- PROVISÓRIA: the list needs a user; open to the assistant; L-1 narrowing of "any member" (the user may widen it back).
- Next: the link screen (designer, then frontend); slice 2 (the balance block) after #58 slice 2.
