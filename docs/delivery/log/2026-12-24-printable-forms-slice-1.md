# 2026-12-24: printable forms, slice 1 (#87)

- **Merged:** PR #53, merge 203508eae; its content is the tested revision ed786b14c. Production is untouched: `build/first-round` stays at 786f489ec.
- **Verification:** §10 in the cloud; commands, counts, exceptions and what did not run are in the PR body. Backend 14,217 passed; e2e desktop 2,074 passed; the forms screens passed axe in the dark theme for the first time.
- **Failures that also happen on main:** 8 OFX upload tests on Node 24.8 and later, 1 cameras test (intermittent), and `finance-contract-buyers-qa.spec.ts:99` (intermittent). The first nine have a reviewed test-only fix, not published yet.
- **Decisions of the user:** the issued PDF is not stored by the browser (`no-store`); the AC-71 golden PDF is approved.
- **Migration:** one, additive (`printable_forms`).

## Verification before the production deploy

On main 203508eae, in the cloud, reported by QA agents:

| Check | Result |
|---|---|
| e2e desktop (identical content, ed786b14c) | 2,074 passed, 80 ignored; `printable-forms-pdf.spec.ts` rerun on main with the full Chromium: 2 passed |
| e2e desktop-dark (`@visual`) | 1,207 passed, 29 ignored |
| e2e tablet | 2,048 passed, 108 ignored |
| e2e mobile | 2,023 passed, 133 ignored |
| migration gate vs 786f489ec, on Linux, no wrappers | passed, 0 blocking |
| `real-backend` specs, desktop, not part of the matrix | 25 of 29 pass; the 4 failures (`real-backend-employee-salary.spec.ts` 268, 495, 636, 702) also happen on 786f489ec; none is a product defect that blocks: two tests predate the salary rules of 2026-11-13, two came from the simulated clock |
| release binary, 786f489ec to main | `app` 128.7 to 183.9 MB (+55.2; ADR 0035 estimated 20 to 30), `mcp` +1.2 MB; cause under study |

API memory (release, test machine, not the production image): idle 211 MiB, 193 on 786f489ec; peak 418 MiB with the largest documents accepted and the 2 default render slots, and it stays there until a restart; stable over 200 previews. With 4 slots, 568 MiB: keep 2. **Before the redeploy: 768 MiB free for the API**, and no lower memory limit on its service.

Ready for the user's decision. `build/first-round` and the redeploy are the user's.

## Follow-ups

- "R$" and "CEP" separated from their value by a line break in the PDF.
- Study of `rsa` 0.10 (RUSTSEC-2023-0071), started in the cloud.
- The three documentation notes of QA [Security].
