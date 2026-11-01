# 2026-10-31 — Download button for the scale app (#62 follow-up)

- **Scope:** the web scale screen offers "Baixar programa da balança" (header and empty state) with version, size and SHA-256, read from the public releases repository (ADR 0010 + Amendment 1, GitHub host); spec AC-1..AC-13 (build/scale-download-spec 78e80f5), design 61ecf81, contract f6287ac; release job that publishes the signed installer to the public releases repository.
- **Revision:** build/scale-download-int 9a4b6b7 (spec 78e80f5, contract f6287ac, api bb89203, fe 6a20a2f, release 36e7d4f) merged into build/first-round as **ab2c043** and pushed (2026-10-31, ~22:55). Merge with the first-round (418940b) had no conflict (test merge f481ba5, identical tree).
- **Gates:**
  - Backend 39d7b6b + cache bb89203: QA [Backend] Nível, Code Reviewer Lince, QA [Security] Vigia approved.
  - Frontend babb078 + tests 6a20a2f: QA [Frontend] Retícula (real browser, 3 viewports, axe), Code Reviewer Lince, design Moldura approved.
  - Release job 36e7d4f: Code Reviewer Lupa, QA [Security] Vigia approved; user accepted L-2 (single approver, Prevent self-review off) and confirmed the scale-release environment.
  - Integration (Esteira): fmt, clippy, cargo test 7686 passed / 1 pre-existing flake (party ac11_ac12, passes on rerun), no OpenAPI or schema drift, typecheck, lint, vitest 6592/6592, next build, release script tests 15. GitHub CI run 41242066080 green: Linux tests with SQL Server, Windows installer, install/run/uninstall smoke; signed release skipped (no tag).
- **Security summary:** backend 0 critical/high/medium, 1 low (no rate limit on GET /scale-program) closed by the 45 s / 10 s single-flight cache; release job approved after one high finding fixed (ASCII asset names).
- **Known limitations:** the cache clock starts before the fetch, so an entry may live a few seconds less (Code Reviewer low, accepted). The route has no per-IP limit (the cache protects the download host only).
- **Release / deploy:** user authorized merge, deploy and first release (2026-10-31 22:25). Pending on the user: push tag `scale-app-v0.1.0` at ab2c043 and approve the `scale-release` environment; deploy with `SCALE_APP_DOWNLOAD_BASE_URL` set on the api.
- **Follow-ups:** second approver + Prevent self-review when the team grows.
