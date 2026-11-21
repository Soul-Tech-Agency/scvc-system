# Slice #0: backend foundation

**Status:** QA verified and reviewed; trial integration green. **Not integrated yet:** waiting for the user's authorization to merge into `main`.

## Scope

Backlog #0: `shared_kernel`, `app` wiring, `party` (users, companies, members, partners), `auth` (login by code, sessions, integration keys), outbox dispatcher. Specs: [shared_kernel](../../../backend/crates/shared_kernel/CLAUDE.md), [app](../../../backend/app/CLAUDE.md), [party](../../../backend/crates/party/CLAUDE.md), [auth](../../../backend/crates/auth/CLAUDE.md), [contract](../../architecture/slice-0-contract.md). Company purge comes with #14.

## Revision

`agent/w10` 7ef72a1a (contains `agent/w9` 06cb802f, with S0, S1 `agent/w3` bdfde71b, S2 `agent/w11` fe3a8e34, S3, QA tests `agent/w4` 78087502, contract `agent/w1`, PO docs `agent/w6` 675644cb, and `backend/deny.toml`).

## Gates

| Gate | Verdict |
|---|---|
| QA [Backend] | approved: S0, S1, S2, S3; every DB test `#[ignore]` and run with `--ignored` on postgres:16.15 |
| Code Reviewer | approved: S0, S1, S2, S3 and the final delta |
| QA [Security] | approved; findings: 1 medium and about 10 low fixed; 3 low logged as accepted risks under the user's policy; 2 open questions for the user (1 high, 1 low), not blocking #0 |
| Database Architect | approved: party, auth, outbox migrations |
| Integration (DevOps) | fmt, clippy `-D warnings`, 601 tests without DB, 122 with DB, `cargo deny`, `cargo audit`: all pass |

## Accepted risks

See [decisions.md](../decisions.md), 2026-11-20 and 2026-11-21: chrono unmaintained (review 2027-02-20); response time of `POST /auth/codes`, 429 not produced yet, DB error message in the 500 log (fix before the first production deploy); outbox events without a subscriber (review by 2027-01-31).

## Known limitations and follow-ups

- Client IP comes from the last `X-Forwarded-For` address: correct only with exactly one proxy (Traefik) in front; re-check on any proxy or CDN change (behind Cloudflare use `CLIENT_IP_HEADER=cf-connecting-ip`).
- DB pool size explicit when notification (#3) lands; outbox CHECKs; auth cleanup indexes; `sessions.ip` NOT NULL; partner FK index with #14/#22; partner name search index depends on the user (pg_trgm).
- Before the first deploy: read-only check that schemas `party`, `auth`, `outbox` don't exist in production and that the current system doesn't use the `outbox` NOTIFY channel.
- Software Architect: evaluate moving from chrono to jiff.
- Open user questions: listed in [board.md](../board.md).
