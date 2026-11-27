# Branch inventory, scvc-system (Phase 0.2)

Taken 2026-11-27 ~04:00 CET after `git fetch origin --prune`. Read-only: nothing merged, pushed, deleted or checked out. Trial merges used `git merge-tree --write-tree` with dangling `commit-tree` objects to chain them; no ref was written.

## Baseline moved during the inventory

- At the first fetch, `origin/build/first-round` = `origin/main` = **ed520ad6**.
- During the run, **agent/gov was fast-forwarded into both**: `origin/build/first-round` = `origin/main` = **d0c2d452** (ed520ad6 + 3 delivery-doc commits: the canonical decisions.md/board/logs from w192 (Phase 0.1), the C4 note, the provisional review table).
- So every branch below is now **behind by 3**. Every branch that carries `docs/delivery/board.md` or `decisions.md` changes now **conflicts on those two files**: port, s84f, c84a, c85a, c85i, w190, w198, ux80, ux81, ux87, design2, fa-po, po-rules, and w192 (decisions.md only). At each step, take the first-round (canonical) side, after checking that the branch's entries are already in the canonical file.
- Every agent/port branch has merge base **ed520ad6** (production lineage). The archived lineage has merge base **8d97ebdd** (2026-10-14).

## Containment facts

- **c84a contains s84f** (all 6 S1-F commits) plus 1 commit of its own (d9659d25, S1-A wiring). It holds an **older port** but **not port's last 3 commits** (#85 S1-G licence gate: ac7036d7, 80ff10cb, fada2a33).
- **port contains** c85g, c85m, c85u, fa-po, fa-arch, p8x-arch2, p8x-arch3, p8x-po, p8x-po2, p8x-po3, p8x-ux2. It does not contain c84a/s84f, c85a, c85i or whf1.
- **c85a and c85i** share the S1-A commits (7011ad71, 60f2dfc6, 55a75c1f, 7a6e228a) and c85po (S0 docs). c85a has 2 commits of its own (22c1b2d8 QA tests, 180fedc7 review delta). c85i has 6 of its own (S1-I deploy and checklist). Neither contains the other.
- **whf1 contains** qa-whf1, whk and wh-po.
- **w190-adr0028 contains wh-arch** (origin cf989781). The local `agent/wh-arch` is stale at b9e68934.
- **ux80 and ux81 each contain w190 and w198**, plus 2 design commits each.
- **gov** = first-round now (0 ahead, 0 behind).
- **backup/main-antes-troca (0240a25f) is contained in archive/main-2026-11-20 (f359e38c)**. Tag `archive-main-2026-11-20` points to f359e38c.

## Table

Status from origin/agent/w192 board.md and decisions.md, plus the current state of the worktrees. A/B = commits ahead/behind `origin/build/first-round` d0c2d452. "Own" = non-merge commits on no other origin branch.

### MERGE (in this order)

| # | Branch | Tip / last commit | A/B | Holds | Review state | Notes |
|---|---|---|---|---|---|---|
| 1 | agent/whf1 | 0e533193 2026-11-27 "F1: a purchase with a reverted withholding never changes its competence month (H-1)" | 32/3 | Funrural competence, ADR 0028 rebuilt: slices K and F1, migrations finance 20261126100000-100300 | QA and Code Reviewer approved 94fdc83f; QA [Security] H-1 fixed in 0e533193; **re-checks (QA [Security], Code Reviewer, QA) still running**; user questions L-1 and L-2 open; **worktree has 1 uncommitted change** (competence_plan.rs) | **Merges clean** onto d0c2d452 (no longer a fast-forward). Own: 5 |
| 2 | port/cameras-service-contracts | d8cdc9a0 2026-11-27 "Merge #85 S1-G licence gate…" | 145/3 | #84 S1-W, S1-K; #85 S1-U, S1-M, S1-G; also spec #87 v5 and ADR 0035 (fa-po, fa-arch), p8x ADR/PO/UX docs | each part integrated after approval (S1-G: Code Reviewer fada2a33, QA [Security] lows closed, 87/87) | Does **not** depend on c84a. Conflicts: `finance/docs/integration.md` (whf1's Competence audit line next to the Subjects line: keep both), board.md, decisions.md |
| 3 | agent/s84f (through c84a) | 018ce40a 2026-11-26 | 58/3 | #84 S1-F finance service contracts, migrations finance 20261125100000-100300 | QA, Code Reviewer, QA [Security] approved at 018ce40a | Board: "integrates only with #84 S1-A", so merge it **as part of c84a**, not alone. Conflict: `finance/src/infra/http/tests.rs`, 2 hunks: (a) the route exclusion list, keep `/recompute-competence` and the two `/service-statements/*` lines; (b) `assert_eq!(total, …)` is 133 on whf1 and 153 on s84f, base 132, so the **resolved value is 154**. Merged before port, it also conflicts on integration.md |
| 4 | agent/c84a | d9659d25 2026-11-26 "app: wire #84 service contracts (S1-A)" | 150/3 | #84 S1-A app wiring (contains s84f) | **Not ready**: resumed with ADR 0034 Delta 12; **12 uncommitted modified files** in its worktree; QA, Code Reviewer, QA [Security] pending | Clean after steps 1-3. Own: 1 |
| 5 | agent/c85a | 180fedc7 2026-11-26 | 62/3 | #85 S1-A camera wiring plus S0 docs (c85po) | QA, CR, QA [Security] approved 22c1b2d8; delta 180fedc7: QA [Security] re-check approved, **Code Reviewer re-check running, QA targeted re-check pending** | Clean after step 4. Own: 2 |
| 6 | agent/c85i | 0087f765 2026-11-27 | 66/3 | #85 S1-I deploy (media VPS, checklist) | CR and QA [Security] approved **b6c48989**; tip 0087f765 is a later checklist wording fix, **confirm the approval covers it** | Clean after step 5. Own: 6 |

