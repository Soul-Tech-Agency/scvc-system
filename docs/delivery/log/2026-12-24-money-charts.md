# 2026-12-24: the money charts of the panel (backlog #80, S2a)

**Só para a frente**, once a chart was saved: a return goes to S2-0 at most, never to the reader of S1 (ADR 0030, D13.2). No migration.

## Order of the publishes

1. S2-0, the reader that keeps a card it does not know, goes on air in a publish of its own.
2. Only then is `agent/charts-s2a-dashboard` merged. It contains S2-0, so merging it earlier would put both in the same publish.
3. The server and the charts' screens go out together.

The Deploy is the user's.
