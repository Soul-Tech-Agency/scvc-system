# 2026-11-21: Wave 2, weighing (#6) and finance (#9)

- **Scope:** #6 weighing (scale tickets, scale codes, scales, freight link), #9 finance (purchases, sales, lousa, titles, settlements, accounts, transactions, settings), kernel additions (W2-K), inventory additions (W2-I), notification addition (W2-N), app wiring (W2-W). Contract: [wave-2-contract.md](../../architecture/wave-2-contract.md).
- **Revision:** main 2b7aafcf (fast-forward from agent/w10; merges agent/w3 bf373bc0 and agent/w1 18a3be29). Not pushed.
- **Gates:** QA Backend approved (W2-F, W2-W: no defects); Code Reviewer approved (W2-W nits fixed in bf373bc0 and 18a3be29); QA [Security] approved (W2-G, W2-F); Database Architect approved (W2-G, W2-F).
- **Integration checks:** fmt, clippy -D warnings, 1201 tests, 251 DB tests (Postgres 16), cargo deny, cargo audit (0 vulnerabilities; chrono/chrono-tz unmaintained warnings under the user's earlier acceptance), openapi.json regenerated with no diff.
- **Known limitations / provisional:** `third_party` tickets answer 422 until #8 (q. 26); pt-BR error texts provisional (q. 27, 29); W2-F QA D4 waits for q. 37; questions 26–42 on the board.
- **Accepted risks:** license exceptions for webpki-roots and quoted_printable in deny.toml still pending the user (q. 1).
- **Follow-ups:** frontend API gaps ([frontend-api-gaps.md](../../architecture/frontend-api-gaps.md)); screen specs on agent/design1.