On every step, `backend/openapi.json` and `backend/assistant-operations.txt` (generated) auto-merge as text (whf1, c84a, c85a all change them). Regenerate them after each merge and run the OpenAPI coverage tests and the full suite. Do not trust the textual merge.

Migrations: there are no file-name collisions. finance whf1 is 20261126…, finance s84f is 20261125…, monitoring is 20261125120000. whf1 3a8a971f renumbered its migrations deliberately to come after s84f. **Do not deploy between step 1 and step 4.** Otherwise production would apply whf1's 20261126 migrations first and later receive s84f's older 20261125 versions out of order.

### KEEP

| Branch | Tip / date | A/B | Holds | State / recommendation |
|---|---|---|---|---|
| archive/main-2026-11-20 | f359e38c 2026-11-24 | lineage 8d97ebdd | archived 2026-11-20 rebuild (643 commits) | **must keep** (user). Same commit as tag archive-main-2026-11-20 and local `main` |
| backup/main-antes-troca | 0240a25f 2026-11-23 | lineage 8d97ebdd | pre-swap main | **must keep** (user). Contained in archive |
| tags archive-main-2026-11-20, scale-app-v0.1.0 | | | | keep |
| agent/w190 | d34ffc63 2026-11-27 | 148/3 | ADR 0029 and 0030 (user approved 11-26 night) plus **ADR 0033/0034 deltas that describe the code in steps 4-6** (Delta 11 and 12, S1-I decisions, D14 triggers) | keep. **Merge it as docs right after step 6**, or the merged code has no matching ADR text. Own: 0 (7 commits not in the merge set) |
| agent/w198 | cfaa4876 2026-11-26 | 134/3 | specs #80/#81, finance doc for the 5 000-link bound (S1-F as built), backlog #87 status | keep; merge the docs with/after c84a |
| agent/w190-adr0028 | 8dccb1fe 2026-11-27 | 10/3 | ADR 0028 D3 export-row fixes plus the wh-arch fragment fix | keep; merge the docs **with/after whf1** (review state not on the board) |
| agent/ux80, agent/ux81 | 4d82e355, c67fa1b6 2026-11-27 | 153/3 | design #80 and #81 reconciled (contain w190 and w198) | keep: waiting for screen-text review (artifact) and formula depth (Architect) |
| agent/ux87 | 95241a4f 2026-11-27 | 95/3 | design #87 reconciled, Q-D1..Q-D7 | keep: screen texts; Q-D7 to record |
| agent/po-rules | 0b9f8743 2026-11-27 | 166/3 | PO module rules 2026-11-27, specs #98 and #99, backlog #89-#105 | keep: 13 user questions open. Conflicts against the chain: `finance/CLAUDE.md`, `docs/product/backlog.md`, delivery docs |
| agent/design2 | bdab9f09 2026-11-26 | 55/3 | #72 home "Saldos negativos" card removed (user decision 2026-11-26) | keep: 2 own commits, review state not on the board; small docs merge candidate |
| agent/dossier | 21bf45bb 2026-11-27 | 1/3 | system dossier (docs/review) | keep (delivered); merges clean. Its worktree also has an untracked `scvc-system-dossier.tar.gz` |
| agent/w192 | 92a0aea9 2026-11-27 | 93/3 | delivery board and decisions (4 own commits, docs/delivery only) | keep **until** the Maestro confirms that canonical decisions.md on first-round (gov, d0c2d452) has all its entries; **then drop** |
| build/scale-r1-backend | 4dadaea5 2026-10-30 | 1/1834 | **#62 slice 3 R1+R2 backend (scale presence reports, removal alert), 41 files, never integrated** | **keep, user decision needed**: its files (e.g. `notification/.../send_scale_removal_alert.rs`, migration 20261029150100) are absent from first-round. ADR 0008 is approved for build. Rebase and re-QA, or abandon |
| build/scale-r3-design, build/scale-r3-frontend | 8fcd1f53, a00a22ae 2026-10-30 | 2/1834 each | #62 slice 3 R3 screens (scale-removal banner, e2e) and design | same as above: absent from first-round |
| build/scale-app | 3119831a 2026-10-31 | 1/1749 | AC-45 text: updates come from the public release repository (user decision 2026-10-31, ADR 0010 Amendment 1) | keep: first-round still has the old AC-45 text, so cherry-pick the 1 line, then drop. (Phase 5 also plans to move this channel off a personal account) |

