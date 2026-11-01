# 2026-10-30 — MCP connection with several companies (#57 slice 7)

- **Scope:** one assistant (MCP) connection can reach several companies of the member, each with its own scope (`read` or `full`). ADR 0005; spec on build/mcp-multi. Slices M1 auth, M2 app, M3 mcp, M4 design, M5 frontend (consent and connections pages).
- **Revision:** build/mcp-multi (backend 916b76d + M5 a600d57, merge cdb7c46), merged into build/first-round and pushed on 2026-10-31 as **418940b** (merge of cdb7c46 into d03f987; the only conflict was docs-only, AC-32 in mcp-assistant.md, resolved with the per-company text plus the user-confirmed explicit-click clause, PO approved).
- **Gates:**
  - M1-M3 backend: QA [Backend], Code Reviewer, QA [Security] approved; Database Architect approved M1.
  - M5 frontend a600d57: Code Reviewer, QA [Security] and QA [Frontend] approved after two rounds (findings: one-click `full` grant on reconnect, multi branch preselecting `full` for a full-only request, fallback to one company after 422, remove-from-company never calling the whole-connection delete).
  - Integration validation on build/mcp-multi: cargo test --workspace 7723 passed / 0 failed, no OpenAPI drift; frontend full vitest 6584 passed with 3 load timeouts (partner-form x2, contract-form broker, pre-existing) that pass isolated 36/36; eslint, tsc, fmt and clippy on the merge result OK.
- **Security summary:** M5 rounds: 1 medium + 1 info, then 1 medium + 2 info found and fixed; final verdict 0 open findings above info.
- **User decisions:** reconnect keeps the replaced connection's companies ticked with "Somente consultar" only; "Acesso completo" is always an explicit click (confirmed 2026-10-30).
- **Known limitations:** `ASSISTANT_MULTI_COMPANY` ships off; until the user turns it on, a connection reaches one company as before. Pre-existing e2e failures shell-navigation.spec.ts:99 and :181 (unrelated).
- **Deploy:** redeploy api, mcp and web; additive migrations only (no backup required for this release). Status: integrated; deployed when the user confirms.
- **Follow-ups:** company-link removal preview reads only page 1; partial index on audit assistant_connection_id if lists grow (board).
