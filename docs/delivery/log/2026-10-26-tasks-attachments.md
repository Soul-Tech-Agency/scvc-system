# #35 tasks slice 3: photos and videos on observations (backend)

- **Scope:** [tasks-and-routines](../../product/features/tasks-and-routines.md) slice 3 and the consumer AC of [file-storage](../../product/features/file-storage.md): send, view, preview and remove photos and videos; export and purge.
- **Revision:** merge 5e90f3f of `build/integration-g` (7d12736: tasks c7ab1d4 + app wiring) into `build/first-round`; pushed.
- **Data in production:** tasks `20261026120000_create_attachments` (new table).
- **New dependency:** `image` 0.25 (jpeg, png, webp; default features off), audited.
- **Gates:** backend QA: 1 major fixed (413 → 422 with the size message), recheck approved; QA [Security]: 1 medium (parallel decodes) and 2 low fixed, permit leak found on recheck and fixed, tests made deterministic. Integration G: backend QA approved, workspace 6865 tests, cargo audit and deny clean. Code Reviewer and e2e: running now (user's request).
- **Follow-ups:** the attachments screens; per-IP cap on media uploads.