### DROP (recommendation only; user approves)

| Branch | Tip / date | A/B | Why |
|---|---|---|---|
| agent/gov | d0c2d452 2026-11-27 | 0/0 | already merged into first-round and main |
| agent/qa-whf1, agent/whk, agent/wh-po | fce1bb6e, fe71af2e, 12b871cb (11-25/26) | 26, 9, 16 ahead | contained in whf1: drop after step 1 |
| agent/fa-po, agent/fa-arch | 4c10e4b3, 9c6c2013 2026-11-26 | 58, 69 ahead | contained in port (and c84a, po-rules, ux*, w190, w198): drop after step 2 |
| agent/c85g, agent/c85m, agent/c85u | fada2a33, 720e64fb, 4f991cd1 | 144, 41, 36 ahead | contained in port: drop after step 2 |
| agent/p8x-arch2, p8x-arch3, p8x-po, p8x-po2, p8x-po3, p8x-ux2 | 2026-11-25 | 28-50 ahead | contained in port: drop after step 2 |
| agent/s84f | 018ce40a | 58 ahead | contained in c84a: drop after step 4 |
| agent/c85po | 1c855283 | 37 ahead | contained in c85a and c85i: drop after step 5 |
| agent/wh-arch | cf989781 2026-11-26 | 8 ahead | contained in w190-adr0028: drop after that branch merges |
| build/barter-fe, harvest-records, hotfix-negative-any-product, hotfix-xml-reader, int-1107, int-1109-docs, mcp-multi, mcp-multi-m5-fe, money-cap, release-1108, release-1110-docs, scale-d1-core, scale-d2-bj, scale-d2b, scale-d4-ci, scale-download-int, scale-followup2, scale-s3a-core, scale-s3b-bj, scale-s3b-followup (20) | 2026-10-27 … 11-16 | **0 ahead** | fully merged into first-round |
| build/scale-ci-d2-bj, build/scale-ci-slice3 | 2026-10-29/30 | 2, 8 ahead | CI-only merge commits; `git cherry` finds no patches missing from first-round |
| build/scale-ci-preview | 72b3be88 2026-10-29 | 24 ahead | CI preview merges plus a "preview only" Cargo.lock refresh (e61b7215) |

## Proposed merge sequence (trial results on d0c2d452)

