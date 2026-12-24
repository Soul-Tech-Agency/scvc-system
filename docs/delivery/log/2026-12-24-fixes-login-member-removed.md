# 2026-12-24: test and salary fixes, constant-time login (#89), MemberRemoved (#80 S1-K, S1-P)

| PR | Content | Tested revision | Merge |
|---|---|---|---|
| #57 | tests on Node 24, an employee's removal, smaller release binaries | tree a94f5341 | d9cd0df68 |
| #55 | `party` publishes `MemberRemoved` for each membership that ends | 38fc907ba | 42ad02473 |
| #56 | a refused login answers in constant time | 1acf0fecd | d7f2ed98a |

- **Verification:** §10 in the cloud for each PR; commands, counts, exceptions and what did not run are in the PR bodies. The three together, main d7f2ed98a, did not run as one tree: they share no file, and the full run before the next deploy covers it.
- **Production is untouched:** `build/first-round` stays at 203508eae. No migration in the three.
- **Intermittent test, not from these PRs:** `waiver-sections.test.tsx` can end with "document is not defined" after its environment is gone. A test-only fix is in review.
- **Order of release:** `MemberRemoved` has no subscriber yet; the dashboard brings it.
