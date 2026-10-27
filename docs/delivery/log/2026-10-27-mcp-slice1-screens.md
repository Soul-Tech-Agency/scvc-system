# 2026-10-27 — #57 MCP slice 1 screens

- Scope: docs/product/features/mcp-assistant.md slice 1 screens (S5): /conectar-assistente (consent), /assistentes (own and company connections, revoke), the owner's "Assistente de IA" section in /companhia (enable/disable), menu entry "Assistentes conectados".
- Revision: build/mcp-s5-fe (517ef0c0, 3ac90044 merge + schema.ts regen, 59cb7fec contract drift fixes, 6c256622 and 29842799 QA tests, 6ec77d59 fixes), merged locally as 2f067e6d (not pushed).
- Gates: frontend QA changes required (3 major a11y/focus/regression, 2 minor), fixed and approved (e2e of the assistant, shells and navigation specs; full vitest 6361 before the fixes); QA [Security] approved (0 critical/high/medium, 1 low, 3 info).
- PROVISÓRIA: product name from APP_NAME ("Management"); connections sorted on the client; the consent notice's added sentences wait for the user's approval (LGPD wording, A5); "Aplicação na lavoura" origin label.
- Open (non-blocking): L-1 the client doesn't scheme-check redirect_to (the backend allow list already does); I-1 the notice doesn't name the AI provider or the international transfer (lawyer, A5); fast-uri advisories (pre-existing, dependency task).
- Not run yet: full e2e on build/first-round after the merges (integration step).
- Next: the user publishes the MCP slice 1 per docs/deploy/mcp.md.
