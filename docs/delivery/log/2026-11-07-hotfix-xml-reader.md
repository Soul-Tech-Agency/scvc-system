# 2026-11-07 — Hotfix: received-XML reader limits

**Scope:** the received NF-e XML reader refuses documents with too many namespaces, elements, nesting levels or attributes per element (pre-scan before parsing; parsing off the async runtime). Protects the API from a crafted XML that took 82 s of CPU per request (now ~5 ms refusal). No AC (defect fix, user-approved hotfix scope).

**Revision:** `build/hotfix-xml-reader` @ 868c803d (3f00912f + 868c803d), base 93136ae5 (the revision in production). Pushed 2026-11-07 ~23:58. Not merged into main; no deploy by the team.

**Changes:** 3 files in `backend/crates/fiscal` (invoice/attach.rs, received_xml.rs, xml_depth.rs). No migration, no frontend change, no new environment variable.

**Gate verdicts (868c803d):**
- Code Reviewer (Lupa) + QA [Security] (Lupa): approved to ship — 0 high, 0 medium, 4 low, 2 info.
- QA [Backend] (Nível): APPROVED — QA tests build/qa-hotfix-xml-reader f796f680 (12/12 serial; boundary tests + a real nfeProc/protNFe/Signature sample).
- DevOps (Trilho): fmt OK; clippy --workspace -D warnings OK; cargo test --workspace 7948 passed / 0 failed. Docker image not built here (EasyPanel builds it).

**Publish:** user, following `inbox/reports/devops-hotfix-xml-publish-guide.md` (backup, point the compose service to the branch or 868c803d, deploy, check /health, login, mcp, one normal XML and one oversized XML). Rollback: back to 93136ae5 (no data impact).

**Known limitations / follow-ups:** the 4 low findings (Lupa) and the debug-build timing flakiness (Nível LOW) stay as follow-ups. The `build/first-round` line gets the equivalent reader hardening (9890bc8d) and this hotfix branch merged in int-1107, with the hotfix QA tests run there, so the next release does not regress.

**Accepted risks:** none.
