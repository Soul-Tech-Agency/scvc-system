use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::header::{CONTENT_TYPE, ETAG};
use reqwest::{Client, RequestBuilder, Response, StatusCode, Url, redirect};
use rusty_s3::actions::{CreateMultipartUpload, ListObjectsV2, ObjectIdentifier, S3Action};
use rusty_s3::{Bucket, Credentials, UrlStyle};
use shared_kernel::storage::{
    ByteStream, FileStorage, StoredFile, check_company_folder, check_key,
};
use shared_kernel::{DomainError, UseCaseError};

const SERVICE: &str = "file_storage";
const PART_SIZE: usize = 8 * 1024 * 1024;
const MAX_PARTS: usize = 10_000;
const SIGNED_FOR: Duration = Duration::from_secs(60 * 60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const PART_TIMEOUT: Duration = Duration::from_secs(300);
const ENCRYPTION_HEADER: &str = "x-amz-server-side-encryption";
const ENCRYPTION: &str = "AES256";
const CONTENT_MD5: &str = "content-md5";
const DELETE_BATCH: usize = 1_000;
const ENDPOINT_MESSAGE: &str = "Endereço do armazenamento de arquivos inválido.";

#[derive(Clone)]
pub struct S3Settings {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub server_side_encryption: bool,
}

impl fmt::Debug for S3Settings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("S3Settings")
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("bucket", &self.bucket)
            .field("server_side_encryption", &self.server_side_encryption)
            .finish_non_exhaustive()
    }
}

pub struct S3FileStorage {
    client: Client,
    bucket: Bucket,
    credentials: Credentials,
    server_side_encryption: bool,
    part_size: usize,
}

impl fmt::Debug for S3FileStorage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("S3FileStorage")
            .field("bucket", &self.bucket.name())
            .field("server_side_encryption", &self.server_side_encryption)
            .finish_non_exhaustive()
    }
}

impl S3FileStorage {
    pub fn new(settings: S3Settings) -> Result<Self, UseCaseError> {
        Self::build(settings, PART_SIZE)
    }

    fn build(settings: S3Settings, part_size: usize) -> Result<Self, UseCaseError> {
        let endpoint = endpoint(&settings.endpoint)?;
        let region = required(
            &settings.region,
            "s3_region",
            "Região do armazenamento de arquivos inválida.",
        )?;
        let bucket = required(
            &settings.bucket,
            "s3_bucket",
            "Bucket do armazenamento de arquivos inválido.",
        )?;
        let access_key_id = required(
            &settings.access_key_id,
            "s3_access_key_id",
            "Chave de acesso do armazenamento de arquivos inválida.",
        )?;
        let secret_access_key = required(
            &settings.secret_access_key,
            "s3_secret_access_key",
            "Segredo do armazenamento de arquivos inválido.",
        )?;
        let bucket = Bucket::new(endpoint, UrlStyle::Path, bucket, region)
            .map_err(|_| invalid("s3_endpoint", ENDPOINT_MESSAGE))?;
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .redirect(redirect::Policy::none())
            .build()
            .map_err(|error| gateway(error.without_url()))?;

        Ok(Self {
            client,
            bucket,
            credentials: Credentials::new(access_key_id, secret_access_key),
            server_side_encryption: settings.server_side_encryption,
            part_size: part_size.max(1),
        })
    }

    async fn create_upload(&self, key: &str) -> Result<String, UseCaseError> {
        let mut action = self
            .bucket
            .create_multipart_upload(Some(&self.credentials), key);
        if self.server_side_encryption {
            action.headers_mut().insert(ENCRYPTION_HEADER, ENCRYPTION);
        }
        let mut request = self
            .client
            .post(action.sign(SIGNED_FOR))
            .timeout(REQUEST_TIMEOUT);
        if self.server_side_encryption {
            request = request.header(ENCRYPTION_HEADER, ENCRYPTION);
        }

        let text = text_of(
            "CreateMultipartUpload",
            send("CreateMultipartUpload", request).await?,
        )
        .await?;
        CreateMultipartUpload::parse_response(&text)
            .map(|created| created.upload_id().to_string())
            .map_err(|_| gateway("CreateMultipartUpload answered without an upload id"))
    }

    async fn upload_parts(
        &self,
        key: &str,
        upload_id: &str,
        mut body: ByteStream,
    ) -> Result<Vec<String>, UseCaseError> {
        let mut etags = Vec::new();
        let mut part = Vec::with_capacity(self.part_size);
        while let Some(chunk) = body.next().await {
            part.extend_from_slice(&chunk?);
            while part.len() >= self.part_size {
                let rest = part.split_off(self.part_size);
                let full = std::mem::replace(&mut part, rest);
                let etag = self
                    .upload_part(key, upload_id, etags.len() + 1, full)
                    .await?;
                etags.push(etag);
            }
        }
        if !part.is_empty() || etags.is_empty() {
            let etag = self
                .upload_part(key, upload_id, etags.len() + 1, part)
                .await?;
            etags.push(etag);
        }
        Ok(etags)
    }

    async fn upload_part(
        &self,
        key: &str,
        upload_id: &str,
        number: usize,
        bytes: Vec<u8>,
    ) -> Result<String, UseCaseError> {
        let number = u16::try_from(number)
            .ok()
            .filter(|number| usize::from(*number) <= MAX_PARTS)
            .ok_or_else(|| gateway("the file has more parts than the storage accepts"))?;
        let url = self
            .bucket
            .upload_part(Some(&self.credentials), key, number, upload_id)
            .sign(SIGNED_FOR);
        let request = self.client.put(url).timeout(PART_TIMEOUT).body(bytes);

        let response = checked("UploadPart", send("UploadPart", request).await?)?;
        response
            .headers()
            .get(ETAG)
            .and_then(|etag| etag.to_str().ok())
            .map(str::to_string)
            .ok_or_else(|| gateway("UploadPart answered without an ETag"))
    }

