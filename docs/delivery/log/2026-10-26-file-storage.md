# #33 file storage for photos and videos (shared infrastructure, backend)

- **Scope:** [file-storage](../../product/features/file-storage.md): the kernel's FileStorage gateway with key and media rules, S3 and local storage in app, the data export streaming stored files; the upload limits for the media route. Also: procurement's settings schemas renamed so the OpenAPI stops colliding with finance's.
- **Revision:** merge ed268f1 of `build/file-storage` (397af7c) into `build/first-round`.
- **Data in production:** no migration; company-exports keys unchanged.
- **Gates:** backend QA approved; QA [Security] approved (2 low fixed in b4fc694: key check before signing, documented proxy body timeout); hardening rechecked by backend QA. Workspace 6732 tests, OpenAPI consistent, cargo audit clean. No new crates. S3 tested against a local fake only. Code Reviewer not run.
- **Known limitations:** no consumer yet (tasks attachments, #35 slice 3); the per-IP cap on media uploads isn't built.
- **Follow-ups:** #35 slice 3 must cap the stream at the limit, set the 61 MB body limit, authorize before reading, and abort slow bodies; frontend schema.ts regen to drop the procurement settings shortcut.
