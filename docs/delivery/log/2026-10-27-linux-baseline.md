# 2026-10-27 — Backend checks pass on Linux and rustc 1.99

- Scope: the team moved to a Linux server. Clippy on rustc 1.99.1 (point allows of result_large_err in fiscal/tasks; the deprecated fetch_update in the app dispatcher test fake replaced by a compare_exchange loop); stored timestamps truncated to microseconds at the source through the new shared_kernel::now() (Linux clocks have nanoseconds, Postgres keeps microseconds, so the API answered a value that differed from a later read); the MCP logs test made stable under parallel tests. docs/ops/server-setup.md describes the server.
- Revision: build/linux-baseline 6c08d61.
- Gates: QA [Backend] approved (fmt, clippy -D warnings, workspace 7469 passed / 0 failed, mcp 80/80 ×4); Code Reviewer approved (2 low); QA [Security] approved (0 findings, 1 info: login code and session windows shorten by under 1 µs, never extend).
- Follow-ups: about 1000 other Utc::now() calls keep nanoseconds; add a backend rule and sweep (board).