    async fn complete_upload(
        &self,
        key: &str,
        upload_id: &str,
        etags: &[String],
    ) -> Result<(), UseCaseError> {
        let action = self.bucket.complete_multipart_upload(
            Some(&self.credentials),
            key,
            upload_id,
            etags.iter().map(String::as_str),
        );
        let url = action.sign(SIGNED_FOR);
        let request = self
            .client
            .post(url)
            .timeout(REQUEST_TIMEOUT)
            .body(action.body());

        let text = text_of(
            "CompleteMultipartUpload",
            send("CompleteMultipartUpload", request).await?,
        )
        .await?;
        if text.contains("<Error>") {
            tracing::warn!(
                service = SERVICE,
                operation = "CompleteMultipartUpload",
                "file storage answered an error"
            );
            return Err(gateway("CompleteMultipartUpload answered an error"));
        }
        Ok(())
    }

    async fn list_page(&self, prefix: &str) -> Result<(Vec<String>, bool), UseCaseError> {
        let mut action = self.bucket.list_objects_v2(Some(&self.credentials));
        action.with_prefix(prefix);
        action.with_max_keys(DELETE_BATCH);
        let request = self
            .client
            .get(action.sign(SIGNED_FOR))
            .timeout(REQUEST_TIMEOUT);

        let text = text_of("ListObjectsV2", send("ListObjectsV2", request).await?).await?;
        let listed = ListObjectsV2::parse_response(&text)
            .map_err(|_| gateway("ListObjectsV2 answered an unreadable list"))?;
        let keys = listed
            .contents
            .into_iter()
            .map(|object| object.key)
            .filter(|key| key.starts_with(prefix))
            .collect();
        Ok((keys, listed.next_continuation_token.is_some()))
    }

    async fn delete_batch(&self, keys: &[String]) -> Result<(), UseCaseError> {
        let objects: Vec<ObjectIdentifier> =
            keys.iter().cloned().map(ObjectIdentifier::new).collect();
        let mut action = self
            .bucket
            .delete_objects(Some(&self.credentials), objects.iter());
        action.set_quiet(true);
        let (body, md5) = action.body_with_md5();
        let mut action = self
            .bucket
            .delete_objects(Some(&self.credentials), objects.iter());
        action.set_quiet(true);
        action.headers_mut().insert(CONTENT_MD5, md5.clone());
        let request = self
            .client
            .post(action.sign(SIGNED_FOR))
            .timeout(REQUEST_TIMEOUT)
            .header(CONTENT_MD5, md5)
            .header(CONTENT_TYPE, "application/xml")
            .body(body);

        let text = text_of("DeleteObjects", send("DeleteObjects", request).await?).await?;
        if text.contains("<Error>") {
            tracing::warn!(
                service = SERVICE,
                operation = "DeleteObjects",
                "file storage answered an error"
            );
            return Err(gateway("DeleteObjects answered an error"));
        }
        Ok(())
    }

    fn abort_request(&self, key: &str, upload_id: &str) -> RequestBuilder {
        let url = self
            .bucket
            .abort_multipart_upload(Some(&self.credentials), key, upload_id)
            .sign(SIGNED_FOR);
        self.client.delete(url).timeout(REQUEST_TIMEOUT)
    }
}

async fn abort(request: RequestBuilder) {
    if let Ok(response) = send("AbortMultipartUpload", request).await {
        let _ = checked("AbortMultipartUpload", response);
    }
}

struct OpenUpload<'a> {
    storage: &'a S3FileStorage,
    key: &'a str,
    upload_id: String,
    open: bool,
}

impl OpenUpload<'_> {
    fn completed(mut self) {
        self.open = false;
    }

    async fn abort(mut self) {
        self.open = false;
        abort(self.storage.abort_request(self.key, &self.upload_id)).await;
    }
}

impl Drop for OpenUpload<'_> {
    fn drop(&mut self) {
        if !self.open {
            return;
        }
        let request = self.storage.abort_request(self.key, &self.upload_id);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(abort(request));
        }
    }
}

fn endpoint(value: &str) -> Result<Url, UseCaseError> {
    let rejected = || invalid("s3_endpoint", ENDPOINT_MESSAGE);
    let endpoint = Url::parse(value.trim()).map_err(|_| rejected())?;
    if !matches!(endpoint.scheme(), "http" | "https")
        || endpoint.host_str().is_none()
        || endpoint.query().is_some()
        || endpoint.fragment().is_some()
    {
        return Err(rejected());
    }
    Ok(endpoint)
}

fn required(value: &str, field: &'static str, message: &str) -> Result<String, UseCaseError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(invalid(field, message));
    }
    Ok(value.to_string())
}

fn invalid(field: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field,
        message: message.to_string(),
    })
}

fn gateway(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> UseCaseError {
    UseCaseError::Gateway {
        service: SERVICE,
        source: source.into(),
    }
}

async fn send(operation: &'static str, request: RequestBuilder) -> Result<Response, UseCaseError> {
    request.send().await.map_err(|error| {
        tracing::warn!(
            service = SERVICE,
            operation,
            timeout = error.is_timeout(),
            connect = error.is_connect(),
            "file storage request failed"
        );
        gateway(error.without_url())
    })
}

fn checked(operation: &'static str, response: Response) -> Result<Response, UseCaseError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    tracing::warn!(
        service = SERVICE,
        operation,
        status = status.as_u16(),
        "file storage answered an error"
    );
    Err(gateway(format!("{operation} answered {status}")))
}

