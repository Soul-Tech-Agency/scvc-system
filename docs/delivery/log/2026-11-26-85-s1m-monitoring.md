# 2026-11-26 — #85 S1-M monitoring crate (live cameras)

- **Scope:** `backend/crates/monitoring`: camera aggregate and repository (per-operation writes, rotate-key guarded by the previous hash), media gateway (oldest publisher, codec/audio policy, UUID-only kicks, 4 MiB body cap, 16 MiB list budget), stream-event prune keeping each camera's latest `publish_started`, watch job, media auth with throttle, viewer token ≤ 60 s, Debug redaction of remote ip and secrets. Not wired into `app` yet (S1-A). Spec: ADR 0033; feature #85.
- **Revision:** `agent/c85m` 720e64fb, merged into `port/cameras-service-contracts` at eff733d8.
- **Gates:**
  - QA [Backend]: approved at 4e5e0525 (monitoring 208 passed) and at 720e64fb (I1 delta; 209 passed per developer, targeted `debug_` tests 8/0 by QA).
  - Code Reviewer: approved.
  - QA [Security]: approved; all findings fixed, last one (I1, low: remote ip in Debug output) closed at 720e64fb. Open: 0.
  - DevOps: fmt and `cargo check --workspace --all-targets` green on the merge; full test suite not run at integration.
- **Migrations:** one new, additive (`20261125120000_create_monitoring_tables`); no committed migration edited.
- **Known limitations:** inert until S1-A (app wiring) and S1-I (deploy) land; list byte budget and 4 MiB body cap have no test (minor, needs a real HTTP server).
- **Follow-ups:** `app` timing test `qa_s2_the_deadline_answers_409...` failed once under load and passed alone; re-run on a quiet machine.
