# data_export: file storage

## Gateways

External services this module calls (see Gateways in `backend/docs/gateways-and-audit.md`).

| Gateway | Service | Configuration |
|---|---|---|
| `FileStorage` | S3-compatible object storage (e.g., Cloudflare R2, Backblaze B2): `put(key, stream)`, `get(key)`, and `delete(key)`, with server-side encryption when the provider takes it | environment variables read by `app`: the endpoint, region, bucket, access key, and whether to ask for server-side encryption |

```rust
pub type ByteStream = BoxStream<'static, Result<Bytes, UseCaseError>>;

pub struct StoredFile {
    pub size_bytes: Option<u64>,
    pub body: ByteStream,
}

#[async_trait]
pub trait FileStorage: Send + Sync {
    async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError>;
    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError>;
    async fn delete(&self, key: &str) -> Result<(), UseCaseError>;
}
```

- `put` stores the object only when the body ends cleanly; an error item in the body aborts the upload and is returned. `get` answers `None` for a missing object. `delete` of a missing object succeeds.
- The bucket is private: files are never public, and there are no pre-signed links for users; downloads go through the API, behind the user's session.
- Keys are `company-exports/<export_id>.zip`.
- The bucket should have a lifecycle rule that aborts incomplete multipart uploads after a day or so: the gateway aborts the upload of every failed build, but an upload cut by a crash or a restart leaves its parts in the bucket (billed, invisible as an object) until the rule removes them.
- Plain AWS S3 answers 403, not 404, for a missing key when the access key lacks `s3:ListBucket` on the bucket. Grant it (with `s3:GetObject`, `s3:PutObject`, `s3:DeleteObject`, and `s3:AbortMultipartUpload`), or a download whose object is gone shows 502 `gateway_error` instead of 404. R2 and B2 answer 404 either way.
- `S3FileStorage` (built by `app` from `S3Settings { endpoint, region, bucket, access_key_id, secret_access_key, server_side_encryption }`) uses `rusty-s3` with path-style URLs (`<endpoint>/<bucket>/<key>`) signed for one hour, over `reqwest` without redirects. `put` is a multipart upload in 8 MiB parts (so up to 10,000 parts, 80 GB), completed only after the whole body arrives and aborted on any failure; a completion answered with an `<Error>` body is a failure. Timeouts: 10 s to connect, 60 s between reads, 30 s per control request, 5 min per part; a download has no total limit.
- Server-side encryption: with `server_side_encryption` on, the upload asks for `x-amz-server-side-encryption: AES256` (signed). It is off by default, because not every S3-compatible provider takes the header (some, like R2, encrypt every object at rest on their own). Turn it on only for a provider whose documentation says it supports SSE-S3 (`AES256`).
- A signed URL is never logged nor kept in an error (`reqwest::Error::without_url()`); failures are logged at `warn` with the operation and the status only. The settings' `Debug` hides the access key and the secret.