async fn text_of(operation: &'static str, response: Response) -> Result<String, UseCaseError> {
    checked(operation, response)?
        .text()
        .await
        .map_err(|error| gateway(error.without_url()))
}

#[async_trait]
impl FileStorage for S3FileStorage {
    async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError> {
        check_key(key)?;
        let upload = OpenUpload {
            storage: self,
            key,
            upload_id: self.create_upload(key).await?,
            open: true,
        };
        let uploaded = match self.upload_parts(key, &upload.upload_id, body).await {
            Ok(etags) => self.complete_upload(key, &upload.upload_id, &etags).await,
            Err(error) => Err(error),
        };
        match uploaded {
            Ok(()) => upload.completed(),
            Err(_) => upload.abort().await,
        }
        uploaded
    }

    async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
        check_key(key)?;
        let url = self
            .bucket
            .get_object(Some(&self.credentials), key)
            .sign(SIGNED_FOR);
        let answer = send("GetObject", self.client.get(url));
        let response = tokio::time::timeout(ANSWER_TIMEOUT, answer)
            .await
            .map_err(|elapsed| {
                tracing::warn!(
                    service = SERVICE,
                    operation = "GetObject",
                    timeout = true,
                    connect = false,
                    "file storage request failed"
                );
                gateway(elapsed)
            })??;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = checked("GetObject", response)?;

