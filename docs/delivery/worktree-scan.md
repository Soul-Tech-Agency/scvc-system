# scvc-system worktree scan (2026-11-27, read-only)

`git fetch origin --prune` ran once before the scan. Sources: `git worktree list --porcelain` (290 entries), every dir under `scvc-system.wt/` (276), and wt-arch, wt-po, wt-port. Deduplicated to **292 paths**, scanned one at a time with a 180 s timeout per git command. Raw data: `results.tsv` in this folder. Columns: path, branch, HEAD, unpushed, modified, untracked, cherry+ vs archive, cherry+ vs first-round, unique.

## Summary

| Metric | Count |
|---|---|
| Scanned | 292 (288 valid git worktrees, 1 stale entry, 2 empty non-git dirs, plus the main checkout among the 288) |
| Clean (0 unpushed, 0 modified, 0 untracked) | 278 |
| Unpushed commits (not on any origin ref) | 1 (w17, 4 commits) |
| Unique unpushed commits (no equivalent patch on archive/main-2026-11-20 or build/first-round) | **0** |
| Uncommitted tracked changes | 6 (b89, c84a, ci, whf1 active; 2 `.claude/worktrees/agent-*`) |
| Untracked files (excluding target/, node_modules/, .next/) | 6 (main, c84a, ci, dossier, 2 `.claude/worktrees/agent-*`) |
| Timeouts / UNKNOWN | 0 |
| Stale worktree entries (dir missing) | 1 (`scvc-system.wt/c84a/.base-80d4`, prunable) |
| Empty dirs in .wt that are not worktrees | 2 (w158, w89) |

## Non-clean worktrees

| Path | Branch | HEAD | Unpushed | Modified | Untracked | Status / note |
|---|---|---|---|---|---|---|
| scvc-system.wt/c84a | agent/c84a | d9659d25 | 0 | 11 | 1 | **active** (untracked: backend/mcp/src/tests/service_contracts.rs) |
| scvc-system.wt/b89 | agent/b89 | 7c50b4cf | 0 | 4 | 0 | **active** |
| scvc-system.wt/whf1 | agent/whf1 | 0e533193 | 0 | 1 | 0 | **active** |
| scvc-system.wt/ci | agent/ci | 88938804 | 0 | 1 | 5 (0 on recheck) | **active** |
| scvc-system.wt/po-rules | agent/po-rules | cde2f7ba | 0 | 0 | 0 | **active**, clean at scan time |
| scvc-system.wt/w17 | agent/w17 | 20c6f06f | 4 | 0 | 0 | All 4 have equivalents on origin/archive/main-2026-11-20 (`git cherry` shows `-` for the 2 non-merge commits 131689c4, 20c6f06f; the other 2 are merges of w12/w3). Not unique. |
| scvc-system/.claude/worktrees/agent-a594b69243bf0db49 | worktree-agent-a594b69243bf0db49 | 174ecc68 | 0 | 25 | 8 | Uncommitted #27 slice A1 (inventory/weighing summaries), last touched 2026-11-23 12:04. Superseded: merged on origin/archive/main-2026-11-20 (48beb76c, merge 51b83aed). The migration is there too, renamed to 20261123120000_ticket_stock_rejected_idx. NOT on build/first-round. |
| scvc-system/.claude/worktrees/agent-ae7bc862f5a4601ce | worktree-agent-ae7bc862f5a4601ce | 174ecc68 | 0 | 15 | 2 | Uncommitted #27 slice A2 (finance titles summary, party /me/membership), last touched 2026-11-23 12:00. Superseded: on archive (f792b124). NOT on build/first-round. |
| scvc-system (main checkout) | main | f359e38c | 0 | 0 | 1 | Untracked `inbox/specs/ficha-aplicacao/` (request.md, logo PNG, 2 PDFs). User input material, not on any origin ref. |
| scvc-system.wt/dossier | agent/dossier | 21bf45bb | 0 | 0 | 1 | Untracked `scvc-system-dossier.tar.gz` (generated artifact) |
| scvc-system.wt/c84a/.base-80d4 | (detached 80d4b2f2) | - | - | - | - | STALE: dir missing, prunable |
| scvc-system.wt/w158, scvc-system.wt/w89 | - | - | - | - | - | Empty directories, not worktrees |

wt-arch (port/arch f20f1116), wt-po (port/po f39d0811) and wt-port (port/cameras-service-contracts d8cdc9a0) are all clean, with nothing unpushed.
