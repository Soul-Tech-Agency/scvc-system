# deploy-backup-gate — automatic Postgres backup on every EasyPanel Deploy (2026-11-10)

**Status:** integrated in build/first-round @ ef18ca70; not deployed. **Revision:** build/ops-deploy-backup-gate ef18ca70 (3e0bbe87 + review deltas) on build/first-round 4905c8f0.
**Authorization:** user 2026-11-10 ("sim, pode abrir no primeiro caminho"): backup inside the Deploy with a gate; downtime equal to the backup duration accepted; a backup failure blocks the deploy (docs/delivery/decisions.md). The user triggers the EasyPanel deploy.

## Scope
- One-shot Compose service `backup-gate` (same digest-pinned image and `/backup-db.sh`, new mode `gate`, read-only `backup` role). The api depends on it with `service_completed_successfully`: if the gate fails, the new api does not start and no migration runs. The api gets no backup credential.
- Gate verdict = exit code 0 and a success marker written by the dump itself; time ceiling `BACKUP_GATE_TIMEOUT` (default 300 s, floor 60) enforced by a watchdog; date-bound `BACKUP_PREDEPLOY_SKIP`/`FORCE` escapes (gate only); heartbeat `/fail` on every gate failure; the gate clears its own stale lock at start.
- docs/deploy/easypanel.md (pt-BR): new update steps, behaviours (R2 required before the first deploy, empty database blocks the api, a web-only deploy is blocked by a failed gate, recovery after a failed gate only through Deploy, Restart/Start skip the gate), disaster steps, the first-deploy observation checklist.
- Design: SRE Farol (inbox/reports/farol-deploy-backup-gate.md). Implementation: Trilho. Provisional defaults Q1–Q4 per SRE (decisions.md).

## Gates (exact revision ef18ca70)
| Gate | Verdict |
|---|---|
| CR Prisma | APPROVED (3e0bbe87: F1 medium, F2/F3 low → all closed on ef18ca70) |
| QA [Security] Vigia | APPROVED, 0 critical/high/medium/low open, 4 info (L-1 fixed) |
| SRE Farol | APPROVED on recheck (3e0bbe87: CHANGES REQUESTED, 3 medium, 4 low → all closed) |
| Author checks (Trilho) | backup harness 269 ok / 0 fail; `docker compose config` valid; api environment identical to 4905c8f0 |

## Not verified (no Docker on the team server)
Real Compose order and EasyPanel flags; how a failed gate shows in the EasyPanel UI; EasyPanel's own deploy timeout; a new Deploy after a failure; real duration; gate container reuse; Restart/Start on a Created api; concurrent or cancelled deploy; env-only change; `setsid` in the production image at runtime. Full harness re-run by reviewers was partial (no PG16/rclone on their hosts; SRE ran the gate cases).

## First deploy (user)
Until this is deployed, keep the manual `docker exec scvc-backup sh /backup-db.sh predeploy`. For the first Deploy that carries the gate: run the manual backup once more, click Deploy, and follow "Roteiro de observação do primeiro Deploy com o `backup-gate`" in docs/deploy/easypanel.md; send the answers to the Maestro for the SRE.

## Follow-ups
- Info (Vigia I-4): `gate` run by hand inside `scvc-backup` would clear the scheduled lock → refuse the mode outside `backup-gate` or drop it from the usage line.
- Optional (Farol L4): fake `aws` that refuses overwrite instead of `sleep 1` in the harness; wording nit N1.
- Strategy for dumps above ~300 MB: decide with measurements (Q4).