        Ok(Some(StoredFile {
            size_bytes: response.content_length(),
            body: response
                .bytes_stream()
                .map(|chunk| chunk.map_err(|error| gateway(error.without_url())))
                .boxed(),
        }))
    }

    async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
        check_key(key)?;
        let url = self
            .bucket
            .delete_object(Some(&self.credentials), key)
            .sign(SIGNED_FOR);
        let response = send(
            "DeleteObject",
            self.client.delete(url).timeout(REQUEST_TIMEOUT),
        )
        .await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(());
        }
        checked("DeleteObject", response)?;
        Ok(())
    }

    async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
        check_company_folder(prefix)?;
        let mut deleted = 0;
        let mut previous_first: Option<String> = None;
        loop {
            let (keys, more) = self.list_page(prefix).await?;
            let Some(first) = keys.first() else {
                return Ok(deleted);
            };
            if previous_first.as_deref() == Some(first) {
                return Err(gateway("DeleteObjects left the listed objects in place"));
            }
            previous_first = Some(first.clone());
            self.delete_batch(&keys).await?;
            deleted += keys.len() as u64;
            if !more {
                return Ok(deleted);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap, HashSet};
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::body::Bytes;
    use axum::extract::State;
    use axum::http::{HeaderMap, Method, Uri};
    use axum::response::{IntoResponse, Response as AxumResponse};

    use super::*;

    const BUCKET: &str = "exports";
    const KEY: &str = "company-exports/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5.zip";
    const ACCESS_KEY_ID: &str = "AKIAEXAMPLE";
    const SECRET: &str = "s3-secret-never-logged";

    #[derive(Debug, Clone)]
    struct Received {
        method: Method,
        path: String,
        query: HashMap<String, String>,
        encryption: Option<String>,
        body: Vec<u8>,
    }

    impl Received {
        fn is(&self, method: Method, parameter: &str) -> bool {
            self.method == method && self.query.contains_key(parameter)
        }
    }

    #[derive(Default)]
    struct FakeS3 {
        objects: Mutex<HashMap<String, Vec<u8>>>,
        uploads: Mutex<HashMap<String, BTreeMap<u16, Vec<u8>>>>,
        received: Mutex<Vec<Received>>,
        failing: Mutex<HashSet<&'static str>>,
        complete_with_error_body: Mutex<bool>,
        parts_without_etag: Mutex<bool>,
        deleted_batches: Mutex<Vec<usize>>,
    }

    impl FakeS3 {
        fn fail(&self, operation: &'static str) {
            self.failing.lock().unwrap().insert(operation);
        }

        fn fails(&self, operation: &'static str) -> bool {
            self.failing.lock().unwrap().contains(operation)
        }

        fn received(&self) -> Vec<Received> {
            self.received.lock().unwrap().clone()
        }

        fn object(&self, key: &str) -> Option<Vec<u8>> {
            self.objects.lock().unwrap().get(key).cloned()
        }
    }

    fn query_of(uri: &Uri) -> HashMap<String, String> {
        Url::parse(&format!("http://fake{uri}"))
            .unwrap()
            .query_pairs()
            .map(|(name, value)| (name.into_owned(), value.into_owned()))
            .collect()
    }

    fn refused() -> AxumResponse {
        (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "<Error><Code>InternalError</Code></Error>",
        )
            .into_response()
    }

    async fn s3(
        State(s3): State<Arc<FakeS3>>,
        method: Method,
        uri: Uri,
        headers: HeaderMap,
        body: Bytes,
    ) -> AxumResponse {
        let query = query_of(&uri);
        let received = Received {
            method: method.clone(),
            path: uri.path().to_string(),
            query: query.clone(),
            encryption: headers
                .get(ENCRYPTION_HEADER)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string),
            body: body.to_vec(),
        };
        s3.received.lock().unwrap().push(received);
        let key = uri
            .path()
            .strip_prefix(&format!("/{BUCKET}/"))
            .unwrap_or_default()
            .to_string();
        let status = axum::http::StatusCode::OK;

        if method == Method::POST && query.contains_key("uploads") {
            if s3.fails("CreateMultipartUpload") {
                return refused();
            }
            let upload_id = format!("upload-{}", s3.uploads.lock().unwrap().len() + 1);
            s3.uploads
                .lock()
                .unwrap()
                .insert(upload_id.clone(), BTreeMap::new());
            return (
                status,
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<InitiateMultipartUploadResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Bucket>{BUCKET}</Bucket><Key>{key}</Key><UploadId>{upload_id}</UploadId></InitiateMultipartUploadResult>"
                ),
            )
                .into_response();
        }
        if let Some(upload_id) = query.get("uploadId") {
            if method == Method::PUT {
                if s3.fails("UploadPart") {
                    return refused();
                }
                let number: u16 = query["partNumber"].parse().unwrap();
                s3.uploads
                    .lock()
                    .unwrap()
                    .get_mut(upload_id)
                    .unwrap()
                    .insert(number, body.to_vec());
                if *s3.parts_without_etag.lock().unwrap() {
                    return status.into_response();
                }
                return (status, [("etag", format!("\"etag-{number}\""))]).into_response();
            }
            if method == Method::POST {
                if *s3.complete_with_error_body.lock().unwrap() {
                    return (status, "<Error><Code>InternalError</Code></Error>").into_response();
                }
                let parts = s3.uploads.lock().unwrap().remove(upload_id).unwrap();
                let listed = String::from_utf8(body.to_vec()).unwrap();
                assert_eq!(listed.matches("<Part>").count(), parts.len());
                for number in parts.keys() {
                    assert!(listed.contains(&format!(
                        "etag-{number}&quot;</ETag><PartNumber>{number}</PartNumber>"
                    )));
                }
                let object: Vec<u8> = parts.into_values().flatten().collect();
                s3.objects.lock().unwrap().insert(key, object);
                return (
                    status,
                    "<CompleteMultipartUploadResult></CompleteMultipartUploadResult>",
                )
                    .into_response();
            }
            if method == Method::DELETE {
                s3.uploads.lock().unwrap().remove(upload_id);
                return axum::http::StatusCode::NO_CONTENT.into_response();
            }
        }
        if method == Method::GET && query.get("list-type").map(String::as_str) == Some("2") {
            if s3.fails("ListObjectsV2") {
                return refused();
            }
            let prefix = query.get("prefix").cloned().unwrap_or_default();
            let ignores_prefix = s3.fails("ListObjectsV2 prefix");
            let max: usize = query["max-keys"].parse().unwrap();
            let start: usize = query
                .get("continuation-token")
                .map_or(0, |token| token.parse().unwrap());
            let mut keys: Vec<String> = s3
                .objects
                .lock()
                .unwrap()
                .keys()
                .filter(|key| ignores_prefix || key.starts_with(&prefix))
                .cloned()
                .collect();
            keys.sort();
            let page: String = keys
                .iter()
                .skip(start)
                .take(max)
                .map(|key| format!("<Contents><Key>{key}</Key><LastModified>2026-10-17T10:00:00.000Z</LastModified><ETag>&quot;e&quot;</ETag><Size>1</Size></Contents>"))
                .collect();
            let next = if start + max < keys.len() {
                format!(
                    "<NextContinuationToken>{}</NextContinuationToken>",
                    start + max
                )
            } else {
                String::new()
            };
            return (
                status,
                format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Name>{BUCKET}</Name><Prefix>{prefix}</Prefix><MaxKeys>{max}</MaxKeys><IsTruncated>{}</IsTruncated>{page}{next}</ListBucketResult>", !next.is_empty()),
            )
                .into_response();
        }
        if method == Method::POST && query.contains_key("delete") {
            assert!(headers.contains_key(CONTENT_MD5));
            if s3.fails("DeleteObjects") {
                return (
                    status,
                    "<DeleteResult><Error><Key>k</Key><Code>AccessDenied</Code><Message>no</Message></Error></DeleteResult>",
                )
                    .into_response();
            }
            let listed = String::from_utf8(body.to_vec()).unwrap();
            let keys: Vec<&str> = listed
                .split("<Key>")
                .skip(1)
                .map(|rest| rest.split("</Key>").next().unwrap())
                .collect();
            s3.deleted_batches.lock().unwrap().push(keys.len());
            for key in keys
                .into_iter()
                .filter(|_| !s3.fails("DeleteObjects ignored"))
            {
                s3.objects.lock().unwrap().remove(key);
            }
            return (status, "<DeleteResult></DeleteResult>").into_response();
        }
        if method == Method::GET {
            if s3.fails("GetObject") {
                return refused();
            }
            return match s3.object(&key) {
                Some(object) => (status, object).into_response(),
                None => axum::http::StatusCode::NOT_FOUND.into_response(),
            };
        }
        if method == Method::DELETE {
            if s3.fails("DeleteObject") {
                return refused();
            }
            s3.objects.lock().unwrap().remove(&key);
            return axum::http::StatusCode::NO_CONTENT.into_response();
        }
        axum::http::StatusCode::BAD_REQUEST.into_response()
    }

    async fn serve(router: Router) -> SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        address
    }

    async fn fake_s3() -> (SocketAddr, Arc<FakeS3>) {
        let state = Arc::new(FakeS3::default());
        let router = Router::new().fallback(s3).with_state(state.clone());
        (serve(router).await, state)
    }

    fn settings(address: SocketAddr, server_side_encryption: bool) -> S3Settings {
        S3Settings {
            endpoint: format!("http://{address}"),
            region: "auto".to_string(),
            bucket: BUCKET.to_string(),
            access_key_id: ACCESS_KEY_ID.to_string(),
            secret_access_key: SECRET.to_string(),
            server_side_encryption,
        }
    }

    fn storage(address: SocketAddr, part_size: usize) -> S3FileStorage {
        S3FileStorage::build(settings(address, false), part_size).unwrap()
    }

    fn body(chunks: &[&[u8]]) -> ByteStream {
        let chunks: Vec<Result<bytes::Bytes, UseCaseError>> = chunks
            .iter()
            .map(|chunk| Ok(bytes::Bytes::copy_from_slice(chunk)))
            .collect();
        futures_util::stream::iter(chunks).boxed()
    }

    fn error_text(error: &UseCaseError) -> String {
        let mut text = format!("{error} {error:?}");
        let mut source = std::error::Error::source(error);
        while let Some(cause) = source {
            text.push_str(&format!(" {cause} {cause:?}"));
            source = cause.source();
        }
        text
    }

    async fn read(file: StoredFile) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut body = file.body;
        while let Some(chunk) = body.next().await {
            bytes.extend_from_slice(&chunk.unwrap());
        }
        bytes
    }

    #[tokio::test]
    async fn uploads_the_body_in_parts_of_the_part_size_and_completes_the_object() {
        let (address, s3) = fake_s3().await;

        storage(address, 10)
            .put(KEY, body(&[b"0123456", b"789abcdefghij", b"klm"]))
            .await
            .unwrap();

        assert_eq!(s3.object(KEY).unwrap(), b"0123456789abcdefghijklm");
        let received = s3.received();
        let parts: Vec<(&str, usize)> = received
            .iter()
            .filter(|request| request.is(Method::PUT, "partNumber"))
            .map(|request| (request.query["partNumber"].as_str(), request.body.len()))
            .collect();
        assert_eq!(parts, [("1", 10), ("2", 10), ("3", 3)]);
        assert!(received[0].is(Method::POST, "uploads"));
        assert!(received.last().unwrap().is(Method::POST, "uploadId"));
        assert!(
            received
                .iter()
                .all(|request| request.path == format!("/{BUCKET}/{KEY}"))
        );
    }

    #[tokio::test]
    async fn every_request_is_signed_with_the_access_key() {
        let (address, s3) = fake_s3().await;

        storage(address, 10)
            .put(KEY, body(&[b"zip"]))
            .await
            .unwrap();

        for request in s3.received() {
            assert!(request.query.contains_key("X-Amz-Signature"));
            assert!(request.query["X-Amz-Credential"].starts_with(ACCESS_KEY_ID));
            assert!(!request.query.values().any(|value| value.contains(SECRET)));
        }
    }

    #[tokio::test]
    async fn a_small_body_is_uploaded_as_one_part() {
        let (address, s3) = fake_s3().await;

        storage(address, PART_SIZE)
            .put(KEY, body(&[b"PK\x03\x04", b"rest"]))
            .await
            .unwrap();

        assert_eq!(s3.object(KEY).unwrap(), b"PK\x03\x04rest");
        assert_eq!(
            s3.received()
                .iter()
                .filter(|request| request.is(Method::PUT, "partNumber"))
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn asks_for_server_side_encryption_only_when_configured() {
        let (address, s3) = fake_s3().await;
        let encrypted = S3FileStorage::new(settings(address, true)).unwrap();

        encrypted.put(KEY, body(&[b"zip"])).await.unwrap();

        let create = s3.received()[0].clone();
        assert_eq!(create.encryption.as_deref(), Some("AES256"));
        assert!(create.query["X-Amz-SignedHeaders"].contains(ENCRYPTION_HEADER));

        let (address, s3) = fake_s3().await;
        S3FileStorage::new(settings(address, false))
            .unwrap()
            .put(KEY, body(&[b"zip"]))
            .await
            .unwrap();

        assert!(
            s3.received()
                .iter()
                .all(|request| request.encryption.is_none())
        );
    }

    #[tokio::test]
    async fn aborts_the_upload_when_the_body_fails() {
        let (address, s3) = fake_s3().await;
        let failing: Vec<Result<bytes::Bytes, UseCaseError>> = vec![
            Ok(bytes::Bytes::from_static(b"0123456789")),
            Err(UseCaseError::Gateway {
                service: "archive",
                source: "the archive was not finished".into(),
            }),
        ];

        let result = storage(address, 4)
            .put(KEY, futures_util::stream::iter(failing).boxed())
            .await;

        assert!(result.is_err());
        assert_eq!(s3.object(KEY), None);
        let received = s3.received();
        assert!(received.last().unwrap().is(Method::DELETE, "uploadId"));
        assert!(
            !received
                .iter()
                .any(|request| request.is(Method::POST, "uploadId"))
        );
    }

    #[tokio::test]
    async fn aborts_the_upload_when_the_put_is_dropped_midway() {
        let (address, s3) = fake_s3().await;
        let storage = storage(address, 4);
        let stalled = futures_util::stream::iter([Ok(bytes::Bytes::from_static(b"01234567"))])
            .chain(futures_util::stream::pending())
            .boxed();

        let cut = tokio::time::timeout(Duration::from_millis(200), storage.put(KEY, stalled)).await;

        assert!(cut.is_err());
        for _ in 0..100 {
            if s3.uploads.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(s3.uploads.lock().unwrap().is_empty());
        assert!(s3.received().last().unwrap().is(Method::DELETE, "uploadId"));
        assert_eq!(s3.object(KEY), None);
    }

    #[tokio::test]
    async fn aborts_the_upload_when_a_part_is_refused_without_showing_the_signed_url() {
        let (address, s3) = fake_s3().await;
        s3.fail("UploadPart");

        let error = storage(address, 4)
            .put(KEY, body(&[b"0123456789"]))
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Gateway {
                service: "file_storage",
                ..
            }
        ));
        let text = error_text(&error);
        assert!(!text.contains("X-Amz-Signature"));
        assert!(!text.contains(SECRET));
        assert!(s3.received().last().unwrap().is(Method::DELETE, "uploadId"));
        assert_eq!(s3.object(KEY), None);
    }

    #[tokio::test]
    async fn a_completion_answered_with_an_error_body_fails_and_aborts() {
        let (address, s3) = fake_s3().await;
        *s3.complete_with_error_body.lock().unwrap() = true;

        let result = storage(address, 10).put(KEY, body(&[b"zip"])).await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert!(s3.received().last().unwrap().is(Method::DELETE, "uploadId"));
    }

    #[tokio::test]
    async fn a_refused_upload_start_is_a_gateway_error() {
        let (address, s3) = fake_s3().await;
        s3.fail("CreateMultipartUpload");

        let result = storage(address, 10).put(KEY, body(&[b"zip"])).await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert_eq!(s3.received().len(), 1);
    }

    #[tokio::test]
    async fn gets_an_object_as_a_stream_with_its_size() {
        let (address, s3) = fake_s3().await;
        s3.objects
            .lock()
            .unwrap()
            .insert(KEY.to_string(), b"PK\x03\x04 zip".to_vec());

        let file = storage(address, 10).get(KEY).await.unwrap().unwrap();

        assert_eq!(file.size_bytes, Some(8));
        assert_eq!(read(file).await, b"PK\x03\x04 zip");
        assert!(s3.received()[0].query.contains_key("X-Amz-Signature"));
    }

    #[tokio::test]
    async fn a_missing_object_is_none() {
        let (address, _) = fake_s3().await;

        assert!(storage(address, 10).get(KEY).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_refused_get_is_a_gateway_error() {
        let (address, s3) = fake_s3().await;
        s3.fail("GetObject");

        assert!(matches!(
            storage(address, 10).get(KEY).await,
            Err(UseCaseError::Gateway { .. })
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn a_get_that_gets_no_answer_in_five_seconds_is_a_gateway_error() {
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let storage = storage(silent.local_addr().unwrap(), 10);
        let started = tokio::time::Instant::now();

        let error = storage.get(KEY).await.unwrap_err();

        assert!(matches!(error, UseCaseError::Gateway { .. }));
        assert_eq!(started.elapsed().as_secs(), 5);
    }

    #[tokio::test]
    async fn deletes_an_object_and_deleting_a_missing_one_succeeds() {
        let (address, s3) = fake_s3().await;
        s3.objects
            .lock()
            .unwrap()
            .insert(KEY.to_string(), b"zip".to_vec());
        let storage = storage(address, 10);

        storage.delete(KEY).await.unwrap();
        storage.delete(KEY).await.unwrap();

        assert_eq!(s3.object(KEY), None);
        assert!(
            s3.received()
                .iter()
                .all(|request| request.method == Method::DELETE)
        );
    }

    #[tokio::test]
    async fn a_refused_delete_is_a_gateway_error() {
        let (address, s3) = fake_s3().await;
        s3.fail("DeleteObject");

        assert!(matches!(
            storage(address, 10).delete(KEY).await,
            Err(UseCaseError::Gateway { .. })
        ));
    }

    #[tokio::test]
    async fn an_unreachable_storage_is_a_gateway_error_without_the_signed_url() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let storage = storage(address, 10);

        let errors = [
            storage.put(KEY, body(&[b"zip"])).await.unwrap_err(),
            storage.get(KEY).await.unwrap_err(),
            storage.delete(KEY).await.unwrap_err(),
        ];

        for error in errors {
            assert!(matches!(error, UseCaseError::Gateway { .. }));
            let text = error_text(&error);
            assert!(!text.contains("X-Amz-Signature"), "{text}");
            assert!(!text.contains(ACCESS_KEY_ID), "{text}");
        }
    }

    #[test]
    fn rejects_an_endpoint_that_is_not_http() {
        for endpoint in [
            "",
            "s3.local",
            "ftp://s3.local",
            "http://",
            "https://s3.local?a=1",
        ] {
            let result = S3FileStorage::new(S3Settings {
                endpoint: endpoint.to_string(),
                ..settings("127.0.0.1:9000".parse().unwrap(), false)
            });

            assert!(
                matches!(
                    result,
                    Err(UseCaseError::Domain(DomainError::Invalid {
                        field: "s3_endpoint",
                        ..
                    }))
                ),
                "{endpoint}"
            );
        }
    }

    #[test]
    fn rejects_a_blank_region_bucket_or_credential() {
        let base = settings("127.0.0.1:9000".parse().unwrap(), false);
        let cases = [
            (
                "s3_region",
                S3Settings {
                    region: " ".to_string(),
                    ..base.clone()
                },
            ),
            (
                "s3_bucket",
                S3Settings {
                    bucket: String::new(),
                    ..base.clone()
                },
            ),
            (
                "s3_access_key_id",
                S3Settings {
                    access_key_id: String::new(),
                    ..base.clone()
                },
            ),
            (
                "s3_secret_access_key",
                S3Settings {
                    secret_access_key: " ".to_string(),
                    ..base.clone()
                },
            ),
        ];

        for (expected, settings) in cases {
            assert!(
                matches!(
                    S3FileStorage::new(settings),
                    Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) if field == expected
                ),
                "{expected}"
            );
        }
    }

    mod captured {
        use std::fmt::{self, Write};
        use std::sync::{Arc, Mutex};

        use tracing::field::{Field, Visit};
        use tracing::span::{Attributes, Id, Record};
        use tracing::{Event, Level, Metadata, Subscriber};

        #[derive(Clone, Default)]
        pub struct Logs(Arc<Mutex<Vec<(Level, String)>>>);

        impl Logs {
            pub fn events(&self) -> Vec<(Level, String)> {
                self.0.lock().unwrap().clone()
            }
        }

        struct Fields<'a>(&'a mut String);

        impl Visit for Fields<'_> {
            fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
                let _ = write!(self.0, "{}={:?};", field.name(), value);
            }
        }

        impl Subscriber for Logs {
            fn enabled(&self, _: &Metadata<'_>) -> bool {
                true
            }

            fn new_span(&self, _: &Attributes<'_>) -> Id {
                Id::from_u64(1)
            }

            fn record(&self, _: &Id, _: &Record<'_>) {}

            fn record_follows_from(&self, _: &Id, _: &Id) {}

            fn event(&self, event: &Event<'_>) {
                let mut fields = String::new();
                event.record(&mut Fields(&mut fields));
                self.0
                    .lock()
                    .unwrap()
                    .push((*event.metadata().level(), fields));
            }

            fn enter(&self, _: &Id) {}

            fn exit(&self, _: &Id) {}
        }
    }

    #[tokio::test]
    async fn a_part_number_above_the_limit_is_refused_before_any_request() {
        let (address, s3) = fake_s3().await;

        let result = storage(address, 10)
            .upload_part(KEY, "upload-1", MAX_PARTS + 1, b"zip".to_vec())
            .await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert!(s3.received().is_empty());
    }

    #[tokio::test]
    async fn an_empty_body_is_uploaded_as_one_empty_part() {
        let (address, s3) = fake_s3().await;

        storage(address, 10).put(KEY, body(&[])).await.unwrap();

        assert_eq!(s3.object(KEY).unwrap(), Vec::<u8>::new());
        assert_eq!(
            s3.received()
                .iter()
                .filter(|request| request.is(Method::PUT, "partNumber"))
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn a_part_answered_without_an_etag_fails_the_upload_and_aborts_it() {
        let (address, s3) = fake_s3().await;
        *s3.parts_without_etag.lock().unwrap() = true;

        let result = storage(address, 10).put(KEY, body(&[b"zip"])).await;

        assert!(matches!(result, Err(UseCaseError::Gateway { .. })));
        assert_eq!(s3.object(KEY), None);
        let received = s3.received();
        assert!(received.last().unwrap().is(Method::DELETE, "uploadId"));
        assert!(
            !received
                .iter()
                .any(|request| request.is(Method::POST, "uploadId"))
        );
    }

    #[tokio::test]
    async fn a_delete_answered_not_found_succeeds() {
        let router = Router::new().fallback(|| async { axum::http::StatusCode::NOT_FOUND });
        let address = serve(router).await;

        storage(address, 10).delete(KEY).await.unwrap();
    }

    #[tokio::test]
    async fn a_redirect_is_never_followed_so_the_signed_url_stays_with_the_storage() {
        let (other_address, other) = fake_s3().await;
        let target = format!("http://{other_address}/{BUCKET}/{KEY}");
        let router = Router::new().fallback(move || {
            let target = target.clone();
            async move {
                (
                    axum::http::StatusCode::TEMPORARY_REDIRECT,
                    [("location", target)],
                )
            }
        });
        let address = serve(router).await;
        let storage = storage(address, 10);

        let errors = [
            storage.get(KEY).await.err(),
            storage.put(KEY, body(&[b"zip"])).await.err(),
            storage.delete(KEY).await.err(),
        ];

        for error in errors {
            assert!(matches!(error, Some(UseCaseError::Gateway { .. })));
        }
        assert!(other.received().is_empty());
    }

    #[tokio::test]
    async fn failures_are_logged_with_the_operation_and_never_with_the_signed_url_or_keys() {
        let logs = captured::Logs::default();
        let _guard = tracing::subscriber::set_default(logs.clone());
        let (address, s3) = fake_s3().await;
        s3.fail("UploadPart");
        s3.fail("GetObject");
        s3.fail("DeleteObject");
        let unreachable = {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            drop(listener);
            address
        };

        for _ in 0..5 {
            tracing::callsite::rebuild_interest_cache();
            let refused = storage(address, 4);
            let _ = refused.put(KEY, body(&[b"0123456789"])).await;
            let _ = refused.get(KEY).await;
            let _ = refused.delete(KEY).await;
            let down = storage(unreachable, 4);
            let _ = down.put(KEY, body(&[b"zip"])).await;
            if ours(&logs).len() >= 4 {
                break;
            }
        }

        let everything = logs.events();
        for (_, fields) in &everything {
            for secret in ["X-Amz", "Signature", SECRET, ACCESS_KEY_ID] {
                assert!(!fields.contains(secret), "{secret} in {fields}");
            }
        }
        let events = ours(&logs);
        assert!(events.len() >= 4, "{everything:?}");
        for (level, fields) in &events {
            assert_eq!(*level, tracing::Level::WARN, "{fields}");
            for secret in ["http://", KEY] {
                assert!(!fields.contains(secret), "{secret} in {fields}");
            }
        }
        assert!(
            events
                .iter()
                .any(|(_, fields)| fields.contains("status=500"))
        );
        assert!(
            events
                .iter()
                .any(|(_, fields)| fields.contains("connect=true"))
        );
    }

    fn ours(logs: &captured::Logs) -> Vec<(tracing::Level, String)> {
        logs.events()
            .into_iter()
            .filter(|(_, fields)| fields.contains("service="))
            .collect()
    }

    const COMPANY_FOLDER: &str = "tasks/0192f1c2-7a3b-7c4d-8e5f-60718293a4b5/";

    fn insert(s3: &FakeS3, key: &str) {
        s3.objects
            .lock()
            .unwrap()
            .insert(key.to_string(), b"photo".to_vec());
    }

    #[tokio::test]
    async fn delete_prefix_lists_and_deletes_the_company_folder_in_batches_of_a_thousand() {
        let (address, s3) = fake_s3().await;
        for index in 0..2_005 {
            insert(&s3, &format!("{COMPANY_FOLDER}{index:05}"));
        }
        let other = "tasks/0192f1c2-7a3b-7c4d-8e5f-60718293a4b6/00001";
        insert(&s3, other);
        insert(&s3, KEY);

        let deleted = storage(address, 10)
            .delete_prefix(COMPANY_FOLDER)
            .await
            .unwrap();

        assert_eq!(deleted, 2_005);
        assert_eq!(*s3.deleted_batches.lock().unwrap(), [1_000, 1_000, 5]);
        let mut left: Vec<String> = s3.objects.lock().unwrap().keys().cloned().collect();
        left.sort();
        assert_eq!(left, [KEY.to_string(), other.to_string()]);
        for request in s3.received() {
            assert!(request.query.contains_key("X-Amz-Signature"));
        }
    }

    #[tokio::test]
    async fn a_key_that_could_leave_its_folder_is_refused_before_any_request() {
        let (address, s3) = fake_s3().await;
        let storage = storage(address, 10);

        for key in ["../other/x", "a/./b", "a//b", "", "a%2e%2e/b"] {
            let body = futures_util::stream::empty().boxed();
            assert!(storage.put(key, body).await.is_err(), "{key}");
            assert!(storage.get(key).await.is_err(), "{key}");
            assert!(storage.delete(key).await.is_err(), "{key}");
        }
        assert!(s3.received().is_empty());
    }

    #[tokio::test]
    async fn delete_prefix_stops_with_an_error_when_the_storage_lists_but_never_deletes() {
        let (address, s3) = fake_s3().await;
        for index in 0..1_001 {
            insert(&s3, &format!("{COMPANY_FOLDER}{index:05}"));
        }
        s3.fail("DeleteObjects ignored");

        assert!(matches!(
            storage(address, 10).delete_prefix(COMPANY_FOLDER).await,
            Err(UseCaseError::Gateway { .. })
        ));
        assert_eq!(*s3.deleted_batches.lock().unwrap(), [1_000]);
    }

    #[tokio::test]
    async fn delete_prefix_of_an_empty_folder_deletes_nothing() {
        let (address, s3) = fake_s3().await;

        assert_eq!(
            storage(address, 10)
                .delete_prefix(COMPANY_FOLDER)
                .await
                .unwrap(),
            0
        );
        assert!(s3.deleted_batches.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn delete_prefix_refuses_a_prefix_shorter_than_a_company_folder_before_any_request() {
        let (address, s3) = fake_s3().await;
        insert(&s3, KEY);

        for prefix in ["", "tasks/", "company-exports/", "tasks/0192f1c2"] {
            assert!(
                storage(address, 10).delete_prefix(prefix).await.is_err(),
                "{prefix}"
            );
        }
        assert!(s3.received().is_empty());
    }

    #[tokio::test]
    async fn delete_prefix_never_deletes_a_listed_key_outside_the_company_folder() {
        let (address, s3) = fake_s3().await;
        let ours = format!("{COMPANY_FOLDER}1");
        let other = "tasks/0192f1c2-7a3b-7c4d-8e5f-60718293a4b6/1";
        for key in [ours.as_str(), other, KEY] {
            insert(&s3, key);
        }
        s3.fail("ListObjectsV2 prefix");

        let deleted = storage(address, 10)
            .delete_prefix(COMPANY_FOLDER)
            .await
            .unwrap();

        assert_eq!(deleted, 1);
        let mut left: Vec<String> = s3.objects.lock().unwrap().keys().cloned().collect();
        left.sort();
        assert_eq!(left, [KEY.to_string(), other.to_string()]);
    }

    #[tokio::test]
    async fn a_delete_answered_with_an_error_fails_delete_prefix_so_the_purge_retries() {
        let (address, s3) = fake_s3().await;
        insert(&s3, &format!("{COMPANY_FOLDER}1"));
        s3.fail("DeleteObjects");

        assert!(matches!(
            storage(address, 10).delete_prefix(COMPANY_FOLDER).await,
            Err(UseCaseError::Gateway { .. })
        ));

        let (address, s3) = fake_s3().await;
        s3.fail("ListObjectsV2");
        assert!(matches!(
            storage(address, 10).delete_prefix(COMPANY_FOLDER).await,
            Err(UseCaseError::Gateway { .. })
        ));
    }

    #[test]
    fn the_debug_output_hides_the_credentials() {
        let settings = settings("127.0.0.1:9000".parse().unwrap(), true);
        let storage = S3FileStorage::new(settings.clone()).unwrap();

        for debug in [format!("{settings:?}"), format!("{storage:?}")] {
            assert!(!debug.contains(SECRET));
            assert!(!debug.contains(ACCESS_KEY_ID));
            assert!(debug.contains("server_side_encryption: true"));
        }
    }
}
