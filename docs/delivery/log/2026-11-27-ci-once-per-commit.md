# 2026-11-27: CI once per commit, Rust 1.99.1 pin

**Scope:** tracker 1.6 (user decision 2026-11-27: CI runs once per commit and ignores docs-only changes) and the Rust toolchain pin.

**Revision:** agent/ci ad233be9 (7cb01f24, c4d7a275, ad233be9), merged into build/first-round as e40844bd and into main.

**What changed**
- `paths-ignore: docs/**` on the backend and frontend push workflows: a push touching only the root `docs/` runs no suite.
- A push to main skips its jobs only when a successful push run of the same workflow exists on build/first-round for that exact SHA; any API error, or a run that failed, was cancelled or is still running, makes main run everything.
- `backend/rust-toolchain.toml` pins 1.99.1, matching CI and the Dockerfile.
- `docs/deploy/ci.md`: a deduped main run is not a result; a docs-only SHA is deployable when the nearest earlier SHA with a run is green and the code is identical.

**Gates**
- Code Reviewer: approved at ad233be9 (2 low notes, below).
- QA [Security]: approved at ad233be9; 0 critical, 0 high, 0 medium in the change; lows fixed or accepted (path-filter 3,000-file limit, accepted as is).
- Merged under DEV-8 (CI-only files, CI red from pre-existing failures); tracker 1.6 not DONE while CI is red.

**Known limitations**
- Push order matters: pushing main before build/first-round runs both (an extra run, never a missed one).

**Follow-ups**
- ci.md: the docs-only `git diff` pathspec must run from the repository root (or use `:(top)`); a future `workflow_call` caller must grant `actions: read`.
- Dockerfile base image pinned by tag, not digest (info).
- No dependency audit job in CI: tracker 2.8 (Phase 2, user decision).
