# 2026-11-01 — #58 slice 2: the farm's read-only harvest position

- **Scope:** on a farm company, the read-only "Posição da safra" (produced, sold, fixed, to sell) under Comercial, AC-9..AC-11, design harvest-position-farm.md. Slice 1 (hide the grain merchant's screens on a farm) was integrated earlier (4a0665d).
- **Revision:** build/farm-position 238a119 (code 2e94397, docs 6bc83c6, merged on harvest-fe and int-wave2, QA e2e spec daac0f1) merged into build/first-round as **7fa24b8** and pushed (2026-11-01 ~05:00).
- **Gates:** Code Reviewer Lupa approved 66aad71 and 2e94397; design Moldura approved 2e94397; QA [Frontend] Lupa Fina approved 2e94397 (76 vitest, QA e2e 44/44 on 4 projects) and, on int-wave2 + #58, approved with one stale test line fixed in 238a119 (shell-navigation: a farm with contract:read sees Posição da safra, AC-11). Integration (Trilho): tsc, lint, vitest navigation + finance 1622/1622.
- **Security:** frontend read-only screen over existing endpoints; no QA [Security] trigger.
- **Known limitations:** offset pagination may skip a contract removed between pages (backend keyset later); dead code isFarm and keepPreviousData across harvests left from a prior review.
- **Deploy:** frontend only, ships with the 9cb7f21 deploy (same backup step because of int-wave2's migrations).
