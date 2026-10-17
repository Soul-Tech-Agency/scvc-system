# data_export: file storage

The .zip lives in the platform's private bucket, through the kernel's `FileStorage` gateway (feature `storage`), which `app` builds once and shares with the other modules that keep files. The gateway, `S3FileStorage`, the development folder, the timeouts, server-side encryption, the bucket's permissions, and its lifecycle rule are in `crates/shared_kernel/docs/file-storage.md`.

- Keys are `company-exports/<export_id>.zip` (see `ExportFile` in `docs/building.md`).
- The bucket is private: files are never public, and there are no pre-signed links for users; downloads go through the API, behind the user's session.
- The gateway aborts the upload of every failed build; an upload cut by a crash or a restart is removed by the bucket's lifecycle rule.
- The photos and videos other modules hand to the export (stored entries) are read from the same bucket while the .zip is written (see Writing the .zip in `docs/building.md`).
