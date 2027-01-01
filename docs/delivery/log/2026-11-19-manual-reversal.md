# 2026-11-19 — Manual movement reversal ("Estornar" on manual exit, loss and adjustment), integrated locally

**Scope:** user request 2026-11-19 (inbox/specs/manual-movement-reversal-request.md); user decisions ~13:20 (Q-1..Q-8, Q-3b, Q-FE-1/2; Q-2 changed: partner may go negative on confirmation as #82 S1, company stock never; Q-7: line harvest kept, used_in_harvest_id not copied). Spec build/po-manual-reversal @ fb40f108; ADR 0032 @ 983d8a53; design @ 542d360c.
- S1 backend + MCP: POST /movements/{id}/reverse accepts origin manual with kind exit/loss/adjustment; mirrored line at original cost; optional reason (single line, ≤200); guards (already reversed, reversal of a reversal, harvest closing in force incl. partial → harvest_closing_in_force + error.harvest_id); partner negative only with confirm_negative_balance; integration keys/assistant cannot confirm; audit; MCP texts.
- S2 web: "Estornar" on the movement detail page for manual exit/loss/adjustment; dialog with summary, Motivo, negative-balance confirm step, closing link; invalidates harvest costs, planting costs, closing preview.
**Revision:** integration head **1a1033e6** on build/rel-manual-reversal (base #82 5e1ac55b): be 938b656e + b9303917, QA be 669a93c6, fe a3157c31 + 9e5c1687, QA fe ec5a70ea. No migrations, no deploy/ change.
**Line:** production line. Local only until the user authorizes the push.

## Gate verdicts
- Software Architect Prancheta: Approved (049913fc; L-1 wording closed in 938b656e).
- Code Reviewer: Peneira backend Approved (049913fc, 938b656e); Lente frontend Approved (1d5317b8, d4fd914e, a3157c31).
- QA [Backend]: Calibre Approved (049913fc; acceptance tests incl. Score Flexi R$ 2.615,43, double reverse, closing, field application after reversal); Esteio updated #82 AC-10 test to the new rule (669a93c6).
- QA [Frontend] Compasso: Approved (QA-1, QA-2, QA-3 closed; mobile 360x800).
- QA [Security] Ferrolho: Approved (0C/0H/0M/0L; I-1 closing check before the transaction = accepted race per ADR; isolation, audit, no privilege widening).
- DevOps Trilho: fmt 0, clippy 0, cargo test --workspace 10,475/0, env_contract 0, typecheck 0, lint 0, build 0, Playwright 3 specs 9/9 desktop + 9/9 mobile, vitest shard 2 4,062/4,062, shard 1 3,832 + conventions/dialog 51/51.

## Known limitations / accepted risks / follow-ups
- Closing vs reversal race at the same instant (ADR 0032, accepted by the user, Q-8).
- The assistant cannot confirm a negative reversal; it must be done on the screen (ADR D6).
- S4 company setting "Defensivos só saem do estoque por aplicação" later (Q-5); seeds question recorded.
- Production: after deploy, reverse the wrong increase adjustment and register the correction transfer between the two partners (a decision kept by the owner) only on the user's "pode aplicar"; the manual "Uso na Soja 2026/27" exits are reversed before recording field applications.
