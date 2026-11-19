# 2026-11-19 — #82 manual stock movements: partner negative on confirmation (S1) and atomic stock batches (S2), integrated locally

**Scope:** spec build/po-negative-manual @ 1dfcc1d7 (user decisions 2026-11-19 ~02:15, re-confirmed ~13:00); ADR 0031 with amendments (docs/arch-negative-manual @ 08bc080d).
- S1: manual transfer (correction) and decrease adjustment may take a partner balance below zero on explicit confirmation; company stock never; error carries the current and resulting balance; UI confirmation step.
- S2: POST /movements/batch in one transaction and /movements/batch/preview (validate-only, same usecase, rolled back); the assistant's stock batches are all-or-nothing; mixed batches refused; preview lists every taking line (D5.1).
**Revision:** integration head **77def453** on build/hotfix-82-negative-manual (base origin/build/first-round 847bdbad): be ff3a139c, QA be f76334e0, fe 8e036364, QA fe 00f9bb82, schema regen.
**Line:** production line (first-round). Local only until the user authorizes the push.

## Gate verdicts
- Code Reviewer: Peneira (backend S1, S2 + deltas to ff3a139c) Approved; Lente (frontend S1 to 8e036364) Approved.
- QA [Backend] Calibre: Approved (S1; S2 to ff3a139c, app negative 49/0).
- QA [Frontend] Compasso: Approved (8e036364; Playwright 10/10 desktop+mobile).
- QA [Security] Ferrolho: Approved (S1, S2 to bb2d6a59; 0 open above Info; delta 3 is docs/preview/fmt).
- Software Architect Prancheta: Approved (ADR 0031 conformance).
- Database Architect Alicerce: Approved (S2 to bb2d6a59; L-2 pool semaphore open as recommendation).
- DevOps integration Trilho: fmt 0, clippy 0, cargo test --workspace 10,435/0, env_contract 0 (deploy/docker-compose.yml touched), typecheck 0, lint 0, build 0, Playwright #82 specs 5/5 desktop + 5/5 mobile, vitest 7,848/7,849 + the 1 load flake (assistant-attach-page) passed 3/3 alone; migrations gate N/A (no migrations).

## Known limitations / follow-ups
- Load flakes recorded: app qa_s3_join (#74), frontend assistant-attach-page, farming application-form, drying reading-form-clock, movement-page-settled-*.
- Alicerce L-2 (pool semaphore for batch previews) recommended, not done.
- Integration keys / assistant cannot confirm a negative balance (ADR 0031 L-2 "refuse", pending user).
- AC-10 pre-filled undo reason out of S1.
- Production data correction (user's plan): after deploy, only on the user's "pode aplicar".