1. **whf1** to first-round: **clean**. Gate: wait for the H-1 re-checks (QA [Security], CR, QA); user L-1 and L-2 open. Then full suite. Merge **w190-adr0028** (docs) with it.
2. **port/cameras-service-contracts**: conflicts in `backend/crates/finance/docs/integration.md` (keep both bullets), `docs/delivery/board.md` and `decisions.md` (take first-round's). Approved; independent of c84a.
3. + 4. **c84a** (brings s84f): conflict in `backend/crates/finance/src/infra/http/tests.rs` (exclusion list: keep both; route total **154**). If port goes after it instead, the integration.md conflict moves to this step. Board and decisions conflicts unless port already resolved them. **Gate: c84a is still being developed** (uncommitted work); QA, CR and QA [Security] are needed. Then merge **w198** docs.
5. **c85a**: clean. Gate: CR re-check and QA targeted re-check.
6. **c85i**: clean. Gate: confirm the approval covers the 0087f765 wording fix. Then merge **w190** docs (ADR 0033/0034 deltas; brings ADR 0029 and 0030).

After every step: regenerate `openapi.json` and `assistant-operations.txt`, then run the full test suite. No deploy until step 4 is in (migration order).

Alternative if c84a stays blocked: 1 whf1, 2 port, then c85a and c85i. Both merge clean on whf1+port. c84a goes last; it then conflicts with whf1 only in finance tests.rs (and integration.md if port was not merged first).

## Local-only work (user requires nothing local-only)

**Unpushed commits: 2 local branches. Every other local branch is reachable from an origin ref or a tag.**

- **agent/w81** (worktree `/home/dev/projects/scvc-system.wt/w81`, tip 55d3531b 2026-11-24): **8 commits on no remote, 6 of them non-merge**, archived lineage (base 8d97ebdd). Holds #55 ADR media architecture (MediaMTX), cameras slice 1 contract, license gate for PRs (A14), security fixes, and review fixes (CR 1-5, Sec M-a/M-b/L-a/L-b). It was ported to production as ADR 0033 (port/arch: "ported from 55d3531b") and the S1-G gate, but **the original commits exist only here**. Recommendation: push it to origin as an archive ref (e.g. `archive/agent-w81`) before any cleanup.
- **agent/w17** (worktree `.../w17`, tip 20c6f06f 2026-11-21): 4 commits on no remote (2 merges and 2 QA W2 journey commits). The 2 non-merge commits are **patch-equivalent in archive/main-2026-11-20**, so nothing would be lost. Push it as an archive ref anyway, or drop it locally.

**Uncommitted changes in worktrees** (scan with `git status --porcelain` over all 290 worktrees):

- `/home/dev/projects/scvc-system.wt/c84a`: **12 modified files** (app middleware timeout/upload_limit, assistant_operations, finance service_contract and qa tests, mcp catalog…). This is #84 S1-A in progress (board: "finishing uncommitted work").
- `/home/dev/projects/scvc-system.wt/b89`: **4 modified files** (auth Cargo.toml, codes-and-security.md, register.rs, code_secret.rs). This is #89 SEC-04 in progress. The `agent/b89` branch has **no own commits and is not on origin** (tip 7c50b4cf, a po-rules commit).
- `/home/dev/projects/scvc-system.wt/dossier`: untracked `scvc-system-dossier.tar.gz`.
- `/home/dev/projects/scvc-system` (main checkout): untracked `inbox/`.
- `/home/dev/projects/scvc-system.wt/whf1`: **1 modified file** (`finance/src/enterprise/value_objects/competence_plan.rs`). **whf1 is not final at 0e533193.** A delta is in progress, so confirm what it is before merging step 1.
- Scan coverage. The first 174 worktrees (in `git worktree list` order) were scanned with a 30 s timeout each, so on this slow disk a worktree that timed out would have looked clean. Scanned fully afterwards: the 24 remaining worktrees on ed520ad6 or with a HEAD dated after 2026-11-23. **Not scanned: ~91 archived-lineage worktrees** (HEAD 2026-10-14 or 2026-11-20..23), skipped to spare the disk. Scan them before any `agent rm` cleanup.

**Local branch names not on origin, with no unpushed commits** (261 in all; safe to remove with `agent rm` after the user approves):

- Production lineage, content already in port/c84a: agent/p8x-arch, agent/p8x-ux, agent/qa-c85, agent/s84k, agent/s84w, port/arch, port/po (the last 3 are worktrees under an old Maestro scratchpad in /tmp/claude-1001/…/3db4ecb8…).
- Empty: agent/ci (ed520ad6, stale).
- 41 agent/w* and worktree-agent-* branches that are ancestors of first-round.
- 207 that are ancestors of archive/main-2026-11-20, among them agent/design1, agent/w100-w139 (all at 0240a25f), and integration/slice-0 (8d97ebdd).
- Prunable worktree entry: `/home/dev/projects/scvc-system.wt/c84a/.base-80d4` (directory missing; `git worktree prune`).

**Local `main` is stale**: f359e38c (archived lineage), ahead 643 and behind 2461 of origin/main. The main checkout is not on the production lineage. Resetting it to origin/main is a user-approved step.

## Counts

- Origin branches (excluding main and build/first-round): **62**.
- **merge: 6** (whf1, port, s84f via c84a, c84a, c85a, c85i). Only whf1, port and s84f are approved today, and whf1 still has re-checks running.
- **keep: 16** (archive and backup, w190, w198, w190-adr0028, ux80, ux81, ux87, po-rules, design2, dossier, w192 until verified, scale-r1-backend, scale-r3-design, scale-r3-frontend, scale-app), plus 2 tags.
- **drop: 40**: gov; 15 contained in the merge set, dropped after their container merges (s84f is counted under merge and is also dropped after step 4); wh-arch; 20 build/* already merged; 3 scale-ci-*.
